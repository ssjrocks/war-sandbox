// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sensors and detection: units fire only at enemies they have spotted.
//!
//! Every `scan_interval` each unit looks at the nearest enemies it doesn't know yet and, for those in
//! sight, rolls a detection with rate
//!
//!   rate = base · size · stance · moving · firing · shared / (1 + (range / reach)²)
//!
//! where `reach` is the best of its sensors (eyes 300 m, magnified optics 750 m, thermal 900 m in
//! daylight; eyes and optics shrink at night, thermal doesn't), size is ×25 for vehicles, stance ×0.5
//! crouching and ×0.2 prone, moving ×3, firing in the last few seconds ×8, and ×4 when the unit's side
//! already has the target spotted (someone points it out). Each unit remembers up to `memory` contacts
//! and forgets one it hasn't seen for `forget_after` seconds. Smoke blocks eyes and optics; thermal sees
//! through it at reduced reach.

use super::{Sim, Stance};
use crate::catalogue::Sensor;

/// Tuning for detection (in `SimConfig::sensors`).
#[derive(Clone, Debug)]
pub struct SensorConfig {
    /// Detections per second at point-blank range for a standing soldier.
    pub base_rate: f32,
    /// Reach in metres of each sensor in daylight.
    pub eyes_m: f32,
    pub optics_m: f32,
    pub thermal_m: f32,
    pub vehicle_size: f32,
    pub crouch: f32,
    pub prone: f32,
    pub moving: f32,
    pub firing: f32,
    /// Seconds after a shot that the shooter counts as firing.
    pub firing_for: f32,
    pub shared: f32,
    /// Seconds a side keeps a contact "spotted" after its last sighting.
    pub shared_for: f32,
    pub scan_interval: f32,
    /// Enemies (nearest first) a unit looks at per scan, besides those it already knows.
    pub scan_candidates: usize,
    pub memory: usize,
    pub forget_after: f32,
    /// Thermal reach through smoke, as a share of its clear reach.
    pub thermal_through_smoke: f32,
}

impl Default for SensorConfig {
    fn default() -> Self {
        Self {
            base_rate: 1.0,
            eyes_m: 300.0,
            optics_m: 750.0,
            thermal_m: 900.0,
            vehicle_size: 25.0,
            crouch: 0.5,
            prone: 0.2,
            moving: 3.0,
            firing: 8.0,
            firing_for: 3.0,
            shared: 4.0,
            shared_for: 5.0,
            scan_interval: 0.5,
            scan_candidates: 6,
            memory: 8,
            forget_after: 15.0,
            thermal_through_smoke: 0.3,
        }
    }
}

/// A smoke cloud: grows to `radius` over its first seconds, then hangs for `life` seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Smoke {
    pub pos: [f32; 3],
    pub born: f64,
    pub life: f32,
    pub radius: f32,
}

impl Smoke {
    /// Radius now (0 once it has cleared).
    pub fn radius_at(&self, now: f64) -> f32 {
        let age = (now - self.born) as f32;
        if age < 0.0 || age > self.life {
            return 0.0;
        }
        let grow = (age / 4.0).min(1.0);
        let fade = ((self.life - age) / 10.0).clamp(0.0, 1.0);
        self.radius * grow * (0.6 + 0.4 * fade)
    }
}

/// What a unit knows about one enemy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    pub unit: u32,
    /// Game time it was last in sight.
    pub seen: f64,
}

impl Sim {
    /// Game time each unit was last spotted by `team` (NEG_INFINITY = never).
    pub fn spotted_by(&self, team: u8) -> &[f64] {
        &self.spotted[team.min(1) as usize]
    }

    /// Smoke clouds still hanging.
    pub fn smokes(&self) -> &[Smoke] {
        &self.smokes
    }

    /// Lays a smoke cloud.
    pub fn add_smoke(&mut self, pos: [f32; 3], radius: f32, life: f32) {
        self.smokes.push(Smoke {
            pos,
            born: self.time,
            life,
            radius,
        });
    }

