//! Helpers shared by unit tests. Compiled only for tests.
//!
//! They load a frozen copy of the data files, so that tuning the shipped ones never breaks a unit test.

use crate::data::*;

pub const SETTINGS: &str = include_str!("../tests/fixtures/settings.toml");
pub const CATALOGUE: &str = include_str!("../tests/fixtures/catalogue.toml");
pub const HARNESS: &str = include_str!("../tests/fixtures/scenario.toml");

pub fn settings() -> Settings {
    parse_settings(SETTINGS).unwrap()
}

pub fn catalogue() -> Catalogue {
    parse_catalogue(CATALOGUE).unwrap()
}

pub fn scenario() -> Scenario {
    parse_scenario(HARNESS, &catalogue()).unwrap()
}

pub fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

use crate::units::*;
use crate::world::{SimRng, World};
use rand::SeedableRng;

pub const WATER: GoodId = GoodId(0);
pub const PLANTS: GoodId = GoodId(1);
pub const MEAL: GoodId = GoodId(2);
pub const COOK: RecipeId = RecipeId(0);
pub const N_WATER: usize = 0;
pub const N_RESERVES: NeedId = NeedId(3);

pub fn rng(seed: u64) -> SimRng {
    SimRng::seed_from_u64(seed)
}

pub fn world(seed: u64) -> World {
    World::new(settings(), catalogue(), &scenario(), &mut rng(seed))
}

/// A world in which gathering and crafting never fail by chance.
pub fn world_no_luck(seed: u64) -> (World, SimRng) {
    let mut w = world(seed);
    w.settings.fail_chance_base = 0.0;
    w.settings.fail_chance_min = 0.0;
    (w, rng(seed))
}

pub const STATION_CATALOGUE: &str = include_str!("../tests/fixtures/station-catalogue.toml");
pub const STATION_SCENARIO: &str = include_str!("../tests/fixtures/station-scenario.toml");

/// The frozen station fixture.
pub fn station_sim(seed: u64) -> crate::sim::Simulation {
    let cat = parse_catalogue(STATION_CATALOGUE).unwrap();
    let sc = parse_scenario(STATION_SCENARIO, &cat).unwrap();
    crate::sim::Simulation::new(settings(), cat, &sc, seed, crate::brain::BrainKind::Random)
}

pub const SOCIAL_CATALOGUE: &str = include_str!("../tests/fixtures/social-catalogue.toml");
pub const SOCIAL_SCENARIO: &str = include_str!("../tests/fixtures/social-scenario.toml");

/// The fixture of the stage 3 tests: four agents in two rooms.
pub fn social_sim(seed: u64) -> crate::sim::Simulation {
    let cat = parse_catalogue(SOCIAL_CATALOGUE).unwrap();
    let sc = parse_scenario(SOCIAL_SCENARIO, &cat).unwrap();
    crate::sim::Simulation::new(settings(), cat, &sc, seed, crate::brain::BrainKind::Random)
}
