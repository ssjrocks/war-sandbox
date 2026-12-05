// SPDX-License-Identifier: AGPL-3.0-or-later
//! Godot binding for warsim. GDScript loads the catalogue, creates a `WarSim` world, spawns units,
//! gives orders, steps it, and reads back state and events for drawing.

use godot::prelude::*;
use warsim::catalogue::{Source, UnitClass};
use warsim::scenario::Scenario;
use warsim::sim::{Fire, Formation, Morale, Stance, Task, UnitRecord, Wound};
use warsim::{Catalogue, Event, Heightfield, ImpactKind, Order, Sim, SimConfig};

struct WarsimExtension;

#[gdextension]
unsafe impl ExtensionLibrary for WarsimExtension {}

const TEAM_COLOURS: [[f32; 4]; 2] = [[0.25, 0.45, 0.95, 1.0], [0.9, 0.25, 0.2, 1.0]];
/// Floats per event in `take_events()`: kind, unit, x, y, z, a, b, c, code.
const EVENT_STRIDE: usize = 9;

/// A running battle simulation.
#[derive(GodotClass)]
#[class(base = RefCounted, init)]
pub struct WarSim {
    sim: Option<Sim>,
    catalogue: Option<Catalogue>,
    last_step_usec: i64,
    /// Unit positions before the latest tick, for interpolating between ticks.
    prev_pos: Vec<[f32; 3]>,
}

#[godot_api]
impl WarSim {
    /// Version of the simulation library.
    #[func]
    fn version() -> GString {
        GString::from(warsim::VERSION)
    }

    // --- catalogue and world ---------------------------------------------------------------------

    /// Loads the catalogue from {kind: [[file_name, json_text], ...]}. Returns the problems found
    /// (empty = loaded). Used by the next create_world().
    #[func]
    fn load_catalogue(&mut self, files: VarDictionary) -> PackedStringArray {
        let mut owned: Vec<(String, String, String)> = Vec::new();
        for (k, v) in files.iter_shared() {
            let kind = k.to_string();
            let Ok(list) = v.try_to::<VarArray>() else {
                continue;
            };
            for item in list.iter_shared() {
                if let Ok(pair) = item.try_to::<PackedStringArray>()
                    && pair.len() == 2
                {
                    owned.push((
                        kind.clone(),
                        pair.get(0).unwrap().to_string(),
                        pair.get(1).unwrap().to_string(),
                    ));
                }
            }
        }
        let sources: Vec<Source> = owned
            .iter()
            .map(|(k, n, t)| Source {
                kind: k,
                file_name: n,
                text: t,
            })
            .collect();
        match Catalogue::from_sources(&sources) {
            Ok(c) => {
                self.catalogue = Some(c);
                PackedStringArray::new()
            }
            Err(errors) => errors.iter().map(GString::from).collect(),
        }
    }

    /// New battle on procedural rolling hills, with the built-in test catalogue (one rifleman per side).
    #[func]
    fn create_test_world(&mut self, size_m: f32, cell_m: f32, seed: i64) {
        let terrain = Heightfield::test_hills(size_m.max(10.0), cell_m.max(0.5));
        self.sim = Some(Sim::new(
            SimConfig::default(),
            terrain,
            Catalogue::builtin_test(),
            seed as u64,
        ));
    }

    /// New battle on given heights: `depth` rows of `width` samples, `cell_m` apart, with sample
    /// (0, 0) at world (`origin_x`, `origin_z`) — the layout mapforge writes. Uses the loaded
    /// catalogue (or the built-in test one). Returns false (and reports why) if the data doesn't fit.
    #[func]
    #[allow(clippy::too_many_arguments)]
    fn create_world(
        &mut self,
        heights: PackedFloat32Array,
        width: i64,
        depth: i64,
        cell_m: f32,
        origin_x: f32,
        origin_z: f32,
        seed: i64,
    ) -> bool {
        let (w, d) = (width.max(0) as usize, depth.max(0) as usize);
        match Heightfield::new(
            w,
            d,
            cell_m,
            origin_x,
            origin_z,
            heights.as_slice().to_vec(),
        ) {
            Ok(terrain) => {
                let cat = self
                    .catalogue
                    .clone()
                    .unwrap_or_else(Catalogue::builtin_test);
                self.sim = Some(Sim::new(SimConfig::default(), terrain, cat, seed as u64));
                true
            }
            Err(e) => {
                godot_error!("WarSim.create_world: {e}");
                false
            }
        }
    }

    // --- spawning and orders ---------------------------------------------------------------------

    /// Spawns a unit; returns its index, or -1 (and reports why).
    #[func]
    fn spawn_unit(&mut self, type_id: GString, team: i64, pos: Vector3, heading: f32) -> i64 {
        let Some(sim) = self.sim.as_mut() else {
            return -1;
        };
        match sim.spawn(
            &type_id.to_string(),
            team.clamp(0, 1) as u8,
            pos.x,
            pos.z,
            heading,
        ) {
            Ok(i) => i as i64,
            Err(e) => {
                godot_error!("WarSim.spawn_unit: {e}");
                -1
            }
        }
    }

    /// Spawns an ORBAT template as a line centred on `pos`; returns the new unit indices.
    #[func]
    fn spawn_orbat(
        &mut self,
        orbat_id: GString,
        team: i64,
        pos: Vector3,
        heading: f32,
    ) -> PackedInt32Array {
        let Some(sim) = self.sim.as_mut() else {
            return PackedInt32Array::new();
        };
        match sim.spawn_orbat(
            &orbat_id.to_string(),
            team.clamp(0, 1) as u8,
            pos.x,
            pos.z,
            heading,
        ) {
            Ok(ids) => ids.iter().map(|&i| i as i32).collect(),
            Err(e) => {
                godot_error!("WarSim.spawn_orbat: {e}");
                PackedInt32Array::new()
            }
        }
    }

    /// Two opposing lines of `type_a` (team 0, west) and `type_b` (team 1, east), advancing.
    #[func]
    fn spawn_lines(
        &mut self,
        type_a: GString,
        type_b: GString,
        per_team: i64,
        separation_m: f32,
        front_m: f32,
    ) {
        let Some(sim) = self.sim.as_mut() else { return };
        let (a, b) = (type_a.to_string(), type_b.to_string());
        if let Err(e) = sim.spawn_lines([&a, &b], per_team.max(0) as usize, separation_m, front_m) {
            godot_error!("WarSim.spawn_lines: {e}");
        }
    }

    /// Orders each unit in `ids` to the matching point in `targets` (same length).
    #[func]
    fn order_move(&mut self, ids: PackedInt32Array, targets: PackedVector3Array) {
        let Some(sim) = self.sim.as_mut() else { return };
        for (id, t) in ids.as_slice().iter().zip(targets.as_slice()) {
            sim.order(*id as u32, Order::MoveTo { x: t.x, z: t.z });
        }
    }

