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
