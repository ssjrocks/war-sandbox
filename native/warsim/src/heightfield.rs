// SPDX-License-Identifier: AGPL-3.0-or-later
//! Terrain heights on a regular grid, plus line-of-sight against them.

/// Heights in metres on a regular grid. Row-major: `heights[iz * width + ix]`.
#[derive(Clone, Debug)]
pub struct Heightfield {
    width: usize,
    depth: usize,
    cell: f32,
    origin_x: f32,
    origin_z: f32,
    heights: Vec<f32>,
    /// What stands on each sample's cell (empty: nothing): kind << 6 | height in whole metres,
    /// kind 0 open, 1 woods, 2 building (mapforge's obstacles.u8), 3 rubble (a ruin, from a
    /// scenario's works).
    obstacles: Vec<u8>,
    /// The going on each sample's cell (empty: open everywhere): 0 open, 1 road, 2 track, 3 water,
    /// 4 wetland (mapforge's going.u8); 5 trench, 6 dragon's teeth, 7 rubble, 8 barbed wire, 9 anti-tank
    /// ditch (a scenario's works).
    going: Vec<u8>,
}

/// What stands on the ground at a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obstacle {
    Open,
    Woods,
    Building,
}

/// Metres of woods below the canopy that a line of sight can't get through.
pub const WOODS_OPAQUE_M: f32 = 30.0;

impl Heightfield {
    /// `width` samples along X, `depth` along Z, `cell` metres apart, sample (0, 0) at
    /// (`origin_x`, `origin_z`).
    pub fn new(
        width: usize,
        depth: usize,
        cell: f32,
        origin_x: f32,
        origin_z: f32,
        heights: Vec<f32>,
    ) -> Result<Self, String> {
        if width < 2 || depth < 2 {
            return Err(format!(
                "heightfield must be at least 2x2 samples, got {width}x{depth}"
            ));
        }
        if !(cell.is_finite() && cell > 0.0) {
            return Err(format!("cell size must be positive, got {cell}"));
        }
        if heights.len() != width * depth {
            return Err(format!(
                "expected {} heights for {width}x{depth}, got {}",
                width * depth,
                heights.len()
            ));
        }
        if let Some(i) = heights.iter().position(|h| !h.is_finite()) {
            return Err(format!("height {i} is not a finite number"));
        }
        Ok(Self {
            width,
            depth,
            cell,
            origin_x,
            origin_z,
            heights,
            obstacles: Vec::new(),
            going: Vec::new(),
        })
    }

    /// Adds what stands on the ground: one byte per sample, kind << 6 | height in metres (kind 0 open,
    /// 1 woods, 2 building), row-major like the heights.
    pub fn set_obstacles(&mut self, obstacles: Vec<u8>) -> Result<(), String> {
        if obstacles.len() != self.width * self.depth {
            return Err(format!(
                "expected {} obstacle bytes for {}x{}, got {}",
                self.width * self.depth,
                self.width,
                self.depth,
                obstacles.len()
            ));
        }
        self.obstacles = obstacles;
        Ok(())
    }

    /// Adds the going for movement: one byte per sample (0 open, 1 road, 2 track, 3 water,
    /// 4 wetland), row-major like the heights.
    pub fn set_going(&mut self, going: Vec<u8>) -> Result<(), String> {
        if going.len() != self.width * self.depth {
            return Err(format!(
                "expected {} going bytes for {}x{}, got {}",
                self.width * self.depth,
                self.width,
                self.depth,
                going.len()
            ));
        }
        if let Some(i) = going.iter().position(|g| *g > 4) {
            return Err(format!("going byte {i} is {} (0 to 4 allowed)", going[i]));
        }
        self.going = going;
        Ok(())
    }

    /// The obstacle bytes (empty if the map has none).
    pub fn obstacles(&self) -> &[u8] {
        &self.obstacles
    }

    /// The going bytes (empty if the map has none).
    pub fn going(&self) -> &[u8] {
        &self.going
    }