    #[func]
    fn order_hold(&mut self, ids: PackedInt32Array) {
        let Some(sim) = self.sim.as_mut() else { return };
        for id in ids.as_slice() {
            sim.order(*id as u32, Order::Hold);
        }
    }

    #[func]
    fn order_advance(&mut self, ids: PackedInt32Array) {
        let Some(sim) = self.sim.as_mut() else { return };
        for id in ids.as_slice() {
            sim.order(*id as u32, Order::Advance);
        }
    }

    /// Adds a waypoint (one per unit, in `targets`) to the end of each unit's route: after the point it
    /// is already moving to, or its queued moves.
    #[func]
    fn queue_move(&mut self, ids: PackedInt32Array, targets: PackedVector3Array) {
        let Some(sim) = self.sim.as_mut() else { return };
        for (id, t) in ids.as_slice().iter().zip(targets.as_slice()) {
            let Some((detached, queued, order)) = sim
                .units()
                .get(*id as usize)
                .map(|u| (u.detached, !u.script.is_empty(), u.order))
            else {
                continue;
            };
            let mv = |x: f32, z: f32| Task::Move {
                route: vec![[x, z]],
                formation: Formation::Line,
                until: None,
                roads: false,
            };
            if !(detached && queued)
                && let Order::MoveTo { x, z } = order
            {
                let _ = sim.queue_task(*id as u32, mv(x, z));
            }
            let _ = sim.queue_task(*id as u32, mv(t.x, t.z));
        }
    }

    /// The points a unit still has to reach (its own queued moves, its move order, or its group's
    /// route when it moves with its group), on the ground.
    #[func]
    fn unit_route(&self, index: i64) -> PackedVector3Array {
        let Some(sim) = self.sim.as_ref() else {
            return PackedVector3Array::new();
        };
        let Some(u) = sim.units().get(index.max(0) as usize) else {
            return PackedVector3Array::new();
        };
        let mut pts: Vec<[f32; 2]> = Vec::new();
        if u.order == Order::FollowGroup && !u.detached {
            if let Some(g) = sim.groups().get(u.group as usize) {
                pts = g.script.route_ahead();
            }
        } else if !u.script.is_empty() {
            pts = u.script.route_ahead();
        } else if let Order::MoveTo { x, z } = u.order {
            pts.push([x, z]);
        }
        if !u.alive {
            pts.clear();
        }
        pts.iter()
            .map(|p| Vector3::new(p[0], sim.terrain().height_at(p[0], p[1]), p[1]))
            .collect()
    }

    /// Runs `ticks` simulation ticks.
    #[func]
    fn step(&mut self, ticks: i64) {
        let Some(sim) = self.sim.as_mut() else { return };
        let t = std::time::Instant::now();
        let n = ticks.max(0);
        for k in 0..n {
            if k == n - 1 {
                self.prev_pos.clear();
                self.prev_pos.extend(sim.units().iter().map(|u| u.pos));
            }
            sim.step();
        }
        self.last_step_usec = t.elapsed().as_micros() as i64;
    }

    /// Unit positions between the previous tick (alpha 0) and the latest one (alpha 1).
    #[func]
    fn unit_positions_lerp(&self, alpha: f32) -> PackedVector3Array {
        let Some(sim) = self.sim.as_ref() else {
            return PackedVector3Array::new();
        };
        sim.units()
            .iter()
            .enumerate()
            .map(|(i, u)| {
                let p = lerp3(self.prev_pos.get(i).copied().unwrap_or(u.pos), u.pos, alpha);
                Vector3::new(p[0], p[1], p[2])
            })
            .collect()
    }

    // --- reading state ---------------------------------------------------------------------------

    #[func]
    fn tick_seconds(&self) -> f32 {
        self.sim
            .as_ref()
            .map_or(SimConfig::default().tick, |s| s.config().tick)
    }

    #[func]
    fn height_at(&self, x: f32, z: f32) -> f32 {
        self.sim
            .as_ref()
            .map_or(0.0, |s| s.terrain().height_at(x, z))
    }

    #[func]
    fn unit_count(&self) -> i64 {
        self.sim.as_ref().map_or(0, |s| s.unit_count() as i64)
    }

    #[func]
    fn projectile_count(&self) -> i64 {
        self.sim
            .as_ref()
            .map_or(0, |s| s.projectile_positions().len() as i64)
    }

    #[func]
    fn unit_positions(&self) -> PackedVector3Array {
        let Some(sim) = self.sim.as_ref() else {
            return PackedVector3Array::new();
        };
        sim.units()
            .iter()
            .map(|u| Vector3::new(u.pos[0], u.pos[1], u.pos[2]))
            .collect()
    }

    /// Yaw of each unit (a unit with yaw θ faces (-sin θ, 0, -cos θ), as Node3D.rotation.y).
    #[func]
    fn unit_headings(&self) -> PackedFloat32Array {
        let Some(sim) = self.sim.as_ref() else {
            return PackedFloat32Array::new();
        };
        sim.units().iter().map(|u| u.heading).collect()
    }

    /// Team of each unit (0 or 1), in spawn order.
    #[func]
    fn unit_teams(&self) -> PackedByteArray {
        let Some(sim) = self.sim.as_ref() else {
            return PackedByteArray::new();
        };
        sim.units().iter().map(|u| u.team).collect()
    }

    /// 1 for each living unit, 0 for each dead one, in spawn order.
    #[func]
    fn unit_alive(&self) -> PackedByteArray {
        let Some(sim) = self.sim.as_ref() else {
            return PackedByteArray::new();
        };
        sim.units().iter().map(|u| u.alive as u8).collect()
    }

    /// 1 for each soldier riding inside a carrier (hidden; it can't be selected).
    #[func]
    fn unit_aboard(&self) -> PackedByteArray {
        let Some(sim) = self.sim.as_ref() else {
            return PackedByteArray::new();
        };
        sim.units()
            .iter()
            .map(|u| u.aboard.is_some() as u8)
            .collect()
    }

    /// Riders in each unit and its seats, as {riders, seats} (0, 0 for anything but a carrier).
    #[func]
    fn unit_load(&self, index: i64) -> VarDictionary {
        let mut d = VarDictionary::new();
        let Some(sim) = self.sim.as_ref() else {
            return d;
        };
        if let Some(u) = sim.units().get(index.max(0) as usize) {
            d.set("riders", u.riders.len() as i64);
            d.set("seats", sim.types()[u.ty].passengers as i64);
        }
        d
    }

    /// Soldiers walk to the nearest friendly carrier with a free seat (within 300 m) and get in.
    /// Returns how many found a seat.
    #[func]
    fn order_mount(&mut self, ids: PackedInt32Array) -> i64 {
        let Some(sim) = self.sim.as_mut() else {
            return 0;
        };
        let mut n = 0;
        for id in ids.as_slice() {
            // An order of its own: out of its group's script, like any other order.
            sim.order(*id as u32, Order::Hold);
            n += sim.send_to_carrier(*id as u32, 300.0) as i64;
        }
        n
    }