    /// Whether the segment a→b passes through smoke.
    pub(super) fn smoke_between(&self, a: [f32; 3], b: [f32; 3]) -> bool {
        self.smokes.iter().any(|s| {
            let r = s.radius_at(self.time);
            r > 0.0 && super::closest_approach(a, b, s.pos).1 <= r * r
        })
    }

    /// How well observer `i` can see `target`: 0 = not at all, else the share of its reach that
    /// still works (1 in the clear, `thermal_through_smoke` through smoke with thermal).
    pub(super) fn sight(&self, i: usize, target: usize) -> f32 {
        self.sight_and_woods(i, target).0
    }

    /// `sight`, and how much of the view gets through woods (1 none in the way, falling to 0 at
    /// `WOODS_OPAQUE_M` metres of them below the canopy).
    pub(super) fn sight_and_woods(&self, i: usize, target: usize) -> (f32, f32) {
        let (eye, body) = (self.eye(i), self.centre(target));
        let woods = self.terrain.see_through(eye, body);
        if woods <= 0.0 {
            return (0.0, 0.0);
        }
        if !self.smoke_between(eye, body) {
            return (1.0, woods);
        }
        let thermal = self.types[self.units[i].ty]
            .sensors
            .contains(&Sensor::Thermal);
        if thermal {
            (self.cfg.sensors.thermal_through_smoke, woods)
        } else {
            (0.0, 0.0)
        }
    }

    /// Best sensor reach of unit `i` in the current light, metres; through smoke (`sight` < 1)
    /// only thermal works, at that share of its reach.
    pub(super) fn reach(&self, i: usize, sight: f32) -> f32 {
        let c = &self.cfg.sensors;
        let light = self.cfg.light.clamp(0.0, 1.0);
        let sensors = &self.types[self.units[i].ty].sensors;
        if sight < 1.0 {
            return if sensors.contains(&Sensor::Thermal) {
                c.thermal_m * sight
            } else {
                0.0
            };
        }
        sensors
            .iter()
            .map(|s| match s {
                Sensor::Eyes => c.eyes_m * light,
                Sensor::Optics => c.optics_m * light,
                Sensor::Thermal => c.thermal_m,
            })
            .fold(0.0, f32::max)
    }

    /// Detection rate (per second) of `target` by observer `i` at the given sight share.
    fn detection_rate(&self, i: usize, target: usize, sight: f32) -> f32 {
        let c = &self.cfg.sensors;
        let (o, t) = (&self.units[i], &self.units[target]);
        let range = ((t.pos[0] - o.pos[0]).powi(2) + (t.pos[2] - o.pos[2]).powi(2)).sqrt();
        let reach = self.reach(i, sight).max(1.0);
        // A tank that lost its commander or sight spots more slowly.
        let mut rate = c.base_rate * o.vehicle.sensor_factor;
        if self.types[t.ty].vehicle {
            rate *= c.vehicle_size;
        } else {
            rate *= match t.stance {
                // Head and shoulders over a trench's parapet: as small as a man lying down.
                _ if self.standing_to(target).is_some() => c.prone,
                Stance::Stand => 1.0,
                Stance::Crouch => c.crouch,
                Stance::Prone => c.prone,
            };
        }
        if t.moving {
            rate *= c.moving;
        }
        if (self.time - t.last_fired) < c.firing_for as f64 {
            rate *= c.firing;
        }
        if (self.time - self.spotted[o.team.min(1) as usize][target]) < c.shared_for as f64 {
            rate *= c.shared;
        }
        rate / (1.0 + (range / reach).powi(2))
    }

