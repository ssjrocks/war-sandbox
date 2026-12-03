// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two catalogue ORBATs facing each other on flat ground; prints losses and shots per side.
//!   cargo run --release -p warsim --example firefight -- us_rifle_platoon ru_motor_rifle_platoon 400 60 [swap]
use std::collections::BTreeMap;
use std::path::Path;
use warsim::{Catalogue, Event, Heightfield, Sim, SimConfig};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (west, east) = (a[0].as_str(), a[1].as_str());
    let gap: f32 = a[2].parse().unwrap();
    let secs: f32 = a[3].parse().unwrap();
    let cat = Catalogue::load_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game/data/catalogue"),
    )
    .unwrap();
    let mut s = Sim::new(
        SimConfig::default(),
        Heightfield::flat(1001, 1001, 4.0, 0.0),
        cat,
        1,
    );
    let h = std::f32::consts::FRAC_PI_2;
    s.spawn_orbat(west, 0, -gap / 2.0, 0.0, -h).unwrap();
    s.spawn_orbat(east, 1, gap / 2.0, 0.0, h).unwrap();
    let start = [s.alive_count(0), s.alive_count(1)];
    let mut shots = [0u32; 2];
    let mut hits_by_ammo: BTreeMap<String, u32> = BTreeMap::new();
    let mut ground_x = [Vec::new(), Vec::new()];
    for _ in 0..(secs / 0.05) as usize {
        s.step();
        for e in s.take_events() {
            match e {
                Event::Shot { unit, .. } => shots[s.units()[unit as usize].team as usize] += 1,
                Event::Impact { pos, kind, ammo } => {
                    let id = s.ammo_types()[ammo as usize].id.clone();
                    if matches!(kind, warsim::ImpactKind::Ground) {
                        ground_x[if pos[0] > 0.0 { 1 } else { 0 }].push(pos[0]);
                    } else {
                        *hits_by_ammo.entry(id).or_default() += 1;
                    }
                }
                _ => {}
            }
        }
    }
    let mean = |v: &Vec<f32>| v.iter().sum::<f32>() / v.len().max(1) as f32;
    println!(
        "west {west}: lost {}/{}  shots {} | east {east}: lost {}/{}  shots {}",
        start[0] - s.alive_count(0),
        start[0],
        shots[0],
        start[1] - s.alive_count(1),
        start[1],
        shots[1]
    );
    println!("hits by ammo {hits_by_ammo:?}");
    println!(
        "ground impacts west half {} (mean x {:.0}), east half {} (mean x {:.0})",
        ground_x[0].len(),
        mean(&ground_x[0]),
        ground_x[1].len(),
        mean(&ground_x[1])
    );
}
