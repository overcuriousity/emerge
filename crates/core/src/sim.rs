//! The run loop: a queue of wake-up times, so that time jumps from one finished action to the next.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use rand::{RngExt, SeedableRng};
use serde::{Deserialize, Serialize};

use crate::action::{self, Action};
use crate::brain::readable::ReadableBrain;
use crate::brain::{AnyBrain, Brain, BrainKind, Choice, Observation, RandomBrain, observe};
use crate::data::{Catalogue, Scenario, Settings};
use crate::event::{DecisionRecord, Event, EventKind, Sink};
use crate::units::{AgentId, Minutes};
use crate::world::{SimRng, World};

/// Where one agent stands in carrying out its last choice.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Course {
    /// The action in progress.
    current: Option<Action>,
    /// What is left of the plan after `current`, next first.
    rest: Vec<Action>,
    /// What has been finished of this choice so far.
    done: Vec<Action>,
    /// What the brain saw when it made the choice.
    before: Option<Observation>,
}

/// (wake time, seeded tie-breaker, agent), smallest first.
type Wake = Reverse<(Minutes, u64, AgentId)>;

#[derive(Serialize, Deserialize)]
pub struct Simulation {
    pub world: World,
    brains: Vec<AnyBrain>,
    courses: Vec<Course>,
    rng: SimRng,
    queue: BinaryHeap<Wake>,
}

impl Simulation {
    pub fn new(settings: Settings, catalogue: Catalogue, scenario: &Scenario, seed: u64, brain: BrainKind) -> Simulation {
        let mut rng = SimRng::seed_from_u64(seed);
        let world = World::new(settings, catalogue, scenario, &mut rng);
        let brains: Vec<AnyBrain> = world
            .agents
            .iter()
            .map(|_| match brain {
                BrainKind::Random => AnyBrain::Random(RandomBrain),
                BrainKind::Readable => AnyBrain::Readable(Box::new(ReadableBrain::new(&world.catalogue, &world.settings))),
            })
            .collect();
        let courses = vec![Course::default(); world.agents.len()];
        let mut queue = BinaryHeap::with_capacity(world.agents.len());
        for agent in &world.agents {
            queue.push(Reverse((Minutes(0), rng.random::<u64>(), agent.id)));
        }
        Simulation { world, brains, courses, rng, queue }
    }

    /// Replaces one agent's brain, for transplanting a saved brain or for experiments.
    pub fn set_brain(&mut self, agent: AgentId, brain: AnyBrain) {
        self.brains[agent.index()] = brain;
    }

    pub fn brain(&self, agent: AgentId) -> &AnyBrain {
        &self.brains[agent.index()]
    }

    pub fn alive(&self) -> usize {
        self.world.agents.iter().filter(|a| a.alive).count()
    }

    /// Runs every wake-up due at or before `end`. An action still in progress then stays in
    /// progress, and a later call continues it.
    pub fn run_until(&mut self, end: Minutes, sink: &mut dyn Sink) {
        while let Some(Reverse((at, _, id))) = self.queue.peek().copied() {
            if at > end {
                break;
            }
            self.queue.pop();
            self.world.now = at;
            let i = id.index();

            if let Some(action) = self.courses[i].current.take() {
                let outcome = action::finish(&mut self.world, id, &action, at, &mut self.rng);
                self.courses[i].done.push(action);
                sink.event(&Event { at, agent: id, kind: EventKind::Finished(action, outcome) });
            }

            if self.world.agents[i].needs.is_dead() {
                let cause = self.world.agents[i].needs.first_empty(&self.world.catalogue);
                let agent = &mut self.world.agents[i];
                agent.alive = false;
                agent.died_of = cause;
                sink.event(&Event { at, agent: id, kind: EventKind::Died { cause } });
                continue;
            }

            let next = self.next_action(id, sink);
            let takes = action::start(&mut self.world, id, &next);
            sink.event(&Event { at, agent: id, kind: EventKind::Started(next) });
            self.courses[i].current = Some(next);
            let wake = Minutes(at.0.saturating_add(takes.0.max(1)));
            self.queue.push(Reverse((wake, self.rng.random::<u64>(), id)));
        }
        if self.world.now < end {
            self.world.now = end;
        }
    }

    /// The next step of the agent's plan, or a fresh decision when the plan is over or blocked.
    fn next_action(&mut self, id: AgentId, sink: &mut dyn Sink) -> Action {
        let i = id.index();
        let observation = observe(&self.world, id);
        if let Some(next) = self.courses[i].rest.first().copied() {
            let carry_on = match &self.courses[i].before {
                Some(start) => self.brains[i].carry_on(start, &observation),
                None => true,
            };
            if carry_on && action::is_legal(&self.world, id, &next) {
                self.courses[i].rest.remove(0);
                return next;
            }
        }

        let course = std::mem::take(&mut self.courses[i]);
        if let Some(before) = &course.before {
            self.brains[i].feedback(before, &observation, &course.done, course.rest.is_empty());
        }

        let candidates = action::candidates(&self.world, id);
        let choice = self.brains[i].decide(&observation, &candidates, &mut self.rng);
        let mut plan = usable_plan(&choice, &candidates, &self.world, id);
        sink.decision(&DecisionRecord { observation: observation.clone(), candidates, choice });
        let first = plan.remove(0);
        self.courses[i] = Course { current: None, rest: plan, done: Vec::new(), before: Some(observation) };
        first
    }

