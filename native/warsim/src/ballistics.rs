// SPDX-License-Identifier: AGPL-3.0-or-later
//! Exterior ballistics: the standard drag functions (G1, G7), the air, one integration step shared by
//! flying projectiles and fire control, and aim tables (time of flight and drop by range).
//!
//! Drag deceleration for a standard-shape drag function: a = (π/8)·ρ·Cd(M)·v² / BC, with the
//! ballistic coefficient BC in kg/m² (sectional density over form factor). Rounds without a
//! published BC (tank darts) use a plain constant: a = k·v².

use crate::sim::GRAVITY;

/// G1 standard projectile drag coefficient by Mach number (US Army BRL data, public domain), as
/// transcribed in py-ballisticcalc's `drag_tables.py` (TableG1).
pub const G1: &[(f32, f32)] = &[
    (0.00, 0.2629),
    (0.05, 0.2558),
    (0.10, 0.2487),
    (0.15, 0.2413),
    (0.20, 0.2344),
    (0.25, 0.2278),
    (0.30, 0.2214),
    (0.35, 0.2155),
    (0.40, 0.2104),
    (0.45, 0.2061),
    (0.50, 0.2032),
    (0.55, 0.2020),
    (0.60, 0.2034),
    (0.70, 0.2165),
    (0.725, 0.2230),
    (0.75, 0.2313),
    (0.775, 0.2417),
    (0.80, 0.2546),
    (0.825, 0.2706),
    (0.85, 0.2901),
    (0.875, 0.3136),
    (0.90, 0.3415),
    (0.925, 0.3734),
    (0.95, 0.4084),
    (0.975, 0.4448),
    (1.0, 0.4805),
    (1.025, 0.5136),
    (1.05, 0.5427),
    (1.075, 0.5677),
    (1.10, 0.5883),
    (1.125, 0.6053),
    (1.15, 0.6191),
    (1.20, 0.6393),
    (1.25, 0.6518),
    (1.30, 0.6589),
    (1.35, 0.6621),
    (1.40, 0.6625),
    (1.45, 0.6607),
    (1.50, 0.6573),
    (1.55, 0.6528),
    (1.60, 0.6474),
    (1.65, 0.6413),
    (1.70, 0.6347),
    (1.75, 0.6280),
    (1.80, 0.6210),
    (1.85, 0.6141),
    (1.90, 0.6072),
    (1.95, 0.6003),
    (2.00, 0.5934),
    (2.05, 0.5867),
    (2.10, 0.5804),
    (2.15, 0.5743),
    (2.20, 0.5685),
    (2.25, 0.5630),
    (2.30, 0.5577),
    (2.35, 0.5527),
    (2.40, 0.5481),
    (2.45, 0.5438),
    (2.50, 0.5397),
    (2.60, 0.5325),
    (2.70, 0.5264),
    (2.80, 0.5211),
    (2.90, 0.5168),
    (3.00, 0.5133),
    (3.10, 0.5105),
    (3.20, 0.5084),
    (3.30, 0.5067),
    (3.40, 0.5054),
    (3.50, 0.5040),
    (3.60, 0.5030),
    (3.70, 0.5022),
    (3.80, 0.5016),
    (3.90, 0.5010),
    (4.00, 0.5006),
    (4.20, 0.4998),
    (4.40, 0.4995),
    (4.60, 0.4992),
    (4.80, 0.4990),
    (5.00, 0.4988),
];

/// G7 standard projectile (long boat-tail) drag coefficient by Mach number; same source (TableG7).
#[allow(clippy::approx_constant)] // 0.3010 at Mach 1.95 is table data, not log10(2)
pub const G7: &[(f32, f32)] = &[
    (0.00, 0.1198),
    (0.05, 0.1197),
    (0.10, 0.1196),
    (0.15, 0.1194),
    (0.20, 0.1193),
    (0.25, 0.1194),
    (0.30, 0.1194),
    (0.35, 0.1194),
    (0.40, 0.1193),
    (0.45, 0.1193),
    (0.50, 0.1194),
    (0.55, 0.1193),
    (0.60, 0.1194),
    (0.65, 0.1197),
    (0.70, 0.1202),
    (0.725, 0.1207),
    (0.75, 0.1215),
    (0.775, 0.1226),
    (0.80, 0.1242),
    (0.825, 0.1266),
    (0.85, 0.1306),
    (0.875, 0.1368),
    (0.90, 0.1464),
    (0.925, 0.1660),
    (0.95, 0.2054),
    (0.975, 0.2993),
    (1.0, 0.3803),
    (1.025, 0.4015),
    (1.05, 0.4043),
    (1.075, 0.4034),
    (1.10, 0.4014),
    (1.125, 0.3987),
    (1.15, 0.3955),
    (1.20, 0.3884),
    (1.25, 0.3810),
    (1.30, 0.3732),
    (1.35, 0.3657),
    (1.40, 0.3580),
    (1.50, 0.3440),
    (1.55, 0.3376),
    (1.60, 0.3315),
    (1.65, 0.3260),
    (1.70, 0.3209),
    (1.75, 0.3160),
    (1.80, 0.3117),
    (1.85, 0.3078),
    (1.90, 0.3042),
    (1.95, 0.3010),
    (2.00, 0.2980),
    (2.05, 0.2951),
    (2.10, 0.2922),
    (2.15, 0.2892),
    (2.20, 0.2864),
    (2.25, 0.2835),
    (2.30, 0.2807),
    (2.35, 0.2779),
    (2.40, 0.2752),
    (2.45, 0.2725),
    (2.50, 0.2697),
    (2.55, 0.2670),
    (2.60, 0.2643),
    (2.65, 0.2615),
    (2.70, 0.2588),
    (2.75, 0.2561),
    (2.80, 0.2533),
    (2.85, 0.2506),
    (2.90, 0.2479),
    (2.95, 0.2451),
    (3.00, 0.2424),
    (3.10, 0.2368),
    (3.20, 0.2313),
    (3.30, 0.2258),
    (3.40, 0.2205),
    (3.50, 0.2154),
    (3.60, 0.2106),
    (3.70, 0.2060),
    (3.80, 0.2017),
    (3.90, 0.1975),
    (4.00, 0.1935),
    (4.20, 0.1861),
    (4.40, 0.1793),
    (4.60, 0.1730),
    (4.80, 0.1672),
    (5.00, 0.1618),
];

