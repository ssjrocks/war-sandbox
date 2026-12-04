// SPDX-License-Identifier: AGPL-3.0-or-later
//! What happens inside a vehicle when a round gets through.
//!
//! Each vehicle type has internals laid out from its size and its catalogue `ammo_stowage`: crew
//! (driver, commander, gunner, and a loader if it has four crew), engine, gun, gunner's sight and the
//! ammunition. A penetration throws spall and the penetrator's remains in a cone along the shot; parts
//! inside it are hit, the nearer and straighter the likelier.
//!
//! Results: engine or driver lost → it can't move (mobility kill); gun lost, or gunner lost with no
//! commander to take over → it can't fire its main armament (firepower kill); commander or sight lost →
//! it spots more slowly; loader lost → slower reloads. Ammunition hit: in a carousel or the hull it
//! usually detonates and kills the crew (catastrophic); in a turret bustle the blow-out panels vent it,
//! the crew lives but the vehicle is out. Low hits on the hull front or side can break a track even
//! without penetrating. The crew bails out when the vehicle burns, when two or more of them are hit,
//! when it can neither move nor fight, and sometimes after any crew casualty.

use super::{Event, Sim};
use crate::catalogue::Stowage;

/// A place inside a vehicle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Driver,
    Commander,
    Gunner,
    Loader,
    Engine,
    Gun,
    Sight,
    Ammo,
    /// A carrier's troop compartment: spall there wounds the riders.
    Troops,
}

/// How a vehicle went out of action (in `Event::Killed`): 1 abandoned, 2 burning, 3 catastrophic.
pub const OUT_ABANDONED: u8 = 1;
pub const OUT_BURNING: u8 = 2;
pub const OUT_CATASTROPHIC: u8 = 3;

/// A vehicle's condition beyond its armour.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VehicleState {
    /// Crew members still able to work, by part (Driver, Commander, Gunner, Loader).
    pub crew_lost: Vec<Part>,
    pub mobility_kill: bool,
    pub firepower_kill: bool,
    pub burning: bool,
    /// Detection rate factor (commander or sight lost: 0.5).
    pub sensor_factor: f32,
    /// Reload time factor (loader lost: 2).
    pub reload_factor: f32,
}

impl VehicleState {
    pub fn new() -> Self {
        Self {
            sensor_factor: 1.0,
            reload_factor: 1.0,
            ..Default::default()
        }
    }
}

/// Where the internals sit in a vehicle `size` = [width, height, length] with hull top at
/// `hull_h`: local coordinates (x right, y up from the ground, z back; the front is at -length/2).
pub(super) fn internals(
    size: [f32; 3],
    hull_h: f32,
    crew: u32,
    stowage: Stowage,
    passengers: u32,
) -> Vec<(Part, [f32; 3])> {
    let [w, h, l] = size;
    if passengers > 0 {
        // Troop carriers: engine at the front beside the driver, the riders in the back.
        let turret_y = (hull_h + (h - hull_h) * 0.4).min(h - 0.2);
        return vec![
            (Part::Driver, [-w * 0.25, hull_h * 0.45, -l * 0.35]),
            (Part::Engine, [w * 0.2, hull_h * 0.5, -l * 0.3]),
            (Part::Commander, [w * 0.15, turret_y, -l * 0.05]),
            (Part::Gunner, [-w * 0.15, turret_y - 0.15, -l * 0.07]),
            (Part::Gun, [0.0, turret_y + 0.1, -l * 0.12]),
            (Part::Sight, [-w * 0.18, h - 0.15, -l * 0.14]),
            (Part::Ammo, [0.0, hull_h * 0.45, -l * 0.02]),
            (Part::Troops, [0.0, hull_h * 0.5, l * 0.25]),
        ];
    }
    let turret_y = (hull_h + (h - hull_h) * 0.4).min(h - 0.2);
    let mut parts = vec![
        (Part::Driver, [0.0, hull_h * 0.45, -l * 0.33]),
        (Part::Engine, [0.0, hull_h * 0.5, l * 0.32]),
        (Part::Commander, [w * 0.15, turret_y, l * 0.02]),
        (Part::Gunner, [-w * 0.15, turret_y - 0.15, -l * 0.04]),
        (Part::Gun, [0.0, turret_y + 0.1, -l * 0.1]),
        (Part::Sight, [-w * 0.18, h - 0.15, -l * 0.12]),
        (
            Part::Ammo,
            match stowage {
                Stowage::Bustle => [0.0, turret_y + 0.05, l * 0.2],
                Stowage::Carousel => [0.0, hull_h * 0.25, 0.0],
                Stowage::Hull => [w * 0.25, hull_h * 0.45, -l * 0.15],
            },
        ),
    ];
    if crew >= 4 {
        parts.push((Part::Loader, [-w * 0.2, turret_y, l * 0.06]));
    }
    parts
}

