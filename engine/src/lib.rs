//! Seedfall: one word in, twelve hundred years of history out.
//!
//! The engine has no dependencies, no floating point, no clock and no hidden
//! random state. The same link gives the same history on every machine.
#![deny(clippy::float_arithmetic, unused_must_use)]

pub mod abi;
pub mod export;
pub mod link;
pub mod names;
pub mod paths;
pub mod rng;
pub mod sim;
pub mod terrain;

pub use link::Genesis;
pub use sim::World;
