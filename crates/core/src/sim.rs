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
use crate::station::Pos;
use crate::population::IMMIGRATION;
use crate::units::{AgentId, DAY, Minutes};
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
    /// The legs of a walk still to finish; the first is under way.
    #[serde(default)]
    legs: Vec<Vec<Pos>>,
    /// When the walk began, and how many of its tiles are behind the agent.
    #[serde(default)]
    walk_start: Minutes,
    #[serde(default)]
    walked: usize,
    /// The action waiting at the end of the walk; none for a move chosen for its own sake.
    #[serde(default)]
    waiting: Option<Action>,
    /// What the agent saw before each step of the choice so far, the first being `before`.
    #[serde(default)]
    states: Vec<Observation>,
    /// When the action in progress began (the walk, for a walk).
    #[serde(default)]
    began: Minutes,
    /// The time of the wake-up this agent is waiting for. A wake-up at any other time is stale
    /// (its action was cut short) and is ignored. None, as in runs saved before stage 3, takes any.
    #[serde(default)]
    expect: Option<Minutes>,
    /// Whether the choice was cut short from outside, so that it does not count as carried out.
    #[serde(default)]
    cut: bool,
}

/// The wake-ups of the infrastructure carry this in place of an agent.
pub const INFRASTRUCTURE: AgentId = AgentId(u32::MAX);

/// (wake time, seeded tie-breaker, agent), smallest first.
type Wake = Reverse<(Minutes, u64, AgentId)>;

#[derive(Serialize, Deserialize)]
pub struct Simulation {
    pub world: World,
    brains: Vec<AnyBrain>,
    courses: Vec<Course>,
    rng: SimRng,
    queue: BinaryHeap<Wake>,
    /// Who may come later and what they are given; none for a closed world.
    #[serde(default)]
    newcomers: Option<Newcomers>,
    /// Whether the agreements the scenario starts with have been reported as events. A run saved
    /// before this existed counts as having reported them.
    #[serde(default = "yes")]
    announced: bool,
}

fn yes() -> bool {
    true
}

/// What the simulation keeps of the scenario for those who arrive later.
#[derive(Clone, Serialize, Deserialize)]
struct Newcomers {
    immigration: crate::data::Immigration,
    /// The routines the scenario gives everyone.
    routines: Vec<crate::data::RoutineDef>,
    /// The kind of brain the run gives its agents.
    brain: BrainKind,
}

