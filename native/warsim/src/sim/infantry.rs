// SPDX-License-Identifier: AGPL-3.0-or-later
//! Infantry behaviour: stances, wounds, suppression, group morale and cover.
//!
//! - **Stances**: standing, crouching (moving under fire) and prone (fighting or pinned), each with
//!   its own eye height, target point and hit radius.
//! - **Wounds**: a hit is a light wound (still fighting, slower, less accurate), incapacitating, or
//!   fatal, from the round's damage roll. Out of action (incapacitated or killed) is `alive = false`.
//! - **Suppression**: enemy rounds passing close (radius and strength grow with calibre) build it up;
//!   it wears off over seconds. Suppressed soldiers go prone, won't advance, aim worse and fire less;
//!   pinned ones don't fire at all.
//! - **Morale** belongs to the group (an ORBAT spawned together): casualties and sustained suppression
//!   lower it, quiet raises it, but never above what the group's remaining strength allows (below half
//!   strength the ceiling falls). Shaken groups hold; broken groups run to a rally point away from the
//!   enemy and come back to the fight once they recover, if enough of them are left.
//! - **Cover**: soldiers in a fight look around every few seconds for a spot nearby where the ground
//!   hides their body from the enemy they face but lets them see it, and crawl there.

use super::{NO_TARGET, Order, Sim};

/// How a soldier holds himself. Vehicles are always `Stand`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stance {
    #[default]
    Stand,
    Crouch,
    Prone,
}

/// A soldier's condition. `Incapacitated` and `Killed` are out of action (`alive = false`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wound {
    #[default]
    None,
    Light,
    Incapacitated,
    Killed,
}

/// A group's state of mind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Morale {
    #[default]
    Steady,
    /// Holds its ground but won't advance.
    Shaken,
    /// Runs for its rally point and doesn't fight until it recovers.
    Broken,
}

/// Units that were spawned together (an ORBAT, or a single unit) and share morale.
#[derive(Clone, Debug)]
pub struct Group {
    pub team: u8,
    pub members: Vec<u32>,
    /// 0-1.
    pub morale: f32,
    pub state: Morale,
    /// Where a broken group runs to (map x, z).
    pub rally: [f32; 2],
    pub start_strength: u32,
    /// Members out of action so far.
    pub casualties: u32,
    /// Game time of the last casualty.
    pub last_casualty: f64,
    /// Its rules of engagement (over its side's).
    pub roe: super::RoeSettings,
    /// Enemy groups that have shot at it, and when last.
    pub fired_on_by: Vec<(u32, f64)>,
    /// Pulled back at its rules' casualty limit.
    pub withdrawn: bool,
    /// Its advance (formation, bounding overwatch, assault).
    pub advance: super::Advance,
    /// Its order queue (from the scenario or the editor).
    pub script: super::Script,
    /// A name scripts can refer to (a scenario force's `name`; empty if none).
    pub name: String,
    /// Follows its script exactly: no stopping when pinned, no cover, no breaking or pulling back.
    pub strict: bool,
    /// What it does when its script runs out.
    pub after_orders: super::AfterOrders,
}

/// Eye height, aim point height and hit radius by stance (metres).
pub(super) struct Profile {
    pub eye: f32,
    pub centre: f32,
    pub radius: f32,
}

pub(super) const CROUCH: Profile = Profile {
    eye: 1.05,
    centre: 0.6,
    radius: 0.38,
};
/// A soldier on a trench's fire step, measured from the top of the parapet: his eyes just over it,
/// only his head and shoulders showing.
pub(super) const FIRE_STEP: Profile = Profile {
    eye: 0.25,
    centre: 0.1,
    radius: 0.25,
};
pub(super) const PRONE: Profile = Profile {
    eye: 0.45,
    centre: 0.25,
    radius: 0.3,
};

