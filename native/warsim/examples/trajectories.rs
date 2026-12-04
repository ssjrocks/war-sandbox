// SPDX-License-Identifier: AGPL-3.0-or-later
//! Prints each catalogue round's remaining speed, time of flight and drop (level shot) by range,
//! from the same aim tables fire control uses.
//!   cargo run --release -p warsim --example trajectories [altitude_m]
use std::path::Path;
use warsim::ballistics::{self, DragModel};
use warsim::{Catalogue, Heightfield, Sim, SimConfig};

fn main() {
    let alt: f32 = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(0.0);
    let cat = Catalogue::load_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game/data/catalogue"),
    )
    .unwrap();
    let s = Sim::new(
        SimConfig::default(),
        Heightfield::flat(11, 11, 10.0, alt),
        cat,
        1,
    );
    println!("air: {:?}", s.air());
    for a in s.ammo_types() {
        let drag = match a.drag {
            DragModel::Constant { k } => format!("k {k}"),
            DragModel::Standard { bc, .. } => {
                format!(
                    "{} BC {:.3}",
                    a.drag.name(),
                    bc / ballistics::BC_LB_PER_IN2_TO_KG_PER_M2
                )
            }
        };
        println!("\n{} ({drag}), {:.0} m/s", a.id, a.muzzle_velocity);
        println!("  range m   speed m/s   tof s   drop m");
        for r in [
            100.0, 200.0, 300.0, 500.0, 800.0, 1000.0, 1500.0, 2000.0, 3000.0,
        ] {
            if r > a.aim.max_range() {
                break;
            }
            let (tof, drop, speed) = a.aim.at(r);
            println!("  {r:7.0} {speed:11.0} {tof:7.3} {drop:8.2}");
        }
    }
}
