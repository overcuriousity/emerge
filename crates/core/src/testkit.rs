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