    /// Carriers stop and let their riders out.
    #[func]
    fn order_unload(&mut self, ids: PackedInt32Array) {
        let Some(sim) = self.sim.as_mut() else { return };
        for id in ids.as_slice() {
            sim.unload(*id as u32);
        }
    }

    /// 1 for each unit moving this tick.
    #[func]
    fn unit_moving(&self) -> PackedByteArray {
        let Some(sim) = self.sim.as_ref() else {
            return PackedByteArray::new();
        };
        sim.units().iter().map(|u| u.moving as u8).collect()
    }

    /// 1 for each soldier lying down.
    #[func]
    fn unit_prone(&self) -> PackedByteArray {
        let Some(sim) = self.sim.as_ref() else {
            return PackedByteArray::new();
        };
        sim.units()
            .iter()
            .map(|u| (u.stance == Stance::Prone) as u8)
            .collect()
    }

    /// 1 for each unit `team` has had in sight within the last `within_s` seconds (its own units
    /// always count as seen). For the fog-of-war view.
    #[func]
    fn unit_spotted(&self, team: i64, within_s: f32) -> PackedByteArray {
        let Some(sim) = self.sim.as_ref() else {
            return PackedByteArray::new();
        };
        let team = team.clamp(0, 1) as u8;
        let now = sim.time();
        let seen = sim.spotted_by(team);
        sim.units()
            .iter()
            .enumerate()
            .map(|(i, u)| (u.team == team || now - seen[i] <= within_s as f64) as u8)
            .collect()
    }

    /// Smoke clouds hanging now: [x, y, z, radius] each.
    #[func]
    fn smoke_clouds(&self) -> PackedFloat32Array {
        let Some(sim) = self.sim.as_ref() else {
            return PackedFloat32Array::new();
        };
        let now = sim.time();
        let mut out = Vec::new();
        for s in sim.smokes() {
            let r = s.radius_at(now);
            if r > 0.0 {
                out.extend_from_slice(&[s.pos[0], s.pos[1], s.pos[2], r]);
            }
        }
        PackedFloat32Array::from(out.as_slice())
    }

    /// Each unit's vehicle condition as bit flags: 1 can't move, 2 can't fire its main armament,
    /// 4 burning (0 for soldiers and undamaged vehicles).
    #[func]
    fn unit_vehicle_flags(&self) -> PackedByteArray {
        let Some(sim) = self.sim.as_ref() else {
            return PackedByteArray::new();
        };
        sim.units()
            .iter()
            .map(|u| {
                let v = &u.vehicle;
                v.mobility_kill as u8 | (v.firepower_kill as u8) << 1 | (v.burning as u8) << 2
            })
            .collect()
    }

    /// Sets rules of engagement on units (their own, over their group's and side's). `fire`: -1 keep,
    /// 0 free, 1 tight, 2 return fire, 3 hold. `max_range_m`: -1 keep, 0 no limit, else metres.
    /// `retreat_at`: -1 keep, else the casualty share (0-1) at which the group pulls back (1 never).
    #[func]
    fn set_roe(&mut self, ids: PackedInt32Array, fire: i64, max_range_m: f32, retreat_at: f32) {
        let Some(sim) = self.sim.as_mut() else {
            return;
        };
        for &i in ids.as_slice() {
            let Some(u) = sim.units().get(i.max(0) as usize) else {
                continue;
            };
            let mut s = u.roe;
            if (0..=3).contains(&fire) {
                s.fire =
                    Some([Fire::Free, Fire::Tight, Fire::ReturnFire, Fire::Hold][fire as usize]);
            }
            if max_range_m >= 0.0 {
                s.max_range_m = Some(if max_range_m == 0.0 {
                    f32::INFINITY
                } else {
                    max_range_m
                });
            }
            if retreat_at >= 0.0 {
                s.retreat_at = Some(retreat_at.clamp(0.0, 1.0));
            }
            sim.set_unit_roe(i as u32, s);
        }
    }

    /// The rules unit `index` follows (own over group's over side's): {fire (0 free, 1 tight,
    /// 2 return fire, 3 hold), max_range_m (0 = no limit), retreat_at}.
    #[func]
    fn unit_roe(&self, index: i64) -> VarDictionary {
        let mut d = VarDictionary::new();
        let Some(sim) = self.sim.as_ref() else {
            return d;
        };
        if index < 0 || index as usize >= sim.unit_count() {
            return d;
        }
        let r = sim.roe_of(index as usize);
        d.set(
            "fire",
            match r.fire {
                Fire::Free => 0,
                Fire::Tight => 1,
                Fire::ReturnFire => 2,
                Fire::Hold => 3,
            },
        );
        d.set(
            "max_range_m",
            if r.max_range_m.is_finite() {
                r.max_range_m
            } else {
                0.0
            },
        );
        d.set("retreat_at", r.retreat_at);
        d
    }

    /// Units of `team` in action and not running (their group hasn't broken).
    #[func]
    fn fighting_count(&self, team: i64) -> i64 {
        self.sim
            .as_ref()
            .map_or(0, |s| s.fighting_count(team.clamp(0, 1) as u8) as i64)
    }

    /// Stance of each unit: 0 standing, 1 crouching, 2 prone.
    #[func]
    fn unit_stance(&self) -> PackedByteArray {
        let Some(sim) = self.sim.as_ref() else {
            return PackedByteArray::new();
        };
        sim.units()
            .iter()
            .map(|u| match u.stance {
                Stance::Stand => 0,
                Stance::Crouch => 1,
                Stance::Prone => 2,
            })
            .collect()
    }

    /// Suppression of each unit (0 calm; 0.25 keeps down; 0.75 pinned).
    #[func]
    fn unit_suppression(&self) -> PackedFloat32Array {
        let Some(sim) = self.sim.as_ref() else {
            return PackedFloat32Array::new();
        };
        sim.units().iter().map(|u| u.suppression).collect()
    }

    /// Each unit's condition: 0 fit, 1 lightly wounded, 2 incapacitated, 3 killed.
    #[func]
    fn unit_wounds(&self) -> PackedByteArray {
        let Some(sim) = self.sim.as_ref() else {
            return PackedByteArray::new();
        };
        sim.units()
            .iter()
            .map(|u| match u.wound {
                Wound::None => 0,
                Wound::Light => 1,
                Wound::Incapacitated => 2,
                Wound::Killed => 3,
            })
            .collect()
    }

    /// Morale of each unit's group: 0 steady, 1 shaken, 2 broken (running).
    #[func]
    fn unit_morale(&self) -> PackedByteArray {
        let Some(sim) = self.sim.as_ref() else {
            return PackedByteArray::new();
        };
        sim.units()
            .iter()
            .map(
                |u| match sim.groups().get(u.group as usize).map(|g| g.state) {
                    Some(Morale::Shaken) => 1,
                    Some(Morale::Broken) => 2,
                    _ => 0,
                },
            )
            .collect()
    }

