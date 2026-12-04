// SPDX-License-Identifier: AGPL-3.0-or-later
//! Group tactics for advancing groups (two or more members on `Order::Advance`):
//!
//! - **Travelling** (no contact): the group moves as a line abreast toward the enemy, each member at
//!   its own slot (8 m apart on foot, 40 m for vehicles), so it keeps its shape.
//! - **Bounding overwatch** (in contact, enemy beyond assault distance): the group splits in two
//!   halves; one rushes to a line `bound_m` past the group's most forward member while the other lies
//!   prone and covers it, then they swap (alternate bounds: each half passes the other). Rushes are at
//!   a run, kept up under fire unless pinned.
//! - **Assault**: when the nearest enemy is within `assault_m` and its group is pinned down, shaken or
//!   broken, everyone closes in.
//! - Within `assault_m` of an enemy that's still fighting, the group stops and fights it out (if it
//!   can see it or is being shot at; otherwise it keeps closing in until it can).
//!
//! Members write their slot into `Unit::plan_goal` (None = hold where you are this tick); movement
//! picks it up for units on `Order::Advance`.

use super::{Morale, NO_TARGET, Order, Sim};

/// Tuning for group tactics (in `SimConfig::groups`).
#[derive(Clone, Debug)]
pub struct GroupConfig {
    pub spacing_foot: f32,
    pub spacing_vehicle: f32,
    /// How far ahead of the group's line travelling members aim (metres).
    pub lead_m: f32,
    /// How far past the most forward member each bound goes (metres).
    pub bound_m: f32,
    /// Seconds before a bound counts as done even if not everyone got there.
    pub bound_timeout: f32,
    /// Distance at which the group either assaults (enemy weak) or stops and fights.
    pub assault_m: f32,
    /// Seconds after being shot at that a group counts as in contact.
    pub contact_for: f64,
}

impl Default for GroupConfig {
    fn default() -> Self {
        Self {
            spacing_foot: 8.0,
            spacing_vehicle: 40.0,
            lead_m: 40.0,
            bound_m: 40.0,
            bound_timeout: 45.0,
            assault_m: 150.0,
            contact_for: 10.0,
        }
    }
}

/// What an advancing group is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tactic {
    #[default]
    None,
    Travelling,
    Bounding,
    Assault,
    /// Close to an enemy still fighting: stop and fight.
    Engaged,
}

/// What a unit is doing (see `Sim::activity`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activity {
    OutOfAction,
    Holding,
    Firing,
    Moving,
    /// Moving with its group, in formation along a route.
    Marching,
    Advancing,
    /// Bounding: moving to the next line while the others cover.
    Rushing,
    /// Bounding: lying still, covering the others' rush.
    Covering,
    Assaulting,
    Pinned,
    PullingBack,
    /// Broken, running for the rally point.
    Running,
    /// Riding in a carrier.
    Mounted,
    /// Walking to its carrier to get in.
    Boarding,
}

impl Activity {
    pub fn label(self) -> &'static str {
        match self {
            Activity::OutOfAction => "out of action",
            Activity::Holding => "holding",
            Activity::Firing => "firing",
            Activity::Moving => "moving",
            Activity::Marching => "moving in formation",
            Activity::Advancing => "advancing in line",
            Activity::Rushing => "bounding forward",
            Activity::Covering => "covering the bound",
            Activity::Assaulting => "assaulting",
            Activity::Pinned => "pinned down",
            Activity::PullingBack => "pulling back",
            Activity::Running => "running (broken)",
            Activity::Mounted => "mounted",
            Activity::Boarding => "getting in",
        }
    }
}

/// A group's advance in progress.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Advance {
    pub tactic: Tactic,
    /// Which half is bounding (0 or 1).
    pub moving_half: u8,
    /// Centre of the line the bounding half is going to (map x, z), fixed when the bound starts.
    pub line: [f32; 2],
    /// Direction of the approach when the bound started (x, z unit vector).
    pub dir: [f32; 2],
    pub bound_started: f64,
}

