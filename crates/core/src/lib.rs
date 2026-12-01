//! Headless colony simulation core. No input or output happens in this crate.

pub mod data;
pub mod needs;
#[cfg(test)]
mod testkit;
pub mod units;
pub mod world;

pub use data::*;
pub use needs::*;
pub use world::*;
pub use units::*;