    /// What stands on the ground, one byte per height sample (mapforge's obstacles.u8): woods and
    /// buildings for line of sight and rounds. Returns a problem, or "".
    #[func]
    fn set_obstacles(&mut self, data: PackedByteArray) -> GString {
        let Some(sim) = self.sim.as_mut() else {
            return "no world".into();
        };
        match sim.terrain_mut().set_obstacles(data.as_slice().to_vec()) {
            Ok(()) => GString::new(),
            Err(e) => GString::from(e.as_str()),
        }
    }

    /// The going for movement, one byte per height sample (mapforge's going.u8): 0 open, 1 road,
    /// 2 track, 3 water, 4 wetland. Returns a problem, or "".
    #[func]
    fn set_going(&mut self, data: PackedByteArray) -> GString {
        let Some(sim) = self.sim.as_mut() else {
            return "no world".into();
        };
        match sim.terrain_mut().set_going(data.as_slice().to_vec()) {
            Ok(()) => GString::new(),
            Err(e) => GString::from(e.as_str()),
        }
    }

    /// Replaces the map's works (a JSON array of works, as in a scenario's "works") and puts them on
    /// the map. Returns a problem, or "".
    #[func]
    fn set_works(&mut self, json: GString) -> GString {
        let Some(sim) = self.sim.as_mut() else {
            return "no world".into();
        };
        match warsim::sim::Work::list_from_json(&json.to_string()).and_then(|w| sim.set_works(w)) {
            Ok(()) => GString::new(),
            Err(e) => GString::from(e.as_str()),
        }
    }

    /// The map's works as a JSON array ("[]" without a world).
    #[func]
    fn works_json(&self) -> GString {
        let Some(sim) = self.sim.as_ref() else {
            return "[]".into();
        };
        GString::from(warsim::sim::Work::list_to_json(sim.works()).as_str())
    }

    /// The minefields: {centre: Vector2, radius, anti_tank, marked, known_blue, known_red, live (mines
    /// still in the ground), mines: PackedVector2Array of those}.
    #[func]
    fn minefields(&self) -> VarArray {
        let mut out = VarArray::new();
        let Some(sim) = self.sim.as_ref() else {
            return out;
        };
        for f in sim.minefields() {
            let mut d = VarDictionary::new();
            d.set("centre", Vector2::new(f.centre[0], f.centre[1]));
            d.set("radius", f.radius);
            d.set("anti_tank", f.mine == warsim::sim::Mine::AntiTank);
            d.set(
                "marked",
                matches!(f.work, warsim::sim::Work::Minefield { marked: true, .. }),
            );
            d.set("known_blue", f.known[0]);
            d.set("known_red", f.known[1]);
            let live: Vec<Vector2> = f
                .mines
                .iter()
                .zip(&f.live)
                .filter(|(_, l)| **l)
                .map(|(m, _)| Vector2::new(m[0], m[1]))
                .collect();
            d.set("live", live.len() as i64);
            d.set("mines", &PackedVector2Array::from(live.as_slice()));
            out.push(&d.to_variant());
        }
        out
    }

    /// Buildings the works ruined: [centre x, centre z, half width, half depth] each.
    #[func]
    fn ruins(&self) -> PackedFloat32Array {
        let Some(sim) = self.sim.as_ref() else {
            return PackedFloat32Array::new();
        };
        sim.ruins()
            .iter()
            .flat_map(|r| [r.centre[0], r.centre[1], r.half[0], r.half[1]])
            .collect()
    }

    /// The terrain's height samples over a box of the map (to redraw it after works change):
    /// {x0, z0 (the first sample), cell, w, d, heights (row-major)}. Empty off the map.
    #[func]
    fn heights_in(&self, from: Vector2, to: Vector2) -> VarDictionary {
        let mut d = VarDictionary::new();
        let Some(sim) = self.sim.as_ref() else {
            return d;
        };
        let t = sim.terrain();
        let c = t.cell();
        let clamp_x = |v: f32| ((v - t.min_x()) / c).clamp(0.0, (t.width() - 1) as f32);
        let clamp_z = |v: f32| ((v - t.min_z()) / c).clamp(0.0, (t.depth() - 1) as f32);
        let (ix0, ix1) = (
            clamp_x(from.x.min(to.x)).floor() as usize,
            clamp_x(from.x.max(to.x)).ceil() as usize,
        );
        let (iz0, iz1) = (
            clamp_z(from.y.min(to.y)).floor() as usize,
            clamp_z(from.y.max(to.y)).ceil() as usize,
        );
        let (w, dep) = (ix1 - ix0 + 1, iz1 - iz0 + 1);
        let all = t.heights();
        let mut h = Vec::with_capacity(w * dep);
        for iz in iz0..=iz1 {
            h.extend_from_slice(&all[iz * t.width() + ix0..=iz * t.width() + ix1]);
        }
        d.set("x0", t.min_x() + ix0 as f32 * c);
        d.set("z0", t.min_z() + iz0 as f32 * c);
        d.set("cell", c);
        d.set("w", w as i64);
        d.set("d", dep as i64);
        d.set("heights", &PackedFloat32Array::from(h.as_slice()));
        d
    }

    /// The rest of the path a unit is following round buildings, woods or water (map x, z), empty
    /// when it goes straight.
    #[func]
    fn unit_path(&self, id: i32) -> PackedVector2Array {
        let Some(sim) = self.sim.as_ref() else {
            return PackedVector2Array::new();
        };
        sim.unit_path(id.max(0) as usize)
            .iter()
            .map(|p| Vector2::new(p[0], p[1]))
            .collect()
    }

    /// Editor: takes units (and their riders) out of the battle, leaving no casualty or wreck.
    #[func]
    fn remove_units(&mut self, ids: PackedInt32Array) {
        if let Some(sim) = self.sim.as_mut() {
            let ids: Vec<u32> = ids.as_slice().iter().map(|i| *i as u32).collect();
            sim.remove_units(&ids);
        }
    }

    /// Editor: [{type, team, pos (Vector3), heading, group}] for units in action, to copy or undo.
    #[func]
    fn unit_records(&self, ids: PackedInt32Array) -> VarArray {
        let mut out = VarArray::new();
        let Some(sim) = self.sim.as_ref() else {
            return out;
        };
        let ids: Vec<u32> = ids.as_slice().iter().map(|i| *i as u32).collect();
        for r in sim.unit_records(&ids) {
            let mut d = VarDictionary::new();
            d.set("type", r.type_id.as_str());
            d.set("team", r.team as i64);
            d.set(
                "pos",
                Vector3::new(r.x, sim.terrain().height_at(r.x, r.z), r.z),
            );
            d.set("heading", r.heading);
            d.set("group", r.group as i64);
            out.push(&d.to_variant());
        }
        out
    }

