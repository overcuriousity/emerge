//! Running totals of a run, kept while it goes on so that no stream has to be stored.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::action::Action;
use crate::brain::observe;
use crate::brain::valuation::dissatisfaction;
use crate::event::{DecisionRecord, Event, EventKind, HashSink, Sink};
use crate::sim::Simulation;
use crate::units::{AgentId, Minutes, NeedId};

/// The order of `Summary::minutes_by_action`.
pub const ACTION_NAMES: [&str; SLOTS] = ["gather", "craft", "consume", "rest", "wait", "walk", "put", "take", "operate", "repair", "relieve", "give", "attack", "observe", "talk", "agree"];
const SLOTS: usize = 16;

fn action_slot(action: &Action) -> usize {
    match action {
        Action::Gather { .. } | Action::GatherFrom { .. } => 0,
        Action::Craft { .. } => 1,
        Action::Consume { .. } => 2,
        Action::Rest { .. } | Action::RestAt { .. } => 3,
        Action::Wait { .. } => 4,
        Action::Move { .. } => 5,
        Action::Put { .. } => 6,
        Action::Take { .. } => 7,
        Action::Operate { .. } => 8,
        Action::Repair { .. } => 9,
        Action::Relieve { .. } => 10,
        Action::Give { .. } => 11,
        Action::Attack { .. } => 12,
        Action::Observe { .. } => 13,
        Action::Talk { .. } => 14,
        Action::Agree { .. } => 15,
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Summary {
    pub events: u64,
    /// The same fingerprint a `HashSink` gives for the same events.
    pub hash: u64,
    pub decisions: u64,
    /// Minutes spent per kind of action, in the order of `ACTION_NAMES`.
    pub minutes_by_action: [u64; SLOTS],
    pub deaths: Vec<(AgentId, Minutes, Option<NeedId>)>,
    #[serde(skip)]
    started: BTreeMap<AgentId, Minutes>,
}

impl Default for Summary {
    fn default() -> Self {
        Summary { events: 0, hash: HashSink::default().hash, decisions: 0, minutes_by_action: [0; SLOTS], deaths: Vec::new(), started: BTreeMap::new() }
    }
}

impl Sink for Summary {
    fn event(&mut self, e: &Event) {
        let mut hasher = HashSink { hash: self.hash, events: self.events };
        hasher.event(e);
        self.hash = hasher.hash;
        self.events = hasher.events;
        match &e.kind {
            EventKind::Started(_) => {
                self.started.insert(e.agent, e.at);
            }
            EventKind::Finished(action, _) => {
                if let Some(began) = self.started.remove(&e.agent) {
                    self.minutes_by_action[action_slot(action)] += e.at.0.saturating_sub(began.0);
                }
            }
            EventKind::Died { cause, .. } => self.deaths.push((e.agent, e.at, *cause)),
            EventKind::Arrived | EventKind::Entered { .. } | EventKind::Infra(_) | EventKind::Used { .. } | EventKind::Agreed { .. } | EventKind::Declined { .. } | EventKind::Kept { .. } | EventKind::Broke { .. } | EventKind::Ended { .. } => {}
        }
    }

    fn decision(&mut self, _: &DecisionRecord) {
        self.decisions += 1;
    }
}

impl Summary {
    /// The share of all acted time spent on each kind of action. All zero before anything finished.
    pub fn action_shares(&self) -> [f64; SLOTS] {
        let total: u64 = self.minutes_by_action.iter().sum();
        if total == 0 {
            return [0.0; SLOTS];
        }
        self.minutes_by_action.map(|m| m as f64 / total as f64)
    }
}

/// Mean dissatisfaction of the living agents now. Zero when nobody is alive.
pub fn mean_dissatisfaction(sim: &Simulation) -> f64 {
    let w = &sim.world;
    let living: Vec<f64> = w.agents.iter().filter(|a| a.alive).map(|a| dissatisfaction(&observe(w, a.id).needs, &w.catalogue, &w.settings)).collect();
    if living.is_empty() { 0.0 } else { living.iter().sum::<f64>() / living.len() as f64 }
}
