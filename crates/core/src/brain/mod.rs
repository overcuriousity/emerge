//! The brain socket: what a brain is shown, what it may answer, and the brains that fit it.
//!
//! The world side lists what is physically possible. Everything about wanting lives behind
//! this trait, so a different kind of brain can be plugged in without touching the world.

pub mod model;
pub mod readable;
pub mod social;
pub mod suspicion;
pub mod valuation;

pub use model::{forecast, options};

use std::sync::Arc;

use rand::RngExt;
use serde::{Deserialize, Serialize};

use crate::action::Action;
use crate::data::NeedKind;
use crate::action::{has_free_place, walk_minutes};
use crate::station::RoomId;
use crate::units::{AgentId, GoodId, Minutes, ObjectId, ObjectTypeId, Qty, RecipeId, SourceId};
use crate::world::{SimRng, Skills, Traits, World};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceView {
    pub id: SourceId,
    pub good: GoodId,
    pub stock: Qty,
}

/// An object as a brain sees it. Goods are indexed by `GoodId`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ObjectView {
    pub id: ObjectId,
    pub kind: ObjectTypeId,
    /// How long the walk there takes from where the agent stands now.
    pub walk_minutes: u32,
    /// The length of the path there, in tiles; what "nearest" goes by.
    #[serde(default)]
    pub tiles: u32,
    pub on: bool,
    pub condition: f64,
    pub outputs: Vec<Qty>,
    pub inputs: Vec<Qty>,
    pub stored: Vec<Qty>,
    /// Whether another user would fit.
    pub free_places: bool,
    /// The moment its contents are as shown. A forecast moves it on as the machine is expected to produce.
    #[serde(default)]
    pub as_of: Minutes,
    /// Which process runs next, and how many minutes into it the machine is.
    #[serde(default)]
    pub next_process: usize,
    #[serde(default)]
    pub progress: u32,
    /// Whose it is, the room it stands in, and whether that room is connected to the grid.
    #[serde(default)]
    pub owner: Option<AgentId>,
    #[serde(default)]
    pub room: Option<RoomId>,
    #[serde(default = "yes")]
    pub powered: bool,
    /// Of all it holds (hopper, buffer and storage together), per good: what is the observer's own.
    #[serde(default)]
    pub own: Vec<Qty>,
    /// Whether it is the observer's: what it makes is then the observer's too.
    #[serde(default)]
    pub mine: bool,
}

fn yes() -> bool {
    true
}

