// SPDX-License-Identifier: AGPL-3.0-or-later
//! Hits on vehicles and high explosive.
//!
//! - **Zones**: a hit's face (front, side, rear, top) and height pick the armour zone; anything above
//!   the catalogue's `hull_height_m` is turret.
//! - **Penetration**: APFSDS (falling off with range) and HE against the zone's kinetic protection,
//!   HEAT against its chemical-energy protection, both divided by the cosine of the impact angle
//!   (capped at 3× for glancing hits).
//! - **Blast**: rounds with a `blast` burst where they hit. Exposed soldiers within the lethal radius
//!   are usually hit, fragments reach out to the fragment radius ever more thinly (∝ 1/r²), the
//!   ground between shields, lying down helps a lot (exposure 1 standing, 0.5 crouching, 0.15
//!   prone or standing to in a trench); everyone within three fragment radii is suppressed.

use super::{Event, ImpactKind, Sim, Stance};
use crate::catalogue::{AmmoKind, Protection};

/// Faces as `segment_obb` reports them.
pub(super) const FACE_FRONT: u8 = 0;
pub(super) const FACE_SIDE: u8 = 1;
pub(super) const FACE_REAR: u8 = 2;
pub(super) const FACE_TOP: u8 = 3;

/// Where a vehicle was hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    HullFront,
    HullSide,
    HullRear,
    TurretFront,
    TurretSide,
    TurretRear,
    Roof,
}

impl Sim {
    /// The armour zone of vehicle `u` hit at `at` on `face`.
    pub(super) fn zone(&self, u: usize, at: [f32; 3], face: u8) -> Zone {
        let unit = &self.units[u];
        let armour = &self.types[unit.ty].armour;
        let turret = at[1] - unit.pos[1] > armour.hull_height_m;
        match (face, turret) {
            (FACE_TOP, _) | (4.., _) => Zone::Roof,
            (FACE_FRONT, false) => Zone::HullFront,
            (FACE_SIDE, false) => Zone::HullSide,
            (FACE_REAR, false) => Zone::HullRear,
            (FACE_FRONT, true) => Zone::TurretFront,
            (FACE_SIDE, true) => Zone::TurretSide,
            (_, true) => Zone::TurretRear,
        }
    }

    pub(super) fn protection(&self, u: usize, zone: Zone) -> Protection {
        let a = &self.types[self.units[u].ty].armour;
        match zone {
            Zone::HullFront => a.hull_front,
            Zone::HullSide => a.hull_side,
            Zone::HullRear => a.hull_rear,
            Zone::TurretFront => a.turret_front,
            Zone::TurretSide => a.turret_side,
            Zone::TurretRear => a.turret_rear,
            Zone::Roof => a.roof,
        }
    }

    /// A round from `origin` hits vehicle `u` at `at` on face (code, outward normal) with velocity
    /// `vel`: does it get through?
    pub(super) fn hit_vehicle(
        &mut self,
        u: usize,
        ammo_i: usize,
        origin: [f32; 3],
        at: [f32; 3],
        face: super::Face,
        vel: [f32; 3],
    ) -> ImpactKind {
        let ammo = self.ammo[ammo_i].clone();
        let zone = self.zone(u, at, face.0);
        let prot = self.protection(u, zone);
        let dist = ((at[0] - origin[0]).powi(2)
            + (at[1] - origin[1]).powi(2)
            + (at[2] - origin[2]).powi(2))
        .sqrt();
        let (pen, armour) = match ammo.kind {
            AmmoKind::Apfsds => (
                ammo.penetration_mm * (1.0 - ammo.penetration_loss_per_m * dist).max(0.0),
                prot.ke,
            ),
            AmmoKind::Heat => (ammo.penetration_mm, prot.ce),
            AmmoKind::HeFrag => (ammo.penetration_mm, prot.ke),
            AmmoKind::Ball => (0.0, prot.ke),
        };
        // Sloped or angled hits meet more armour; capped at 3x.
        let speed = (vel[0] * vel[0] + vel[1] * vel[1] + vel[2] * vel[2])
            .sqrt()
            .max(1e-3);
        let cos = -(vel[0] * face.1[0] + vel[1] * face.1[1] + vel[2] * face.1[2]) / speed;
        let effective = armour / cos.clamp(0.33, 1.0);
        // Low hits on the hull front or side can break the running gear, through armour or not.
        let low = at[1] - self.units[u].pos[1] < 0.7;
        if low && matches!(zone, Zone::HullSide | Zone::HullFront) && ammo.kind != AmmoKind::Ball {
            self.track_hit(u, if ammo.blast.is_some() { 0.4 } else { 0.3 });
        }
        let kind = if pen > 0.0 && pen >= effective {
            self.stats.penetrations += 1;
            let dir = [vel[0] / speed, vel[1] / speed, vel[2] / speed];
            self.penetrated(u, at, dir, pen / effective.max(1.0));
            ImpactKind::Penetration
        } else {
            self.stats.non_penetrations += 1;
            ImpactKind::Ricochet
        };
        if self.units[u].alive && ammo.penetration_mm > 0.0 {
            // Something that can kill it is shooting at it: hide.
            self.screen_with_smoke(u, origin);
        }
        kind
    }