/// Local point of a vehicle at `pos` with yaw `heading` → world (forward is -z locally).
fn to_world(pos: [f32; 3], heading: f32, p: [f32; 3]) -> [f32; 3] {
    let (s, c) = heading.sin_cos();
    [
        pos[0] + p[0] * c + p[2] * s,
        pos[1] + p[1],
        pos[2] - p[0] * s + p[2] * c,
    ]
}

impl Sim {
    /// A round got through vehicle `u`'s armour at `at`, travelling along `dir` (unit vector), with
    /// `overmatch` = penetration / effective armour (≥ 1). The more it exceeds the armour, the wider
    /// and further the spall: a shaped charge through a carrier's 10 mm side wrecks the inside, a dart
    /// barely through a tank's front hits only what's on its line.
    pub(super) fn penetrated(&mut self, u: usize, at: [f32; 3], dir: [f32; 3], overmatch: f32) {
        let spread = overmatch.max(1.0).ln().min(3.0);
        let reach = 4.5 + spread;
        let cone = 0.87 - spread * 0.06;
        let ty = &self.types[self.units[u].ty];
        let stowage = ty.ammo_stowage;
        let (pos, heading) = (self.units[u].pos, self.units[u].heading);
        let mut hit_parts = Vec::new();
        for &(part, local) in &ty.internals {
            let p = to_world(pos, heading, local);
            let v = [p[0] - at[0], p[1] - at[1], p[2] - at[2]];
            let d = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(0.05);
            if d > reach {
                continue;
            }
            let cos = (v[0] * dir[0] + v[1] * dir[1] + v[2] * dir[2]) / d;
            let chance = if cos > 0.99 {
                0.9 // on the penetrator's line
            } else if cos > cone {
                // In the spall cone (~30°, up to ~45° with a large overmatch).
                (0.6 + spread * 0.1) * (1.0 - d / (reach + 1.5))
            } else {
                continue;
            };
            if self.rng.next_f32() < chance {
                hit_parts.push(part);
            }
        }
        let mut crew_hit = 0u64;
        let mut ammo_hit = false;
        {
            let crew = self.types[self.units[u].ty].crew;
            let st = &mut self.units[u].vehicle;
            let was_immobile = st.mobility_kill;
            for part in &hit_parts {
                match part {
                    Part::Driver | Part::Commander | Part::Gunner | Part::Loader => {
                        if !st.crew_lost.contains(part) {
                            st.crew_lost.push(*part);
                            crew_hit += 1;
                        }
                    }
                    Part::Engine => st.mobility_kill = true,
                    Part::Gun => st.firepower_kill = true,
                    Part::Sight => st.sensor_factor *= 0.5,
                    Part::Ammo => ammo_hit = true,
                    Part::Troops => {}
                }
            }
            let lost = |p: Part| st.crew_lost.contains(&p);
            if lost(Part::Driver) {
                st.mobility_kill = true;
            }
            if lost(Part::Gunner) && lost(Part::Commander) {
                st.firepower_kill = true;
            }
            if lost(Part::Commander) || lost(Part::Gunner) {
                st.sensor_factor = st.sensor_factor.min(0.5); // the commander's eyes, or he's gunning
            }
            if lost(Part::Loader) {
                st.reload_factor = 2.0;
            }
            if st.crew_lost.len() as u32 >= crew.max(1) {
                st.firepower_kill = true;
                st.mobility_kill = true;
            }
            if st.mobility_kill && !was_immobile {
                self.stats.mobility_kills += 1;
            }
        }
        if hit_parts.contains(&Part::Troops) {
            self.spall_riders(u);
        }
        // Fuel sits around the troop compartment in carriers (the BTR's tanks are in it).
        if hit_parts.contains(&Part::Troops) && self.rng.next_f32() < 0.25 {
            self.units[u].vehicle.burning = true;
        }
        if hit_parts.contains(&Part::Engine) && self.rng.next_f32() < 0.2 {
            self.units[u].vehicle.burning = true;
        }
        self.stats.crew_casualties += crew_hit;
        if ammo_hit {
            let detonates = match stowage {
                Stowage::Bustle => 0.5,
                Stowage::Carousel | Stowage::Hull => 0.7,
            };
            if self.rng.next_f32() < detonates {
                if stowage == Stowage::Bustle {
                    // Blow-out panels vent it upward: the crew lives, the tank is done and burning.
                    self.units[u].vehicle.burning = true;
                    self.knock_out(u, super::damage::OUT_BURNING);
                } else {
                    self.stats.catastrophic += 1;
                    let crew = self.types[self.units[u].ty].crew;
                    self.stats.crew_casualties +=
                        crew as u64 - self.units[u].vehicle.crew_lost.len() as u64;
                    self.knock_out(u, OUT_CATASTROPHIC);
                }
                return;
            }
        }
        let st = &self.units[u].vehicle;
        let bail = st.burning
            || crew_hit >= 2
            || (st.mobility_kill && st.firepower_kill)
            || (crew_hit >= 1 && self.rng.next_f32() < 0.3);
        if bail {
            let how = if self.units[u].vehicle.burning {
                OUT_BURNING
            } else {
                OUT_ABANDONED
            };
            self.knock_out(u, how);
        }
    }