impl Sim {
    /// Once per tick: plans the advance of every advancing group and gives members their slots.
    pub(super) fn update_groups(&mut self) {
        let cfg = self.cfg.groups.clone();
        for g in 0..self.groups.len() {
            let members: Vec<usize> = self.groups[g]
                .members
                .iter()
                .map(|m| *m as usize)
                .filter(|m| {
                    let u = &self.units[*m];
                    u.alive && u.order == Order::Advance && u.aboard.is_none()
                })
                .collect();
            let group = &self.groups[g];
            if members.len() < 2 || group.state == Morale::Broken || group.withdrawn {
                for &m in &members {
                    self.units[m].plan_goal = None;
                    self.units[m].in_plan = false;
                }
                self.groups[g].advance.tactic = Tactic::None;
                continue;
            }
            let n = members.len() as f32;
            let centre = members.iter().fold([0.0f32; 2], |c, m| {
                [
                    c[0] + self.units[*m].pos[0] / n,
                    c[1] + self.units[*m].pos[2] / n,
                ]
            });
            let team = group.team;
            let Some(enemy) = self.nearest_enemy_unit(centre, team) else {
                // No enemy left: stay put.
                for &m in &members {
                    self.units[m].plan_goal = None;
                    self.units[m].in_plan = true;
                }
                self.groups[g].advance.tactic = Tactic::None;
                continue;
            };
            let e = self.units[enemy].pos;
            let (dx, dz) = (e[0] - centre[0], e[2] - centre[1]);
            let dist = (dx * dx + dz * dz).sqrt().max(1.0);
            let fwd = [dx / dist, dz / dist];
            let right = [-fwd[1], fwd[0]];
            let under_fire = (self.time
                - self.groups[g]
                    .fired_on_by
                    .iter()
                    .map(|f| f.1)
                    .fold(f64::NEG_INFINITY, f64::max))
                < cfg.contact_for;
            let engaging = members
                .iter()
                .any(|m| self.units[*m].mounts.iter().any(|s| s.target != NO_TARGET));
            let contact = under_fire || engaging;
            let enemy_weak = self
                .groups
                .get(self.units[enemy].group as usize)
                .is_some_and(|eg| {
                    eg.state != Morale::Steady || {
                        let alive: Vec<_> = eg
                            .members
                            .iter()
                            .filter(|m| self.units[**m as usize].alive)
                            .collect();
                        !alive.is_empty()
                            && alive
                                .iter()
                                .map(|m| self.units[**m as usize].suppression.min(1.0))
                                .sum::<f32>()
                                / alive.len() as f32
                                > 0.5
                    }
                });
            let vehicle = self.types[self.units[members[0]].ty].vehicle;
            let spacing = if vehicle {
                cfg.spacing_vehicle
            } else {
                cfg.spacing_foot
            };
            // Close in: assault a weakened enemy, stop and fight one still fighting, and keep closing on
            // one nobody can see yet (behind a crest, in a wood).
            let tactic = if dist < cfg.assault_m {
                if enemy_weak {
                    Tactic::Assault
                } else if contact {
                    Tactic::Engaged
                } else {
                    Tactic::Travelling
                }
            } else if contact {
                Tactic::Bounding
            } else {
                Tactic::Travelling
            };
            let now = self.time;
            // The next bound's line: `bound_m` past the most forward member.
            let lead = members
                .iter()
                .map(|m| {
                    let p = self.units[*m].pos;
                    (p[0] - centre[0]) * fwd[0] + (p[2] - centre[1]) * fwd[1]
                })
                .fold(0.0f32, f32::max);
            let next_line = [
                centre[0] + fwd[0] * (lead + cfg.bound_m),
                centre[1] + fwd[1] * (lead + cfg.bound_m),
            ];
            let adv = &mut self.groups[g].advance;
            if tactic == Tactic::Bounding && adv.tactic != Tactic::Bounding {
                adv.moving_half = 0;
                adv.line = next_line;
                adv.dir = fwd;
                adv.bound_started = now;
            }
            adv.tactic = tactic;
            let adv = *adv;
            let side = [-adv.dir[1], adv.dir[0]];
            // Slots across the line, in member order.
            let mut arrived = (0u32, 0u32);
            for (k, &m) in members.iter().enumerate() {
                let lateral = (k as f32 - (n - 1.0) / 2.0) * spacing;
                let base = [
                    centre[0] + right[0] * lateral,
                    centre[1] + right[1] * lateral,
                ];
                let (goal, moves) = match tactic {
                    Tactic::Travelling => (
                        Some([base[0] + fwd[0] * cfg.lead_m, base[1] + fwd[1] * cfg.lead_m]),
                        true,
                    ),
                    Tactic::Assault => (
                        Some([
                            e[0] + right[0] * lateral * 0.3,
                            e[2] + right[1] * lateral * 0.3,
                        ]),
                        true,
                    ),
                    Tactic::Engaged => (None, false),
                    Tactic::Bounding => {
                        let mine = (k % 2) as u8 == adv.moving_half;
                        let goal = [
                            adv.line[0] + side[0] * lateral,
                            adv.line[1] + side[1] * lateral,
                        ];
                        if mine {
                            let u = &self.units[m];
                            let d = ((u.pos[0] - goal[0]).powi(2) + (u.pos[2] - goal[1]).powi(2))
                                .sqrt();
                            arrived.1 += 1;
                            if d < 6.0 {
                                arrived.0 += 1;
                            }
                        }
                        (Some(goal), mine)
                    }
                    Tactic::None => (None, false),
                };
                let u = &mut self.units[m];
                u.in_plan = true;
                u.plan_goal = if moves { goal } else { None };
            }
            if tactic == Tactic::Bounding {
                let done = arrived.1 > 0 && arrived.0 * 10 >= arrived.1 * 7;
                if done || (now - adv.bound_started) as f32 > cfg.bound_timeout {
                    // Swap: the other half bounds past the line just reached.
                    let adv = &mut self.groups[g].advance;
                    adv.moving_half ^= 1;
                    adv.line = next_line;
                    adv.dir = fwd;
                    adv.bound_started = now;
                    self.stats.bounds += 1;
                }
            }
        }
    }