impl Simulation {
    pub fn new(settings: Settings, catalogue: Catalogue, scenario: &Scenario, seed: u64, brain: BrainKind) -> Simulation {
        let mut rng = SimRng::seed_from_u64(seed);
        let world = World::new(settings, catalogue, scenario, &mut rng);
        let brains: Vec<AnyBrain> = (0..world.agents.len() as u32)
            .map(|i| {
                let known: Vec<crate::data::RoutineDef> = scenario.routines.iter().filter(|r| r.agents.as_ref().is_none_or(|list| list.contains(&i))).cloned().collect();
                fresh_brain(brain, &world, AgentId(i), &known)
            })
            .collect();
        let courses = vec![Course::default(); world.agents.len()];
        let mut queue = BinaryHeap::with_capacity(world.agents.len());
        for agent in &world.agents {
            queue.push(Reverse((Minutes(0), rng.random::<u64>(), agent.id)));
        }
        // A world without objects has no infrastructure, and its history stays as in stage 1.
        if !world.objects.is_empty() {
            queue.push(Reverse((Minutes(0), rng.random::<u64>(), INFRASTRUCTURE)));
        }
        // A world nobody comes to draws nothing for it, and its history stays as it was.
        let newcomers = scenario.immigration.clone().map(|immigration| {
            queue.push(Reverse((Minutes(immigration.check_days as u64 * DAY), rng.random::<u64>(), IMMIGRATION)));
            Newcomers { immigration, routines: scenario.routines.iter().filter(|r| r.agents.is_none()).cloned().collect(), brain }
        });
        Simulation { world, brains, courses, rng, queue, newcomers, announced: false }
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
        // The agreements a scenario starts with are told once, as made by their first party at
        // the start, so that whoever reads only the events knows of them.
        if !self.announced {
            self.announced = true;
            for a in &self.world.agreements {
                if a.status == crate::agreement::Status::InForce
                    && let [first, second] = a.parties[..]
                {
                    sink.event(&Event { at: a.made, agent: first, kind: EventKind::Agreed { agreement: a.id, with: second, terms: a.terms.clone(), days: None } });
                }
            }
        }
        while let Some(Reverse((at, _, id))) = self.queue.peek().copied() {
            if at > end {
                break;
            }
            self.queue.pop();
            self.world.now = at;
            if id == INFRASTRUCTURE {
                // What has fallen due under agreements is settled first, then the machines run.
                for (agent, kind) in crate::agreement::settle(&mut self.world, at) {
                    sink.event(&Event { at, agent, kind });
                }
                for e in crate::infrastructure::tick(&mut self.world, at, &mut self.rng) {
                    sink.event(&Event { at, agent: INFRASTRUCTURE, kind: EventKind::Infra(e) });
                }
                let wake = Minutes(at.0.saturating_add(self.world.settings.infrastructure_tick_minutes.max(1) as u64));
                self.queue.push(Reverse((wake, self.rng.random::<u64>(), INFRASTRUCTURE)));
                continue;
            }
            if id == IMMIGRATION {
                let Some(newcomers) = self.newcomers.clone() else { continue };
                if let Some(new) = crate::population::arrive(&mut self.world, &newcomers.immigration, &mut self.rng) {
                    self.brains.push(fresh_brain(newcomers.brain, &self.world, new, &newcomers.routines));
                    self.courses.push(Course::default());
                    self.queue.push(Reverse((at, self.rng.random::<u64>(), new)));
                    sink.event(&Event { at, agent: new, kind: EventKind::Arrived });
                }
                let wake = Minutes(at.0.saturating_add(newcomers.immigration.check_days.max(1) as u64 * DAY));
                self.queue.push(Reverse((wake, self.rng.random::<u64>(), IMMIGRATION)));
                continue;
            }
            let i = id.index();
            // The dead do nothing, and a wake-up for an action that was cut short is stale.
            if !self.world.agents[i].alive || self.courses[i].expect.is_some_and(|expected| expected != at) {
                continue;
            }

            // What the agent arrived to do, if it just finished a walk.
            let mut arrived_for = None;
            if let Some(action) = self.courses[i].current.take() {
                if self.courses[i].legs.is_empty() {
                    // Whose thing it touches is read before the action lets go of it.
                    let touched = self.world.owner_touched(id, &action).map(|owner| (owner, self.world.permitted(id, &action)));
                    let outcome = action::finish(&mut self.world, id, &action, at, &mut self.rng);
                    self.world.agents[i].doing = None;
                    self.courses[i].done.push(action);
                    sink.event(&Event { at, agent: id, kind: EventKind::Finished(action, outcome) });
                    crate::agreement::book(&mut self.world, id, &action, &outcome);
                    // One record per owner whose thing or goods the action used, by ID.
                    let mut owners = std::mem::take(&mut self.world.agents[i].used_of);
                    let permitted = touched.is_some_and(|(_, permitted)| permitted);
                    if let Some((owner, _)) = touched
                        && let Err(slot) = owners.binary_search(&owner)
                    {
                        owners.insert(slot, owner);
                    }
                    for owner in &owners {
                        sink.event(&Event { at, agent: id, kind: EventKind::Used { owner: *owner, permitted } });
                    }
                    // A talk or a gift that came about is company for both, by what each thinks of the other.
                    let with = match (action, outcome) {
                        (Action::Talk { to, .. }, action::Outcome::Done) | (Action::Give { to, .. }, action::Outcome::Left { .. }) => Some(to),
                        _ => None,
                    };
                    if let Some(other) = with {
                        let (mine, theirs) = (self.brains[i].regard(other), self.brains[other.index()].regard(id));
                        crate::knowledge::socialise(&mut self.world, id, other, mine, theirs);
                    }
                    // Whatever is done in a room can be noticed by those in it.
                    if let Some(room) = self.world.agents[i].room {
                        let to = match action {
                            Action::Give { to, .. } | Action::Talk { to, .. } | Action::Agree { with: to, .. } => Some(to),
                            Action::Attack { target } => Some(target),
                            _ => None,
                        };
                        let owner = if permitted { None } else { owners.first().copied() };
                        let what = crate::knowledge::What::Did { actor: id, action, outcome, owner };
                        crate::knowledge::notice(&mut self.world, room, id, to, what, at, &mut self.rng);
                    }
                    // Terms were put to the other, or an agreement was ended to its face.
                    if let (Action::Agree { with, draft }, action::Outcome::Done) = (action, outcome) {
                        self.conclude(id, with, draft, at, sink);
                    }
                    // An attack that hit: whatever the target was doing ends, then it is hurt.
                    if let (Action::Attack { target }, action::Outcome::Done) = (action, outcome) {
                        self.cut_short(target, at, sink);
                        action::injure(&mut self.world, id, target);
                    }
                } else {
                    let still_walking = self.finish_leg(id, at, sink);
                    if still_walking && !self.world.agents[i].needs.is_dead() {
                        self.courses[i].current = Some(action);
                        self.schedule_leg(id);
                        continue;
                    }
                    self.world.agents[i].doing = None;
                    if !still_walking {
                        sink.event(&Event { at, agent: id, kind: EventKind::Finished(action, action::Outcome::Done) });
                        crate::agreement::book(&mut self.world, id, &action, &action::Outcome::Done);
                        match self.courses[i].waiting.take() {
                            Some(waiting) => arrived_for = Some(waiting),
                            None => self.courses[i].done.push(action),
                        }
                    } else {
                        // It died on the way: the walk ends here.
                        sink.event(&Event { at, agent: id, kind: EventKind::Finished(action, action::Outcome::Cut) });
                    }
                }
            }

            if self.world.agents[i].needs.is_dead() {
                let cause = self.world.agents[i].needs.first_empty(&self.world.catalogue);
                let agent = &mut self.world.agents[i];
                agent.alive = false;
                agent.died_of = cause;
                agent.doing = None;
                // Killed by another, if it was injured and no need that costs health is empty.
                let by = agent.hurt_by.filter(|_| cause.is_none());
                self.courses[i].legs.clear();
                self.world.bury(id);
                sink.event(&Event { at, agent: id, kind: EventKind::Died { cause, by } });
                continue;
            }

            let next = match arrived_for {
                Some(waiting) if action::is_legal(&self.world, id, &waiting) => waiting,
                Some(waiting) => {
                    // The thing it came for is gone or taken: the plan is cut short like any illegal step.
                    self.courses[i].rest.insert(0, waiting);
                    self.next_action(id, sink)
                }
                None => self.next_action(id, sink),
            };
            self.begin(id, next, at, sink);
        }
        if self.world.now < end {
            self.world.now = end;
        }
    }