    /// The going byte of the sample nearest (x, z): 0 (open) if the map has none.
    pub fn going_at(&self, x: f32, z: f32) -> u8 {
        if self.going.is_empty() {
            return 0;
        }
        let ix = ((x - self.origin_x) / self.cell)
            .round()
            .clamp(0.0, (self.width - 1) as f32);
        let iz = ((z - self.origin_z) / self.cell)
            .round()
            .clamp(0.0, (self.depth - 1) as f32);
        self.going[iz as usize * self.width + ix as usize]
    }

    /// The heights, row-major.
    pub fn heights(&self) -> &[f32] {
        &self.heights
    }

    /// Heights, obstacles and going to change (a scenario's works); the last two are made (all open)
    /// if the map has none.
    pub(crate) fn layers_mut(&mut self) -> (&mut [f32], &mut [u8], &mut [u8]) {
        let n = self.width * self.depth;
        if self.obstacles.is_empty() {
            self.obstacles = vec![0; n];
        }
        if self.going.is_empty() {
            self.going = vec![0; n];
        }
        (&mut self.heights, &mut self.obstacles, &mut self.going)
    }

    /// What stands at (x, z) and the height of its top above sea level (the nearest sample's cell).
    pub fn obstacle_at(&self, x: f32, z: f32) -> (Obstacle, f32) {
        if self.obstacles.is_empty() {
            return (Obstacle::Open, f32::NEG_INFINITY);
        }
        let ix = ((x - self.origin_x) / self.cell)
            .round()
            .clamp(0.0, (self.width - 1) as f32) as usize;
        let iz = ((z - self.origin_z) / self.cell)
            .round()
            .clamp(0.0, (self.depth - 1) as f32) as usize;
        let i = iz * self.width + ix;
        let b = self.obstacles[i];
        let kind = match b >> 6 {
            1 => Obstacle::Woods,
            // Rubble stops a line of sight or a round below its top, as the building did.
            2 | 3 => Obstacle::Building,
            _ => return (Obstacle::Open, f32::NEG_INFINITY),
        };
        (kind, self.heights[i] + (b & 63) as f32)
    }

    /// Grid centred on the world origin, heights from `f(x, z)` in world metres.
    pub fn from_fn(width: usize, depth: usize, cell: f32, f: impl Fn(f32, f32) -> f32) -> Self {
        let origin_x = -((width - 1) as f32) * cell * 0.5;
        let origin_z = -((depth - 1) as f32) * cell * 0.5;
        let mut heights = Vec::with_capacity(width * depth);
        for iz in 0..depth {
            for ix in 0..width {
                heights.push(f(origin_x + ix as f32 * cell, origin_z + iz as f32 * cell));
            }
        }
        Self::new(width, depth, cell, origin_x, origin_z, heights)
            .expect("valid generated heightfield")
    }

    /// Flat grid centred on the origin.
    pub fn flat(width: usize, depth: usize, cell: f32, height: f32) -> Self {
        Self::from_fn(width, depth, cell, |_, _| height)
    }

    /// Rolling hills used by tests, the benchmark and the Phase 0 test scene.
    pub fn test_hills(size_m: f32, cell: f32) -> Self {
        let n = ((size_m / cell).round() as usize).max(1) + 1;
        Self::from_fn(n, n, cell, |x, z| {
            20.0 * (x / 700.0).sin() * (z / 900.0).cos()
                + 8.0 * (x / 230.0 + z / 310.0).sin()
                + 3.0 * (x / 60.0).sin() * (z / 80.0).cos()
        })
    }

    pub fn width(&self) -> usize {
        self.width
    }
    pub fn depth(&self) -> usize {
        self.depth
    }
    pub fn cell(&self) -> f32 {
        self.cell
    }
    pub fn min_x(&self) -> f32 {
        self.origin_x
    }
    pub fn min_z(&self) -> f32 {
        self.origin_z
    }
    pub fn max_x(&self) -> f32 {
        self.origin_x + (self.width - 1) as f32 * self.cell
    }
    pub fn max_z(&self) -> f32 {
        self.origin_z + (self.depth - 1) as f32 * self.cell
    }

