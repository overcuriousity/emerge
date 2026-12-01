#![allow(dead_code)]
use colony_core::*;

pub const SETTINGS: &str = include_str!("../../../../data/settings.toml");
pub const CATALOGUE: &str = include_str!("../../../../data/catalogue.toml");
pub const HARNESS: &str = include_str!("../../../../scenarios/harness.toml");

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
