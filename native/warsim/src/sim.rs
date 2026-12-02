// SPDX-License-Identifier: AGPL-3.0-or-later
//! The battle simulation: units, targeting, projectiles, damage.
//!
//! Phase 0 version: every unit is a rifleman, two teams, no orders yet. Data is kept in flat
//! arrays (structure of arrays) so it scales to thousands of units and projectiles.

use crate::Heightfield;
use crate::rng::Rng;

pub const GRAVITY: f32 = 9.81;
const NO_TARGET: u32 = u32::MAX;
/// How many nearest enemies a unit checks line of sight to when looking for a target.
const TARGET_CANDIDATES: usize = 4;

#[derive(Clone, Debug)]
pub struct SimConfig {
    /// Seconds per tick (0.05 = 20 Hz).
    pub tick: f32,
    /// Projectile integration steps per tick.
    pub projectile_substeps: u32,
    pub engage_range: f32,
    pub retarget_interval: f32,
    /// Mean seconds between shots while engaged.
    pub fire_interval: f32,
    pub muzzle_velocity: f32,
    /// Drag constant k in a = -k |v| v (1/m). 0.0015 ≈ 5.56 mm ball losing half its speed by ~450 m.
    pub drag_k: f32,
    /// One-sigma aiming error in milliradians.
    pub dispersion_mrad: f32,
    pub damage: f32,
    pub unit_speed: f32,
    pub eye_height: f32,
    /// Hit sphere centred `hit_height` above the unit's feet.
    pub hit_radius: f32,
    pub hit_height: f32,
    pub projectile_ttl: f32,
    pub grid_cell: f32,
}

