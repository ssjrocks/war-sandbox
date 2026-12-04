// SPDX-License-Identifier: AGPL-3.0-or-later
//! Guided missiles: steering onto moving targets, losing guidance, top attack.

use crate::catalogue::Catalogue;
use crate::sim::{Fire, Order, RoeSettings};
use crate::{Event, Heightfield, Sim, SimConfig};
use std::f32::consts::FRAC_PI_2;
use std::path::Path;

fn sim(seed: u64) -> Sim {
    let cat = Catalogue::load_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game/data/catalogue"),
    )
    .unwrap();
    Sim::new(
        SimConfig::default(),
        Heightfield::flat(3001, 3001, 2.0, 0.0),
        cat,
        seed,
    )
}

fn hold_fire(s: &mut Sim, u: u32) {
    s.set_unit_roe(
        u,
        RoeSettings {
            fire: Some(Fire::Hold),
            ..Default::default()
        },
    );
}

/// Steps until the first missile (ammo `id`) is fired and then until it has gone; returns
/// (fired, impacts on a vehicle).
fn missile_run(s: &mut Sim, id: &str, secs: f32) -> (u32, u32) {
    let ammo = s.ammo_index(id).unwrap() as u16;
    let (mut fired, mut hits) = (0, 0);
    for _ in 0..(secs / 0.05) as usize {
        s.step();
        for e in s.take_events() {
            match e {
                Event::Shot { ammo: a, .. } if a == ammo => fired += 1,
                Event::Impact { ammo: a, kind, .. }
                    if a == ammo && kind != crate::ImpactKind::Ground =>
                {
                    hits += 1
                }
                _ => {}
            }
        }
    }
    (fired, hits)
}

#[test]
fn a_kornet_follows_a_crossing_tank() {
    let mut s = sim(1);
    let team = s.spawn("ru_kornet_team", 1, 0.0, 0.0, FRAC_PI_2).unwrap();
    // An Abrams crossing 1.8 km away at full speed: about 80 m along by the time a missile arrives.
    let tank = s.spawn("m1a2_sepv3", 0, -1800.0, -600.0, 0.0).unwrap();
    hold_fire(&mut s, tank);
    s.order(
        tank,
        Order::MoveTo {
            x: -1800.0,
            z: 900.0,
        },
    );
    let (fired, hits) = missile_run(&mut s, "9m133", 40.0);
    let _ = team;
    assert!(fired >= 1, "the team fired");
    assert!(
        hits >= 1,
        "and steered onto the moving tank: {fired} fired, {hits} hit"
    );
}

#[test]
fn a_missile_without_its_gunner_flies_on_blind() {
    let mut s = sim(2);
    let team = s.spawn("ru_kornet_team", 1, 0.0, 0.0, FRAC_PI_2).unwrap();
    let tank = s.spawn("m1a2_sepv3", 0, -1800.0, -600.0, 0.0).unwrap();
    hold_fire(&mut s, tank);
    s.order(
        tank,
        Order::MoveTo {
            x: -1800.0,
            z: 900.0,
        },
    );
    let ammo = s.ammo_index("9m133").unwrap() as u16;
    let mut hits = 0;
    let mut gone = false;
    for _ in 0..(40.0 / 0.05) as usize {
        s.step();
        for e in s.take_events() {
            match e {
                Event::Shot { ammo: a, .. } if a == ammo && !gone => {
                    // The gunner goes down as the missile leaves: nobody guides it.
                    s.wound(team as usize, 1e4);
                    gone = true;
                }
                Event::Impact { ammo: a, kind, .. }
                    if a == ammo && kind != crate::ImpactKind::Ground =>
                {
                    hits += 1
                }
                _ => {}
            }
        }
    }
    assert!(gone, "it fired");
    assert_eq!(
        hits, 0,
        "an unguided missile misses a tank crossing at 1.8 km"
    );
}

#[test]
fn tow_2b_kills_a_t90m_through_the_roof_from_the_front() {
    let mut s = sim(3);
    let bradley = s.spawn("m2a4_bradley", 0, 0.0, 0.0, -FRAC_PI_2).unwrap();
    let t90 = s.spawn("t_90m", 1, 2400.0, 0.0, FRAC_PI_2).unwrap();
    hold_fire(&mut s, t90);
    let front = s.types()[s.units()[t90 as usize].ty].armour.turret_front.ce;
    let roof = s.types()[s.units()[t90 as usize].ty].armour.roof.ce;
    let tow = s.ammo_index("tow_2b").unwrap();
    let pen = s.ammo_types()[tow].penetration_mm;
    assert!(
        pen < front && pen > roof,
        "only the roof can be got through: {pen} vs {front} / {roof}"
    );
    let (fired, hits) = missile_run(&mut s, "tow_2b", 90.0);
    let _ = bradley;
    assert!(fired >= 1 && hits >= 1, "{fired} fired, {hits} hit");
    assert!(s.stats().penetrations >= 1, "{:?}", s.stats());
}