    /// Starts an action, walking to its place first if that is elsewhere.
    fn begin(&mut self, id: AgentId, next: Action, at: Minutes, sink: &mut dyn Sink) {
        let i = id.index();
        let here = self.world.agents[i].pos;
        let walk_to = action::place_of(&self.world, id, &next).filter(|p| *p != here);
        if let Some(to) = walk_to
            && let Some(legs) = self.world.station.legs(here, to).filter(|l| !l.is_empty())
        {
            let course = &mut self.courses[i];
            course.legs = legs;
            course.walk_start = at;
            course.walked = 0;
            course.waiting = if matches!(next, Action::Move { .. }) { None } else { Some(next) };
            course.current = Some(Action::Move { to });
            course.began = at;
            self.world.agents[i].doing = Some(Action::Move { to });
            sink.event(&Event { at, agent: id, kind: EventKind::Started(Action::Move { to }) });
            self.schedule_leg(id);
            return;
        }
        let takes = action::start(&mut self.world, id, &next);
        sink.event(&Event { at, agent: id, kind: EventKind::Started(next) });
        self.courses[i].current = Some(next);
        self.courses[i].began = at;
        self.world.agents[i].doing = Some(next);
        self.wake(id, Minutes(at.0.saturating_add(takes.0.max(1))));
    }

    /// Queues the agent's next wake-up, and notes its time as the one to expect.
    fn wake(&mut self, id: AgentId, at: Minutes) {
        self.courses[id.index()].expect = Some(at);
        self.queue.push(Reverse((at, self.rng.random::<u64>(), id)));
    }

