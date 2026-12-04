// SPDX-License-Identifier: AGPL-3.0-or-later
//! warsim: the war sandbox simulation core.
//!
//! Plain Rust with no engine dependency, so it can be tested, benchmarked and run headless.
//! Coordinates follow Godot: X east, Y up, Z south, metres.

pub mod ballistics;
pub mod catalogue;
pub mod heightfield;
pub mod nav;
pub mod rng;
pub mod scenario;
pub mod sim;

pub use catalogue::Catalogue;
pub use heightfield::{Heightfield, Obstacle};
pub use sim::{Event, ImpactKind, Order, Sim, SimConfig, Stats};

/// Crate version, shown in the game and in error reports.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
