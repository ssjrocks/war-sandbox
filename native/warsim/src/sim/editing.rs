// SPDX-License-Identifier: AGPL-3.0-or-later
//! Editing the battle (the game's editor): removing units, putting them somewhere else at once, and
//! placing copies. Meant for setting a battle up; removed units leave no casualty, wreck or body.

use super::Sim;

/// Where removed units are parked: far under the map, so no view shows anything of them.
const PARKED_Y: f32 = -1.0e4;

/// A unit as the editor copies it: type, side, place, facing and group.
#[derive(Clone, Debug, PartialEq)]
pub struct UnitRecord {
    pub type_id: String,
    pub team: u8,
    pub x: f32,
    pub z: f32,
    pub heading: f32,
    pub group: u32,
}

impl Sim {
    /// Takes units out of the battle, with their riders. They stop counting anywhere: not alive, not
    /// casualties, not in their group.
    pub fn remove_units(&mut self, ids: &[u32]) {
        let mut all: Vec<u32> = Vec::new();
        for &i in ids {
            if let Some(u) = self.units.get(i as usize)
                && u.alive
            {
                all.push(i);
                all.extend(u.riders.iter().copied());
            }
        }
        for &i in &all {
            let i = i as usize;
            if let Some(c) = self.units[i].aboard.take() {
                self.units[c as usize].riders.retain(|r| *r as usize != i);
            }
            let g = self.units[i].group as usize;
            if let Some(group) = self.groups.get_mut(g)
                && group.members.contains(&(i as u32))
            {
                group.members.retain(|m| *m as usize != i);
                group.start_strength = group.start_strength.saturating_sub(1);
            }
            let u = &mut self.units[i];
            u.alive = false;
            u.removed = true;
            u.riders.clear();
            u.moving = false;
            u.pos = [u.pos[0], PARKED_Y, u.pos[2]];
        }
    }

    /// Records of units in action, for copying or undoing.
    pub fn unit_records(&self, ids: &[u32]) -> Vec<UnitRecord> {
        ids.iter()
            .filter_map(|i| self.units.get(*i as usize))
            .filter(|u| u.alive)
            .map(|u| UnitRecord {
                type_id: self.types[u.ty].id.clone(),
                team: u.team,
                x: u.pos[0],
                z: u.pos[2],
                heading: u.heading,
                group: u.group,
            })
            .collect()
    }

    /// Places units from records. `same_groups` puts each back in its own group (undoing a removal);
    /// otherwise each original group becomes a new one (a paste). Returns the new units.
    pub fn place_records(
        &mut self,
        records: &[UnitRecord],
        same_groups: bool,
    ) -> Result<Vec<u32>, String> {
        let mut new_groups: Vec<(u32, u32)> = Vec::new();
        let mut ids = Vec::with_capacity(records.len());
        for r in records {
            self.type_by_id(&r.type_id)
                .ok_or_else(|| format!("unknown unit type '{}'", r.type_id))?;
            let group = if same_groups && (r.group as usize) < self.groups.len() {
                r.group
            } else {
                match new_groups.iter().find(|(old, _)| *old == r.group) {
                    Some((_, g)) => *g,
                    None => {
                        let g = self.new_group(r.team, [r.x, r.z]);
                        new_groups.push((r.group, g));
                        g
                    }
                }
            };
            let (x, z) = (
                r.x.clamp(self.terrain.min_x(), self.terrain.max_x()),
                r.z.clamp(self.terrain.min_z(), self.terrain.max_z()),
            );
            ids.push(self.spawn_into(&r.type_id, r.team, x, z, r.heading, group)?);
        }
        Ok(ids)
    }

    /// Puts a unit at (x, z) facing `heading` at once (editing, not movement).
    pub fn teleport(&mut self, unit: u32, x: f32, z: f32, heading: f32) {
        let (x, z) = (
            x.clamp(self.terrain.min_x(), self.terrain.max_x()),
            z.clamp(self.terrain.min_z(), self.terrain.max_z()),
        );
        let y = self.terrain.height_at(x, z);
        if let Some(u) = self.units.get_mut(unit as usize)
            && u.alive
        {
            u.pos = [x, y, z];
            u.heading = heading;
            u.vel = [0.0; 3];
            u.plan_goal = None;
            u.path.clear();
            let riders = u.riders.clone();
            for r in riders {
                self.units[r as usize].pos = [x, y, z];
            }
        }
    }