/// Tuning for the infantry model (in `SimConfig::infantry`).
#[derive(Clone, Debug)]
pub struct InfantryConfig {
    /// Suppression lost per second.
    pub suppression_decay: f32,
    /// At or above this, a soldier stays down and won't advance.
    pub suppressed: f32,
    /// At or above this, a soldier is pinned: no firing, no moving except to run.
    pub pinned: f32,
    /// Morale lost per casualty is `casualty_shock + casualty_share / start_strength`.
    pub casualty_shock: f32,
    pub casualty_share: f32,
    /// Morale lost per second at full average suppression of the group.
    pub suppression_drain: f32,
    /// Morale regained per second when the group is quiet.
    pub recovery: f32,
    /// Seconds without casualties (and little suppression) before morale recovers.
    pub quiet_after: f32,
    /// A group with less than this share of its strength still in action can't hold its morale above
    /// its share over this one (a group at a fifth of its strength, 0.4 of the most): what's left of a
    /// shattered group is shaken at best, and a remnant breaks for good.
    pub full_morale_share: f32,
    /// Morale at or below which a group is shaken / broken, and at or above which a broken one rallies.
    pub shaken_below: f32,
    pub broken_below: f32,
    pub rally_above: f32,
    /// How far a broken group runs (metres).
    pub rally_distance: f32,
    /// Speed factors: crouching, light wound, running away.
    pub crouch_speed: f32,
    pub wounded_speed: f32,
    pub run_speed: f32,
    /// Seconds between a fighting soldier's looks for better cover, and how far he looks.
    pub cover_interval: f32,
    pub cover_radius: f32,
}

impl Default for InfantryConfig {
    fn default() -> Self {
        Self {
            suppression_decay: 0.1,
            suppressed: 0.25,
            pinned: 0.75,
            casualty_shock: 0.03,
            casualty_share: 0.6,
            suppression_drain: 0.005,
            recovery: 0.01,
            quiet_after: 20.0,
            full_morale_share: 0.5,
            shaken_below: 0.5,
            broken_below: 0.25,
            rally_above: 0.45,
            rally_distance: 350.0,
            crouch_speed: 0.6,
            wounded_speed: 0.5,
            run_speed: 1.8,
            cover_interval: 8.0,
            cover_radius: 12.0,
        }
    }
}

/// Suppression a near miss adds at the passing round's closest approach, and the radius it counts
/// in: both grow with calibre (5.56 mm: 0.22 within 3 m; 7.62 mm: 0.3 within 3.8 m; 120 mm: 0.8
/// within 12 m), fading linearly to the edge.
pub(super) fn near_miss(calibre_mm: f32, distance: f32) -> f32 {
    let radius = (calibre_mm * 0.5).clamp(3.0, 12.0);
    if distance >= radius {
        return 0.0;
    }
    (calibre_mm * 0.04).min(0.8) * (1.0 - distance / radius)
}

impl Sim {
    /// Groups, in creation order.
    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    /// Units of `team` that are in action and not running (broken).
    pub fn fighting_count(&self, team: u8) -> usize {
        self.units
            .iter()
            .filter(|u| u.alive && u.team == team && !self.broken(u.group))
            .count()
    }

    pub(super) fn broken(&self, group: u32) -> bool {
        self.groups
            .get(group as usize)
            .is_some_and(|g| g.state == Morale::Broken)
    }

    pub(super) fn new_group(&mut self, team: u8, at: [f32; 2]) -> u32 {
        self.groups.push(Group {
            team,
            members: Vec::new(),
            morale: 1.0,
            state: Morale::Steady,
            rally: at,
            start_strength: 0,
            casualties: 0,
            last_casualty: f64::NEG_INFINITY,
            roe: super::RoeSettings::default(),
            fired_on_by: Vec::new(),
            withdrawn: false,
            advance: super::Advance::default(),
            script: super::Script::default(),
            name: String::new(),
            strict: false,
            after_orders: super::AfterOrders::Hold,
        });
        (self.groups.len() - 1) as u32
    }

    /// A unit went out of action: its group takes the blow.
    pub(super) fn casualty(&mut self, u: usize) {
        let g = self.units[u].group as usize;
        let cfg = &self.cfg.infantry;
        if let Some(group) = self.groups.get_mut(g) {
            group.casualties += 1;
            group.last_casualty = self.time;
            group.morale -=
                cfg.casualty_shock + cfg.casualty_share / group.start_strength.max(1) as f32;
            group.morale = group.morale.max(0.0);
        }
    }

    /// Applies a hit on a soldier: rolls the wound from the round's damage.
    pub(super) fn wound(&mut self, u: usize, damage: f32) {
        let severity = damage * self.rng.range(0.5, 2.0);
        let unit = &mut self.units[u];
        let next = match unit.wound {
            Wound::None if severity < 60.0 => Wound::Light,
            _ if severity >= 130.0 => Wound::Killed,
            Wound::Light if severity < 30.0 => Wound::Light,
            _ => Wound::Incapacitated,
        };
        unit.wound = next;
        unit.suppression = unit.suppression.max(0.6); // being hit puts anyone down for a moment
        if matches!(next, Wound::Incapacitated | Wound::Killed) && unit.alive {
            unit.alive = false;
            unit.moving = false;
            unit.stance = Stance::Prone;
            self.stats.kills += 1;
            if next == Wound::Killed {
                self.stats.killed += 1;
            }
            self.events.push(super::Event::Killed {
                unit: u as u32,
                how: 0,
            });
            self.casualty(u);
        } else {
            self.stats.wounded += 1;
        }
    }