    /// What unit `i` is doing, in a word or two, for the interface.
    pub fn activity(&self, i: usize) -> Activity {
        let Some(u) = self.units.get(i) else {
            return Activity::OutOfAction;
        };
        if !u.alive {
            return Activity::OutOfAction;
        }
        let group = self.groups.get(u.group as usize);
        let soldier = !self.types[u.ty].vehicle;
        if u.aboard.is_some() {
            return Activity::Mounted;
        }
        if group.is_some_and(|g| g.state == Morale::Broken) {
            return Activity::Running;
        }
        if group.is_some_and(|g| g.withdrawn) {
            return Activity::PullingBack;
        }
        if soldier && u.suppression >= self.cfg.infantry.pinned {
            return Activity::Pinned;
        }
        let engaged = u.mounts.iter().any(|m| m.target != NO_TARGET);
        match u.order {
            Order::Hold => {
                if engaged {
                    Activity::Firing
                } else {
                    Activity::Holding
                }
            }
            Order::MoveTo { .. } => Activity::Moving,
            Order::FollowGroup => Activity::Marching,
            Order::Board { .. } => Activity::Boarding,
            Order::Advance => match group.filter(|_| u.in_plan).map(|g| g.advance.tactic) {
                Some(Tactic::Travelling) => Activity::Advancing,
                Some(Tactic::Bounding) if u.plan_goal.is_some() => Activity::Rushing,
                Some(Tactic::Bounding) => Activity::Covering,
                Some(Tactic::Assault) => Activity::Assaulting,
                Some(Tactic::Engaged) => Activity::Firing,
                _ if engaged => Activity::Firing,
                Some(Tactic::None) => Activity::Holding,
                _ => Activity::Advancing,
            },
        }
    }

    fn nearest_enemy_unit(&self, at: [f32; 2], team: u8) -> Option<usize> {
        self.units
            .iter()
            .enumerate()
            .filter(|(_, u)| u.alive && u.team != team)
            .min_by(|a, b| {
                let da = (a.1.pos[0] - at[0]).powi(2) + (a.1.pos[2] - at[1]).powi(2);
                let db = (b.1.pos[0] - at[0]).powi(2) + (b.1.pos[2] - at[1]).powi(2);
                da.total_cmp(&db)
            })
            .map(|(i, _)| i)
    }
}

