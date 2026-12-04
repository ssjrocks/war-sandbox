// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rules of engagement, set per side and overridable per group and per unit (each field on its own:
//! a unit can tighten the range and keep its group's firing mode).
//!
//! - `free`: engage any enemy spotted.
//! - `tight`: engage only enemies identified as hostile: close enough to make out (half the observer's
//!   sensor reach; vehicles three times further), or caught shooting at us.
//! - `return_fire`: engage only groups that have shot at this group in the last minute.
//! - `hold`: don't fire.
//!
//! `max_range_m` caps engagement range (an ambush holds fire until the enemy is close), except against a
//! group that is shooting at us: self-defence is always allowed, except under `hold`.
//! `retreat_at` is the share of casualties at which a group pulls back in good order to a rally point
//! away from the enemy, still returning fire (unlike a rout).

use super::Sim;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Fire {
    #[default]
    Free,
    Tight,
    ReturnFire,
    Hold,
}

/// Rules of engagement in force for a unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Roe {
    pub fire: Fire,
    pub max_range_m: f32,
    pub retreat_at: f32,
}

impl Default for Roe {
    fn default() -> Self {
        Self {
            fire: Fire::Free,
            max_range_m: f32::INFINITY,
            retreat_at: 1.0,
        }
    }
}

/// Rules set at one level (side, group, unit); unset fields come from the level above.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RoeSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fire: Option<Fire>,
    /// Engage nothing further than this (metres).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_range_m: Option<f32>,
    /// Pull back when this share of the group is out of action (0-1; 1 = never).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retreat_at: Option<f32>,
}

impl RoeSettings {
    /// These settings over `base`.
    pub fn over(&self, base: Roe) -> Roe {
        Roe {
            fire: self.fire.unwrap_or(base.fire),
            max_range_m: self.max_range_m.unwrap_or(base.max_range_m),
            retreat_at: self.retreat_at.unwrap_or(base.retreat_at),
        }
    }
}

/// Seconds a group remembers being shot at by another (for return fire and identification).
const REMEMBER_FIRED_ON: f64 = 60.0;

impl Sim {
    /// Sets a side's rules (the defaults for all its groups and units).
    pub fn set_team_roe(&mut self, team: u8, settings: RoeSettings) {
        let t = team.min(1) as usize;
        self.team_roe[t] = settings.over(Roe::default());
    }

    /// A side's rules (the defaults for its groups and units).
    pub fn team_roe(&self, team: u8) -> Roe {
        self.team_roe[team.min(1) as usize]
    }

    pub fn set_group_roe(&mut self, group: u32, settings: RoeSettings) {
        if let Some(g) = self.groups.get_mut(group as usize) {
            g.roe = settings;
        }
    }

    pub fn set_unit_roe(&mut self, unit: u32, settings: RoeSettings) {
        if let Some(u) = self.units.get_mut(unit as usize) {
            u.roe = settings;
        }
    }

    /// The rules unit `i` follows: its own over its group's over its side's.
    pub fn roe_of(&self, i: usize) -> Roe {
        let u = &self.units[i];
        let team = self.team_roe[u.team.min(1) as usize];
        let group = self
            .groups
            .get(u.group as usize)
            .map_or(team, |g| g.roe.over(team));
        u.roe.over(group)
    }

    /// A round fired by `shooter` came close to or hit `target`: its group remembers.
    pub(super) fn fired_on(&mut self, target: usize, shooter: u32) {
        let Some(s) = self.units.get(shooter as usize) else {
            return;
        };
        let (from, now) = (s.group, self.time);
        let g = self.units[target].group as usize;
        if let Some(group) = self.groups.get_mut(g) {
            match group.fired_on_by.iter_mut().find(|(f, _)| *f == from) {
                Some(entry) => entry.1 = now,
                None => group.fired_on_by.push((from, now)),
            }
        }
    }

    pub(super) fn has_fired_on_us(&self, i: usize, target: usize) -> bool {
        let their = self.units[target].group;
        self.groups
            .get(self.units[i].group as usize)
            .is_some_and(|g| {
                g.fired_on_by
                    .iter()
                    .any(|(f, t)| *f == their && self.time - t < REMEMBER_FIRED_ON)
            })
    }

    /// Whether unit `i` may engage `target`, `range` metres away, under its rules.
    pub(super) fn may_engage(&self, i: usize, target: usize, range: f32) -> bool {
        let roe = self.roe_of(i);
        if roe.fire == Fire::Hold {
            return false;
        }
        // Self-defence: shooting back at a group that's shooting at us is always allowed.
        let attacked = self.has_fired_on_us(i, target);
        if range > roe.max_range_m && !attacked {
            return false;
        }
        match roe.fire {
            Fire::Free => true,
            Fire::Hold => false,
            Fire::ReturnFire => attacked,
            Fire::Tight => {
                let size = if self.types[self.units[target].ty].vehicle {
                    3.0
                } else {
                    1.0
                };
                range <= self.reach(i, 1.0) * 0.5 * size || attacked
            }
        }
    }

