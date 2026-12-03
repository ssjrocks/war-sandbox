// SPDX-License-Identifier: AGPL-3.0-or-later
//! Godot binding for warsim. GDScript creates a `WarSim`, steps it and reads back buffers
//! ready to drop into a MultiMesh.

use godot::prelude::*;
use warsim::{Heightfield, Sim, SimConfig};

struct WarsimExtension;

#[gdextension]
unsafe impl ExtensionLibrary for WarsimExtension {}

const TEAM_COLOURS: [[f32; 4]; 2] = [[0.25, 0.45, 0.95, 1.0], [0.9, 0.25, 0.2, 1.0]];

/// A running battle simulation.
#[derive(GodotClass)]
#[class(base = RefCounted, init)]
pub struct WarSim {
    sim: Option<Sim>,
    last_step_usec: i64,
}

#[godot_api]
impl WarSim {
    /// Version of the simulation library.
    #[func]
    fn version() -> GString {
        GString::from(warsim::VERSION)
    }

    /// New battle on procedural rolling hills `size_m` across with samples every `cell_m`.
    #[func]
    fn create_test_world(&mut self, size_m: f32, cell_m: f32, seed: i64) {
        let terrain = Heightfield::test_hills(size_m.max(10.0), cell_m.max(0.5));
        self.sim = Some(Sim::new(SimConfig::default(), terrain, seed as u64));
    }

    /// New battle on given heights: `depth` rows of `width` samples, `cell_m` apart, with sample
    /// (0, 0) at world (`origin_x`, `origin_z`) — the same layout mapforge writes.
    /// Returns false (and reports why) if the data doesn't fit.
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
                self.sim = Some(Sim::new(SimConfig::default(), terrain, seed as u64));
                true
            }
            Err(e) => {
                godot_error!("WarSim.create_world: {e}");
                false
            }
        }
    }

    /// Two opposing lines of riflemen across X.
    #[func]
    fn spawn_lines(&mut self, per_team: i64, separation_m: f32, front_m: f32) {
        if let Some(sim) = self.sim.as_mut() {
            sim.spawn_lines(per_team.max(0) as usize, separation_m, front_m);
        }
    }

    /// Runs `ticks` simulation ticks.
    #[func]
    fn step(&mut self, ticks: i64) {
        let Some(sim) = self.sim.as_mut() else { return };
        let t = std::time::Instant::now();
        for _ in 0..ticks.max(0) {
            sim.step();
        }
        self.last_step_usec = t.elapsed().as_micros() as i64;
    }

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
        sim.positions()
            .iter()
            .map(|p| Vector3::new(p[0], p[1], p[2]))
            .collect()
    }

    /// MultiMesh buffer (transform + colour, 16 floats each) for all units; dead units are
    /// shrunk to nothing.
    #[func]
    fn unit_multimesh_buffer(&self, height_offset: f32) -> PackedFloat32Array {
        let Some(sim) = self.sim.as_ref() else {
            return PackedFloat32Array::new();
        };
        let mut buf = Vec::with_capacity(sim.unit_count() * 16);
        for ((p, &team), &alive) in sim.positions().iter().zip(sim.teams()).zip(sim.alive()) {
            let s = if alive { 1.0 } else { 0.0 };
            let c = TEAM_COLOURS[(team as usize).min(1)];
            buf.extend_from_slice(&[
                s,
                0.0,
                0.0,
                p[0],
                0.0,
                s,
                0.0,
                p[1] + height_offset,
                0.0,
                0.0,
                s,
                p[2],
            ]);
            buf.extend_from_slice(&c);
        }
        PackedFloat32Array::from(buf.as_slice())
    }

    /// MultiMesh buffer (transform only, 12 floats each) for projectiles, stretched along their
    /// velocity like tracers.
    #[func]
    fn projectile_multimesh_buffer(&self, length_m: f32) -> PackedFloat32Array {
        let Some(sim) = self.sim.as_ref() else {
            return PackedFloat32Array::new();
        };
        let mut buf = Vec::with_capacity(sim.projectile_positions().len() * 12);
        for (p, v) in sim
            .projectile_positions()
            .iter()
            .zip(sim.projectile_velocities())
        {
            let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-3);
            let f = [v[0] / speed, v[1] / speed, v[2] / speed];
            // Basis columns: X = side, Y = up-ish, Z = along velocity scaled to tracer length.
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
        }
        PackedFloat32Array::from(buf.as_slice())
    }

    /// Team of each unit (0 or 1), in spawn order.
    #[func]
    fn unit_teams(&self) -> PackedByteArray {
        let Some(sim) = self.sim.as_ref() else {
            return PackedByteArray::new();
        };
        PackedByteArray::from(sim.teams())
    }

    /// 1 for each living unit, 0 for each dead one, in spawn order.
    #[func]
    fn unit_alive(&self) -> PackedByteArray {
        let Some(sim) = self.sim.as_ref() else {
            return PackedByteArray::new();
        };
        sim.alive().iter().map(|&a| a as u8).collect()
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
        d.set("hits", st.hits as i64);
        d.set("kills", st.kills as i64);
        d.set("ground_impacts", st.ground_impacts as i64);
        d.set("los_checks", st.los_checks as i64);
        d.set("projectiles", sim.projectile_positions().len() as i64);
        d.set("last_step_usec", self.last_step_usec);
        d
    }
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