    /// Editor: places units from unit_records, moved by `offset`. `same_groups` puts them back in
    /// their groups (undo); otherwise each group copied becomes a new one (paste). Returns the units.
    #[func]
    fn place_records(
        &mut self,
        records: VarArray,
        offset: Vector3,
        same_groups: bool,
    ) -> PackedInt32Array {
        let Some(sim) = self.sim.as_mut() else {
            return PackedInt32Array::new();
        };
        let recs: Vec<UnitRecord> = records
            .iter_shared()
            .filter_map(|v| v.try_to::<VarDictionary>().ok())
            .map(|d| {
                let pos = d
                    .get("pos")
                    .and_then(|v| v.try_to::<Vector3>().ok())
                    .unwrap_or_default();
                UnitRecord {
                    type_id: d.get("type").map(|v| v.to_string()).unwrap_or_default(),
                    team: d
                        .get("team")
                        .and_then(|v| v.try_to::<i64>().ok())
                        .unwrap_or(0) as u8,
                    x: pos.x + offset.x,
                    z: pos.z + offset.z,
                    heading: d
                        .get("heading")
                        .and_then(|v| v.try_to::<f32>().ok())
                        .unwrap_or(0.0),
                    group: d
                        .get("group")
                        .and_then(|v| v.try_to::<i64>().ok())
                        .unwrap_or(0) as u32,
                }
            })
            .collect();
        match sim.place_records(&recs, same_groups) {
            Ok(ids) => ids.into_iter().map(|i| i as i32).collect(),
            Err(e) => {
                godot_error!("place_records: {e}");
                PackedInt32Array::new()
            }
        }
    }

    /// Editor: turns units about their centre (radians, like a heading).
    #[func]
    fn rotate_units(&mut self, ids: PackedInt32Array, angle: f32) {
        if let Some(sim) = self.sim.as_mut() {
            let ids: Vec<u32> = ids.as_slice().iter().map(|i| *i as u32).collect();
            sim.rotate_units(&ids, angle);
        }
    }

    /// Editor: puts units at these places and headings at once (undoing a rotation).
    #[func]
    fn teleport_units(
        &mut self,
        ids: PackedInt32Array,
        positions: PackedVector3Array,
        headings: PackedFloat32Array,
    ) {
        let Some(sim) = self.sim.as_mut() else { return };
        for ((i, p), h) in ids
            .as_slice()
            .iter()
            .zip(positions.as_slice())
            .zip(headings.as_slice())
        {
            sim.teleport(*i as u32, p.x, p.z, *h);
        }
    }

    /// For the unit inspector: {name, type, team, class, wound, stance, morale, suppression,
    /// activity, group, roe, mounts: [{weapon, rounds: [{ammo, left}]}], vehicle: {crew_lost,
    /// mobility_kill, firepower_kill, burning}, riders, seats}. Empty if there's no such unit.
    #[func]
    fn unit_info(&self, index: i64) -> VarDictionary {
        let mut d = VarDictionary::new();
        let Some(sim) = self.sim.as_ref() else {
            return d;
        };
        let Some(u) = sim.units().get(index.max(0) as usize) else {
            return d;
        };
        let ty = &sim.types()[u.ty];
        d.set("name", ty.name.as_str());
        d.set("type", ty.id.as_str());
        d.set("team", u.team as i64);
        d.set("class", class_name(ty.class));
        d.set(
            "wound",
            match u.wound {
                Wound::None => "unhurt",
                Wound::Light => "lightly wounded",
                Wound::Incapacitated => "out of action",
                Wound::Killed => "killed",
            },
        );
        let in_trench = sim.parapet(index as usize).is_some();
        d.set(
            "stance",
            match u.stance {
                _ if in_trench && u.stance == Stance::Prone => "ducked in a trench",
                _ if in_trench => "standing to in a trench",
                Stance::Stand => "standing",
                Stance::Crouch => "crouching",
                Stance::Prone => "prone",
            },
        );
        let group = sim.groups().get(u.group as usize);
        d.set(
            "morale",
            match group.map(|g| g.state) {
                Some(Morale::Shaken) => "shaken",
                Some(Morale::Broken) => "broken",
                _ => "steady",
            },
        );
        d.set("suppression", u.suppression.min(1.0));
        d.set("activity", sim.activity(index as usize).label());
        d.set("group", group.map_or("", |g| g.name.as_str()));
        let roe = sim.roe_of(index as usize);
        d.set(
            "roe",
            format!(
                "{}{}",
                match roe.fire {
                    Fire::Free => "fire at will",
                    Fire::Tight => "fire tight",
                    Fire::ReturnFire => "return fire",
                    Fire::Hold => "hold fire",
                },
                if roe.max_range_m.is_finite() {
                    format!(" to {:.0} m", roe.max_range_m)
                } else {
                    String::new()
                }
            )
            .as_str(),
        );
        let mut mounts = VarArray::new();
        for (m, st) in ty.mounts.iter().zip(&u.mounts) {
            let mut md = VarDictionary::new();
            md.set("weapon", sim.weapon_types()[m.weapon].id.as_str());
            let mut rounds = VarArray::new();
            for ((a, _), left) in m.loads.iter().zip(st.rounds()) {
                let mut r = VarDictionary::new();
                r.set("ammo", sim.ammo_types()[*a].id.as_str());
                r.set("left", *left as i64);
                rounds.push(&r.to_variant());
            }
            md.set("rounds", &rounds.to_variant());
            mounts.push(&md.to_variant());
        }
        d.set("mounts", &mounts.to_variant());
        if ty.vehicle {
            let mut v = VarDictionary::new();
            v.set("crew_lost", u.vehicle.crew_lost.len() as i64);
            v.set("mobility_kill", u.vehicle.mobility_kill);
            v.set("firepower_kill", u.vehicle.firepower_kill);
            v.set("burning", u.vehicle.burning);
            d.set("vehicle", &v.to_variant());
        }
        d.set("riders", u.riders.len() as i64);
        d.set("seats", ty.passengers as i64);
        d
    }

    /// What a unit is doing, in a word or two ("bounding forward", "covering the bound", "pinned
    /// down"...).
    #[func]
    fn unit_activity(&self, index: i64) -> GString {
        let Some(sim) = self.sim.as_ref() else {
            return GString::new();
        };
        sim.activity(index.max(0) as usize).label().into()
    }

    /// Catalogue type index of each unit (see type_info()).
    #[func]
    fn unit_types(&self) -> PackedInt32Array {
        let Some(sim) = self.sim.as_ref() else {
            return PackedInt32Array::new();
        };
        sim.units().iter().map(|u| u.ty as i32).collect()
    }

    /// Hit points left as a fraction of full (0 = dead).
    #[func]
    fn unit_health(&self) -> PackedFloat32Array {
        let Some(sim) = self.sim.as_ref() else {
            return PackedFloat32Array::new();
        };
        sim.units()
            .iter()
            .map(|u| (u.hp / sim.types()[u.ty].hp).max(0.0))
            .collect()
    }

    /// Where each unit's mount `mount` last aimed (for turrets); Vector3.INF if it hasn't fired.
    #[func]
    fn unit_aims(&self, mount: i64) -> PackedVector3Array {
        let Some(sim) = self.sim.as_ref() else {
            return PackedVector3Array::new();
        };
        sim.units()
            .iter()
            .map(|u| match u.mounts.get(mount.max(0) as usize) {
                Some(m) if m.has_aim => Vector3::new(m.aim[0], m.aim[1], m.aim[2]),
                _ => Vector3::INF,
            })
            .collect()
    }