    /// A high-explosive burst of round `ammo_i` at `at`.
    pub(super) fn explode(&mut self, at: [f32; 3], ammo_i: usize) {
        let Some(blast) = self.ammo[ammo_i].blast else {
            return;
        };
        self.stats.explosions += 1;
        self.events.push(Event::Explosion {
            pos: at,
            ammo: ammo_i as u16,
        });
        let reach = blast.fragment_radius_m * 3.0;
        let mut near = Vec::new();
        self.grid
            .for_each_near(at[0], at[2], reach, |u| near.push(u as usize));
        // Burst point a little above the ground so the ground itself doesn't shield everything.
        let burst = [
            at[0],
            at[1].max(self.terrain.height_at(at[0], at[2]) + 0.3),
            at[2],
        ];
        for u in near {
            if !self.units[u].alive || self.types[self.units[u].ty].vehicle {
                continue;
            }
            let c = self.centre(u);
            let d =
                ((c[0] - burst[0]).powi(2) + (c[1] - burst[1]).powi(2) + (c[2] - burst[2]).powi(2))
                    .sqrt()
                    .max(0.5);
            if d <= reach {
                let s = &mut self.units[u].suppression;
                *s = (*s + 0.8 * (1.0 - d / reach)).min(1.5);
            }
            if d > blast.fragment_radius_m || !self.terrain.line_of_sight(burst, c) {
                continue;
            }
            // Fragments from a ground burst fly outward and upward: a man lying flat shows them a
            // small fraction of what a standing one does.
            let exposure = match self.units[u].stance {
                // Standing to in a trench, he shows the burst as little as a man lying flat.
                _ if self.standing_to(u).is_some() => 0.15,
                Stance::Stand => 1.0,
                Stance::Crouch => 0.5,
                Stance::Prone => 0.15,
            };
            let p = ((blast.lethal_radius_m / d).powi(2) * exposure).min(0.95);
            if self.rng.next_f32() < p {
                self.stats.fragment_hits += 1;
                self.wound(u, 100.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::catalogue::Catalogue;
    use crate::sim::{Event, ImpactKind};
    use crate::{Heightfield, Sim, SimConfig};
    use std::f32::consts::FRAC_PI_2;
    use std::path::Path;

    fn cat() -> Catalogue {
        Catalogue::load_dir(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game/data/catalogue"),
        )
        .unwrap()
    }

    fn ammo(s: &Sim, id: &str) -> u16 {
        s.ammo_types().iter().position(|a| a.id == id).unwrap() as u16
    }

    /// Fires one round of `id` at a T-90M (facing east at the origin) from `from`, aimed at
    /// height `h`, and returns what the hit did.
    fn shoot_t90(id: &str, from: [f32; 3], h: f32) -> Option<ImpactKind> {
        let mut s = Sim::new(
            SimConfig::default(),
            Heightfield::flat(2001, 2001, 2.0, 0.0),
            cat(),
            1,
        );
        let t = s.spawn("t_90m", 1, 0.0, 0.0, -FRAC_PI_2).unwrap();
        s.units[t as usize].mounts.clear();
        let a = ammo(&s, id);
        let v = s.ammo_types()[a as usize].muzzle_velocity;
        let d = [-from[0], h - from[1], -from[2]];
        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        s.spawn_projectile(
            from,
            [d[0] / l * v, d[1] / l * v, d[2] / l * v],
            0,
            a,
            0,
            u32::MAX,
        );
        for _ in 0..40 {
            s.step();
            for e in s.take_events() {
                if let Event::Impact { kind, .. } = e
                    && kind != ImpactKind::Ground
                {
                    return Some(kind);
                }
            }
        }
        None
    }

    #[test]
    fn zones_and_round_types_meet_the_right_armour() {
        // Close range, level shots. Hull front 750 KE / 1100 CE; hull side 80 / 400; turret
        // front 850 / 1250.
        let hull = 0.8;
        let turret = 1.9;
        let front = [100.0, hull, 0.0];
        let side = [0.0, hull, 100.0];
        assert_eq!(
            shoot_t90("m829a4", front, hull),
            Some(ImpactKind::Penetration),
            "850 KE > 750"
        );
        assert_eq!(
            shoot_t90("m829a4", [100.0, turret, 0.0], turret),
            Some(ImpactKind::Ricochet),
            "< 850 turret"
        );
        assert_eq!(
            shoot_t90("m830a1", front, hull),
            Some(ImpactKind::Ricochet),
            "600 CE < 1100"
        );
        assert_eq!(
            shoot_t90("m830a1", side, hull),
            Some(ImpactKind::Penetration),
            "600 CE > 400 side"
        );
        assert_eq!(shoot_t90("7n13", side, hull), Some(ImpactKind::Ricochet));
    }

    #[test]
    fn high_explosive_wounds_and_suppresses_around_the_burst() {
        // 3OF26 (lethal 12 m, fragments 40 m) bursting among standing men at 4, 14 and 24 m,
        // ten times over: nearly all close ones go down, few far ones, and everyone ducks.
        let mut down = [0u32; 3];
        for seed in 0..10 {
            let mut s = Sim::new(
                SimConfig::default(),
                Heightfield::flat(501, 501, 2.0, 0.0),
                cat(),
                seed,
            );
            let mut men = Vec::new();
            for k in 0..12 {
                let a = k as f32 * std::f32::consts::TAU / 12.0;
                let ring = k % 3;
                let r = 4.0 + ring as f32 * 10.0;
                let m = s
                    .spawn("us_rifleman", 0, r * a.cos(), r * a.sin(), 0.0)
                    .unwrap();
                s.units[m as usize].mounts.clear();
                men.push((m as usize, ring));
            }
            s.step(); // builds the spatial grid the burst looks soldiers up in
            let he = ammo(&s, "3of26") as usize;
            s.explode([0.0, 0.0, 0.0], he);
            for &(m, ring) in &men {
                if !s.units[m].alive {
                    down[ring] += 1;
                }
                assert!(s.units[m].suppression > 0.3 || !s.units[m].alive);
            }
            assert_eq!(s.stats().explosions, 1);
        }
        // 40 men per ring.
        assert!(down[0] >= 30, "4 m: {} of 40 down", down[0]);
        assert!(down[2] <= 18, "24 m: {} of 40 down", down[2]);
        assert!(down[0] > down[1] && down[1] > down[2], "{down:?}");
    }
}

#[cfg(test)]
mod launcher_tests {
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

    #[test]
    fn an_at4_gets_through_a_tanks_side() {
        // A T-90M side-on 150 m away (it doesn't shoot back); a US rifleman with one AT4. The rifle
        // can't hurt it; the AT4 hits, and gets through the hull side (400 CE) but not the turret
        // side (500 CE): aimed at the middle, about half its hits are on the turret.
        let (mut hits, mut pens) = (0, 0);
        for seed in 0..10 {
            let mut s = Sim::new(
                SimConfig::default(),
                Heightfield::flat(501, 501, 2.0, 0.0),
                cat(),
                seed,
            );
            let tank = s.spawn("t_90m", 1, 0.0, 0.0, 0.0).unwrap(); // facing north: its side to the west
            s.units[tank as usize].mounts.clear();
            s.spawn("us_rifleman_at", 0, -150.0, 0.0, -FRAC_PI_2)
                .unwrap();
            for _ in 0..(40.0 / 0.05) as usize {
                s.step();
            }
            hits += (s.stats().hits > 0) as u32;
            pens += (s.stats().penetrations > 0) as u32;
        }
        assert!(hits >= 8, "the AT4 hit in {hits} of 10 tries");
        assert!(pens >= 2, "and got through in {pens} of 10");
    }

    #[test]
    fn rockets_lead_a_crossing_tank() {
        // A T-90M drives north across a grenadier's front at 200 m; the RPG has to aim ahead of it.
        let mut hits = 0;
        for seed in 0..10 {
            let mut s = Sim::new(
                SimConfig::default(),
                Heightfield::flat(801, 801, 2.0, 0.0),
                cat(),
                seed,
            );
            let tank = s.spawn("t_90m", 1, 0.0, 150.0, 0.0).unwrap();
            s.units[tank as usize].mounts.clear();
            s.order(tank, crate::sim::Order::MoveTo { x: 0.0, z: -400.0 });
            let g = s.spawn("ru_grenadier", 0, -200.0, 0.0, -FRAC_PI_2).unwrap();
            // No rifle rounds: only the RPG.
            let rifle = &mut s.units[g as usize].mounts[0];
            rifle.stocks.iter_mut().for_each(|n| *n = 0);
            rifle.in_mag = 0;
            for _ in 0..(35.0 / 0.05) as usize {
                s.step();
            }
            hits += (s.stats().hits > 0) as u32;
        }
        assert!(hits >= 5, "hit the crossing tank in {hits} of 10 tries");
    }
}
