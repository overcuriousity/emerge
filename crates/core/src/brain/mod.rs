//! The brain socket: what a brain is shown, what it may answer, and the brains that fit it.
//!
//! The world side lists what is physically possible. Everything about wanting lives behind
//! this trait, so a different kind of brain can be plugged in without touching the world.

pub mod model;
pub mod readable;
pub mod valuation;

use rand::RngExt;
use serde::{Deserialize, Serialize};

use crate::action::Action;
use crate::data::NeedKind;
use crate::units::{AgentId, GoodId, Minutes, Qty, RecipeId, SourceId};
use crate::world::{SimRng, Skills, Traits, World};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceView {
    pub id: SourceId,
    pub good: GoodId,
    pub stock: Qty,
}

/// Everything a brain is shown. Bounded in size, so that a network can take it as input:
/// sources are the first `max_observed_sources` the agent may use, by ID.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Observation {
    pub now: Minutes,
    pub agent: AgentId,
    /// Fill per need, with reserve needs computed from holdings.
    pub needs: Vec<f64>,
    pub health: f64,
    /// Adrenalin, 0 to 1.
    pub stress: f64,
    pub holdings: Vec<Qty>,
    pub carry_free: f64,
    pub traits: Traits,
    pub skills: Skills,
    pub known_recipes: Vec<RecipeId>,
    pub sources: Vec<SourceView>,
}

pub fn observe(w: &World, a: AgentId) -> Observation {
    let agent = &w.agents[a.index()];
    let needs = w
        .catalogue
        .needs
        .iter()
        .enumerate()
        .map(|(i, def)| match def.kind {
            NeedKind::Drain | NeedKind::Ambient | NeedKind::Pressure => agent.needs.fill[i],
            NeedKind::Reserve => w.reserve_fill(a, crate::units::NeedId(i as u16)),
        })
        .collect();
    let sources = w
        .visible_sources(a)
        .map(|s| SourceView { id: s.id, good: s.good, stock: w.source_stock_at(s.id, w.now) })
        .collect();
    Observation {
        now: w.now,
        agent: a,
        needs,
        health: agent.needs.health,
        stress: agent.needs.stress,
        holdings: agent.holdings.clone(),
        carry_free: (w.settings.carry_capacity - w.carried_weight(a)).max(0.0),
        traits: agent.traits,
        skills: agent.skills.clone(),
        known_recipes: agent.known_recipes.clone(),
        sources,
    }
}

/// A brain's answer: one of the candidates by index, or a sequence it commits to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Choice {
    Act(usize),
    Plan(Vec<Action>),
}

pub trait Brain {
    fn decide(&mut self, obs: &Observation, candidates: &[Action], rng: &mut SimRng) -> Choice;
    /// Called when a choice has run its course. `done` are the actions actually finished;
    /// `completed` is false if the choice was cut short.
    fn feedback(&mut self, before: &Observation, after: &Observation, done: &[Action], completed: bool);
    /// Asked between the steps of a plan: carry on, or stop and decide afresh?
    /// `start` is what the brain saw when it chose the plan.
    fn carry_on(&mut self, _start: &Observation, _now: &Observation) -> bool {
        true
    }
}

/// Picks any candidate with equal chance. The baseline every other brain should beat.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RandomBrain;

impl Brain for RandomBrain {
    fn decide(&mut self, _: &Observation, candidates: &[Action], rng: &mut SimRng) -> Choice {
        Choice::Act(rng.random_range(0..candidates.len().max(1)))
    }
    fn feedback(&mut self, _: &Observation, _: &Observation, _: &[Action], _: bool) {}
}

/// Always gives the same answer, whatever it is shown. For experiments and tests.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScriptedBrain {
    pub choice: Choice,
}

impl Brain for ScriptedBrain {
    fn decide(&mut self, _: &Observation, _: &[Action], _: &mut SimRng) -> Choice {
        self.choice.clone()
    }
    fn feedback(&mut self, _: &Observation, _: &Observation, _: &[Action], _: bool) {}
}

/// Every kind of brain that can sit in the socket. A new kind adds a variant here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum AnyBrain {
    Random(RandomBrain),
    Scripted(ScriptedBrain),
    /// Boxed because it is far larger than the others.
    Readable(Box<readable::ReadableBrain>),
}

impl Brain for AnyBrain {
    fn decide(&mut self, obs: &Observation, candidates: &[Action], rng: &mut SimRng) -> Choice {
        match self {
            AnyBrain::Random(b) => b.decide(obs, candidates, rng),
            AnyBrain::Scripted(b) => b.decide(obs, candidates, rng),
            AnyBrain::Readable(b) => b.decide(obs, candidates, rng),
        }
    }
    fn feedback(&mut self, before: &Observation, after: &Observation, done: &[Action], completed: bool) {
        match self {
            AnyBrain::Random(b) => b.feedback(before, after, done, completed),
            AnyBrain::Scripted(b) => b.feedback(before, after, done, completed),
            AnyBrain::Readable(b) => b.feedback(before, after, done, completed),
        }
    }
    fn carry_on(&mut self, start: &Observation, now: &Observation) -> bool {
        match self {
            AnyBrain::Random(b) => b.carry_on(start, now),
            AnyBrain::Scripted(b) => b.carry_on(start, now),
            AnyBrain::Readable(b) => b.carry_on(start, now),
        }
    }
}

/// Which kind of brain a new simulation gives its agents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrainKind {
    Random,
    Readable,
}
