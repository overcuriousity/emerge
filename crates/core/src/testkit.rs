//! Helpers shared by unit tests. Compiled only for tests.

use crate::data::*;

pub const SETTINGS: &str = include_str!("../../../data/settings.toml");
pub const CATALOGUE: &str = include_str!("../../../data/catalogue.toml");
pub const HARNESS: &str = include_str!("../../../scenarios/harness.toml");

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