    pub fn contains(&self, x: f32, z: f32) -> bool {
        x >= self.min_x() && x <= self.max_x() && z >= self.min_z() && z <= self.max_z()
    }

    fn sample(&self, ix: usize, iz: usize) -> f32 {
        self.heights[iz * self.width + ix]
    }

    /// Bilinear height at a world position; positions outside are clamped to the edge.
    pub fn height_at(&self, x: f32, z: f32) -> f32 {
        let fx = ((x - self.origin_x) / self.cell).clamp(0.0, (self.width - 1) as f32);
        let fz = ((z - self.origin_z) / self.cell).clamp(0.0, (self.depth - 1) as f32);
        let ix = (fx as usize).min(self.width - 2);
        let iz = (fz as usize).min(self.depth - 2);
        let tx = fx - ix as f32;
        let tz = fz - iz as f32;
        let h00 = self.sample(ix, iz);
        let h10 = self.sample(ix + 1, iz);
        let h01 = self.sample(ix, iz + 1);
        let h11 = self.sample(ix + 1, iz + 1);
        let a = h00 + (h10 - h00) * tx;
        let b = h01 + (h11 - h01) * tx;
        a + (b - a) * tz
    }

    /// True if the straight line between two points stays above the terrain.
    /// Samples every half cell, so ridges narrower than that can be missed.
    pub fn line_of_sight(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        self.see_through(from, to) > 0.0
    }