    /// Observer `i` refreshes what it knows and looks for new enemies (every `scan_interval`).
    pub(super) fn scan(&mut self, i: usize, look_range: f32) {
        let c = self.cfg.sensors.clone();
        let now = self.time;
        let team = self.units[i].team.min(1) as usize;
        // Refresh or forget known contacts.
        let mut known = std::mem::take(&mut self.units[i].known);
        known.retain_mut(|k| {
            let t = k.unit as usize;
            if !self.units[t].alive {
                return false;
            }
            if self.sight(i, t) > 0.0 {
                k.seen = now;
                self.spotted[team][t] = now;
            }
            (now - k.seen) < c.forget_after as f64
        });
        // Look at the nearest enemies not known yet.
        let me = self.units[i].pos;
        let my_team = self.units[i].team;
        // Keep only the nearest few while walking the grid (no sort of everyone in range).
        let k_max = c.scan_candidates.clamp(1, 16);
        let mut near = [(f32::MAX, u32::MAX); 16];
        self.grid.for_each_near(me[0], me[2], look_range, |u| {
            let o = &self.units[u as usize];
            if o.team == my_team || !o.alive || known.iter().any(|k| k.unit == u) {
                return;
            }
            let d2 = (o.pos[0] - me[0]).powi(2) + (o.pos[2] - me[2]).powi(2);
            if d2 > look_range * look_range || d2 >= near[k_max - 1].0 {
                return;
            }
            let mut k = k_max - 1;
            while k > 0 && near[k - 1].0 > d2 {
                near[k] = near[k - 1];
                k -= 1;
            }
            near[k] = (d2, u);
        });
        for &(_, u) in near[..k_max].iter().take_while(|n| n.1 != u32::MAX) {
            self.stats.los_checks += 1;
            let (s, woods) = self.sight_and_woods(i, u as usize);
            if s <= 0.0 {
                continue;
            }
            // Through woods a target is a glimpse between trunks: harder to make out.
            let rate = self.detection_rate(i, u as usize, s) * woods * woods;
            let p = 1.0 - (-rate * c.scan_interval).exp();
            if self.rng.next_f32() < p {
                if known.len() >= c.memory {
                    // Forget the contact seen longest ago.
                    if let Some(oldest) = known
                        .iter()
                        .enumerate()
                        .min_by(|a, b| a.1.seen.total_cmp(&b.1.seen))
                        .map(|(k, _)| k)
                    {
                        known.swap_remove(oldest);
                    }
                }
                known.push(Contact { unit: u, seen: now });
                self.spotted[team][u as usize] = now;
                self.stats.detections += 1;
            }
        }
        self.units[i].known = known;
    }
}

#[cfg(test)]
mod tests {
    use crate::catalogue::Catalogue;
    use crate::{Heightfield, Sim, SimConfig};
    use std::f32::consts::FRAC_PI_2;
    use std::path::Path;

    fn cat() -> Catalogue {
        Catalogue::load_dir(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game/data/catalogue"),
        )
        .unwrap()
    }

    /// Seconds until `observer` first knows `target` (None within `limit` s).
    fn time_to_spot(s: &mut Sim, observer: usize, target: u32, limit: f32) -> Option<f32> {
        while (s.time() as f32) < limit {
            s.step();
            if s.units[observer].known.iter().any(|k| k.unit == target) {
                return Some(s.time() as f32);
            }
        }
        None
    }

    fn quiet(s: &mut Sim, u: u32) {
        s.units[u as usize].mounts.clear();
    }

    #[test]
    fn prone_men_are_hard_to_spot_until_they_fire() {
        let mut slow = 0.0;
        let mut fast = 0.0;
        for seed in 0..20 {
            for firing in [false, true] {
                let mut s = Sim::new(
                    SimConfig::default(),
                    Heightfield::flat(801, 801, 2.0, 0.0),
                    cat(),
                    seed,
                );
                let me = s.spawn("ru_rifleman", 1, -300.0, 0.0, -FRAC_PI_2).unwrap();
                let them = s.spawn("us_rifleman", 0, 300.0, 0.0, FRAC_PI_2).unwrap();
                quiet(&mut s, me);
                quiet(&mut s, them);
                s.units[them as usize].stance = crate::sim::Stance::Prone;
                if firing {
                    s.units[them as usize].last_fired = 1e9; // always "just fired"
                }
                let t = time_to_spot(&mut s, me as usize, them, 120.0).unwrap_or(120.0);
                if firing { fast += t } else { slow += t }
            }
        }
        // A prone man at 600 m against bare eyes: ~0.02/s (about a minute); firing: ~8x faster.
        assert!(
            slow / 20.0 > 10.0,
            "quiet prone man spotted after {} s on average",
            slow / 20.0
        );
        assert!(
            fast * 4.0 < slow,
            "firing gives him away: {} vs {} s",
            fast / 20.0,
            slow / 20.0
        );
    }

