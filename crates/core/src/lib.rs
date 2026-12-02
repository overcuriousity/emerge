//! Headless colony simulation core. No input or output happens in this crate.

pub mod action;
pub mod agreement;
pub mod brain;
pub mod census;
pub mod data;
pub mod event;
pub mod infrastructure;
pub mod knowledge;
pub mod needs;
pub mod object;
pub mod population;
pub mod report;
pub mod sim;
pub mod station;
pub mod summary;
#[cfg(test)]
mod testkit;
pub mod units;
pub mod world;

pub use action::*;
pub use agreement::*;
pub use brain::*;
pub use census::*;
pub use data::*;
pub use event::*;
pub use infrastructure::*;
pub use knowledge::*;
pub use needs::*;
pub use object::*;
pub use population::*;
pub use report::*;
pub use sim::*;
pub use station::*;
pub use summary::*;
pub use world::*;
pub use units::*;