    #[func]
    fn type_count(&self) -> i64 {
        self.sim.as_ref().map_or(0, |s| s.types().len() as i64)
    }

    /// {id, name, faction, class, vehicle, size (Vector3 w,h,l), model, eye_height}.
    #[func]
    fn type_info(&self, index: i64) -> VarDictionary {
        let mut d = VarDictionary::new();
        let Some(t) = self
            .sim
            .as_ref()
            .and_then(|s| s.types().get(index.max(0) as usize))
        else {
            return d;
        };
        d.set("id", t.id.as_str());
        d.set("name", t.name.as_str());
        d.set("faction", t.faction.as_str());
        d.set("class", class_name(t.class));
        d.set("vehicle", t.vehicle);
        d.set("size", Vector3::new(t.size[0], t.size[1], t.size[2]));
        d.set("model", t.model.as_str());
        d.set("eye_height", t.eye_height);
        d
    }

    /// Spawns a scenario's forces (scenario JSON text, see game/data/scenarios) into the world
    /// and gives their orders. Returns the problems found (empty when it worked).
    #[func]
    fn spawn_scenario(&mut self, json: GString) -> PackedStringArray {
        let Some(sim) = self.sim.as_mut() else {
            return PackedStringArray::from(&[GString::from("no world: call create_world first")]);
        };
        match Scenario::from_json(&json.to_string()).and_then(|s| s.apply(sim)) {
            Ok(_) => PackedStringArray::new(),
            Err(e) => PackedStringArray::from(&[GString::from(e.as_str())]),
        }
    }

    /// The battle as it stands, as scenario JSON to save (see `Scenario::snapshot`), on the real map
    /// `map_name`. Empty without a world.
    #[func]
    fn snapshot_json(
        &self,
        name: GString,
        map_name: GString,
        centre: Vector2,
        duration_s: f32,
    ) -> GString {
        let Some(sim) = self.sim.as_ref() else {
            return GString::new();
        };
        let name = name.to_string();
        let id: String = name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let s = Scenario::snapshot(
            sim,
            &id,
            &name,
            warsim::scenario::MapRef::Real {
                name: map_name.to_string(),
            },
            [centre.x, centre.y],
            duration_s,
        );
        GString::from(s.to_json().as_str())
    }

    /// A scenario trigger: {name, message (its first message action, or ""), fired_at (game
    /// seconds, -1 if it hasn't fired)}.
    #[func]
    fn trigger_info(&self, index: i64) -> VarDictionary {
        let mut d = VarDictionary::new();
        let Some(t) = self
            .sim
            .as_ref()
            .and_then(|s| s.triggers().get(index.max(0) as usize))
        else {
            return d;
        };
        d.set("name", t.trigger.name.as_str());
        let message = t.trigger.actions.iter().find_map(|a| match a {
            warsim::sim::Action::Message(m) => Some(m.as_str()),
            _ => None,
        });
        d.set("message", message.unwrap_or(""));
        d.set("fired_at", t.fired_at.unwrap_or(-1.0));
        d
    }

    /// Editor: adds a trigger given as JSON (as in a scenario's `triggers`); returns a problem or "".
    #[func]
    fn add_trigger(&mut self, json: GString) -> GString {
        let Some(sim) = self.sim.as_mut() else {
            return "no world".into();
        };
        match warsim::sim::Trigger::from_json(&json.to_string()).and_then(|t| sim.add_trigger(t)) {
            Ok(()) => GString::new(),
            Err(e) => GString::from(e.as_str()),
        }
    }

    #[func]
    fn remove_trigger(&mut self, index: i64) {
        if let Some(sim) = self.sim.as_mut() {
            sim.remove_trigger(index.max(0) as usize);
        }
    }

    /// The battle's triggers: [{name, text ("when → do"), fired}].
    #[func]
    fn trigger_list(&self) -> VarArray {
        let mut out = VarArray::new();
        let Some(sim) = self.sim.as_ref() else {
            return out;
        };
        for t in sim.triggers() {
            let mut d = VarDictionary::new();
            d.set("name", t.trigger.name.as_str());
            d.set("text", t.trigger.describe().as_str());
            d.set("fired", t.fired_at.is_some());
            out.push(&d.to_variant());
        }
        out
    }

    /// Areas the triggers watch, to draw: [{centre (Vector3 on the ground), radius, team, fired}].
    #[func]
    fn trigger_areas(&self) -> VarArray {
        let mut out = VarArray::new();
        let Some(sim) = self.sim.as_ref() else {
            return out;
        };
        for t in sim.triggers() {
            let mut areas = Vec::new();
            t.trigger.when.areas(&mut areas);
            for (c, r, side) in areas {
                let mut d = VarDictionary::new();
                d.set(
                    "centre",
                    Vector3::new(c[0], sim.terrain().height_at(c[0], c[1]), c[1]),
                );
                d.set("radius", r);
                d.set("team", side.team() as i64);
                d.set("fired", t.fired_at.is_some());
                out.push(&d.to_variant());
            }
        }
        out
    }

    /// Editor: names the group of unit `index` (scripts and triggers refer to forces by name).
    #[func]
    fn name_group_of(&mut self, index: i64, name: GString) {
        let Some(sim) = self.sim.as_mut() else { return };
        if let Some(g) = sim.units().get(index.max(0) as usize).map(|u| u.group) {
            sim.set_group_name(g, &name.to_string());
        }
    }

    /// A side at a glance: {units (placed, not removed), alive, fighting, vehicles, vehicles_alive,
    /// shots (fired so far)}.
    #[func]
    fn side_summary(&self, team: i64) -> VarDictionary {
        let mut d = VarDictionary::new();
        let Some(sim) = self.sim.as_ref() else {
            return d;
        };
        let team = team.clamp(0, 1) as u8;
        let ours: Vec<&warsim::sim::Unit> = sim
            .units()
            .iter()
            .filter(|u| u.team == team && !u.removed)
            .collect();
        let vehicle = |u: &&&warsim::sim::Unit| sim.types()[u.ty].vehicle;
        d.set("units", ours.len() as i64);
        d.set("alive", ours.iter().filter(|u| u.alive).count() as i64);
        d.set("fighting", sim.fighting_count(team) as i64);
        d.set("vehicles", ours.iter().filter(vehicle).count() as i64);
        d.set(
            "vehicles_alive",
            ours.iter().filter(vehicle).filter(|u| u.alive).count() as i64,
        );
        d.set(
            "shots",
            ours.iter()
                .map(|u| u.mounts.iter().map(|m| m.fired()).sum::<u32>() as i64)
                .sum::<i64>(),
        );
        d
    }