    #[test]
    fn thermal_sees_at_night_eyes_dont() {
        let cfg = SimConfig {
            light: 0.3,
            ..SimConfig::default()
        };
        let mut s = Sim::new(cfg, Heightfield::flat(1501, 1501, 2.0, 0.0), cat(), 1);
        let tank = s.spawn("t_90m", 1, 600.0, 0.0, FRAC_PI_2).unwrap();
        let man = s.spawn("ru_rifleman", 1, 600.0, 20.0, FRAC_PI_2).unwrap();
        let enemy = s.spawn("us_rifleman", 0, -600.0, 0.0, -FRAC_PI_2).unwrap();
        for u in [tank, man, enemy] {
            quiet(&mut s, u);
        }
        let mut seen_by_tank = false;
        for _ in 0..(60.0 / 0.05) as usize {
            s.step();
            seen_by_tank |= s.units[tank as usize].known.iter().any(|k| k.unit == enemy);
            assert!(
                !s.units[man as usize].known.iter().any(|k| k.unit == enemy),
                "1.2 km at night is far beyond bare eyes"
            );
        }
        assert!(
            seen_by_tank,
            "the T-90M's thermal sight finds a standing man at 1.2 km at night"
        );
    }

    #[test]
    fn smoke_hides_from_eyes_and_tanks_smoke_when_hit() {
        let mut s = Sim::new(
            SimConfig::default(),
            Heightfield::flat(801, 801, 2.0, 0.0),
            cat(),
            1,
        );
        let a = s.spawn("ru_rifleman", 1, -200.0, 0.0, -FRAC_PI_2).unwrap() as usize;
        let b = s.spawn("m1a2_sepv3", 0, 200.0, 0.0, FRAC_PI_2).unwrap() as usize;
        assert_eq!(s.sight(a, b), 1.0);
        s.add_smoke([0.0, 3.0, 0.0], 14.0, 60.0);
        for _ in 0..100 {
            s.step(); // let it build up
        }
        assert_eq!(s.sight(a, b), 0.0, "eyes don't see through smoke");
        assert!(
            s.sight(b, a) > 0.0 && s.sight(b, a) < 1.0,
            "thermal does, at reduced reach"
        );

        // An Abrams hit by a dart that doesn't get through (3BM60 at 1 km against its turret front)
        // throws smoke between itself and the shooter.
        let mut s = Sim::new(
            SimConfig::default(),
            Heightfield::flat(1501, 1501, 2.0, 0.0),
            cat(),
            1,
        );
        let abrams = s.spawn("m1a2_sepv3", 0, 0.0, 0.0, -FRAC_PI_2).unwrap();
        quiet(&mut s, abrams);
        let dart = s.ammo_types().iter().position(|a| a.id == "3bm60").unwrap() as u16;
        s.spawn_projectile(
            [1000.0, 3.8, 0.0],
            [-1660.0, 0.0, 0.0],
            1,
            dart,
            0,
            u32::MAX,
        ); // drops ~1.8 m: turret
        for _ in 0..30 {
            s.step();
        }
        assert!(s.units[abrams as usize].alive);
        assert_eq!(s.stats().non_penetrations, 1, "{:?}", s.stats());
        assert_eq!(s.stats().smoke_salvos, 1);
        assert!(
            s.smokes().iter().all(|c| c.pos[0] > 10.0),
            "smoke goes toward the shooter (east)"
        );
    }
}
