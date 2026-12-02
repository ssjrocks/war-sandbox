// SPDX-License-Identifier: AGPL-3.0-or-later
//! warsim: the war sandbox simulation core.
//!
//! Plain Rust with no engine dependency, so it can be tested, benchmarked and run headless.
//! Coordinates follow Godot: X east, Y up, Z south, metres.

pub mod heightfield;
pub mod rng;
pub mod sim;

pub use heightfield::Heightfield;
pub use sim::{Sim, SimConfig, Stats};

/// Crate version, shown in the game and in error reports.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
