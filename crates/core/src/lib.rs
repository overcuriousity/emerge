//! Headless colony simulation core. No input or output happens in this crate.

pub mod action;
pub mod data;
pub mod event;
pub mod needs;
#[cfg(test)]
mod testkit;
pub mod units;
pub mod world;

pub use action::*;
pub use data::*;
pub use event::*;
pub use needs::*;
pub use world::*;
pub use units::*;