    /// Ends what the agent is doing before its time, as an attack does: the action is aborted and
    /// reported as cut, the rest of the walk and of the plan is dropped, and the agent wakes now.
    /// Its brain hears of it as of any plan cut short. Does nothing if no action is under way.
    pub fn cut_short(&mut self, agent: AgentId, at: Minutes, sink: &mut dyn Sink) {
        let i = agent.index();
        let Some(action) = self.courses[i].current.take() else { return };
        if self.courses[i].legs.is_empty() {
            action::abort(&mut self.world, agent, &action, self.courses[i].began, at);
        } else {
            // On a walk it stops where the last leg ended; the way so far was walked.
            let World { agents, catalogue, settings, .. } = &mut self.world;
            agents[i].needs.advance_walking(catalogue, settings, at, false, true);
        }
        sink.event(&Event { at, agent, kind: EventKind::Finished(action, action::Outcome::Cut) });
        let course = &mut self.courses[i];
        course.legs.clear();
        course.waiting = None;
        course.rest.clear();
        course.cut = true;
        let who = &mut self.world.agents[i];
        who.doing = None;
        who.used_of.clear();
        self.wake(agent, at);
    }

    /// Queues the end of the leg under way. Legs are timed from the start of the walk, so a whole
    /// walk takes exactly `walk_minutes` of its length.
    fn schedule_leg(&mut self, id: AgentId) {
        let course = &self.courses[id.index()];
        let tiles = course.walked + course.legs.first().map_or(0, Vec::len);
        let wake = Minutes(course.walk_start.0.saturating_add(action::walk_minutes(tiles, &self.world.settings)));
        self.wake(id, wake);
    }

    /// Ends the leg under way: needs drain as for walking, the agent stands at the leg's end and
    /// enters its room. Returns whether legs remain.
    fn finish_leg(&mut self, id: AgentId, at: Minutes, sink: &mut dyn Sink) -> bool {
        let i = id.index();
        let leg = self.courses[i].legs.remove(0);
        self.courses[i].walked += leg.len();
        let World { agents, catalogue, settings, station, .. } = &mut self.world;
        let agent = &mut agents[i];
        agent.needs.advance_walking(catalogue, settings, at, false, true);
        if let Some(&end) = leg.last() {
            agent.pos = end;
            if let Some(room) = station.room_at(end) {
                if agent.room != Some(room) {
                    sink.event(&Event { at, agent: id, kind: EventKind::Entered { room } });
                }
                agent.room = Some(room);
            }
        }
        !self.courses[i].legs.is_empty()
    }

