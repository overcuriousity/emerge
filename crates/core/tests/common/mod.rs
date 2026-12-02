#![allow(dead_code)]
use colony_core::*;

/// Frozen copies, so that tuning the shipped files never breaks these tests.
pub const SETTINGS: &str = include_str!("../fixtures/settings.toml");
pub const CATALOGUE: &str = include_str!("../fixtures/catalogue.toml");
pub const HARNESS: &str = include_str!("../fixtures/scenario.toml");

/// The files a user actually runs. Only the acceptance tests use these.
pub const SHIPPED_SETTINGS: &str = include_str!("../../../../data/settings.toml");
pub const SHIPPED_CATALOGUE: &str = include_str!("../../../../data/catalogue.toml");
pub const SHIPPED_SCENARIO: &str = include_str!("../../../../scenarios/harness.toml");

pub fn build_shipped(seed: u64, brain: BrainKind) -> Simulation {
    let settings = parse_settings(SHIPPED_SETTINGS).unwrap();
    let catalogue = parse_catalogue(SHIPPED_CATALOGUE).unwrap();
    let scenario = parse_scenario(SHIPPED_SCENARIO, &catalogue).unwrap();
    Simulation::new(settings, catalogue, &scenario, seed, brain)
}

/// Builds a simulation from the shipped files after letting the caller edit them.
pub fn build_with(seed: u64, brain: BrainKind, edit: impl FnOnce(&mut Scenario, &mut Settings)) -> Simulation {
    let mut settings = parse_settings(SETTINGS).unwrap();
    let catalogue = parse_catalogue(CATALOGUE).unwrap();
    let mut scenario = parse_scenario(HARNESS, &catalogue).unwrap();
    edit(&mut scenario, &mut settings);
    Simulation::new(settings, catalogue, &scenario, seed, brain)
}

pub fn build(seed: u64, brain: BrainKind) -> Simulation {
    build_with(seed, brain, |_, _| {})
}

/// Frozen station fixtures for the stage 2 tests.
pub const STATION_CATALOGUE: &str = include_str!("../fixtures/station-catalogue.toml");
pub const STATION_SCENARIO: &str = include_str!("../fixtures/station-scenario.toml");

pub fn station_catalogue() -> Catalogue {
    parse_catalogue(STATION_CATALOGUE).unwrap()
}

pub fn station_scenario(cat: &Catalogue) -> Scenario {
    parse_scenario(STATION_SCENARIO, cat).unwrap()
}

/// The station fixture after letting the caller edit catalogue, scenario and settings.
pub fn build_station_with(seed: u64, brain: BrainKind, edit: impl FnOnce(&mut Catalogue, &mut Scenario, &mut Settings)) -> Simulation {
    let mut settings = parse_settings(SETTINGS).unwrap();
    let mut catalogue = station_catalogue();
    let mut scenario = station_scenario(&catalogue);
    edit(&mut catalogue, &mut scenario, &mut settings);
    Simulation::new(settings, catalogue, &scenario, seed, brain)
}

pub fn build_station(seed: u64, brain: BrainKind) -> Simulation {
    build_station_with(seed, brain, |_, _, _| {})
}

pub fn good(cat: &Catalogue, key: &str) -> GoodId {
    cat.good(key).unwrap()
}

/// The first object of a type.
pub fn object_of(w: &World, key: &str) -> ObjectId {
    let kind = w.catalogue.object(key).unwrap();
    w.objects.iter().find(|o| o.kind == kind).unwrap().id
}

/// Same as `Pos { x, y }`.
pub fn at(x: u16, y: u16) -> Pos {
    Pos { x, y }
}

/// Keeps the events and drops the decisions: a long run's decision records do not fit in memory.
#[derive(Default)]
pub struct EventSink {
    pub events: Vec<Event>,
}

impl Sink for EventSink {
    fn event(&mut self, e: &Event) {
        self.events.push(e.clone());
    }
    fn decision(&mut self, _: &DecisionRecord) {}
}

/// The shipped station: settings, its catalogue and the founders scenario. Acceptance tests only.
pub const SHIPPED_STATION_CATALOGUE: &str = include_str!("../../../../data/station-catalogue.toml");
pub const SHIPPED_STATION: &str = include_str!("../../../../scenarios/station.toml");

pub fn build_shipped_station(seed: u64, brain: BrainKind) -> Simulation {
    let settings = parse_settings(SHIPPED_SETTINGS).unwrap();
    let catalogue = parse_catalogue(SHIPPED_STATION_CATALOGUE).unwrap();
    let scenario = parse_scenario(SHIPPED_STATION, &catalogue).unwrap();
    Simulation::new(settings, catalogue, &scenario, seed, brain)
}

/// Fixtures of the stage 3 tests: four agents in two rooms, with owned and unowned things.
pub const SOCIAL_CATALOGUE: &str = include_str!("../fixtures/social-catalogue.toml");
pub const SOCIAL_SCENARIO: &str = include_str!("../fixtures/social-scenario.toml");

pub fn build_social_with(seed: u64, brain: BrainKind, edit: impl FnOnce(&mut Catalogue, &mut Scenario, &mut Settings)) -> Simulation {
    let mut settings = parse_settings(SETTINGS).unwrap();
    let mut catalogue = parse_catalogue(SOCIAL_CATALOGUE).unwrap();
    let mut scenario = parse_scenario(SOCIAL_SCENARIO, &catalogue).unwrap();
    edit(&mut catalogue, &mut scenario, &mut settings);
    Simulation::new(settings, catalogue, &scenario, seed, brain)
}

pub fn build_social(seed: u64, brain: BrainKind) -> Simulation {
    build_social_with(seed, brain, |_, _, _| {})
}

/// Gives one agent a fixed plan.
pub fn scripted(sim: &mut Simulation, agent: u32, plan: Vec<Action>) {
    sim.set_brain(AgentId(agent), AnyBrain::Scripted(ScriptedBrain { choice: Choice::Plan(plan) }));
}

/// The social fixture in which everyone waits, except as the plans given say.
pub fn social_with_plans(plans: &[(u32, Vec<Action>)], edit: impl FnOnce(&mut Catalogue, &mut Scenario, &mut Settings)) -> Simulation {
    let mut sim = build_social_with(1, BrainKind::Random, edit);
    for i in 0..sim.world.agents.len() as u32 {
        scripted(&mut sim, i, vec![Action::Wait { minutes: 30 }]);
    }
    for (agent, plan) in plans {
        scripted(&mut sim, *agent, plan.clone());
    }
    sim
}

/// The events of one agent, in order.
pub fn events_of(v: &VecSink, a: u32) -> Vec<EventKind> {
    v.events.iter().filter(|e| e.agent == AgentId(a)).map(|e| e.kind.clone()).collect()
}