#[test]
fn tank_guns_hit_most_but_not_all_first_rounds_at_3_km() {
    // An Abrams' first round at a T-90M head-on and still at 3 km, over 40 seeds: modern fire control
    // against a tank-sized target is quoted at roughly 50-90 % there; with dispersion alone it was
    // nearly certain.
    let mut hits = 0;
    let n = 40;
    for seed in 0..n {
        let mut s = sim(100 + seed);
        let m1 = s.spawn("m1a2_sepv3", 0, 0.0, 0.0, -FRAC_PI_2).unwrap();
        let t90 = s.spawn("t_90m", 1, 3000.0, 0.0, FRAC_PI_2).unwrap();
        hold_fire(&mut s, t90);
        let _ = m1;
        'run: for _ in 0..(30.0 / 0.05) as usize {
            s.step();
            for e in s.take_events() {
                if let Event::Impact { kind, .. } = e {
                    hits += (kind != crate::ImpactKind::Ground) as u32;
                    break 'run;
                }
            }
        }
    }
    let share = hits as f32 / n as f32;
    eprintln!("first-round hits at 3 km: {share:.2}");
    assert!(
        (0.5..=0.92).contains(&share),
        "first-round hits at 3 km: {share:.2}"
    );
}

/// Woods 20 m tall from x = 100 to 160 across the whole map, and a 10 m building at x = 300.
fn wooded(seed: u64) -> Sim {
    let cat = Catalogue::load_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game/data/catalogue"),
    )
    .unwrap();
    let mut h = Heightfield::flat(1001, 1001, 2.0, 0.0);
    let mut o = vec![0u8; 1001 * 1001];
    for iz in 0..1001 {
        for ix in 0..1001 {
            let x = ix as f32 * 2.0 - 1000.0;
            if (100.0..=160.0).contains(&x) {
                o[iz * 1001 + ix] = (1 << 6) | 20;
            } else if (300.0..=310.0).contains(&x) {
                o[iz * 1001 + ix] = (2 << 6) | 10;
            }
        }
    }
    h.set_obstacles(o).unwrap();
    Sim::new(SimConfig::default(), h, cat, seed)
}

/// Seconds until an observer 200 m west spots a still rifleman at `x` (60 if never).
fn seconds_to_spot(seed: u64, x: f32) -> f32 {
    let mut s = wooded(seed);
    let obs = s
        .spawn("us_rifleman", 0, x - 200.0, 0.0, -FRAC_PI_2)
        .unwrap();
    let tgt = s.spawn("ru_rifleman", 1, x, 0.0, FRAC_PI_2).unwrap();
    hold_fire(&mut s, obs);
    hold_fire(&mut s, tgt);
    for k in 0..(60.0 / 0.05) as usize {
        s.step();
        if s.units()[obs as usize].known.iter().any(|c| c.unit == tgt) {
            return k as f32 * 0.05;
        }
    }
    60.0
}

#[test]
fn a_soldier_in_the_woods_is_spotted_far_later_than_one_in_the_open() {
    // 10 m inside the wood (a third of what blocks the view): seen at under half the rate.
    let (mut open_t, mut wood_t) = (0.0, 0.0);
    for seed in 0..20 {
        open_t += seconds_to_spot(seed, 0.0);
        wood_t += seconds_to_spot(seed, 110.0);
    }
    assert!(
        wood_t > open_t * 1.5,
        "woods hide: {wood_t:.0} s vs {open_t:.0} s in the open (20 runs)"
    );
    // 50 m in: never.
    assert_eq!(seconds_to_spot(1, 150.0), 60.0);
}

#[test]
fn rounds_stop_on_a_building() {
    let mut s = wooded(3);
    let shooter = s
        .spawn("us_machine_gunner", 0, 250.0, 0.0, -FRAC_PI_2)
        .unwrap();
    // Twenty rounds at chest height straight at the 10 m building at x = 300.
    for k in 0..20 {
        s.spawn_projectile(
            [280.0, 1.5, k as f32 - 10.0],
            [900.0, 0.0, 0.0],
            0,
            0,
            0,
            shooter,
        );
    }
    for _ in 0..20 {
        s.step();
    }
    assert_eq!(s.stats().obstacle_hits, 20, "{:?}", s.stats());
}