    /// Groups that have taken their `retreat_at` share of casualties pull back (once).
    pub(super) fn check_retreats(&mut self) {
        for g in 0..self.groups.len() {
            let group = &self.groups[g];
            if group.withdrawn
                || group.strict
                || group.members.is_empty()
                || group.state == super::Morale::Broken
            {
                continue;
            }
            let first = group.members[0] as usize;
            let roe = self.roe_of(first);
            let share = group.casualties as f32 / group.start_strength.max(1) as f32;
            if roe.retreat_at >= 1.0 || share < roe.retreat_at {
                continue;
            }
            let rally = self.rally_point(g);
            let group = &mut self.groups[g];
            group.withdrawn = true;
            group.rally = rally;
            for &m in &group.members.clone() {
                let u = &mut self.units[m as usize];
                if u.alive {
                    u.order = super::Order::MoveTo {
                        x: rally[0],
                        z: rally[1],
                    };
                }
            }
            self.stats.retreats += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Fire, RoeSettings};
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

    fn two_squads(gap: f32) -> (Sim, Vec<u32>, Vec<u32>) {
        let mut s = Sim::new(
            SimConfig::default(),
            Heightfield::flat(1001, 1001, 2.0, 0.0),
            cat(),
            3,
        );
        let blue = s
            .spawn_orbat("us_rifle_platoon", 0, -gap / 2.0, 0.0, -FRAC_PI_2)
            .unwrap();
        let red = s
            .spawn_orbat("ru_motor_rifle_platoon", 1, gap / 2.0, 0.0, FRAC_PI_2)
            .unwrap();
        (s, blue, red)
    }

    fn shots_by(s: &mut Sim, ticks: usize, team: u8) -> u32 {
        let mut n = 0;
        for _ in 0..ticks {
            s.step();
            for e in s.take_events() {
                if let crate::Event::Shot { unit, .. } = e {
                    n += (s.units()[unit as usize].team == team) as u32;
                }
            }
        }
        n
    }

    #[test]
    fn rules_inherit_field_by_field() {
        let (mut s, blue, _) = two_squads(400.0);
        s.set_team_roe(
            0,
            RoeSettings {
                fire: Some(Fire::Tight),
                max_range_m: Some(500.0),
                ..Default::default()
            },
        );
        let g = s.units()[blue[0] as usize].group;
        s.set_group_roe(
            g,
            RoeSettings {
                max_range_m: Some(300.0),
                ..Default::default()
            },
        );
        s.set_unit_roe(
            blue[0],
            RoeSettings {
                fire: Some(Fire::Hold),
                ..Default::default()
            },
        );
        let unit = s.roe_of(blue[0] as usize);
        assert_eq!((unit.fire, unit.max_range_m), (Fire::Hold, 300.0));
        let mate = s.roe_of(blue[1] as usize);
        assert_eq!((mate.fire, mate.max_range_m), (Fire::Tight, 300.0));
    }

    #[test]
    fn hold_and_return_fire_and_ranges_change_who_shoots() {
        // Holding: never.
        let (mut s, _, _) = two_squads(400.0);
        s.set_team_roe(
            0,
            RoeSettings {
                fire: Some(Fire::Hold),
                ..Default::default()
            },
        );
        assert_eq!(shots_by(&mut s, 600, 0), 0);
        // Return fire: Blue waits for Red to open up, Red holding: nobody fires.
        let (mut s, _, _) = two_squads(400.0);
        s.set_team_roe(
            0,
            RoeSettings {
                fire: Some(Fire::ReturnFire),
                ..Default::default()
            },
        );
        s.set_team_roe(
            1,
            RoeSettings {
                fire: Some(Fire::Hold),
                ..Default::default()
            },
        );
        assert_eq!(shots_by(&mut s, 600, 0), 0);
        // Return fire against a side that shoots: Blue answers.
        let (mut s, _, _) = two_squads(400.0);
        s.set_team_roe(
            0,
            RoeSettings {
                fire: Some(Fire::ReturnFire),
                ..Default::default()
            },
        );
        assert!(shots_by(&mut s, 600, 0) > 0);
        // A 200 m limit at 400 m: quiet.
        let (mut s, _, _) = two_squads(400.0);
        s.set_team_roe(
            0,
            RoeSettings {
                max_range_m: Some(200.0),
                ..Default::default()
            },
        );
        s.set_team_roe(
            1,
            RoeSettings {
                fire: Some(Fire::Hold),
                ..Default::default()
            },
        );
        assert_eq!(shots_by(&mut s, 600, 0), 0);
    }

    #[test]
    fn groups_pull_back_at_their_casualty_limit() {
        let (mut s, _, red) = two_squads(400.0);
        s.set_team_roe(
            1,
            RoeSettings {
                retreat_at: Some(0.2),
                ..Default::default()
            },
        );
        let start_x = s.units()[red[10] as usize].pos[0];
        // Run until the pull-back starts, then 30 s more: they head east, away from Blue, whether or
        // not they make it (runners in the open draw fire).
        let mut after = None;
        for k in 0..(180.0 / 0.05) as usize {
            s.step();
            if after.is_none() && s.stats().retreats > 0 {
                after = Some(k);
            }
            if after.is_some_and(|a| k > a + 600) {
                break;
            }
        }
        assert!(after.is_some(), "{:?}", s.stats());
        let g = s.units()[red[0] as usize].group as usize;
        assert!(s.groups()[g].withdrawn);
        let movers = red
            .iter()
            .filter(|u| s.units()[**u as usize].pos[0] > start_x + 20.0)
            .count();
        assert!(movers > 0, "some of Red fell back east");
    }
}