    /// How much of a view from `from` to `to` gets through: 0 when the ground or a building is in the
    /// way, else 1 less the share of `WOODS_OPAQUE_M` metres of woods (below the canopy) it crosses.
    pub fn see_through(&self, from: [f32; 3], to: [f32; 3]) -> f32 {
        let dx = to[0] - from[0];
        let dz = to[2] - from[2];
        let dist = (dx * dx + dz * dz).sqrt();
        let steps = ((dist / (self.cell * 0.5)).ceil() as usize).max(1);
        let inv = 1.0 / steps as f32;
        let step_m = dist * inv;
        let mut woods = 0.0f32;
        for i in 1..steps {
            let t = i as f32 * inv;
            let x = from[0] + dx * t;
            let y = from[1] + (to[1] - from[1]) * t;
            let z = from[2] + dz * t;
            if self.height_at(x, z) > y {
                return 0.0;
            }
            match self.obstacle_at(x, z) {
                (Obstacle::Building, top) if y < top => return 0.0,
                (Obstacle::Woods, top) if y < top => {
                    woods += step_m;
                    if woods >= WOODS_OPAQUE_M {
                        return 0.0;
                    }
                }
                _ => {}
            }
        }
        1.0 - woods / WOODS_OPAQUE_M
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat 201 x 201 grid (1 m cells) with a 6 m building over x in [-5, 5], z in [-5, 5], and woods
    /// 20 m tall over x in [`woods_from`, `woods_to`].
    fn with_obstacles(woods_from: f32, woods_to: f32) -> Heightfield {
        let mut h = Heightfield::flat(201, 201, 1.0, 0.0);
        let mut o = vec![0u8; 201 * 201];
        for iz in 0..201 {
            for ix in 0..201 {
                let (x, z) = (ix as f32 - 100.0, iz as f32 - 100.0);
                if x.abs() <= 5.0 && z.abs() <= 5.0 {
                    o[iz * 201 + ix] = (2 << 6) | 6;
                } else if x >= woods_from && x <= woods_to {
                    o[iz * 201 + ix] = (1 << 6) | 20;
                }
            }
        }
        h.set_obstacles(o).unwrap();
        h
    }

    #[test]
    fn buildings_block_and_woods_thin_the_view() {
        let h = with_obstacles(30.0, 45.0);
        assert_eq!(h.obstacle_at(0.0, 0.0), (Obstacle::Building, 6.0));
        assert_eq!(h.obstacle_at(40.0, 50.0), (Obstacle::Woods, 20.0));
        assert_eq!(h.obstacle_at(-50.0, 50.0).0, Obstacle::Open);
        // Through the building at eye height: nothing; over its roof: clear.
        assert_eq!(h.see_through([-50.0, 1.6, 0.0], [50.0, 1.6, 0.0]), 0.0);
        assert_eq!(h.see_through([-50.0, 10.0, 0.0], [25.0, 10.0, 0.0]), 1.0); // short of the woods
        // 15 m of woods (x 30 to 45) along a line clear of the building: half the view.
        let v = h.see_through([0.0, 1.6, 50.0], [80.0, 1.6, 50.0]);
        assert!((v - 0.5).abs() < 0.05, "{v}");
        // Over the canopy: clear.
        assert_eq!(h.see_through([0.0, 25.0, 50.0], [80.0, 25.0, 50.0]), 1.0);
        // 40 m of woods: nothing.
        let deep = with_obstacles(20.0, 60.0);
        assert_eq!(deep.see_through([0.0, 1.6, 50.0], [80.0, 1.6, 50.0]), 0.0);
        assert!(!deep.line_of_sight([0.0, 1.6, 50.0], [80.0, 1.6, 50.0]));
        assert!(
            Heightfield::flat(3, 3, 1.0, 0.0)
                .set_obstacles(vec![0; 8])
                .is_err()
        );
    }

    #[test]
    fn rejects_bad_input() {
        assert!(Heightfield::new(1, 5, 1.0, 0.0, 0.0, vec![0.0; 5]).is_err());
        assert!(Heightfield::new(2, 2, 0.0, 0.0, 0.0, vec![0.0; 4]).is_err());
        assert!(Heightfield::new(2, 2, 1.0, 0.0, 0.0, vec![0.0; 3]).is_err());
        assert!(Heightfield::new(2, 2, 1.0, 0.0, 0.0, vec![0.0, f32::NAN, 0.0, 0.0]).is_err());
    }

    #[test]
    fn centred_extent() {
        let hf = Heightfield::flat(101, 51, 2.0, 0.0);
        assert_eq!((hf.min_x(), hf.max_x()), (-100.0, 100.0));
        assert_eq!((hf.min_z(), hf.max_z()), (-50.0, 50.0));
    }

    #[test]
    fn bilinear_and_clamped() {
        // 2x2 grid at x,z in {0,10}: heights 0,10 / 20,30
        let hf = Heightfield::new(2, 2, 10.0, 0.0, 0.0, vec![0.0, 10.0, 20.0, 30.0]).unwrap();
        assert_eq!(hf.height_at(0.0, 0.0), 0.0);
        assert_eq!(hf.height_at(10.0, 10.0), 30.0);
        assert!((hf.height_at(5.0, 5.0) - 15.0).abs() < 1e-5);
        assert_eq!(hf.height_at(-50.0, -50.0), 0.0);
        assert_eq!(hf.height_at(99.0, 99.0), 30.0);
    }

    #[test]
    fn line_of_sight_flat_and_ridge() {
        let flat = Heightfield::flat(201, 201, 1.0, 0.0);
        assert!(flat.line_of_sight([-80.0, 1.6, 0.0], [80.0, 1.0, 0.0]));

        // 10 m ridge along x = 0
        let ridge =
            Heightfield::from_fn(201, 201, 1.0, |x, _| if x.abs() < 2.0 { 10.0 } else { 0.0 });
        assert!(!ridge.line_of_sight([-80.0, 1.6, 0.0], [80.0, 1.0, 0.0]));
        // high enough to see over it
        assert!(ridge.line_of_sight([-80.0, 30.0, 0.0], [80.0, 30.0, 0.0]));
    }
}