/// Someone in the same room, as a brain sees them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PersonView {
    pub id: AgentId,
    /// The kind of thing they are doing, if anything.
    pub doing: Option<crate::action::ActionKind>,
    /// What they carry, per good.
    pub carrying: Vec<Qty>,
    pub health: f64,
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
    /// The room the agent is in, if any.
    #[serde(default)]
    pub room: Option<RoomId>,
    /// The objects it knows of: per type, the nearest few it may use.
    #[serde(default)]
    pub objects: Vec<Arc<ObjectView>>,
    /// Goods lying on the floor of its room, indexed by `GoodId`; all zero outside a room.
    #[serde(default)]
    pub floor: Vec<Qty>,
    #[serde(default)]
    pub grid_up: bool,
    /// What the grid is supplied with and asked for, as a meter on the wall would show.
    #[serde(default)]
    pub grid_supply: f64,
    #[serde(default)]
    pub grid_demand: f64,
    /// What the station's shared air holds, per good, and how many breathe it.
    #[serde(default)]
    pub air: Vec<Qty>,
    #[serde(default)]
    pub living: u32,
    /// Whose the room it is in is, and whether that room is connected to the grid.
    #[serde(default)]
    pub room_owner: Option<AgentId>,
    #[serde(default = "yes")]
    pub room_powered: bool,
    /// Of what it holds, and of what lies on the floor of its room, per good: what is its own.
    #[serde(default)]
    pub own: Vec<Qty>,
    #[serde(default)]
    pub floor_own: Vec<Qty>,
    /// The people it takes in: of those in its room, the next few after its own ID.
    #[serde(default)]
    pub people: Vec<PersonView>,
    /// The newest facts it knows, oldest first.
    #[serde(default)]
    pub facts: Arc<Vec<crate::knowledge::Fact>>,
    /// Its own agreements in force, the newest few, with what it still owes under each.
    #[serde(default)]
    pub agreements: Arc<Vec<crate::agreement::AgreementView>>,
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
            NeedKind::Reserve => 0.0,
            NeedKind::Threat => crate::knowledge::threat_fill(w, a, def),
        })
        .collect::<Vec<f64>>();
    let mut needs = needs;
    for (i, def) in w.catalogue.needs.iter().enumerate() {
        if def.kind == NeedKind::Reserve {
            needs[i] = crate::world::reserve_fill_net(&agent.holdings, &agent.needs.fill, crate::units::NeedId(i as u16), &w.catalogue, &w.settings);
        }
    }
    // What is the agent's own, per place, from one pass over the lots.
    let goods = w.catalogue.goods.len();
    let mut own = vec![Qty::ZERO; goods];
    let mut floor_own = vec![Qty::ZERO; goods];
    let mut own_in: Vec<(ObjectId, Vec<Qty>)> = Vec::new();
    for lot in w.lots.iter().filter(|l| l.owner == Some(a)) {
        let slot = match lot.place {
            crate::world::Place::Hands(holder) if holder == a => &mut own[lot.good.index()],
            crate::world::Place::Floor(room) if Some(room) == agent.room => &mut floor_own[lot.good.index()],
            crate::world::Place::Inputs(o) | crate::world::Place::Outputs(o) | crate::world::Place::Stored(o) => {
                let at = match own_in.binary_search_by_key(&o, |(id, _)| *id) {
                    Ok(at) => at,
                    Err(at) => {
                        own_in.insert(at, (o, vec![Qty::ZERO; goods]));
                        at
                    }
                };
                &mut own_in[at].1[lot.good.index()]
            }
            _ => continue,
        };
        *slot = slot.saturating_add(lot.qty);
    }
    let objects = w
        .visible_objects_with_distance(a)
        .into_iter()
        .map(|(id, tiles)| {
            let o = &w.objects[id.index()];
            Arc::new(ObjectView {
                id,
                kind: o.kind,
                walk_minutes: walk_minutes(tiles as usize, &w.settings).min(u32::MAX as u64) as u32,
                tiles,
                on: o.on,
                condition: o.condition,
                outputs: o.outputs.clone(),
                inputs: o.inputs.clone(),
                stored: o.stored.clone(),
                free_places: has_free_place(w, id),
                as_of: w.now,
                next_process: o.next_process,
                progress: o.progress,
                owner: o.owner,
                room: o.room,
                powered: o.room.is_none_or(|r| w.station.rooms[r.index()].powered),
                mine: o.owner == Some(a),
                own: match own_in.binary_search_by_key(&id, |(o, _)| *o) {
                    Ok(at) => own_in[at].1.clone(),
                    Err(_) => vec![Qty::ZERO; goods],
                },
            })
        })
        .collect();
    let floor = match agent.room {
        Some(r) => w.floor[r.index()].clone(),
        None => vec![Qty::ZERO; w.catalogue.goods.len()],
    };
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
        room: agent.room,
        objects,
        floor,
        grid_up: w.grid_up,
        grid_supply: w.grid_supply,
        grid_demand: w.grid_demand,
        air: w.air.clone(),
        living: w.agents.iter().filter(|a| a.alive).count() as u32,
        room_owner: agent.room.and_then(|r| w.station.rooms[r.index()].owner),
        room_powered: agent.room.is_none_or(|r| w.station.rooms[r.index()].powered),
        own,
        floor_own,
        people: w
            .people(a)
            .into_iter()
            .map(|p| {
                let other = &w.agents[p.index()];
                PersonView { id: p, doing: other.doing.map(|action| action.kind()), carrying: other.holdings.clone(), health: other.needs.health }
            })
            .collect(),
        facts: Arc::new(crate::action::shown_facts(w, a)),
        agreements: Arc::new(w.agreements_of(a)),
    }
}

/// A brain's answer: one of the candidates by index, or a sequence it commits to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Choice {
    Act(usize),
    Plan(Vec<Action>),
    /// Propose these terms to someone in the room, for so many days or open-ended.
    Offer { with: AgentId, terms: Vec<crate::agreement::Term>, days: Option<u32> },
}