impl Default for SimConfig {
    fn default() -> Self {
        Self {
            tick: 0.05,
            projectile_substeps: 4,
            engage_range: 800.0,
            retarget_interval: 1.0,
            fire_interval: 0.4,
            muzzle_velocity: 900.0,
            drag_k: 0.0015,
            dispersion_mrad: 2.5,
            damage: 35.0,
            unit_speed: 1.5,
            eye_height: 1.6,
            hit_radius: 0.45,
            hit_height: 1.0,
            projectile_ttl: 4.0,
            grid_cell: 100.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub ticks: u64,
    pub shots: u64,
    pub hits: u64,
    pub kills: u64,
    pub ground_impacts: u64,
    pub expired: u64,
    pub los_checks: u64,
}

/// Uniform grid over the map holding unit indices, rebuilt each tick (counting sort).
#[derive(Debug, Default)]
struct Grid {
    cell: f32,
    min_x: f32,
    min_z: f32,
    nx: usize,
    nz: usize,
    start: Vec<u32>,
    items: Vec<u32>,
}

impl Grid {
    fn new(terrain: &Heightfield, cell: f32) -> Self {
        let nx = (((terrain.max_x() - terrain.min_x()) / cell).ceil() as usize).max(1);
        let nz = (((terrain.max_z() - terrain.min_z()) / cell).ceil() as usize).max(1);
        Self {
            cell,
            min_x: terrain.min_x(),
            min_z: terrain.min_z(),
            nx,
            nz,
            start: vec![0; nx * nz + 1],
            items: Vec::new(),
        }
    }

    fn cell_of(&self, x: f32, z: f32) -> (usize, usize) {
        let ix = ((x - self.min_x) / self.cell)
            .floor()
            .clamp(0.0, (self.nx - 1) as f32) as usize;
        let iz = ((z - self.min_z) / self.cell)
            .floor()
            .clamp(0.0, (self.nz - 1) as f32) as usize;
        (ix, iz)
    }

    fn rebuild(&mut self, pos: &[[f32; 3]], alive: &[bool]) {
        self.start.iter_mut().for_each(|s| *s = 0);
        for (p, _) in pos.iter().zip(alive).filter(|(_, a)| **a) {
            let (ix, iz) = self.cell_of(p[0], p[2]);
            self.start[iz * self.nx + ix + 1] += 1;
        }
        for i in 1..self.start.len() {
            self.start[i] += self.start[i - 1];
        }
        self.items.resize(*self.start.last().unwrap() as usize, 0);
        let mut fill = self.start.clone();
        for (i, (p, _)) in pos.iter().zip(alive).enumerate().filter(|(_, (_, a))| **a) {
            let (ix, iz) = self.cell_of(p[0], p[2]);
            let c = iz * self.nx + ix;
            self.items[fill[c] as usize] = i as u32;
            fill[c] += 1;
        }
    }

    fn cell_items(&self, ix: usize, iz: usize) -> &[u32] {
        let c = iz * self.nx + ix;
        &self.items[self.start[c] as usize..self.start[c + 1] as usize]
    }

    /// Calls `f` for every unit in cells overlapping the square around (x, z).
    fn for_each_near(&self, x: f32, z: f32, r: f32, mut f: impl FnMut(u32)) {
        let (x0, z0) = self.cell_of(x - r, z - r);
        let (x1, z1) = self.cell_of(x + r, z + r);
        for iz in z0..=z1 {
            for ix in x0..=x1 {
                for &u in self.cell_items(ix, iz) {
                    f(u);
                }
            }
        }
    }
}

pub struct Sim {
    cfg: SimConfig,
    terrain: Heightfield,
    rng: Rng,
    time: f64,
    // Units
    pos: Vec<[f32; 3]>,
    team: Vec<u8>,
    hp: Vec<f32>,
    alive: Vec<bool>,
    target: Vec<u32>,
    retarget_in: Vec<f32>,
    cooldown: Vec<f32>,
    // Projectiles
    p_pos: Vec<[f32; 3]>,
    p_vel: Vec<[f32; 3]>,
    p_ttl: Vec<f32>,
    p_team: Vec<u8>,
    grid: Grid,
    stats: Stats,
}

impl Sim {
    pub fn new(cfg: SimConfig, terrain: Heightfield, seed: u64) -> Self {
        let grid = Grid::new(&terrain, cfg.grid_cell);
        Self {
            cfg,
            terrain,
            rng: Rng::new(seed),
            time: 0.0,
            pos: Vec::new(),
            team: Vec::new(),
            hp: Vec::new(),
            alive: Vec::new(),
            target: Vec::new(),
            retarget_in: Vec::new(),
            cooldown: Vec::new(),
            p_pos: Vec::new(),
            p_vel: Vec::new(),
            p_ttl: Vec::new(),
            p_team: Vec::new(),
            grid,
            stats: Stats::default(),
        }
    }

    pub fn config(&self) -> &SimConfig {
        &self.cfg
    }
    pub fn terrain(&self) -> &Heightfield {
        &self.terrain
    }
    pub fn time(&self) -> f64 {
        self.time
    }
    pub fn stats(&self) -> Stats {
        self.stats
    }
    pub fn unit_count(&self) -> usize {
        self.pos.len()
    }
    pub fn positions(&self) -> &[[f32; 3]] {
        &self.pos
    }
    pub fn teams(&self) -> &[u8] {
        &self.team
    }
    pub fn alive(&self) -> &[bool] {
        &self.alive
    }
    pub fn alive_count(&self, team: u8) -> usize {
        self.team
            .iter()
            .zip(&self.alive)
            .filter(|(t, a)| **t == team && **a)
            .count()
    }
    pub fn projectile_positions(&self) -> &[[f32; 3]] {
        &self.p_pos
    }
    pub fn projectile_velocities(&self) -> &[[f32; 3]] {
        &self.p_vel
    }

    /// Adds a unit standing on the terrain at (x, z). Returns its index.
    pub fn spawn(&mut self, team: u8, x: f32, z: f32) -> u32 {
        let i = self.pos.len() as u32;
        let stagger = self.rng.range(0.0, self.cfg.retarget_interval);
        self.pos.push([x, self.terrain.height_at(x, z), z]);
        self.team.push(team);
        self.hp.push(100.0);
        self.alive.push(true);
        self.target.push(NO_TARGET);
        self.retarget_in.push(stagger);
        self.cooldown
            .push(self.rng.range(0.0, self.cfg.fire_interval));
        i
    }

    /// Two opposing lines facing each other across X: team 0 west, team 1 east.
    pub fn spawn_lines(&mut self, per_team: usize, separation: f32, front: f32) {
        for team in 0..2u8 {
            let x = if team == 0 {
                -separation * 0.5
            } else {
                separation * 0.5
            };
            for k in 0..per_team {
                let z = -front * 0.5 + front * (k as f32 + 0.5) / per_team as f32;
                let jx = self.rng.range(-15.0, 15.0);
                let jz = self.rng.range(-2.0, 2.0);
                self.spawn(team, x + jx, z + jz);
            }
        }
    }

    /// Advances the simulation by one tick.
    pub fn step(&mut self) {
        self.grid.rebuild(&self.pos, &self.alive);
        self.update_targets();
        self.move_and_fire();
        self.update_projectiles();
        self.time += self.cfg.tick as f64;
        self.stats.ticks += 1;
    }

    fn eye(&self, i: usize) -> [f32; 3] {
        let p = self.pos[i];
        [p[0], p[1] + self.cfg.eye_height, p[2]]
    }

    fn update_targets(&mut self) {
        let dt = self.cfg.tick;
        let range = self.cfg.engage_range;
        for i in 0..self.pos.len() {
            if !self.alive[i] {
                continue;
            }
            let t = self.target[i];
            let target_lost = t != NO_TARGET && !self.alive[t as usize];
            self.retarget_in[i] -= dt;
            if self.retarget_in[i] > 0.0 && !target_lost {
                continue;
            }
            self.retarget_in[i] = self.cfg.retarget_interval;

            // Nearest few enemies within range, closest first.
            let me = self.pos[i];
            let my_team = self.team[i];
            let mut best: [(f32, u32); TARGET_CANDIDATES] =
                [(f32::MAX, NO_TARGET); TARGET_CANDIDATES];
            let (pos, team) = (&self.pos, &self.team);
            self.grid.for_each_near(me[0], me[2], range, |u| {
                if team[u as usize] == my_team {
                    return;
                }
                let q = pos[u as usize];
                let d2 = (q[0] - me[0]).powi(2) + (q[2] - me[2]).powi(2);
                if d2 > range * range || d2 >= best[TARGET_CANDIDATES - 1].0 {
                    return;
                }
                let mut k = TARGET_CANDIDATES - 1;
                while k > 0 && best[k - 1].0 > d2 {
                    best[k] = best[k - 1];
                    k -= 1;
                }
                best[k] = (d2, u);
            });

            let eye = self.eye(i);
            self.target[i] = NO_TARGET;
            for &(_, u) in best.iter().take_while(|(_, u)| *u != NO_TARGET) {
                let q = self.pos[u as usize];
                self.stats.los_checks += 1;
                if self
                    .terrain
                    .line_of_sight(eye, [q[0], q[1] + self.cfg.hit_height, q[2]])
                {
                    self.target[i] = u;
                    break;
                }
            }
        }
    }

    fn move_and_fire(&mut self) {
        let dt = self.cfg.tick;
        for i in 0..self.pos.len() {
            if !self.alive[i] {
                continue;
            }
            let t = self.target[i];
            if t != NO_TARGET && self.alive[t as usize] {
                self.cooldown[i] -= dt;
                if self.cooldown[i] <= 0.0 {
                    self.fire(i, t as usize);
                    self.cooldown[i] = self.cfg.fire_interval * self.rng.range(0.7, 1.3);
                }
            } else {
                // Advance toward the enemy side until something is in sight.
                let dir = if self.team[i] == 0 { 1.0 } else { -1.0 };
                let x = (self.pos[i][0] + dir * self.cfg.unit_speed * dt)
                    .clamp(self.terrain.min_x(), self.terrain.max_x());
                let z = self.pos[i][2];
                self.pos[i] = [x, self.terrain.height_at(x, z), z];
            }
        }
    }

    /// Aim at the target's centre with gravity-drop compensation (drag included) plus random error.
    fn fire(&mut self, shooter: usize, target: usize) {
        let from = self.eye(shooter);
        let q = self.pos[target];
        let to = [q[0], q[1] + self.cfg.hit_height, q[2]];
        let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
        let range = (dx * dx + dz * dz).sqrt().max(0.1);
        let v = self.cfg.muzzle_velocity;
        let k = self.cfg.drag_k;
        // Time of flight with drag: x(t) = ln(1 + k v t) / k  =>  t = (e^{kR} - 1) / (k v).
        let tof = if k > 0.0 {
            ((k * range).exp() - 1.0) / (k * v)
        } else {
            range / v
        };
        let drop = 0.5 * GRAVITY * tof * tof;
        let err = self.cfg.dispersion_mrad * 1e-3;
        let pitch = (dy + drop).atan2(range) + self.rng.normal() * err;
        let yaw = dz.atan2(dx) + self.rng.normal() * err;
        let vel = [
            v * pitch.cos() * yaw.cos(),
            v * pitch.sin(),
            v * pitch.cos() * yaw.sin(),
        ];
        self.spawn_projectile(from, vel, self.team[shooter]);
        self.stats.shots += 1;
    }

    pub(crate) fn spawn_projectile(&mut self, pos: [f32; 3], vel: [f32; 3], team: u8) {
        self.p_pos.push(pos);
        self.p_vel.push(vel);
        self.p_ttl.push(self.cfg.projectile_ttl);
        self.p_team.push(team);
    }

    fn update_projectiles(&mut self) {
        let dt = self.cfg.tick;
        let n_sub = self.cfg.projectile_substeps.max(1);
        let h = dt / n_sub as f32;
        let k = self.cfg.drag_k;
        let mut j = 0;
        while j < self.p_pos.len() {
            let mut remove = false;
            let mut p = self.p_pos[j];
            let mut v = self.p_vel[j];
            for _ in 0..n_sub {
                let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                v = [
                    v[0] - k * speed * v[0] * h,
                    v[1] - (GRAVITY + k * speed * v[1]) * h,
                    v[2] - k * speed * v[2] * h,
                ];
                let np = [p[0] + v[0] * h, p[1] + v[1] * h, p[2] + v[2] * h];
                if let Some(u) = self.find_hit(p, np, self.p_team[j]) {
                    self.apply_hit(u);
                    remove = true;
                    break;
                }
                if !self.terrain.contains(np[0], np[2]) {
                    self.stats.expired += 1;
                    remove = true;
                    break;
                }
                if np[1] < self.terrain.height_at(np[0], np[2]) {
                    self.stats.ground_impacts += 1;
                    remove = true;
                    break;
                }
                p = np;
            }
            self.p_ttl[j] -= dt;
            if !remove && self.p_ttl[j] <= 0.0 {
                self.stats.expired += 1;
                remove = true;
            }
            if remove {
                self.p_pos.swap_remove(j);
                self.p_vel.swap_remove(j);
                self.p_ttl.swap_remove(j);
                self.p_team.swap_remove(j);
            } else {
                self.p_pos[j] = p;
                self.p_vel[j] = v;
                j += 1;
            }
        }
    }

    /// First enemy (by grid order) whose hit sphere the segment a→b passes through.
    fn find_hit(&self, a: [f32; 3], b: [f32; 3], team: u8) -> Option<usize> {
        let r = self.cfg.hit_radius;
        let mid = [(a[0] + b[0]) * 0.5, (a[2] + b[2]) * 0.5];
        let half = ((b[0] - a[0]).powi(2) + (b[2] - a[2]).powi(2)).sqrt() * 0.5 + r;
        let mut hit = None;
        self.grid.for_each_near(mid[0], mid[1], half, |u| {
            let u = u as usize;
            if hit.is_some() || self.team[u] == team || !self.alive[u] {
                return;
            }
            let q = self.pos[u];
            let c = [q[0], q[1] + self.cfg.hit_height, q[2]];
            if segment_point_dist2(a, b, c) <= r * r {
                hit = Some(u);
            }
        });
        hit
    }

    fn apply_hit(&mut self, u: usize) {
        self.stats.hits += 1;
        self.hp[u] -= self.cfg.damage;
        if self.hp[u] <= 0.0 && self.alive[u] {
            self.alive[u] = false;
            self.stats.kills += 1;
        }
    }
}

fn segment_point_dist2(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> f32 {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let len2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    let t = if len2 > 0.0 {
        ((ac[0] * ab[0] + ac[1] * ab[1] + ac[2] * ab[2]) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let d = [ac[0] - ab[0] * t, ac[1] - ab[1] * t, ac[2] - ab[2] * t];
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat_sim(cfg: SimConfig) -> Sim {
        Sim::new(cfg, Heightfield::flat(1001, 1001, 2.0, 0.0), 1)
    }

    #[test]
    fn same_seed_same_battle() {
        let run = || {
            let mut s = Sim::new(
                SimConfig::default(),
                Heightfield::test_hills(2000.0, 4.0),
                99,
            );
            s.spawn_lines(60, 500.0, 400.0);
            for _ in 0..400 {
                s.step();
            }
            (s.stats(), s.positions().to_vec(), s.alive().to_vec())
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn projectile_drops_like_gravity_without_drag() {
        let cfg = SimConfig {
            drag_k: 0.0,
            projectile_substeps: 8,
            ..SimConfig::default()
        };
        let mut s = flat_sim(cfg);
        s.spawn_projectile([-900.0, 100.0, 0.0], [800.0, 0.0, 0.0], 0);
        for _ in 0..10 {
            s.step(); // 0.5 s
        }
        let p = s.projectile_positions()[0];
        let expected_drop = 0.5 * GRAVITY * 0.25;
        assert!((p[0] - (-900.0 + 400.0)).abs() < 0.5, "x = {}", p[0]);
        assert!(
            ((100.0 - p[1]) - expected_drop).abs() < 0.05 * expected_drop,
            "y = {}",
            p[1]
        );
    }

    #[test]
    fn drag_slows_bullets() {
        let mut s = flat_sim(SimConfig::default());
        s.spawn_projectile([-900.0, 100.0, 0.0], [900.0, 0.0, 0.0], 0);
        for _ in 0..10 {
            s.step();
        }
        let v = s.projectile_velocities()[0];
        let speed = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        // a = -k v^2  =>  v(t) = v0 / (1 + k v0 t) = 900 / (1 + 0.0015 * 900 * 0.5) ≈ 538 m/s
        assert!((speed - 538.0).abs() < 10.0, "speed {speed}");
    }

    #[test]
    fn squads_in_the_open_fight() {
        let mut s = flat_sim(SimConfig::default());
        s.spawn_lines(10, 300.0, 100.0);
        for _ in 0..600 {
            s.step(); // 30 s
        }
        let st = s.stats();
        assert!(st.shots > 100, "{st:?}");
        assert!(st.hits > 10, "{st:?}");
        assert!(st.kills > 0, "{st:?}");
        assert_eq!(st.kills as usize, 20 - s.alive_count(0) - s.alive_count(1));
    }

    #[test]
    fn ridge_blocks_fire() {
        // 25 m ridge between the lines; units stop at the ridge foot (they only advance in X
        // when nothing is visible), so run briefly while they are still apart.
        let terrain = Heightfield::from_fn(1001, 1001, 2.0, |x, _| (25.0 - x.abs() * 0.5).max(0.0));
        let mut s = Sim::new(SimConfig::default(), terrain, 3);
        s.spawn_lines(10, 400.0, 100.0);
        for _ in 0..100 {
            s.step(); // 5 s, lines move only ~7.5 m
        }
        assert_eq!(s.stats().shots, 0);
        assert!(s.stats().los_checks > 0);
    }
}
