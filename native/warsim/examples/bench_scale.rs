// SPDX-License-Identifier: AGPL-3.0-or-later
//! Spike C: how fast is the sim with thousands of units and projectiles?
//!
//!     cargo run --release -p warsim --example bench_scale -- [units] [seconds] [hills|flat]
//!
//! `flat` puts everyone in plain sight of each other: the worst case for projectile load.

use std::time::Instant;
use warsim::{Catalogue, Heightfield, Sim, SimConfig};

fn main() {
    let mut args = std::env::args().skip(1);
    let units: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(2000);
    let seconds: f32 = args.next().and_then(|a| a.parse().ok()).unwrap_or(60.0);
    let flat = args.next().as_deref() == Some("flat");

    let t0 = Instant::now();
    let terrain = if flat {
        Heightfield::flat(2001, 2001, 4.0, 0.0)
    } else {
        Heightfield::test_hills(8000.0, 4.0)
    };
    let build_ms = t0.elapsed().as_secs_f64() * 1e3;
    let cfg = SimConfig::default();
    let ticks = (seconds / cfg.tick).round() as usize;
    let mut sim = Sim::new(cfg, terrain, Catalogue::builtin_test(), 1);
    sim.spawn_lines(
        ["test_rifleman_blue", "test_rifleman_red"],
        units / 2,
        600.0,
        3000.0,
    )
    .expect("built-in test catalogue");

    let mut tick_ms = Vec::with_capacity(ticks);
    let mut max_projectiles = 0;
    let mut sum_projectiles = 0usize;
    for _ in 0..ticks {
        let t = Instant::now();
        sim.step();
        tick_ms.push(t.elapsed().as_secs_f64() * 1e3);
        let n = sim.projectile_positions().len();
        max_projectiles = max_projectiles.max(n);
        sum_projectiles += n;
    }
    let st = sim.stats();
    let mut sorted = tick_ms.clone();
    sorted.sort_by(f64::total_cmp);
    let pct = |p: f64| sorted[((sorted.len() - 1) as f64 * p) as usize];
    let avg = tick_ms.iter().sum::<f64>() / tick_ms.len() as f64;
    let secs = sim.time();

    println!(
        "terrain 8x8 km @ 4 m ({} x {} samples) built in {build_ms:.0} ms",
        sim.terrain().width(),
        sim.terrain().depth()
    );
    println!("units {units}, simulated {secs:.0} s in {ticks} ticks");
    println!(
        "tick ms: avg {avg:.3}  p50 {:.3}  p99 {:.3}  max {:.3}",
        pct(0.5),
        pct(0.99),
        pct(1.0)
    );
    println!(
        "shots/s {:.0}  projectiles in flight avg {:.0} max {}  LOS checks/s {:.0}",
        st.shots as f64 / secs,
        sum_projectiles as f64 / ticks as f64,
        max_projectiles,
        st.los_checks as f64 / secs
    );
    println!(
        "hits {}  kills {}  ground {}  expired {}  alive: team0 {} team1 {}",
        st.hits,
        st.kills,
        st.ground_impacts,
        st.expired,
        sim.alive_count(0),
        sim.alive_count(1)
    );
}
