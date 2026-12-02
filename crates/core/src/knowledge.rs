//! What agents know: facts, each with a source and an age. A fact is learnt by being there when
//! something happens, or by being told. Nothing here says what a fact means; that is the brain's.

use rand::RngExt;
use serde::{Deserialize, Serialize};

use crate::action::{Action, Outcome};
use crate::station::RoomId;
use crate::units::{AgentId, Minutes, Qty};
use crate::world::{SimRng, World};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct FactId(pub u32);

/// How an agent came by a fact. (The plan calls this `Source`; the stage 1 harness has a `Source` already.)
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum FactSource {
    /// It was done to the agent, or to its thing.
    Own,
    /// It was there and noticed.
    Saw,
    /// Someone told it.
    Told(AgentId),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum What {
    /// Someone finished an action. `owner`: whose thing or goods it used, if another's and without a permit.
    Did { actor: AgentId, action: Action, outcome: Outcome, owner: Option<AgentId> },
    /// `a` proposed these terms to `b`, and they were accepted.
    Agreed { agreement: crate::agreement::AgreementId, a: AgentId, b: AgentId, terms: Vec<crate::agreement::Term> },
    /// A proposal by `from` came to nothing: `by` said no.
    Declined { from: AgentId, by: AgentId },
    /// `by` performed, or did not perform, a term by the time it fell due.
    Kept { agreement: crate::agreement::AgreementId, by: AgentId, term: u16 },
    Broke { agreement: crate::agreement::AgreementId, by: AgentId, term: u16 },
    /// An agreement was ended.
    Ended { agreement: crate::agreement::AgreementId },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    pub id: FactId,
    /// When it happened. A fact keeps its ID and its time wherever it goes.
    pub at: Minutes,
    pub source: FactSource,
    /// Whether it is known in full: with its quantities and its exact outcome.
    pub detail: bool,
    pub what: What,
}

impl What {
    /// The same without what only a close look shows: every quantity zero, the outcome only done or failed.
    fn at_a_glance(&self) -> What {
        match self {
            What::Did { actor, action, outcome, owner } => {
                let action = match *action {
                    Action::Give { to, good, .. } => Action::Give { to, good, qty: Qty::ZERO },
                    other => other,
                };
                let outcome = if *outcome == Outcome::Failed { Outcome::Failed } else { Outcome::Done };
                What::Did { actor: *actor, action, outcome, owner: *owner }
            }
            What::Agreed { agreement, a, b, terms } => {
                use crate::agreement::{Deed, Duty, Term};
                let blur = |d: Deed| Deed { qty: Qty::ZERO, minutes: 0, ..d };
                let terms = terms
                    .iter()
                    .map(|t| Term {
                        duty: match t.duty {
                            Duty::Perform(d) => Duty::Perform(blur(d)),
                            Duty::Refrain(d) => Duty::Refrain(blur(d)),
                            Duty::Permit(d) => Duty::Permit(blur(d)),
                        },
                        ..*t
                    })
                    .collect();
                What::Agreed { agreement: *agreement, a: *a, b: *b, terms }
            }
            other => other.clone(),
        }
    }
}

impl World {
    /// The agent learns a fact, unless it knows it already. Beyond `max_facts` the oldest goes.
    /// Returns whether it was new.
    pub fn learn(&mut self, a: AgentId, fact: Fact) -> bool {
        let limit = self.settings.max_facts.max(1);
        let Some(agent) = self.agents.get_mut(a.index()) else { return false };
        if !agent.alive || agent.knowledge.iter().any(|f| f.id == fact.id) {
            return false;
        }
        agent.knowledge.push(fact);
        if agent.knowledge.len() > limit {
            let over = agent.knowledge.len() - limit;
            agent.knowledge.drain(..over);
        }
        true
    }

    /// The chance that an agent notices what happens around it, by what it is doing itself.
    fn notice_chance(&self, a: AgentId) -> f64 {
        let s = &self.settings;
        match self.agents[a.index()].doing {
            Some(Action::Observe { .. }) => s.notice_chance_observing,
            None | Some(Action::Wait { .. }) => s.notice_chance_idle,
            Some(Action::Rest { .. } | Action::RestAt { .. }) => s.notice_chance_asleep,
            Some(_) => s.notice_chance_busy,
        }
    }
}

/// Lets those present learn of something. The one it was done to (`to`) and the owner whose thing
/// it used, if present, learn it for certain and in full, with no random number. Every other agent
/// in the room, in ID order, draws one number against the chance for what it is doing; one who
/// observes sees it in full, anyone else at a glance. The actor stores nothing.
pub fn notice(w: &mut World, room: RoomId, actor: AgentId, to: Option<AgentId>, what: What, at: Minutes, rng: &mut SimRng) -> FactId {
    let id = FactId(w.next_fact);
    w.next_fact = w.next_fact.wrapping_add(1);
    let owner = match &what {
        What::Did { owner, .. } => *owner,
        _ => None,
    };
    let glance = what.at_a_glance();
    for other in w.present(room) {
        if other == actor {
            continue;
        }
        if Some(other) == to || Some(other) == owner {
            w.learn(other, Fact { id, at, source: FactSource::Own, detail: true, what: what.clone() });
            continue;
        }
        let chance = w.notice_chance(other);
        if rng.random::<f64>() < chance {
            let observing = matches!(w.agents[other.index()].doing, Some(Action::Observe { .. }));
            if observing {
                teach(w, other, &what);
            }
            w.learn(other, Fact { id, at, source: FactSource::Saw, detail: observing, what: if observing { what.clone() } else { glance.clone() } });
        }
    }
    id
}

/// Learning by watching: an observer who sees someone more skilled at what the action uses gains a little of it.
fn teach(w: &mut World, watcher: AgentId, what: &What) {
    let What::Did { actor, action, .. } = what else { return };
    let gain = w.settings.skill_gain_per_observation;
    match *action {
        Action::Gather { .. } | Action::GatherFrom { .. } => {
            let theirs = w.agents[actor.index()].skills.gather;
            let mine = &mut w.agents[watcher.index()].skills.gather;
            if theirs > *mine {
                *mine = (*mine + gain).min(1.0);
            }
        }
        Action::Craft { recipe } => {
            let theirs = w.agents[actor.index()].skills.recipes.get(recipe.index()).copied().unwrap_or(0.0);
            if let Some(mine) = w.agents[watcher.index()].skills.recipes.get_mut(recipe.index())
                && theirs > *mine
            {
                *mine = (*mine + gain).min(1.0);
            }
        }
        _ => {}
    }
}

/// Two people had to do with each other (a talk, a gift): each gains, in every need that is met
/// by company, that need's `social_fill` times what it thinks of the other (0 to 1).
pub fn socialise(w: &mut World, a: AgentId, b: AgentId, a_thinks_of_b: f64, b_thinks_of_a: f64) {
    for (who, regard) in [(a, a_thinks_of_b), (b, b_thinks_of_a)] {
        let regard = if regard.is_finite() { regard.clamp(0.0, 1.0) } else { 0.0 };
        for (i, def) in w.catalogue.needs.iter().enumerate() {
            if def.social_fill > 0.0 {
                w.agents[who.index()].needs.add(crate::units::NeedId(i as u16), def.social_fill * regard);
            }
        }
    }
}

/// How full a threat need is for an agent: 1 less `per_incident` for every fact younger than
/// `memory_days` of a successful attack or of a use without a permit, counted whole if the agent
/// was the target or the owner and at `threat_hearsay_share` otherwise; the sum scaled up by
/// what the agent owns.
pub fn threat_fill(w: &World, a: AgentId, def: &crate::data::NeedDef) -> f64 {
    let s = &w.settings;
    let agent = &w.agents[a.index()];
    let since = w.now.0.saturating_sub((def.memory_days * crate::units::DAY as f64) as u64);
    let mut sum = 0.0;
    for fact in agent.knowledge.iter().filter(|f| f.at.0 >= since) {
        let What::Did { action, outcome, owner, .. } = &fact.what else { continue };
        let attack_on = match action {
            Action::Attack { target } if *outcome == Outcome::Done => Some(*target),
            _ => None,
        };
        if attack_on.is_none() && owner.is_none() {
            continue;
        }
        let mine = attack_on == Some(a) || *owner == Some(a);
        sum += def.per_incident * if mine { 1.0 } else { s.threat_hearsay_share };
    }
    let wealth = if s.threat_wealth_units > 0.0 { (w.owned_units(a) / s.threat_wealth_units).min(1.0) } else { 0.0 };
    1.0 - (sum * (1.0 + s.threat_wealth_gain * wealth)).min(1.0)
}