/// Published ballistic coefficients are in lb/in²; the simulation uses kg/m².
pub const BC_LB_PER_IN2_TO_KG_PER_M2: f32 = 703.069_6;

/// Drag coefficient of a standard projectile at a Mach number (linear between table rows, held
/// at the ends).
pub fn drag_coefficient(table: &[(f32, f32)], mach: f32) -> f32 {
    let i = table.partition_point(|&(m, _)| m < mach);
    if i == 0 {
        return table[0].1;
    }
    if i >= table.len() {
        return table[table.len() - 1].1;
    }
    let (m0, c0) = table[i - 1];
    let (m1, c1) = table[i];
    c0 + (c1 - c0) * (mach - m0) / (m1 - m0)
}

/// The air projectiles fly through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Air {
    /// kg/m³
    pub density: f32,
    /// m/s
    pub speed_of_sound: f32,
}

impl Air {
    /// The ICAO standard atmosphere's sea-level values, with density thinning with altitude
    /// (scale height 8.4 km). Temperature and weather come later.
    pub fn standard_at(altitude_m: f32) -> Self {
        Self {
            density: 1.225 * (-altitude_m / 8434.5).exp(),
            speed_of_sound: 340.29,
        }
    }
}

/// How a round slows down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DragModel {
    /// a = k·v², k per metre.
    Constant { k: f32 },
    /// A standard drag function and the round's ballistic coefficient in kg/m².
    Standard {
        table: &'static [(f32, f32)],
        bc: f32,
    },
}

impl DragModel {
    /// "G1", "G7" or "constant".
    pub fn name(&self) -> &'static str {
        match *self {
            DragModel::Constant { .. } => "constant",
            DragModel::Standard { table, .. } if std::ptr::eq(table, G1) => "G1",
            DragModel::Standard { .. } => "G7",
        }
    }

    /// The factor k such that drag deceleration is k·|v|·v at this speed.
    pub fn k(&self, speed: f32, air: &Air) -> f32 {
        match *self {
            DragModel::Constant { k } => k,
            DragModel::Standard { table, bc } => {
                std::f32::consts::FRAC_PI_8
                    * air.density
                    * drag_coefficient(table, speed / air.speed_of_sound)
                    / bc
            }
        }
    }
}

/// One integration step of `h` seconds (semi-implicit Euler: velocity first, then position with
/// the new velocity). Flying projectiles and aim tables both use this, so fire control matches
/// what the rounds do.
#[inline]
pub fn step(
    pos: [f32; 3],
    vel: [f32; 3],
    drag: &DragModel,
    air: &Air,
    h: f32,
) -> ([f32; 3], [f32; 3]) {
    let speed = (vel[0] * vel[0] + vel[1] * vel[1] + vel[2] * vel[2]).sqrt();
    let k = drag.k(speed, air);
    let v = [
        vel[0] - k * speed * vel[0] * h,
        vel[1] - (GRAVITY + k * speed * vel[1]) * h,
        vel[2] - k * speed * vel[2] * h,
    ];
    ([pos[0] + v[0] * h, pos[1] + v[1] * h, pos[2] + v[2] * h], v)
}

/// Time of flight and drop below the bore line of a level shot, by horizontal distance.
#[derive(Clone, Debug, PartialEq)]
pub struct AimTable {
    step_m: f32,
    tof: Vec<f32>,
    drop: Vec<f32>,
    speed: Vec<f32>,
}

