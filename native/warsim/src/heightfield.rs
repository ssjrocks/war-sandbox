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
}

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
        })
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
        let dx = to[0] - from[0];
        let dz = to[2] - from[2];
        let dist = (dx * dx + dz * dz).sqrt();
        let steps = ((dist / (self.cell * 0.5)).ceil() as usize).max(1);
        let inv = 1.0 / steps as f32;
        for i in 1..steps {
            let t = i as f32 * inv;
            let x = from[0] + dx * t;
            let y = from[1] + (to[1] - from[1]) * t;
            let z = from[2] + dz * t;
            if self.height_at(x, z) > y {
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