    pub fn save(&self) -> Vec<u8> {
        // The state holds only plain data, which always serialises.
        serde_json::to_vec(self).expect("simulation state serialises")
    }

    /// Reads a saved run and checks that its parts fit together, so that a damaged or
    /// hand-edited file is reported instead of crashing the run later.
    pub fn load(bytes: &[u8]) -> Result<Simulation, LoadError> {
        let sim: Simulation = serde_json::from_slice(bytes)?;
        let w = &sim.world;
        crate::data::validate_settings(&w.settings)?;
        let n = w.agents.len();
        let bad = |what: &str| Err(LoadError::Inconsistent(what.to_string()));
        if sim.brains.len() != n || sim.courses.len() != n {
            return bad("the numbers of agents, brains and plans differ");
        }
        let (goods, recipes, needs) = (w.catalogue.goods.len(), w.catalogue.recipes.len(), w.catalogue.needs.len());
        if w.ledger.inflow.len() != goods || w.ledger.outflow.len() != goods {
            return bad("the goods ledger does not match the catalogue");
        }
        for (i, agent) in w.agents.iter().enumerate() {
            if agent.id.index() != i || agent.holdings.len() != goods || agent.skills.recipes.len() != recipes || agent.needs.fill.len() != needs {
                return bad("an agent does not match the catalogue");
            }
            if agent.known_recipes.iter().any(|r| r.index() >= recipes) {
                return bad("an agent knows a recipe that does not exist");
            }
        }
        if w.sources.iter().enumerate().any(|(i, s)| s.id.0 as usize != i || s.good.index() >= goods) {
            return bad("a source does not match the catalogue");
        }
        let rooms = w.station.rooms.len();
        let room_ok = |r: Option<crate::station::RoomId>| r.is_none_or(|r| r.index() < rooms);
        let agent_ok = |a: Option<AgentId>| a.is_none_or(|a| a.index() < n);
        if w.station.tiles.len() != w.station.width as usize * w.station.height as usize
            || w.station.rooms.iter().enumerate().any(|(i, r)| r.id.index() != i || !agent_ok(r.owner))
        {
            return bad("the station map does not fit together");
        }
        if w.agents.iter().any(|a| !room_ok(a.room)) {
            return bad("an agent is in a room that does not exist");
        }
        if w.floor.len() != rooms || w.floor.iter().any(|f| f.len() != goods) || w.air.len() != goods {
            return bad("the floors or the air do not match the station and the catalogue");
        }
        for (i, o) in w.objects.iter().enumerate() {
            if o.id.index() != i
                || o.kind.index() >= w.catalogue.objects.len()
                || [&o.inputs, &o.outputs, &o.stored].iter().any(|v| v.len() != goods)
                || !room_ok(o.room)
                || !agent_ok(o.owner)
                || o.users.iter().any(|u| u.index() >= n)
            {
                return bad("an object does not match the catalogue or the station");
            }
        }
        if sim.queue.iter().any(|Reverse((_, _, id))| id.index() >= n) {
            return bad("the wake-up queue names an agent that does not exist");
        }
        for brain in &sim.brains {
            if let AnyBrain::Readable(b) = brain
                && !b.fits(&w.catalogue, &w.settings)
            {
                return bad("a brain was built for a different catalogue or settings");
            }
        }
        Ok(sim)
    }
}

#[derive(thiserror::Error, Debug)]
pub enum LoadError {
    #[error("not a saved run: {0}")]
    Json(#[from] serde_json::Error),
    #[error("the saved settings are invalid: {0}")]
    Settings(#[from] crate::data::DataError),
    #[error("the saved run does not fit together: {0}")]
    Inconsistent(String),
}

/// A brain's answer as a non-empty list of actions whose first is legal.
/// Anything unusable becomes the last candidate, which is always the wait.
fn usable_plan(choice: &Choice, candidates: &[Action], w: &World, a: AgentId) -> Vec<Action> {
    let fallback = || vec![*candidates.last().expect("candidates are never empty")];
    match choice {
        Choice::Act(i) => candidates.get(*i).map_or_else(fallback, |c| vec![*c]),
        Choice::Plan(actions) => match actions.first() {
            Some(first) if action::is_legal(w, a, first) => actions.clone(),
            _ => fallback(),
        },
    }
}

/// Turns a brain's answer into the action to start; anything unusable becomes the wait.
pub fn sanitise(choice: &Choice, candidates: &[Action], w: &World, a: AgentId) -> Action {
    usable_plan(choice, candidates, w, a)[0]
}