impl AimTable {
    /// Flies a level shot at `muzzle_velocity` with integration step `h` out to `max_range`
    /// metres (or until it slows to 60 m/s or 30 s pass), sampling every `step_m` metres.
    pub fn build(
        muzzle_velocity: f32,
        drag: &DragModel,
        air: &Air,
        h: f32,
        max_range: f32,
        step_m: f32,
    ) -> Self {
        let mut table = Self {
            step_m,
            tof: vec![0.0],
            drop: vec![0.0],
            speed: vec![muzzle_velocity],
        };
        let (mut pos, mut vel) = ([0.0f32; 3], [muzzle_velocity, 0.0, 0.0]);
        let mut t = 0.0f32;
        while t < 30.0 {
            let (np, nv) = step(pos, vel, drag, air, h);
            let nt = t + h;
            // Record every sample distance crossed during this step.
            loop {
                let x = table.tof.len() as f32 * step_m;
                if x > np[0] || x > max_range {
                    break;
                }
                let f = (x - pos[0]) / (np[0] - pos[0]).max(1e-6);
                table.tof.push(t + (nt - t) * f);
                table.drop.push(-(pos[1] + (np[1] - pos[1]) * f));
                let s0 = (vel[0] * vel[0] + vel[1] * vel[1]).sqrt();
                let s1 = (nv[0] * nv[0] + nv[1] * nv[1]).sqrt();
                table.speed.push(s0 + (s1 - s0) * f);
            }
            pos = np;
            vel = nv;
            t = nt;
            if pos[0] >= max_range || vel[0] < 60.0 {
                break;
            }
        }
        table
    }

    /// Farthest tabulated range in metres.
    pub fn max_range(&self) -> f32 {
        (self.tof.len() - 1) as f32 * self.step_m
    }

    /// (time of flight in s, drop in m, remaining speed in m/s) at `range` metres; beyond the
    /// table, the last segment is extended.
    pub fn at(&self, range: f32) -> (f32, f32, f32) {
        let n = self.tof.len();
        if n < 2 {
            return (0.0, 0.0, self.speed[0]);
        }
        let x = (range.max(0.0) / self.step_m).min((n - 1) as f32 + 1e6);
        let i = (x.floor() as usize).min(n - 2);
        let f = x - i as f32;
        let lerp = |v: &[f32]| v[i] + (v[i + 1] - v[i]) * f;
        (
            lerp(&self.tof),
            lerp(&self.drop),
            lerp(&self.speed).max(0.0),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_interpolate_and_clamp() {
        assert_eq!(drag_coefficient(G7, 1.0), 0.3803);
        assert!((drag_coefficient(G7, 1.0125) - (0.3803 + 0.4015) / 2.0).abs() < 1e-6);
        assert_eq!(drag_coefficient(G1, -1.0), 0.2629);
        assert_eq!(drag_coefficient(G1, 9.0), 0.4988);
        for t in [G1, G7] {
            assert!(
                t.windows(2).all(|w| w[0].0 < w[1].0),
                "Mach column must increase"
            );
        }
    }

    #[test]
    fn subsonic_g7_matches_closed_form() {
        // Below Mach 0.6 the G7 coefficient is flat (≈0.1194), so v(t) = v0 / (1 + k v0 t).
        let air = Air::standard_at(0.0);
        let drag = DragModel::Standard {
            table: G7,
            bc: 0.2 * BC_LB_PER_IN2_TO_KG_PER_M2,
        };
        let (v0, h) = (180.0f32, 0.0005f32);
        let (mut p, mut v) = ([0.0; 3], [v0, 0.0, 0.0]);
        let mut t = 0.0;
        while t < 2.0 {
            // Horizontal speed only: cancel gravity to isolate drag.
            (p, v) = step(p, v, &drag, &air, h);
            v[1] = 0.0;
            p[1] = 0.0;
            t += h;
        }
        let k = drag.k(150.0, &air);
        let expected = v0 / (1.0 + k * v0 * t);
        assert!(
            (v[0] - expected).abs() / expected < 0.005,
            "v {} expected {}",
            v[0],
            expected
        );
    }

    #[test]
    fn aim_table_follows_its_own_flight() {
        let air = Air::standard_at(150.0);
        let drag = DragModel::Standard {
            table: G7,
            bc: 0.149 * BC_LB_PER_IN2_TO_KG_PER_M2,
        };
        let h = 0.0125;
        let table = AimTable::build(910.0, &drag, &air, h, 800.0, 10.0);
        assert!(table.max_range() >= 800.0);
        let (tof, drop, speed) = table.at(500.0);
        // Fly the same shot and compare where it is when it reaches 500 m.
        let (mut p, mut v) = ([0.0; 3], [910.0, 0.0, 0.0]);
        let mut t = 0.0;
        while p[0] < 500.0 {
            (p, v) = step(p, v, &drag, &air, h);
            t += h;
        }
        assert!((t - tof).abs() < h, "tof {tof} vs flight {t}");
        assert!(
            (-p[1] - drop).abs() < 0.05,
            "drop {drop} vs flight {}",
            -p[1]
        );
        assert!(speed < 910.0 && speed > 400.0, "speed {speed}");
        // Drag also slows the fall (it acts against the whole velocity), so a point-mass bullet
        // drops less than ½gt² for the same time of flight; the old fire control assumed ½gt².
        let vacuum = 0.5 * GRAVITY * tof * tof;
        assert!(
            drop > vacuum * 0.7 && drop < vacuum,
            "drop {drop} vacuum {vacuum}"
        );
    }
}