    /// Turns units about their centre by `angle` (radians, positive turns clockwise seen from above,
    /// like a heading), facing included.
    pub fn rotate_units(&mut self, ids: &[u32], angle: f32) {
        let live: Vec<u32> = ids
            .iter()
            .copied()
            .filter(|i| {
                self.units
                    .get(*i as usize)
                    .is_some_and(|u| u.alive && u.aboard.is_none())
            })
            .collect();
        if live.is_empty() {
            return;
        }
        let n = live.len() as f32;
        let c = live.iter().fold([0.0f32; 2], |c, i| {
            let p = self.units[*i as usize].pos;
            [c[0] + p[0] / n, c[1] + p[2] / n]
        });
        // A heading h faces (-sin h, -cos h); adding `angle` to every heading turns the formation
        // the same way: offsets rotate by the matrix that maps (-sin h, -cos h) to (-sin(h+a), ...).
        let (s, co) = angle.sin_cos();
        for i in live {
            let u = &self.units[i as usize];
            let (dx, dz) = (u.pos[0] - c[0], u.pos[2] - c[1]);
            let (rx, rz) = (dx * co + dz * s, -dx * s + dz * co);
            let h = u.heading + angle;
            self.teleport(i, c[0] + rx, c[1] + rz, h);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::catalogue::Catalogue;
    use crate::{Heightfield, Sim, SimConfig};
    use std::path::Path;

    fn sim() -> Sim {
        let cat = Catalogue::load_dir(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game/data/catalogue"),
        )
        .unwrap();
        Sim::new(
            SimConfig::default(),
            Heightfield::flat(1001, 1001, 2.0, 0.0),
            cat,
            1,
        )
    }

    #[test]
    fn removed_units_leave_no_trace_and_come_back_on_undo() {
        let mut s = sim();
        let ids = s.spawn_orbat("us_rifle_squad", 0, 0.0, 0.0, 0.0).unwrap();
        let g = s.units()[ids[0] as usize].group as usize;
        let rec = s.unit_records(&ids[..3]);
        s.remove_units(&ids[..3]);
        assert_eq!(s.alive_count(0), 6);
        assert_eq!(s.groups()[g].members.len(), 6);
        assert_eq!(s.groups()[g].casualties, 0, "not casualties");
        assert_eq!(s.groups()[g].start_strength, 6);
        assert!(
            s.units()[ids[0] as usize].pos[1] < -1000.0,
            "parked out of sight"
        );
        let back = s.place_records(&rec, true).unwrap();
        assert_eq!(s.alive_count(0), 9);
        assert!(
            back.iter()
                .all(|i| s.units()[*i as usize].group as usize == g),
            "back in their group"
        );
        assert_eq!(s.units()[back[0] as usize].pos[0], rec[0].x);
    }

    #[test]
    fn a_carrier_removed_takes_its_riders() {
        let mut s = sim();
        let c = s.spawn("btr_82a", 1, 0.0, 0.0, 0.0).unwrap();
        let r = s.spawn("ru_rifleman", 1, 5.0, 0.0, 0.0).unwrap();
        assert!(s.board(r, c));
        s.remove_units(&[c]);
        assert_eq!(s.alive_count(1), 0);
    }

    #[test]
    fn pasted_groups_are_new_and_rotation_turns_the_formation() {
        let mut s = sim();
        let ids = s.spawn_orbat("us_rifle_squad", 0, 0.0, 0.0, 0.0).unwrap();
        let g = s.units()[ids[0] as usize].group;
        let mut rec = s.unit_records(&ids);
        for r in rec.iter_mut() {
            r.x += 100.0;
        }
        let copy = s.place_records(&rec, false).unwrap();
        let g2 = s.units()[copy[0] as usize].group;
        assert_ne!(g, g2);
        assert!(
            copy.iter().all(|i| s.units()[*i as usize].group == g2),
            "one new group"
        );
        // The squad faces north in a line across x; a quarter turn clockwise faces it east, the
        // line now running north-south, centre unchanged.
        let before: Vec<[f32; 3]> = ids.iter().map(|i| s.units()[*i as usize].pos).collect();
        s.rotate_units(&ids, -std::f32::consts::FRAC_PI_2);
        let xs: Vec<f32> = ids.iter().map(|i| s.units()[*i as usize].pos[0]).collect();
        let zs: Vec<f32> = ids.iter().map(|i| s.units()[*i as usize].pos[2]).collect();
        let spread = |v: &[f32]| {
            v.iter().cloned().fold(f32::MIN, f32::max) - v.iter().cloned().fold(f32::MAX, f32::min)
        };
        let bx: Vec<f32> = before.iter().map(|p| p[0]).collect();
        assert!(
            spread(&zs) > spread(&bx) * 0.9 && spread(&xs) < 6.0,
            "x {xs:?} z {zs:?}"
        );
        let h = s.units()[ids[0] as usize].heading;
        assert!(
            (h + std::f32::consts::FRAC_PI_2).abs() < 1e-3,
            "facing turned with it: {h}"
        );
    }
}