pub trait Brain {
    fn decide(&mut self, obs: &Observation, candidates: &[Action], rng: &mut SimRng) -> Choice;
    /// Called when a choice has run its course. `done` are the actions actually finished;
    /// `completed` is false if the choice was cut short.
    fn feedback(&mut self, before: &Observation, after: &Observation, done: &[Action], completed: bool);
    /// As `feedback`, with what the agent saw before each finished step and after the last, so
    /// that a brain can judge each step on its own. By default only the first and last count.
    fn feedback_steps(&mut self, states: &[Observation], done: &[Action], completed: bool) {
        if let (Some(first), Some(last)) = (states.first(), states.last()) {
            self.feedback(first, last, done, completed);
        }
    }
    /// Asked between the steps of a plan: carry on, or stop and decide afresh?
    /// `start` is what the brain saw when it chose the plan.
    fn carry_on(&mut self, _start: &Observation, _now: &Observation) -> bool {
        true
    }
    /// How much it thinks of another agent, 0 to 1: what company with them is worth to it. The
    /// world asks after a talk or a gift and clamps the answer. Trust is the brain's own business.
    fn regard(&self, _other: AgentId) -> f64 {
        1.0
    }
    /// Asked when another agent proposes terms: accept, reject, or counter once. `obs` is what the
    /// brain sees now. Also asked of a proposer whose offer was countered.
    fn consider(&mut self, _obs: &Observation, _proposal: &crate::agreement::Proposal, _rng: &mut SimRng) -> crate::agreement::Reply {
        crate::agreement::Reply::Reject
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

/// Gives fixed answers to every question of the socket. For tests.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StubBrain {
    pub choice: Choice,
    pub regard: f64,
    pub reply: crate::agreement::Reply,
}

impl Brain for StubBrain {
    fn decide(&mut self, _: &Observation, _: &[Action], _: &mut SimRng) -> Choice {
        self.choice.clone()
    }
    fn feedback(&mut self, _: &Observation, _: &Observation, _: &[Action], _: bool) {}
    fn regard(&self, _: AgentId) -> f64 {
        self.regard
    }
    fn consider(&mut self, _: &Observation, _: &crate::agreement::Proposal, _: &mut SimRng) -> crate::agreement::Reply {
        self.reply.clone()
    }
}

/// Every kind of brain that can sit in the socket. A new kind adds a variant here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum AnyBrain {
    Random(RandomBrain),
    Scripted(ScriptedBrain),
    Stub(StubBrain),
    /// Boxed because it is far larger than the others.
    Readable(Box<readable::ReadableBrain>),
}

impl Brain for AnyBrain {
    fn decide(&mut self, obs: &Observation, candidates: &[Action], rng: &mut SimRng) -> Choice {
        match self {
            AnyBrain::Random(b) => b.decide(obs, candidates, rng),
            AnyBrain::Scripted(b) => b.decide(obs, candidates, rng),
            AnyBrain::Stub(b) => b.decide(obs, candidates, rng),
            AnyBrain::Readable(b) => b.decide(obs, candidates, rng),
        }
    }
    fn feedback(&mut self, before: &Observation, after: &Observation, done: &[Action], completed: bool) {
        match self {
            AnyBrain::Random(b) => b.feedback(before, after, done, completed),
            AnyBrain::Scripted(b) => b.feedback(before, after, done, completed),
            AnyBrain::Stub(b) => b.feedback(before, after, done, completed),
            AnyBrain::Readable(b) => b.feedback(before, after, done, completed),
        }
    }
    fn feedback_steps(&mut self, states: &[Observation], done: &[Action], completed: bool) {
        match self {
            AnyBrain::Random(b) => b.feedback_steps(states, done, completed),
            AnyBrain::Scripted(b) => b.feedback_steps(states, done, completed),
            AnyBrain::Stub(b) => b.feedback_steps(states, done, completed),
            AnyBrain::Readable(b) => b.feedback_steps(states, done, completed),
        }
    }
    fn carry_on(&mut self, start: &Observation, now: &Observation) -> bool {
        match self {
            AnyBrain::Random(b) => b.carry_on(start, now),
            AnyBrain::Scripted(b) => b.carry_on(start, now),
            AnyBrain::Stub(b) => b.carry_on(start, now),
            AnyBrain::Readable(b) => b.carry_on(start, now),
        }
    }
    fn consider(&mut self, obs: &Observation, proposal: &crate::agreement::Proposal, rng: &mut SimRng) -> crate::agreement::Reply {
        match self {
            AnyBrain::Random(b) => b.consider(obs, proposal, rng),
            AnyBrain::Scripted(b) => b.consider(obs, proposal, rng),
            AnyBrain::Stub(b) => b.consider(obs, proposal, rng),
            AnyBrain::Readable(b) => b.consider(obs, proposal, rng),
        }
    }
    fn regard(&self, other: AgentId) -> f64 {
        match self {
            AnyBrain::Random(b) => b.regard(other),
            AnyBrain::Scripted(b) => b.regard(other),
            AnyBrain::Stub(b) => b.regard(other),
            AnyBrain::Readable(b) => b.regard(other),
        }
    }
}

/// Which kind of brain a new simulation gives its agents.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BrainKind {
    Random,
    Readable,
}