    /// Once per tick: suppression wears off, group morale moves, broken groups pick rally points,
    /// and fighting soldiers look for cover.
    pub(super) fn update_infantry(&mut self) {
        let dt = self.cfg.tick;
        let cfg = self.cfg.infantry.clone();
        for u in self.units.iter_mut() {
            u.suppression = (u.suppression - cfg.suppression_decay * dt).max(0.0);
        }
        for g in 0..self.groups.len() {
            let (mut sum, mut n) = (0.0f32, 0u32);
            for &m in &self.groups[g].members {
                let u = &self.units[m as usize];
                if u.alive {
                    sum += u.suppression.min(1.0);
                    n += 1;
                }
            }
            if n == 0 {
                continue;
            }
            let mean = sum / n as f32;
            let quiet =
                (self.time - self.groups[g].last_casualty) as f32 > cfg.quiet_after && mean < 0.1;
            let group = &mut self.groups[g];
            group.morale -= cfg.suppression_drain * mean * dt;
            if quiet {
                group.morale += cfg.recovery * dt;
            }
            let share = n as f32 / group.start_strength.max(n) as f32;
            let ceiling = (share / cfg.full_morale_share).min(1.0);
            group.morale = group.morale.clamp(0.0, ceiling);
            let was = group.state;
            group.state = match was {
                Morale::Broken if group.morale >= cfg.rally_above => Morale::Shaken,
                Morale::Broken => Morale::Broken,
                _ if group.strict => Morale::Steady, // scripted to the end
                _ if group.morale < cfg.broken_below => Morale::Broken,
                _ if group.morale < cfg.shaken_below => Morale::Shaken,
                _ => Morale::Steady,
            };
            let now = group.state;
            if now == Morale::Broken && was != Morale::Broken {
                let rally = self.rally_point(g);
                let group = &mut self.groups[g];
                group.rally = rally;
                for &m in &group.members.clone() {
                    let u = &mut self.units[m as usize];
                    u.cover_goal = None;
                    for st in u.mounts.iter_mut() {
                        st.target = NO_TARGET;
                    }
                }
            }
            if was == Morale::Broken && self.groups[g].state != Morale::Broken {
                // Rallied: hold where they are.
                for &m in &self.groups[g].members.clone() {
                    let u = &mut self.units[m as usize];
                    if u.alive {
                        u.order = Order::Hold;
                    }
                }
            }
        }
        self.check_retreats();
        self.look_for_cover(&cfg);
    }

    /// A point `rally_distance` behind group `g`: away from the enemy nearest its centre.
    pub(super) fn rally_point(&self, g: usize) -> [f32; 2] {
        let (mut n, mut centre) = (0u32, [0.0f32; 2]);
        for &m in &self.groups[g].members {
            let u = &self.units[m as usize];
            if u.alive {
                centre[0] += u.pos[0];
                centre[1] += u.pos[2];
                n += 1;
            }
        }
        if n > 0 {
            centre = [centre[0] / n as f32, centre[1] / n as f32];
        }
        let team = self.groups[g].team;
        let away = self
            .nearest_enemy_to(centre, team)
            .map_or([-1.0, 0.0], |e| {
                let (dx, dz) = (centre[0] - e[0], centre[1] - e[1]);
                let l = (dx * dx + dz * dz).sqrt().max(1e-3);
                [dx / l, dz / l]
            });
        let d = self.cfg.infantry.rally_distance;
        let t = &self.terrain;
        [
            (centre[0] + away[0] * d).clamp(t.min_x() + 5.0, t.max_x() - 5.0),
            (centre[1] + away[1] * d).clamp(t.min_z() + 5.0, t.max_z() - 5.0),
        ]
    }

    fn nearest_enemy_to(&self, at: [f32; 2], team: u8) -> Option<[f32; 2]> {
        self.units
            .iter()
            .filter(|u| u.alive && u.team != team)
            .map(|u| [u.pos[0], u.pos[2]])
            .min_by(|a, b| {
                let da = (a[0] - at[0]).powi(2) + (a[1] - at[1]).powi(2);
                let db = (b[0] - at[0]).powi(2) + (b[1] - at[1]).powi(2);
                da.total_cmp(&db)
            })
    }