    /// Sets a scenario flag (triggers and scripts waiting on it react next tick).
    #[func]
    fn set_flag(&mut self, flag: GString) {
        if let Some(sim) = self.sim.as_mut() {
            sim.set_flag(&flag.to_string());
        }
    }

    /// How the battle ended by trigger: -1 not over, 0 blue won, 1 red won, 2 draw.
    #[func]
    fn outcome(&self) -> i64 {
        match self.sim.as_ref().and_then(|s| s.outcome()) {
            None => -1,
            Some(o) => o.winner.map_or(2, |w| w as i64),
        }
    }

    /// Catalogue units for menus: [{id, name, faction, class}], sorted by id.
    #[func]
    fn catalogue_units(&self) -> VarArray {
        let mut out = VarArray::new();
        let Some(cat) = self.catalogue.as_ref() else {
            return out;
        };
        for u in cat.units.values() {
            let mut d = VarDictionary::new();
            d.set("id", u.id.as_str());
            d.set("name", u.name.as_str());
            d.set("faction", u.faction.as_str());
            d.set("class", class_name(u.class));
            out.push(&d.to_variant());
        }
        out
    }

    /// Catalogue ORBAT templates for menus: [{id, name, faction, units}].
    #[func]
    fn catalogue_orbats(&self) -> VarArray {
        let mut out = VarArray::new();
        let Some(cat) = self.catalogue.as_ref() else {
            return out;
        };
        for o in cat.orbats.values() {
            let mut d = VarDictionary::new();
            d.set("id", o.id.as_str());
            d.set("name", o.name.as_str());
            d.set("faction", o.faction.as_str());
            d.set("units", cat.orbat_size(&o.id) as i64);
            out.push(&d.to_variant());
        }
        out
    }

    /// Kind of each ammunition type by index: "ball", "apfsds", "heat" or "he_frag".
    #[func]
    fn ammo_kinds(&self) -> PackedStringArray {
        let Some(sim) = self.sim.as_ref() else {
            return PackedStringArray::new();
        };
        sim.ammo_types()
            .iter()
            .map(|a| {
                GString::from(match a.kind {
                    warsim::catalogue::AmmoKind::Ball => "ball",
                    warsim::catalogue::AmmoKind::Apfsds => "apfsds",
                    warsim::catalogue::AmmoKind::Heat => "heat",
                    warsim::catalogue::AmmoKind::HeFrag => "he_frag",
                })
            })
            .collect()
    }

    /// Events since the last call, 9 floats each: [kind, unit, x, y, z, a, b, c, code].
    /// kind 0 = shot (a,b,c = direction, code = ammo index), 1 = impact (code = impact kind:
    /// 0 ground, 1 soft, 2 penetration, 3 ricochet; a = ammo index), 2 = out of action (unit; code
    /// for vehicles: 1 abandoned, 2 burning, 3 catastrophic),
    /// 3 = high-explosive burst (a = ammo index), 4 = trigger fired (code = trigger index, see
    /// trigger_info).
    #[func]
    fn take_events(&mut self) -> PackedFloat32Array {
        let Some(sim) = self.sim.as_mut() else {
            return PackedFloat32Array::new();
        };
        let events = sim.take_events();
        let mut out = Vec::with_capacity(events.len() * EVENT_STRIDE);
        for e in events {
            match e {
                Event::Shot {
                    unit,
                    pos,
                    dir,
                    ammo,
                    ..
                } => out.extend_from_slice(&[
                    0.0,
                    unit as f32,
                    pos[0],
                    pos[1],
                    pos[2],
                    dir[0],
                    dir[1],
                    dir[2],
                    ammo as f32,
                ]),
                Event::Impact { pos, kind, ammo } => {
                    let k = match kind {
                        ImpactKind::Ground => 0.0,
                        ImpactKind::Soft => 1.0,
                        ImpactKind::Penetration => 2.0,
                        ImpactKind::Ricochet => 3.0,
                    };
                    out.extend_from_slice(&[
                        1.0,
                        -1.0,
                        pos[0],
                        pos[1],
                        pos[2],
                        ammo as f32,
                        0.0,
                        0.0,
                        k,
                    ])
                }
                Event::Killed { unit, how } => {
                    let p = sim.units()[unit as usize].pos;
                    out.extend_from_slice(&[
                        2.0,
                        unit as f32,
                        p[0],
                        p[1],
                        p[2],
                        0.0,
                        0.0,
                        0.0,
                        how as f32,
                    ])
                }
                Event::Explosion { pos, ammo } => out.extend_from_slice(&[
                    3.0,
                    -1.0,
                    pos[0],
                    pos[1],
                    pos[2],
                    ammo as f32,
                    0.0,
                    0.0,
                    0.0,
                ]),
                Event::Trigger { index } => {
                    out.extend_from_slice(&[4.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, index as f32])
                }
                Event::Mine {
                    pos,
                    unit,
                    anti_tank,
                } => out.extend_from_slice(&[
                    5.0,
                    if unit == u32::MAX { -1.0 } else { unit as f32 },
                    pos[0],
                    pos[1],
                    pos[2],
                    0.0,
                    0.0,
                    0.0,
                    anti_tank as u8 as f32,
                ]),
            }
        }
        PackedFloat32Array::from(out.as_slice())
    }

    /// Soldiers (alive or dead, not vehicles) within `radius` of `pos`, nearest first, at most `max`.
    #[func]
    fn soldiers_near(&self, pos: Vector3, max: i64, radius: f32) -> PackedInt32Array {
        let Some(sim) = self.sim.as_ref() else {
            return PackedInt32Array::new();
        };
        let r2 = radius * radius;
        let mut near: Vec<(f32, i32)> = sim
            .units()
            .iter()
            .enumerate()
            .filter(|(_, u)| !sim.types()[u.ty].vehicle && u.aboard.is_none())
            .map(|(i, u)| {
                let d = [u.pos[0] - pos.x, u.pos[1] - pos.y, u.pos[2] - pos.z];
                (d[0] * d[0] + d[1] * d[1] + d[2] * d[2], i as i32)
            })
            .filter(|(d2, _)| *d2 <= r2)
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(max.max(0) as usize);
        near.into_iter().map(|(_, i)| i).collect()
    }

