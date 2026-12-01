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