#[cfg(test)]
mod tests {
    use crate::catalogue::Catalogue;
    use crate::sim::{Activity, Order, RoeSettings};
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
    fn an_advancing_platoon_keeps_its_line() {
        let mut s = Sim::new(
            SimConfig::default(),
            Heightfield::flat(1501, 1501, 2.0, 0.0),
            cat(),
            1,
        );
        let ids = s
            .spawn_orbat("us_rifle_platoon", 0, -600.0, 0.0, -FRAC_PI_2)
            .unwrap();
        // A far, silent enemy to advance on.
        let e = s.spawn("ru_rifleman", 1, 1400.0, 0.0, FRAC_PI_2).unwrap();
        s.units[e as usize].mounts.clear();
        for &i in &ids {
            s.order(i, Order::Advance);
        }
        for _ in 0..(60.0 / 0.05) as usize {
            s.step();
        }
        let zs: Vec<f32> = ids.iter().map(|i| s.units()[*i as usize].pos[2]).collect();
        let spread = zs.iter().cloned().fold(f32::MIN, f32::max)
            - zs.iter().cloned().fold(f32::MAX, f32::min);
        assert!(
            spread > 200.0,
            "still a line across the front: {spread:.0} m"
        );
        let xs: Vec<f32> = ids.iter().map(|i| s.units()[*i as usize].pos[0]).collect();
        let depth = xs.iter().cloned().fold(f32::MIN, f32::max)
            - xs.iter().cloned().fold(f32::MAX, f32::min);
        assert!(
            depth < 30.0,
            "and abreast, not strung out: {depth:.0} m deep"
        );
        assert!(xs.iter().all(|x| *x > -560.0), "it moved toward the enemy");
    }

    #[test]
    fn keeps_closing_on_an_enemy_it_cannot_see() {
        // A ridge 8 m high halfway to a red rifleman 120 m away: inside assault distance, but nobody
        // can see anybody, so the tanks keep going instead of stopping to fight.
        let terrain = Heightfield::from_fn(1001, 1001, 2.0, |x, _| {
            (8.0 - (x - 60.0).abs() * 0.5).max(0.0)
        });
        let mut s = Sim::new(SimConfig::default(), terrain, cat(), 4);
        let tanks = s
            .spawn_orbat("us_tank_section", 0, 0.0, 0.0, -FRAC_PI_2)
            .unwrap();
        let red = s.spawn("ru_rifleman", 1, 120.0, 0.0, FRAC_PI_2).unwrap();
        s.set_team_roe(
            1,
            RoeSettings {
                fire: Some(crate::sim::Fire::Hold),
                ..Default::default()
            },
        );
        let start: Vec<f32> = tanks
            .iter()
            .map(|t| s.units()[*t as usize].pos[0])
            .collect();
        for &t in &tanks {
            s.order(t, Order::Advance);
        }
        for _ in 0..(15.0 / 0.05) as usize {
            s.step();
        }
        let g = s.units()[tanks[0] as usize].group as usize;
        for (k, t) in tanks.iter().enumerate() {
            let x = s.units()[*t as usize].pos[0];
            assert!(
                x > start[k] + 15.0 || s.stats().shots > 0,
                "tank {k} moved from {:.0} to {x:.0} ({:?}) without a shot",
                start[k],
                s.groups()[g].advance.tactic
            );
        }
        let _ = red;
    }

    #[test]
    fn under_fire_half_moves_while_half_covers() {
        let mut s = Sim::new(
            SimConfig::default(),
            Heightfield::flat(1501, 1501, 2.0, 0.0),
            cat(),
            2,
        );
        let ids = s
            .spawn_orbat("us_rifle_platoon", 0, -500.0, 0.0, -FRAC_PI_2)
            .unwrap();
        // A Russian squad at 700 m that only shoots back: contact from the first exchange.
        let red = s
            .spawn_orbat("ru_motor_rifle_platoon", 1, 200.0, 0.0, FRAC_PI_2)
            .unwrap();
        for &i in &ids {
            s.order(i, Order::Advance);
        }
        s.set_team_roe(
            1,
            RoeSettings {
                fire: Some(crate::sim::Fire::ReturnFire),
                ..Default::default()
            },
        );
        let (mut mixed, mut samples) = (0, 0);
        for k in 0..(240.0 / 0.05) as usize {
            s.step();
            if k % 20 == 0 && s.stats().bounds > 0 {
                let alive: Vec<_> = ids
                    .iter()
                    .filter(|i| s.units()[**i as usize].alive)
                    .collect();
                let moving = alive
                    .iter()
                    .filter(|i| s.units()[***i as usize].moving)
                    .count();
                samples += 1;
                if moving > 0 && moving < alive.len() {
                    mixed += 1;
                }
            }
        }
        let _ = red;
        assert!(s.stats().bounds >= 2, "{:?}", s.stats());
        let doing: Vec<_> = ids.iter().map(|i| s.activity(*i as usize)).collect();
        assert!(
            doing.iter().any(|a| matches!(
                a,
                Activity::Rushing | Activity::Covering | Activity::Firing | Activity::Assaulting
            )),
            "{doing:?}"
        );
        assert!(
            mixed * 2 >= samples,
            "some move while others hold in most samples: {mixed} of {samples}"
        );
    }
}
