//! Linking what went wrong to what was done before it. An agent keeps the kinds of act it saw,
//! did or was told of; when it is hurt, every kind of act in the time before becomes a little
//! more suspect, and every time such an act passes without hurt, a little less. Nothing here
//! names an act as dangerous: the tallies do. They can be wrong.

use serde::{Deserialize, Serialize};

use crate::action::{Action, ActionKind};
use crate::brain::Observation;
use crate::data::{Catalogue, NeedKind, Settings};
use crate::infrastructure::Switch;
use crate::units::{AgentId, DAY, GoodId, HOUR, Minutes, ObjectId, ObjectTypeId};

/// A kind of act as it is remembered: what was done, to what kind of thing, with what good, and
/// for a switch which way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ActKind {
    pub kind: ActionKind,
    pub thing: Option<ObjectTypeId>,
    pub good: Option<GoodId>,
    pub on: Option<bool>,
}

impl ActKind {
    /// The kind of an action, given the kinds of the objects the agent has seen.
    pub fn of(action: &Action, kinds: &[(ObjectId, ObjectTypeId)]) -> ActKind {
        let thing = |o: ObjectId| kinds.binary_search_by_key(&o, |(id, _)| *id).ok().map(|i| kinds[i].1);
        let (object, good, on) = match *action {
            Action::Operate { switch: Switch::Object(o), on } => (Some(o), None, Some(on)),
            Action::Operate { switch: Switch::Room(_), on } => (None, None, Some(on)),
            Action::GatherFrom { object, good } => (Some(object), Some(good), None),
            Action::Put { good, into } => (into, Some(good), None),
            Action::Take { good, from } => (from, Some(good), None),
            Action::Consume { good } | Action::Give { good, .. } => (None, Some(good), None),
            Action::Repair { object } | Action::RestAt { object, .. } => (Some(object), None, None),
            Action::Relieve { at } => (at, None, None),
            _ => (None, None, None),
        };
        ActKind { kind: action.kind(), thing: object.and_then(thing), good, on }
    }
}

/// How often a kind of act was met with, and how often hurt followed within the time looked back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tally {
    pub met: f64,
    pub before_hurt: f64,
}

/// What the agent last felt of the things whose worsening counts as hurt.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Felt {
    pub health: f64,
    /// The fill of each ambient need (the air), in need order.
    pub ambient: Vec<f64>,
    pub grid_up: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Suspicion {
    /// Sorted by kind.
    pub of: Vec<(ActKind, Tally)>,
    /// The acts met with in the time looked back, oldest first: when, what kind, by whom, and
    /// how much the knowledge counts (hearsay less).
    pub recent: Vec<(Minutes, ActKind, AgentId, f64)>,
    pub felt: Option<Felt>,
    /// When it was last hurt: one hurt is not counted again within the hour.
    pub hurt_at: Option<Minutes>,
}

impl Suspicion {
    fn tally(&mut self, kind: ActKind) -> &mut Tally {
        let i = match self.of.binary_search_by_key(&kind, |(k, _)| *k) {
            Ok(i) => i,
            Err(i) => {
                self.of.insert(i, (kind, Tally::default()));
                i
            }
        };
        &mut self.of[i].1
    }

    /// How suspect a kind of act is, from 0 to 1: the share of the times it was met with that
    /// hurt followed, with `suspicion_prior` meetings without hurt counted in beforehand.
    pub fn get(&self, kind: ActKind, s: &Settings) -> f64 {
        match self.of.binary_search_by_key(&kind, |(k, _)| *k) {
            Ok(i) => {
                let t = self.of[i].1;
                (t.before_hurt / (t.met + s.suspicion_prior).max(f64::MIN_POSITIVE)).clamp(0.0, 1.0)
            }
            Err(_) => 0.0,
        }
    }

    /// An act was seen, done or told of.
    pub fn met(&mut self, at: Minutes, kind: ActKind, by: AgentId, weight: f64, s: &Settings) {
        if s.suspicion_days <= 0.0 {
            return;
        }
        self.tally(kind).met += weight;
        self.recent.push((at, kind, by, weight));
        // An act already followed by a hurt that came before it was known is not counted again.
    }

    /// Looks at what the agent feels now. If it is worse off than at the last look in a way that
    /// counts as hurt (health lost, the air thinner, the grid gone down), every kind of act met
    /// with in the time looked back is counted once as followed by hurt. Returns whether it was.
    pub fn feel(&mut self, obs: &Observation, cat: &Catalogue, s: &Settings) -> bool {
        if s.suspicion_days <= 0.0 {
            return false;
        }
        let ambient: Vec<f64> = cat.needs.iter().zip(&obs.needs).filter(|(def, _)| def.kind == NeedKind::Ambient).map(|(_, fill)| *fill).collect();
        let now = Felt { health: obs.health, ambient, grid_up: obs.grid_up };
        let hurt = self.felt.as_ref().is_some_and(|was| {
            now.health < was.health - 1e-9 || (was.grid_up && !now.grid_up) || now.ambient.iter().zip(&was.ambient).any(|(is, was)| *is < *was - 1e-9)
        });
        self.felt = Some(now);
        let since = Minutes(obs.now.0.saturating_sub((s.suspicion_days * DAY as f64) as u64));
        self.recent.retain(|(at, ..)| *at >= since);
        if !hurt || self.hurt_at.is_some_and(|at| obs.now.0 < at.0 + HOUR) {
            return false;
        }
        self.hurt_at = Some(obs.now);
        let mut kinds: Vec<(ActKind, f64)> = Vec::new();
        for (_, kind, _, weight) in &self.recent {
            match kinds.iter_mut().find(|(k, _)| k == kind) {
                Some((_, most)) => *most = most.max(*weight),
                None => kinds.push((*kind, *weight)),
            }
        }
        for (kind, weight) in kinds {
            self.tally(kind).before_hurt += weight;
        }
        true
    }
}