    /// A hit on the running gear (low on the hull front or side), even without penetrating.
    pub(super) fn track_hit(&mut self, u: usize, chance: f32) {
        if self.rng.next_f32() < chance && !self.units[u].vehicle.mobility_kill {
            self.units[u].vehicle.mobility_kill = true;
            self.stats.mobility_kills += 1;
        }
    }

    /// Vehicle `u` is out of action.
    pub(super) fn knock_out(&mut self, u: usize, how: u8) {
        let unit = &mut self.units[u];
        if !unit.alive {
            return;
        }
        unit.alive = false;
        unit.moving = false;
        self.stats.kills += 1;
        if how == OUT_ABANDONED || how == OUT_BURNING {
            self.stats.bailouts += 1;
        }
        self.events.push(Event::Killed {
            unit: u as u32,
            how,
        });
        self.casualty(u);
        if !self.units[u].riders.is_empty() {
            self.riders_out(u, how);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::catalogue::Catalogue;
    use crate::sim::damage::Part;
    use crate::{Heightfield, Sim, SimConfig};
    use std::f32::consts::FRAC_PI_2;
    use std::path::Path;

    fn cat() -> Catalogue {
        Catalogue::load_dir(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game/data/catalogue"),
        )
        .unwrap()
    }

    /// Penetrates a tank (facing east at the origin) once at `at` travelling along `dir`, over many
    /// seeds; returns (still in action, mobility kills, firepower kills, catastrophic) counts.
    fn penetrate(unit: &str, at: [f32; 3], dir: [f32; 3], runs: u64) -> (u32, u32, u32, u32) {
        let (mut alive, mut mob, mut fire, mut cat_) = (0, 0, 0, 0);
        for seed in 0..runs {
            let mut s = Sim::new(
                SimConfig::default(),
                Heightfield::flat(201, 201, 2.0, 0.0),
                cat(),
                seed,
            );
            let t = s.spawn(unit, 1, 0.0, 0.0, -FRAC_PI_2).unwrap() as usize;
            s.units[t].mounts.clear();
            s.penetrated(t, at, dir, 1.0);
            let st = &s.units[t].vehicle;
            alive += s.units[t].alive as u32;
            mob += st.mobility_kill as u32;
            fire += st.firepower_kill as u32;
            cat_ += s.stats().catastrophic as u32;
        }
        (alive, mob, fire, cat_)
    }

    #[test]
    fn internals_follow_the_layout() {
        let s = Sim::new(
            SimConfig::default(),
            Heightfield::flat(11, 11, 1.0, 0.0),
            cat(),
            1,
        );
        let m1 = &s.types()[s.type_by_id("m1a2_sepv3").unwrap()];
        let t90 = &s.types()[s.type_by_id("t_90m").unwrap()];
        assert!(
            m1.internals.iter().any(|(p, _)| *p == Part::Loader),
            "the Abrams has a loader"
        );
        assert!(
            !t90.internals.iter().any(|(p, _)| *p == Part::Loader),
            "the T-90M has an autoloader"
        );
        let ammo_y = |t: &crate::sim::UnitType| {
            t.internals
                .iter()
                .find(|(p, _)| *p == Part::Ammo)
                .unwrap()
                .1[1]
        };
        assert!(
            ammo_y(m1) > ammo_y(t90),
            "bustle sits high in the turret, carousel low in the hull"
        );
    }

    #[test]
    fn where_it_gets_through_decides_what_breaks() {
        // Through the rear plate, low (the T-90M is 6.86 m long, facing east): the engine. The tank
        // stops; crews usually bail out (fire risk, spall into the turret), some fight on.
        let (alive, mob, _, _) = penetrate("t_90m", [-3.43, 0.6, 0.0], [1.0, 0.0, 0.0], 40);
        assert!(mob >= 25, "engine hits stop it: {mob} of 40");
        assert!(alive >= 3, "some fight on: {alive} of 40 still in action");
        // From the side at the turret ring: the T-90M's carousel often goes up, the Abrams' bustle
        // never kills the crew outright.
        let (_, _, _, t90_cat) = penetrate("t_90m", [0.0, 0.5, 1.89], [0.0, 0.0, -1.0], 40);
        let (_, _, _, m1_cat) = penetrate("m1a2_sepv3", [0.0, 0.5, 1.83], [0.0, 0.0, -1.0], 40);
        assert!(t90_cat >= 8, "carousel detonations: {t90_cat} of 40");
        assert_eq!(
            m1_cat, 0,
            "a bustle with blow-out panels doesn't kill the crew"
        );
    }
}