    /// Soldiers who are fighting and not moving check, every `cover_interval`, whether a spot within
    /// `cover_radius` hides them from the enemy they face better than where they lie, and crawl there.
    /// Soldiers holding near a trench get into it; in one, they stay.
    fn look_for_cover(&mut self, cfg: &super::InfantryConfig) {
        let dt = self.cfg.tick;
        for i in 0..self.units.len() {
            let u = &self.units[i];
            if !u.alive
                || self.types[u.ty].vehicle
                || u.cover_goal.is_some()
                || self.broken(u.group)
                || self.groups.get(u.group as usize).is_some_and(|g| g.strict)
                || self.parapet(i).is_some()
            {
                continue; // (in a trench: there's no better cover about)
            }
            let threat = u.mounts.iter().map(|m| m.target).find(|t| *t != NO_TARGET);
            if matches!(u.order, Order::Hold) && !u.moving {
                // Holding next to a trench: man it.
                if let Some(p) = self.trench_spot([u.pos[0], u.pos[2]]) {
                    self.units[i].cover_goal = Some(p);
                    self.stats.cover_moves += 1;
                    continue;
                }
            }
            let u = &mut self.units[i];
            u.cover_in -= dt;
            let Some(threat) = threat else { continue };
            if u.cover_in > 0.0 || u.moving {
                continue;
            }
            u.cover_in = cfg.cover_interval;
            let here = [u.pos[0], u.pos[2]];
            let their_eye = self.eye(threat as usize);
            let their_centre = self.centre(threat as usize);
            let score = |sim: &Sim, p: [f32; 2]| -> f32 {
                let d = ((p[0] - here[0]).powi(2) + (p[1] - here[1]).powi(2)).sqrt();
                if sim.works_base.is_some()
                    && sim.terrain.going_at(p[0], p[1]) == super::works::GOING_TRENCH
                {
                    return 3.5 - d / 15.0; // hidden and seeing, from a trench's fire step
                }
                let y = sim.terrain.height_at(p[0], p[1]);
                let body = [p[0], y + super::infantry::PRONE.centre, p[1]];
                let eye = [p[0], y + super::infantry::PRONE.eye, p[1]];
                // Hidden by the ground or a wall, or partly by trees (woods thin the view).
                let hidden = 1.0 - sim.terrain.see_through(their_eye, body);
                let sees = sim.terrain.see_through(eye, their_centre) > 0.3;
                2.0 * hidden + 1.5 * sees as u8 as f32 - d / 15.0
            };
            let current = score(self, here);
            let mut best = (current + 0.5, None);
            for ring in [
                cfg.cover_radius / 3.0,
                cfg.cover_radius * 2.0 / 3.0,
                cfg.cover_radius,
            ] {
                for k in 0..8 {
                    let a = k as f32 * std::f32::consts::FRAC_PI_4;
                    let p = [here[0] + ring * a.cos(), here[1] + ring * a.sin()];
                    if !self.terrain.contains(p[0], p[1])
                        || self
                            .nav
                            .as_ref()
                            .is_some_and(|n| n.factor_at(p, crate::nav::Profile::FOOT) <= 0.0)
                    {
                        continue; // off the map, or in a building or water
                    }
                    self.stats.los_checks += 2;
                    let s = score(self, p);
                    if s > best.0 {
                        best = (s, Some(p));
                    }
                }
            }
            if let Some(p) = best.1 {
                self.units[i].cover_goal = Some(p);
                self.stats.cover_moves += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Catalogue, Heightfield, SimConfig};
    use std::f32::consts::FRAC_PI_2;
    use std::path::Path;

    fn cat() -> Catalogue {
        Catalogue::load_dir(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game/data/catalogue"),
        )
        .unwrap()
    }

    #[test]
    fn near_misses_scale_with_calibre() {
        assert_eq!(near_miss(5.56, 3.0), 0.0);
        assert!(near_miss(5.56, 0.5) > near_miss(5.56, 2.0));
        assert!(near_miss(7.62, 1.0) > near_miss(5.56, 1.0));
        assert!(near_miss(120.0, 8.0) > 0.0);
        assert!(near_miss(120.0, 0.0) <= 0.8);
    }

    #[test]
    fn machine_gun_fire_pins_a_soldier() {
        // Two machine gunners fire on a soldier 300 m away who doesn't shoot back; most rounds pass
        // close rather than hit.
        let mut s = Sim::new(
            SimConfig::default(),
            Heightfield::flat(501, 501, 2.0, 0.0),
            cat(),
            3,
        );
        for z in [0.0, 6.0] {
            s.spawn("us_machine_gunner", 0, -150.0, z, -FRAC_PI_2)
                .unwrap();
        }
        let target = s.spawn("ru_rifleman", 1, 150.0, 0.0, FRAC_PI_2).unwrap() as usize;
        s.units[target].mounts.clear(); // he doesn't shoot back
        let mut peak = 0.0f32;
        let mut pinned_ticks = 0;
        for _ in 0..600 {
            s.step();
            if !s.units[target].alive {
                break;
            }
            peak = peak.max(s.units[target].suppression);
            if s.units[target].suppression >= s.cfg.infantry.pinned {
                pinned_ticks += 1;
                assert_eq!(
                    s.units[target].stance,
                    Stance::Prone,
                    "pinned soldiers lie down"
                );
            }
        }
        assert!(peak >= 0.75, "suppression peaked at {peak}");
        assert!(pinned_ticks > 0);
    }

    #[test]
    fn wounds_escalate() {
        let mut s = Sim::new(
            SimConfig::default(),
            Heightfield::flat(101, 101, 2.0, 0.0),
            cat(),
            1,
        );
        let u = s.spawn("us_rifleman", 0, 0.0, 0.0, 0.0).unwrap() as usize;
        s.wound(u, 10.0); // a graze: light at most
        assert_eq!(s.units[u].wound, Wound::Light);
        assert!(s.units[u].alive);
        s.wound(u, 200.0); // a second, heavy hit
        assert!(!s.units[u].alive);
        assert!(matches!(
            s.units[u].wound,
            Wound::Incapacitated | Wound::Killed
        ));
        assert_eq!(s.stats().kills, 1);
    }

    #[test]
    fn heavy_losses_break_a_group_and_it_runs() {
        let mut s = Sim::new(
            SimConfig::default(),
            Heightfield::flat(801, 801, 2.0, 0.0),
            cat(),
            2,
        );
        let ids = s
            .spawn_orbat("ru_motor_rifle_platoon", 1, 0.0, 0.0, FRAC_PI_2)
            .unwrap();
        s.spawn("us_rifleman", 0, -600.0, 0.0, -FRAC_PI_2).unwrap(); // an enemy to run from
        let g = s.units[ids[0] as usize].group as usize;
        for &i in ids.iter().take(16) {
            s.wound(i as usize, 500.0);
        }
        s.step();
        assert_eq!(
            s.groups()[g].state,
            Morale::Broken,
            "morale {}",
            s.groups()[g].morale
        );
        assert_eq!(
            s.fighting_count(1),
            0,
            "broken units don't count as fighting"
        );
        let before = s.units[ids[20] as usize].pos[0];
        for _ in 0..200 {
            s.step();
        }
        let after = s.units[ids[20] as usize].pos[0];
        assert!(
            after > before + 20.0,
            "runs away from the enemy (east): {before} -> {after}"
        );
    }

    #[test]
    fn soldiers_crawl_into_cover() {
        // The enemy stands on a 15 m plateau 200 m west, looking down. A 0.7 m bank 9 m west of a
        // soldier hides a prone body just behind it but still lets him look over; where he lies
        // now, he's in plain view.
        let terrain = Heightfield::from_fn(801, 801, 1.0, |x, _| {
            if x <= -200.0 {
                15.0
            } else if (x + 6.0).abs() < 1.5 {
                0.7
            } else {
                0.0
            }
        });
        // Nobody goes to ground under fire here, so the enemy keeps standing where he is.
        let mut cfg = SimConfig::default();
        cfg.infantry.suppressed = 10.0;
        cfg.infantry.pinned = 10.0;
        let mut s = Sim::new(cfg, terrain, cat(), 4);
        let me = s.spawn("us_rifleman", 0, 3.0, 0.0, FRAC_PI_2).unwrap() as usize;
        let enemy = s.spawn("ru_rifleman", 1, -203.0, 0.0, -FRAC_PI_2).unwrap() as usize;
        s.units[enemy].mounts.clear();
        for _ in 0..400 {
            s.step();
        }
        assert!(s.stats().cover_moves > 0, "{:?}", s.stats());
        let x = s.units[me].pos[0];
        assert!(
            (-2.0..1.0).contains(&x),
            "crawled in behind the bank: x = {x}"
        );
        assert!(
            !s.terrain.line_of_sight(s.eye(enemy), s.centre(me)),
            "now hidden from the enemy"
        );
    }
}