    /// The tile the agent is on at `at`: along the leg under way by its progress, otherwise where it stands.
    pub fn position_at(&self, a: AgentId, at: Minutes) -> Pos {
        let agent = &self.world.agents[a.index()];
        let course = &self.courses[a.index()];
        let Some(leg) = course.legs.first() else { return agent.pos };
        let s = &self.world.settings;
        let begun = course.walk_start.0 + action::walk_minutes(course.walked, s);
        let ends = course.walk_start.0 + action::walk_minutes(course.walked + leg.len(), s);
        let elapsed = at.0.saturating_sub(begun);
        let length = ends.saturating_sub(begun);
        let k = if length == 0 { leg.len() } else { ((elapsed as u128 * leg.len() as u128) / length as u128).min(leg.len() as u128) as usize };
        if k == 0 { agent.pos } else { leg[k - 1] }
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
                self.courses[i].states.push(observation);
                return next;
            }
        }

        let course = std::mem::take(&mut self.courses[i]);
        self.courses[i].expect = course.expect;
        if course.before.is_some() {
            let mut states = course.states;
            if states.is_empty() {
                states.extend(course.before.clone());
            }
            states.push(observation.clone());
            self.brains[i].feedback_steps(&states, &course.done, course.rest.is_empty() && !course.cut);
        }

        let candidates = action::candidates(&self.world, id);
        let choice = self.brains[i].decide(&observation, &candidates, &mut self.rng);
        let mut plan = match &choice {
            // Terms that can be proposed become a draft and the action of putting it to the other.
            Choice::Offer { with, terms, days } if *days != Some(0) && crate::agreement::valid(&self.world, id, *with, terms) => {
                let draft = self.world.draft(id, *with, terms.clone(), *days);
                vec![Action::Agree { with: *with, draft }]
            }
            _ => usable_plan(&choice, &candidates, &self.world, id),
        };
        let deeds = if sink.wants_deeds() { observation.people.iter().flat_map(|p| crate::agreement::deeds(&observation, p.id, &self.world.catalogue)).collect() } else { Vec::new() };
        sink.decision(&DecisionRecord { observation: observation.clone(), candidates, choice, deeds });
        let first = plan.remove(0);
        let expect = self.courses[i].expect;
        self.courses[i] = Course { current: None, rest: plan, done: Vec::new(), before: Some(observation.clone()), states: vec![observation], expect, ..Course::default() };
        first
    }

    /// What comes of an `Agree` that reached the other. For a draft: the other's brain is asked;
    /// a counter with valid terms is put to the proposer once, and anything but acceptance
    /// declines. For an agreement in force between the two: it is ended. Both parties learn the
    /// outcome for certain, and those present may notice.
    fn conclude(&mut self, from: AgentId, with: AgentId, id: crate::agreement::AgreementId, at: Minutes, sink: &mut dyn Sink) {
        use crate::agreement::{Proposal, Reply, Status};
        use crate::knowledge::{Fact, FactSource, What};
        let Some(agreement) = self.world.agreement(id).cloned() else { return };
        let what = match agreement.status {
            Status::Over => return,
            Status::InForce => {
                self.world.close(id);
                sink.event(&Event { at, agent: from, kind: EventKind::Ended { agreement: id, by: Some(from) } });
                What::Ended { agreement: id }
            }
            Status::Drafted => {
                // While drafted, `ends` holds how long it is to run.
                let days = agreement.ends.map(|length| (length.0 / crate::units::DAY).min(u32::MAX as u64) as u32);
                let reply = self.brains[with.index()].consider(&observe(&self.world, with), &Proposal { from, terms: agreement.terms.clone(), days }, &mut self.rng);
                let settled = match reply {
                    Reply::Accept => Ok(agreement.terms.clone()),
                    Reply::Counter(terms) if crate::agreement::valid(&self.world, from, with, &terms) => {
                        match self.brains[from.index()].consider(&observe(&self.world, from), &Proposal { from: with, terms: terms.clone(), days }, &mut self.rng) {
                            Reply::Accept => Ok(terms),
                            _ => Err(from),
                        }
                    }
                    Reply::Reject | Reply::Counter(_) => Err(with),
                };
                match settled {
                    Ok(terms) => {
                        self.world.enforce(id, terms.clone(), at);
                        sink.event(&Event { at, agent: from, kind: EventKind::Agreed { agreement: id, with, terms: terms.clone(), days } });
                        What::Agreed { agreement: id, a: from, b: with, terms }
                    }
                    Err(by) => {
                        self.world.close(id);
                        sink.event(&Event { at, agent: from, kind: EventKind::Declined { by } });
                        What::Declined { from, by }
                    }
                }
            }
        };
        let Some(room) = self.world.agents[from.index()].room else { return };
        let fact = crate::knowledge::notice(&mut self.world, room, from, Some(with), what.clone(), at, &mut self.rng);
        self.world.learn(from, Fact { id: fact, at, source: FactSource::Own, detail: true, what });
    }

    pub fn save(&self) -> Vec<u8> {
        // The state holds only plain data, which always serialises.
        serde_json::to_vec(self).expect("simulation state serialises")
    }

    /// Reads a saved run and checks that its parts fit together, so that a damaged or
    /// hand-edited file is reported instead of crashing the run later.
    pub fn load(bytes: &[u8]) -> Result<Simulation, LoadError> {
        let mut sim: Simulation = serde_json::from_slice(bytes)?;
        // A run saved before goods were kept per owner has no lots: everything is its holder's.
        if sim.world.lots.is_empty() {
            sim.world.adopt_totals();
        }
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
        let action_ok = |action: &Action| match *action {
            Action::Give { to, good, .. } => to.index() < n && good.index() < goods,
            Action::Attack { target } => target.index() < n,
            Action::Talk { to, .. } => to.index() < n,
            _ => true,
        };
        let term_ok = |t: &crate::agreement::Term| {
            use crate::agreement::{Duty, Schedule};
            let deed_ok = |d: &crate::agreement::Deed| {
                d.good.is_none_or(|g| g.index() < goods) && d.object.is_none_or(|o| o.index() < w.objects.len()) && d.room.is_none_or(|r| r.index() < rooms) && agent_ok(d.toward)
            };
            let (Duty::Perform(d) | Duty::Refrain(d) | Duty::Permit(d)) = &t.duty;
            t.by.index() < n && deed_ok(d) && !matches!(&t.schedule, Schedule::On { deed } if !deed_ok(deed))
        };
        let fact_ok = |f: &crate::knowledge::Fact| {
            use crate::knowledge::What;
            let what_ok = match &f.what {
                What::Did { actor, action, owner, .. } => actor.index() < n && agent_ok(*owner) && action_ok(action),
                What::Agreed { a, b, terms, .. } => a.index() < n && b.index() < n && terms.iter().all(term_ok),
                What::Declined { from, by } => from.index() < n && by.index() < n,
                What::Kept { by, .. } | What::Broke { by, .. } => by.index() < n,
                What::Ended { .. } => true,
            };
            what_ok && !matches!(f.source, crate::knowledge::FactSource::Told(by) if by.index() >= n)
        };
        let agreements_ok = w.agreements.iter().enumerate().all(|(i, a)| {
            a.id.0 as usize == i && a.parties.len() == 2 && a.parties.iter().all(|p| p.index() < n) && a.progress.len() == a.terms.len() && a.terms.iter().all(term_ok)
        });
        if !agreements_ok || w.in_force.iter().any(|id| !w.agreement(*id).is_some_and(|a| a.status == crate::agreement::Status::InForce)) {
            return bad("an agreement names an agent or a thing that does not exist");
        }
        let place_ok = |p: crate::world::Place| match p {
            crate::world::Place::Hands(a) => a.index() < n,
            crate::world::Place::Inputs(o) | crate::world::Place::Outputs(o) | crate::world::Place::Stored(o) => o.index() < w.objects.len(),
            crate::world::Place::Floor(r) => r.index() < rooms,
            crate::world::Place::Air => true,
        };
        if w.lots.iter().any(|l| !place_ok(l.place) || l.good.index() >= goods || !agent_ok(l.owner)) || w.agents.iter().any(|a| a.used_of.iter().any(|o| o.index() >= n) || !agent_ok(a.hurt_by) || a.knowledge.iter().any(|f| !fact_ok(f))) {
            return bad("a lot names a place, a good or an owner that does not exist");
        }
        if w.breath_remainder.len() != needs || w.floor.len() != rooms || w.floor.iter().any(|f| f.len() != goods) || w.air.len() != goods {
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
        if sim.queue.iter().any(|Reverse((_, _, id))| id.index() >= n && *id != INFRASTRUCTURE && !(*id == IMMIGRATION && sim.newcomers.is_some())) {
            return bad("the wake-up queue names an agent that does not exist");
        }
        if let Some(newcomers) = &sim.newcomers {
            let im = &newcomers.immigration;
            if im.check_days == 0 || !im.spare_food_days.is_finite() || im.endowment.iter().any(|(g, _)| g.index() >= goods) || im.known_recipes.iter().any(|r| r.index() >= recipes) {
                return bad("what newcomers are given does not match the catalogue");
            }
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

/// A new brain of the run's kind, knowing the routines given.
fn fresh_brain(kind: BrainKind, world: &World, agent: AgentId, routines: &[crate::data::RoutineDef]) -> AnyBrain {
    match kind {
        BrainKind::Random => AnyBrain::Random(RandomBrain),
        BrainKind::Readable => {
            let mut b = ReadableBrain::new(&world.catalogue, &world.settings);
            if !routines.is_empty() {
                b.seed(routines, &observe(world, agent));
            }
            AnyBrain::Readable(Box::new(b))
        }
    }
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
        // An offer that could be proposed was turned into its action before this; any other is unusable.
        Choice::Offer { .. } => fallback(),
    }
}

/// Turns a brain's answer into the action to start; anything unusable becomes the wait.
pub fn sanitise(choice: &Choice, candidates: &[Action], w: &World, a: AgentId) -> Action {
    usable_plan(choice, candidates, w, a)[0]
}