    /// MultiMesh buffer (transform + colour, 16 floats each) for soldiers only, for a mesh whose
    /// long axis is Y: standing soldiers upright with their centre `height_offset` above the
    /// ground, prone ones lying along their heading `prone_offset` above it. Vehicles, the dead
    /// and units marked 1 in `hidden` (drawn some other way) are shrunk to nothing.
    #[func]
    fn unit_multimesh_buffer(
        &self,
        height_offset: f32,
        prone_offset: f32,
        alpha: f32,
        hidden: PackedByteArray,
    ) -> PackedFloat32Array {
        let Some(sim) = self.sim.as_ref() else {
            return PackedFloat32Array::new();
        };
        let hidden = hidden.as_slice();
        let mut buf = Vec::with_capacity(sim.unit_count() * 16);
        for (i, u) in sim.units().iter().enumerate() {
            let show = u.alive
                && u.aboard.is_none()
                && !sim.types()[u.ty].vehicle
                && hidden.get(i).is_none_or(|h| *h == 0);
            let s = if show { 1.0 } else { 0.0 };
            let mut p = lerp3(self.prev_pos.get(i).copied().unwrap_or(u.pos), u.pos, alpha);
            p[1] += sim.fire_step_lift(i); // up on a trench's fire step
            let c = TEAM_COLOURS[(u.team as usize).min(1)];
            // Rows of the basis then the origin, as Godot's MultiMesh buffer wants them.
            let row = if u.stance == Stance::Prone {
                // Columns: right, forward (the mesh's Y lies along the heading), up.
                let (sn, cs) = u.heading.sin_cos();
                [
                    [cs * s, -sn * s, 0.0, p[0]],
                    [0.0, 0.0, s, p[1] + prone_offset],
                    [-sn * s, -cs * s, 0.0, p[2]],
                ]
            } else {
                // Crouching: squashed to 60 % of standing height.
                let k = if u.stance == Stance::Crouch { 0.6 } else { 1.0 };
                [
                    [s, 0.0, 0.0, p[0]],
                    [0.0, s * k, 0.0, p[1] + height_offset * k],
                    [0.0, 0.0, s, p[2]],
                ]
            };
            buf.extend(row.iter().flatten());
            buf.extend_from_slice(&c);
        }
        PackedFloat32Array::from(buf.as_slice())
    }

    /// MultiMesh buffer (transform + colour, 16 floats each) for map markers: one per unit, a
    /// point `above` metres over the top of each living vehicle (`vehicles` true) or soldier
    /// (false), in its team colour (paled when its group has broken); the rest, and units marked 1
    /// in `hidden` (fog of war), get colour alpha 0.
    #[func]
    fn unit_marker_buffer(
        &self,
        vehicles: bool,
        above: f32,
        alpha: f32,
        hidden: PackedByteArray,
    ) -> PackedFloat32Array {
        let Some(sim) = self.sim.as_ref() else {
            return PackedFloat32Array::new();
        };
        let hidden = hidden.as_slice();
        let mut buf = Vec::with_capacity(sim.unit_count() * 16);
        for (i, u) in sim.units().iter().enumerate() {
            let ty = &sim.types()[u.ty];
            let show = u.alive
                && u.aboard.is_none()
                && ty.vehicle == vehicles
                && hidden.get(i).is_none_or(|h| *h == 0);
            let mut p = lerp3(self.prev_pos.get(i).copied().unwrap_or(u.pos), u.pos, alpha);
            p[1] += sim.fire_step_lift(i);
            let top = match u.stance {
                Stance::Prone => 0.5,
                Stance::Crouch => ty.size[1] * 0.6,
                Stance::Stand => ty.size[1],
            };
            let mut c = TEAM_COLOURS[(u.team as usize).min(1)];
            if sim
                .groups()
                .get(u.group as usize)
                .is_some_and(|g| g.state == Morale::Broken)
            {
                // Routed units fade toward white.
                for ch in c.iter_mut().take(3) {
                    *ch += (1.0 - *ch) * 0.6;
                }
            }
            c[3] = if show { 1.0 } else { 0.0 };
            buf.extend_from_slice(&[
                1.0,
                0.0,
                0.0,
                p[0],
                0.0,
                1.0,
                0.0,
                p[1] + top + above,
                0.0,
                0.0,
                1.0,
                p[2],
            ]);
            buf.extend_from_slice(&c);
        }
        PackedFloat32Array::from(buf.as_slice())
    }

    /// MultiMesh buffer (transform + colour, 16 floats each) for the tracer rounds in flight
    /// (other rounds can't be seen), each stretched `length_m` along its velocity and coloured
    /// by its tracer (red, green or white). Instance count = size / 16.
    #[func]
    fn projectile_multimesh_buffer(&self, length_m: f32) -> PackedFloat32Array {
        const COLOURS: [[f32; 4]; 4] = [
            [0.0, 0.0, 0.0, 0.0],
            [1.0, 0.32, 0.12, 1.0],
            [0.35, 1.0, 0.3, 1.0],
            [1.0, 0.95, 0.85, 1.0],
        ];
        let Some(sim) = self.sim.as_ref() else {
            return PackedFloat32Array::new();
        };
        let mut buf = Vec::with_capacity(sim.projectile_positions().len() * 16);
        for ((p, v), tracer) in sim
            .projectile_positions()
            .iter()
            .zip(sim.projectile_velocities())
            .zip(sim.projectile_tracers())
            .filter(|(_, tracer)| **tracer > 0)
        {
            let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-3);
            let f = [v[0] / speed, v[1] / speed, v[2] / speed];
            let up = if f[1].abs() > 0.99 {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            };
            let side = normalise(cross(up, f));
            let up2 = cross(f, side);
            let l = length_m;
            buf.extend_from_slice(&[
                side[0],
                up2[0],
                f[0] * l,
                p[0],
                side[1],
                up2[1],
                f[1] * l,
                p[1],
                side[2],
                up2[2],
                f[2] * l,
                p[2],
            ]);
            buf.extend_from_slice(&COLOURS[(*tracer as usize).min(3)]);
        }
        PackedFloat32Array::from(buf.as_slice())
    }

    #[func]
    fn alive_count(&self, team: i64) -> i64 {
        self.sim
            .as_ref()
            .map_or(0, |s| s.alive_count(team.clamp(0, 255) as u8) as i64)
    }

    /// Counters since the start, plus timing of the last `step` call.
    #[func]
    fn stats(&self) -> VarDictionary {
        let mut d = VarDictionary::new();
        let Some(sim) = self.sim.as_ref() else {
            return d;
        };
        let st = sim.stats();
        d.set("ticks", st.ticks as i64);
        d.set("time", sim.time());
        d.set("shots", st.shots as i64);
        d.set("mines", st.mines as i64);
        d.set("hits", st.hits as i64);
        d.set("kills", st.kills as i64);
        d.set("penetrations", st.penetrations as i64);
        d.set("non_penetrations", st.non_penetrations as i64);
        d.set("ground_impacts", st.ground_impacts as i64);
        d.set("obstacle_hits", st.obstacle_hits as i64);
        d.set("paths", st.paths as i64);
        d.set("path_fails", st.path_fails as i64);
        d.set("path_nodes", st.path_nodes as i64);
        d.set("los_checks", st.los_checks as i64);
        d.set("projectiles", sim.projectile_positions().len() as i64);
        d.set("last_step_usec", self.last_step_usec);
        d
    }
}

fn class_name(c: UnitClass) -> &'static str {
    match c {
        UnitClass::Rifleman => "rifleman",
        UnitClass::MachineGunner => "machine_gunner",
        UnitClass::Mbt => "mbt",
        UnitClass::Ifv => "ifv",
        UnitClass::Apc => "apc",
    }
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalise(a: [f32; 3]) -> [f32; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-6);
    [a[0] / l, a[1] / l, a[2] / l]
}
