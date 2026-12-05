// SPDX-License-Identifier: AGPL-3.0-or-later
//! Changes a scenario makes to its map: damage (craters, ruined buildings, wrecks) and field works
//! (trenches, dragon's teeth, minefields). OpenStreetMap shows places as they were before any war;
//! these put the war on them.
//!
//! Works are applied to a copy of the terrain as it was before any of them, so the editor can add
//! and take them away in any order. Minefields also live on as state: which mines are still in the
//! ground, and which sides know of the field (the side that laid it, both if it's marked, and a side
//! that has set one off). A side's units plan their routes round the fields it knows.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Event, Side, Sim, Stance};
use crate::Heightfield;
use crate::rng::Rng;

/// One change to the map.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Work {
    /// A shell or bomb crater: a bowl `radius_m` in radius (default 2.5, a 152/155 mm shell's) and
    /// half that deep, with a raised lip. From 3 m, broken ground round the bowl stops wheels.
    Crater {
        at: [f32; 2],
        #[serde(default = "crater_radius")]
        radius_m: f32,
    },
    /// `count` shell holes scattered over a circle, from 1.5 m up to `size_m` in radius.
    Craters {
        centre: [f32; 2],
        radius_m: f32,
        count: u32,
        #[serde(default = "crater_radius")]
        size_m: f32,
    },
    /// A fire trench along `line`: about 2 m wide and `depth_m` deep (default 1.5), with spoil heaped
    /// 0.5 m high along both sides. Slow to cross on foot or in a tank; wheels can't.
    Trench {
        line: Vec<[f32; 2]>,
        #[serde(default = "trench_depth")]
        depth_m: f32,
    },
    /// Dragon's teeth along `line`: concrete pyramids that stop vehicles; soldiers climb through.
    Teeth { line: Vec<[f32; 2]> },
    /// Coils of barbed wire along `line`: soldiers have to cut or climb a way through (slowly),
    /// wheels get tangled, tracks roll over it.
    Wire { line: Vec<[f32; 2]> },
    /// An anti-tank ditch along `line`: about 5 m wide and `depth_m` deep (default 3), with its spoil
    /// heaped along both sides. No vehicle crosses it; soldiers climb through. Not a fire trench.
    Ditch {
        line: Vec<[f32; 2]>,
        #[serde(default = "ditch_depth")]
        depth_m: f32,
    },
    /// Of the buildings whose middle is within the circle, `share` (0 to 1, default 0.5) are rubble
    /// a third of their height: slow going on foot or in a tank, no way through on wheels. Which ones
    /// is drawn from the work itself, so it's the same every time.
    Ruins {
        centre: [f32; 2],
        radius_m: f32,
        #[serde(default = "half")]
        share: f32,
    },
    /// The burnt-out hulk of catalogue unit `unit`, in the way like a small building (its size; 7 by
    /// 3.5 m if the catalogue hasn't got it), facing `facing_deg` like a force (0 north, 90 east).
    Wreck {
        at: [f32; 2],
        #[serde(default)]
        facing_deg: f32,
        unit: String,
    },
    /// A minefield over a circle: `mines` of them (0: one per 40 m² for anti-tank mines, one per
    /// 10 m² for anti-personnel ones), scattered. `laid_by` knows where it is; so does everyone if
    /// it's `marked` (warning signs round it), and a side learns of it when one goes off under it.
    Minefield {
        centre: [f32; 2],
        radius_m: f32,
        mine: Mine,
        #[serde(default)]
        mines: u32,
        #[serde(default)]
        marked: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        laid_by: Option<Side>,
    },
}

/// What kind of mine a field has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Mine {
    /// Goes off under a vehicle (a TM-62 sort: 7 kg of explosive): always breaks its running gear,
    /// often gets through the belly.
    AntiTank,
    /// Goes off under a foot (a PMN-2 sort: 100 g): wounds the one who steps on it, maybe those
    /// beside them.
    AntiPersonnel,
}

fn crater_radius() -> f32 {
    2.5
}
fn trench_depth() -> f32 {
    1.5
}
fn ditch_depth() -> f32 {
    3.0
}
fn half() -> f32 {
    0.5
}

/// Depth of a crater's bowl over its radius, and the height of its lip.
const CRATER_DEPTH: f32 = 0.5;
const CRATER_LIP: f32 = 0.2;
/// Height samples this close to a trench's or teeth's line are part of it (m), and spoil reaches
/// this much further either side of a trench.
const LINE_HALF_WIDTH: f32 = 1.5;
/// Half the width of a trench's cut and of an anti-tank ditch's (m), and the deepest either goes.
const TRENCH_HALF_WIDTH: f32 = LINE_HALF_WIDTH;
const DITCH_HALF_WIDTH: f32 = 2.5;
const MAX_CUT_DEPTH: f32 = 5.0;
const SPOIL_WIDTH: f32 = 2.0;
const SPOIL_HEIGHT: f32 = 0.5;
/// Soldiers holding this close to a trench get into it (m), this far apart along it.
const TRENCH_REACH: f32 = 30.0;
const TRENCH_SPACING: f32 = 3.0;
/// A ruin's height over the building's.
const RUIN_HEIGHT: f32 = 0.35;
/// A wreck's height (m), and its size when the catalogue hasn't got the unit (width, length).
const WRECK_HEIGHT: u8 = 2;
const WRECK_SIZE: [f32; 2] = [3.5, 7.0];
/// Ground per mine when a field doesn't say how many (m²), and the most a field may have.
const AT_AREA_M2: f32 = 40.0;
const AP_AREA_M2: f32 = 10.0;
const MAX_MINES: u32 = 5000;
const MAX_CRATERS: u32 = 1000;
/// How close a foot has to come to an anti-personnel mine (m).
const AP_REACH: f32 = 0.45;
/// Chance an anti-tank mine gets through a tracked or a wheeled vehicle's belly.
const AT_BELLY: [f32; 2] = [0.3, 0.6];
/// Side of the cells mines are filed in, to find the ones under a unit (m).
const MINE_CELL: f32 = 4.0;

// Going codes the works write (see `Heightfield::going`), and the rubble obstacle kind.
pub(super) const GOING_TRENCH: u8 = 5;
const GOING_TEETH: u8 = 6;
const GOING_RUBBLE: u8 = 7;
const GOING_WIRE: u8 = 8;
const GOING_DITCH: u8 = 9;
const KIND_BUILDING: u8 = 2;
const KIND_RUBBLE: u8 = 3;

impl Work {
    /// A list of works from JSON (as in a scenario's `works`).
    pub fn list_from_json(text: &str) -> Result<Vec<Work>, String> {
        serde_json::from_str(text).map_err(|e| e.to_string())
    }

    /// A list of works as JSON.
    pub fn list_to_json(works: &[Work]) -> String {
        serde_json::to_string(works).unwrap_or_default()
    }

    /// Whether the numbers make sense.
    pub fn check(&self) -> Result<(), String> {
        let positive = |v: f32, what: &str| {
            if v.is_finite() && v > 0.0 {
                Ok(())
            } else {
                Err(format!("{what} must be > 0"))
            }
        };
        let line = |l: &Vec<[f32; 2]>| {
            if l.len() < 2 || l.iter().flatten().any(|v| !v.is_finite()) {
                Err("a line needs at least two points".to_string())
            } else {
                Ok(())
            }
        };
        match self {
            Work::Crater { radius_m, .. } => positive(*radius_m, "radius_m"),
            Work::Craters {
                radius_m,
                count,
                size_m,
                ..
            } => {
                positive(*radius_m, "radius_m")?;
                positive(*size_m, "size_m")?;
                if *count > MAX_CRATERS {
                    return Err(format!("at most {MAX_CRATERS} craters"));
                }
                Ok(())
            }
            Work::Trench { line: l, depth_m } => {
                line(l)?;
                positive(*depth_m, "depth_m")
            }
            Work::Teeth { line: l } | Work::Wire { line: l } => line(l),
            Work::Ditch { line: l, depth_m } => {
                line(l)?;
                positive(*depth_m, "depth_m")
            }
            Work::Ruins {
                radius_m, share, ..
            } => {
                positive(*radius_m, "radius_m")?;
                if !(0.0..=1.0).contains(share) {
                    return Err("share must be 0 to 1".into());
                }
                Ok(())
            }
            Work::Wreck { facing_deg, .. } if !facing_deg.is_finite() => {
                Err("facing_deg must be a number".into())
            }
            Work::Wreck { .. } => Ok(()),
            Work::Minefield {
                radius_m, mines, ..
            } => {
                positive(*radius_m, "radius_m")?;
                if *mines > MAX_MINES {
                    return Err(format!("at most {MAX_MINES} mines a field"));
                }
                Ok(())
            }
        }
    }

    /// A seed drawn from the work itself (FNV-1a over its JSON), for the parts of it picked at
    /// random: the same work gives the same craters, ruins and mines every time.
    fn seed(&self) -> u64 {
        let text = serde_json::to_string(self).unwrap_or_default();
        text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
            (h ^ b as u64).wrapping_mul(0x0100_0000_01b3)
        })
    }
}

/// A minefield as it stands.
#[derive(Clone, Debug)]
pub struct Minefield {
    /// The work it came from (kept when the works change round it).
    pub work: Work,
    pub centre: [f32; 2],
    pub radius: f32,
    pub mine: Mine,
    pub mines: Vec<[f32; 2]>,
    /// Still in the ground, by mine.
    pub live: Vec<bool>,
    /// Blue and red know where it is.
    pub known: [bool; 2],
    /// Mines filed by cell of `MINE_CELL` over the field's square: cell k's mines are
    /// `cell_items[cell_start[k]..cell_start[k + 1]]`.
    cells: usize,
    cell_start: Vec<u32>,
    cell_items: Vec<u32>,
}

impl Minefield {
    fn new(work: &Work) -> Option<Minefield> {
        let Work::Minefield {
            centre,
            radius_m,
            mine,
            mines,
            marked,
            laid_by,
        } = work
        else {
            return None;
        };
        let area = std::f32::consts::PI * radius_m * radius_m;
        let per = if *mine == Mine::AntiTank {
            AT_AREA_M2
        } else {
            AP_AREA_M2
        };
        let n = if *mines > 0 {
            *mines
        } else {
            ((area / per).round() as u32).clamp(1, MAX_MINES)
        };
        let mut rng = Rng::new(work.seed());
        let pts: Vec<[f32; 2]> = (0..n)
            .map(|_| {
                let r = radius_m * rng.next_f32().sqrt();
                let a = rng.range(0.0, std::f32::consts::TAU);
                [centre[0] + r * a.cos(), centre[1] + r * a.sin()]
            })
            .collect();
        let mut known = [*marked; 2];
        if let Some(side) = laid_by {
            known[*side as usize] = true;
        }
        let cells = ((2.0 * radius_m / MINE_CELL).ceil() as usize).max(1);
        let mut f = Minefield {
            work: work.clone(),
            centre: *centre,
            radius: *radius_m,
            mine: *mine,
            live: vec![true; pts.len()],
            mines: pts,
            known,
            cells,
            cell_start: Vec::new(),
            cell_items: Vec::new(),
        };
        // Counting sort of the mines into their cells.
        let cell_of: Vec<usize> = f.mines.iter().map(|p| f.cell(*p)).collect();
        let mut start = vec![0u32; cells * cells + 1];
        for c in &cell_of {
            start[c + 1] += 1;
        }
        for k in 0..cells * cells {
            start[k + 1] += start[k];
        }
        let mut next = start.clone();
        let mut items = vec![0u32; f.mines.len()];
        for (m, c) in cell_of.iter().enumerate() {
            items[next[*c] as usize] = m as u32;
            next[*c] += 1;
        }
        f.cell_start = start;
        f.cell_items = items;
        Some(f)
    }

    fn cell(&self, p: [f32; 2]) -> usize {
        let to = |v: f32, c: f32| {
            (((v - c + self.radius) / MINE_CELL).floor().max(0.0) as usize).min(self.cells - 1)
        };
        to(p[1], self.centre[1]) * self.cells + to(p[0], self.centre[0])
    }

    /// Live mines within `reach` of `p` (only within the field's square).
    fn live_near(&self, p: [f32; 2], reach: f32, out: &mut Vec<usize>) {
        out.clear();
        let lo = self.cell([p[0] - reach, p[1] - reach]);
        let hi = self.cell([p[0] + reach, p[1] + reach]);
        for cz in lo / self.cells..=hi / self.cells {
            for cx in lo % self.cells..=hi % self.cells {
                let k = cz * self.cells + cx;
                for &m in
                    &self.cell_items[self.cell_start[k] as usize..self.cell_start[k + 1] as usize]
                {
                    let m = m as usize;
                    let q = self.mines[m];
                    if self.live[m] && (q[0] - p[0]).abs() <= reach && (q[1] - p[1]).abs() <= reach
                    {
                        out.push(m);
                    }
                }
            }
        }
    }
}

/// A ruined building: the middle and half-size of its footprint (map metres), for drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ruin {
    pub centre: [f32; 2],
    pub half: [f32; 2],
}

/// Distance from `p` to the polyline `line`.
fn to_line(p: [f32; 2], line: &[[f32; 2]]) -> f32 {
    let q = on_line(p, line);
    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt()
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// How far along `line` its point nearest `p` is (m), and that point.
fn along_line(p: [f32; 2], line: &[[f32; 2]]) -> (f32, [f32; 2]) {
    let q = on_line(p, line);
    let mut along = 0.0;
    for w in line.windows(2) {
        // The segment the point lies on (first match): distance to it is ~0.
        let (a, b) = (w[0], w[1]);
        if (dist(a, q) + dist(q, b) - dist(a, b)).abs() < 1e-3 {
            return (along + dist(a, q), q);
        }
        along += dist(a, b);
    }
    (along, q)
}

/// The point `s` metres along `line` (clamped to its ends).
fn point_along(line: &[[f32; 2]], s: f32) -> [f32; 2] {
    let mut left = s.max(0.0);
    for w in line.windows(2) {
        let l = dist(w[0], w[1]);
        if left <= l && l > 0.0 {
            let t = left / l;
            return [
                w[0][0] + (w[1][0] - w[0][0]) * t,
                w[0][1] + (w[1][1] - w[0][1]) * t,
            ];
        }
        left -= l;
    }
    *line.last().unwrap_or(&[0.0, 0.0])
}

/// The point of a line nearest `p`.
fn on_line(p: [f32; 2], line: &[[f32; 2]]) -> [f32; 2] {
    let mut best = (f32::INFINITY, line.first().copied().unwrap_or(p));
    for w in line.windows(2) {
        let (a, b) = (w[0], w[1]);
        let ab = [b[0] - a[0], b[1] - a[1]];
        let len2 = ab[0] * ab[0] + ab[1] * ab[1];
        let t = if len2 > 0.0 {
            (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let q = [a[0] + ab[0] * t, a[1] + ab[1] * t];
        let d2 = (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2);
        if d2 < best.0 {
            best = (d2, q);
        }
    }
    best.1
}

/// Calls `f(index, x, z)` for every height sample within the box `lo`..`hi` (map metres).
fn each_sample(hf: &Heightfield, lo: [f32; 2], hi: [f32; 2], mut f: impl FnMut(usize, f32, f32)) {
    let c = hf.cell();
    let ix0 = ((lo[0] - hf.min_x()) / c).floor().max(0.0) as usize;
    let iz0 = ((lo[1] - hf.min_z()) / c).floor().max(0.0) as usize;
    let ix1 = (((hi[0] - hf.min_x()) / c).ceil().max(0.0) as usize).min(hf.width() - 1);
    let iz1 = (((hi[1] - hf.min_z()) / c).ceil().max(0.0) as usize).min(hf.depth() - 1);
    if lo[0] > hf.max_x() || lo[1] > hf.max_z() || hi[0] < hf.min_x() || hi[1] < hf.min_z() {
        return;
    }
    for iz in iz0..=iz1 {
        for ix in ix0..=ix1 {
            f(
                iz * hf.width() + ix,
                hf.min_x() + ix as f32 * c,
                hf.min_z() + iz as f32 * c,
            );
        }
    }
}

fn bounds(line: &[[f32; 2]], pad: f32) -> ([f32; 2], [f32; 2]) {
    let mut lo = [f32::INFINITY; 2];
    let mut hi = [f32::NEG_INFINITY; 2];
    for p in line {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k] - pad);
            hi[k] = hi[k].max(p[k] + pad);
        }
    }
    (lo, hi)
}

fn crater(hf: &mut Heightfield, at: [f32; 2], radius: f32) {
    let r = radius.clamp(0.5, 30.0);
    let depth = r * CRATER_DEPTH;
    let reach = r * 1.8;
    let mut edits = Vec::new();
    each_sample(
        hf,
        [at[0] - reach, at[1] - reach],
        [at[0] + reach, at[1] + reach],
        |i, x, z| {
            let t = ((x - at[0]).powi(2) + (z - at[1]).powi(2)).sqrt() / r;
            if t < 1.8 {
                let bowl = if t < 1.0 { -(1.0 - t * t) } else { 0.0 };
                let lip = CRATER_LIP * (-((t - 1.0) / 0.3).powi(2)).exp();
                edits.push((i, depth * (bowl + lip), t < 1.2 && r >= 3.0));
            }
        },
    );
    let (h, _, going) = hf.layers_mut();
    for (i, dh, broken) in edits {
        h[i] += dh;
        if broken && going[i] != GOING_TRENCH && going[i] != GOING_TEETH {
            going[i] = GOING_RUBBLE;
        }
    }
}

/// Digs a trench or ditch along `line`: samples within `half_width` (at least three quarters of a
/// cell, so it has no gaps) go `depth` down and take `going`; the spoil is heaped `SPOIL_WIDTH`
/// beyond them.
fn cut(hf: &mut Heightfield, line: &[[f32; 2]], depth: f32, half_width: f32, going_code: u8) {
    let half = half_width.max(hf.cell() * 0.75);
    let (lo, hi) = bounds(line, half + SPOIL_WIDTH);
    let mut edits = Vec::new();
    each_sample(hf, lo, hi, |i, x, z| {
        let d = to_line([x, z], line);
        if d <= half {
            edits.push((i, true));
        } else if d <= half + SPOIL_WIDTH {
            edits.push((i, false));
        }
    });
    let (h, obstacles, going) = hf.layers_mut();
    for (i, dug) in edits {
        if dug {
            h[i] -= depth.min(MAX_CUT_DEPTH);
            going[i] = going_code;
            obstacles[i] = 0; // dug through whatever grew there
        } else {
            h[i] += SPOIL_HEIGHT;
        }
    }
}

/// Teeth or wire along `line`: the samples within half a line's width (at least three quarters of
/// a cell) take `going`.
fn along(hf: &mut Heightfield, line: &[[f32; 2]], going_code: u8) {
    let half = LINE_HALF_WIDTH.max(hf.cell() * 0.75);
    let (lo, hi) = bounds(line, half);
    let mut cells = Vec::new();
    each_sample(hf, lo, hi, |i, x, z| {
        if to_line([x, z], line) <= half {
            cells.push(i);
        }
    });
    let (_, _, going) = hf.layers_mut();
    for i in cells {
        going[i] = going_code;
    }
}

/// Ruins the share of the buildings in the circle that the work's seed picks; returns them.
fn ruins(hf: &mut Heightfield, centre: [f32; 2], radius: f32, share: f32, seed: u64) -> Vec<Ruin> {
    if hf.obstacles().is_empty() {
        return Vec::new();
    }
    // Buildings: 4-connected building samples, searched over the circle's box plus a margin for
    // buildings whose middle is inside but whose walls reach out.
    let pad = radius + 40.0;
    let c = hf.cell();
    let (w, d) = (hf.width(), hf.depth());
    let ix0 = ((centre[0] - pad - hf.min_x()) / c).floor().max(0.0) as usize;
    let iz0 = ((centre[1] - pad - hf.min_z()) / c).floor().max(0.0) as usize;
    let ix1 = (((centre[0] + pad - hf.min_x()) / c).ceil().max(0.0) as usize).min(w - 1);
    let iz1 = (((centre[1] + pad - hf.min_z()) / c).ceil().max(0.0) as usize).min(d - 1);
    if ix0 > ix1 || iz0 > iz1 {
        return Vec::new();
    }
    let obs = hf.obstacles().to_vec();
    let building = |i: usize| obs[i] >> 6 == KIND_BUILDING;
    let (bw, bd) = (ix1 - ix0 + 1, iz1 - iz0 + 1);
    let mut seen = vec![false; bw * bd];
    let mut out = Vec::new();
    let mut ruined = Vec::new();
    let mut stack = Vec::new();
    for bz in 0..bd {
        for bx in 0..bw {
            let i = (iz0 + bz) * w + ix0 + bx;
            if seen[bz * bw + bx] || !building(i) {
                continue;
            }
            // One building's samples.
            let mut members = Vec::new();
            seen[bz * bw + bx] = true;
            stack.push((bx, bz));
            while let Some((x, z)) = stack.pop() {
                members.push((x, z));
                let around = [
                    (x.wrapping_sub(1), z),
                    (x + 1, z),
                    (x, z.wrapping_sub(1)),
                    (x, z + 1),
                ];
                for (nx, nz) in around {
                    if nx < bw
                        && nz < bd
                        && !seen[nz * bw + nx]
                        && building((iz0 + nz) * w + ix0 + nx)
                    {
                        seen[nz * bw + nx] = true;
                        stack.push((nx, nz));
                    }
                }
            }
            let n = members.len() as f32;
            let mx = members.iter().map(|m| m.0 as f32).sum::<f32>() / n;
            let mz = members.iter().map(|m| m.1 as f32).sum::<f32>() / n;
            let mid = [
                hf.min_x() + (ix0 as f32 + mx) * c,
                hf.min_z() + (iz0 as f32 + mz) * c,
            ];
            if (mid[0] - centre[0]).powi(2) + (mid[1] - centre[1]).powi(2) > radius * radius {
                continue;
            }
            let first = (iz0 + members[0].1) * w + ix0 + members[0].0;
            let mut rng = Rng::new(seed ^ (first as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
            if rng.next_f32() >= share {
                continue;
            }
            let (x0, x1) = members
                .iter()
                .fold((usize::MAX, 0), |a, m| (a.0.min(m.0), a.1.max(m.0)));
            let (z0, z1) = members
                .iter()
                .fold((usize::MAX, 0), |a, m| (a.0.min(m.1), a.1.max(m.1)));
            out.push(Ruin {
                centre: [
                    hf.min_x() + (ix0 as f32 + (x0 + x1) as f32 * 0.5) * c,
                    hf.min_z() + (iz0 as f32 + (z0 + z1) as f32 * 0.5) * c,
                ],
                half: [
                    (x1 - x0 + 1) as f32 * c * 0.5,
                    (z1 - z0 + 1) as f32 * c * 0.5,
                ],
            });
            ruined.extend(members.iter().map(|m| (iz0 + m.1) * w + ix0 + m.0));
        }
    }
    let (_, obstacles, going) = hf.layers_mut();
    for i in ruined {
        let h = (obstacles[i] & 63) as f32;
        obstacles[i] = KIND_RUBBLE << 6 | ((h * RUIN_HEIGHT).round() as u8).clamp(1, 63);
        going[i] = GOING_RUBBLE;
    }
    out
}

fn wreck(hf: &mut Heightfield, at: [f32; 2], heading: f32, size: [f32; 2]) {
    let (s, c) = heading.sin_cos();
    let reach = (size[0] * size[0] + size[1] * size[1]).sqrt() * 0.5 + 1.0;
    let mut cells = Vec::new();
    each_sample(
        hf,
        [at[0] - reach, at[1] - reach],
        [at[0] + reach, at[1] + reach],
        |i, x, z| {
            // Into the hull's own axes (see `damage::to_world`): x right, z back.
            let (dx, dz) = (x - at[0], z - at[1]);
            let (lx, lz) = (dx * c - dz * s, dx * s + dz * c);
            if lx.abs() <= size[0] * 0.5 + 0.5 && lz.abs() <= size[1] * 0.5 + 0.5 {
                cells.push(i);
            }
        },
    );
    let (_, obstacles, _) = hf.layers_mut();
    for i in cells {
        obstacles[i] = KIND_BUILDING << 6 | WRECK_HEIGHT;
    }
}

impl Sim {
    /// The scenario's works.
    pub fn works(&self) -> &[Work] {
        &self.works
    }

    /// Replaces the works and puts them on the map (from the terrain as it was before any).
    pub fn set_works(&mut self, works: Vec<Work>) -> Result<(), String> {
        for (k, w) in works.iter().enumerate() {
            w.check().map_err(|e| format!("work {k}: {e}"))?;
        }
        self.works = works;
        self.apply_works();
        Ok(())
    }

    /// The top of the parapet over soldier `i` when he's in a trench (the ground as it was there, plus
    /// the spoil); None out of one, aboard, or for a vehicle.
    pub fn parapet(&self, i: usize) -> Option<f32> {
        let base = self.works_base.as_ref()?;
        let u = &self.units[i];
        if u.aboard.is_some() || self.types[u.ty].vehicle {
            return None;
        }
        (self.terrain.going_at(u.pos[0], u.pos[2]) == GOING_TRENCH)
            .then(|| base.height_at(u.pos[0], u.pos[2]) + SPOIL_HEIGHT)
    }

    /// A place in a trench for soldier `i`: the nearest trench within `TRENCH_REACH`, at the point
    /// of it nearest him that no one of his side stands in or is heading for (soldiers spread
    /// `TRENCH_SPACING` apart along it, up to `TRENCH_REACH` either way). None without one.
    pub(super) fn trench_spot(&self, i: usize) -> Option<[f32; 2]> {
        let u = &self.units[i];
        let p = [u.pos[0], u.pos[2]];
        let mut best: Option<(f32, &Vec<[f32; 2]>, f32)> = None; // (distance², line, along)
        for w in &self.works {
            if let Work::Trench { line, .. } = w {
                let (along, q) = along_line(p, line);
                let d2 = (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2);
                if d2 <= TRENCH_REACH * TRENCH_REACH && best.is_none_or(|b| d2 < b.0) {
                    best = Some((d2, line, along));
                }
            }
        }
        let (_, line, along) = best?;
        let taken = |q: [f32; 2]| {
            self.units.iter().enumerate().any(|(j, o)| {
                let near = |a: [f32; 2]| {
                    (a[0] - q[0]).powi(2) + (a[1] - q[1]).powi(2) < TRENCH_SPACING.powi(2) * 0.8
                };
                j != i
                    && o.alive
                    && o.team == u.team
                    && (o.cover_goal.is_some_and(near)
                        || (near([o.pos[0], o.pos[2]]) && self.parapet(j).is_some()))
            })
        };
        let length: f32 = line.windows(2).map(|w| dist(w[0], w[1])).sum();
        let steps = (TRENCH_REACH / TRENCH_SPACING) as i32;
        (0..=2 * steps)
            .map(|k| if k % 2 == 1 { (k + 1) / 2 } else { -k / 2 })
            .map(|k| along + k as f32 * TRENCH_SPACING)
            .filter(|s| (0.0..=length).contains(s))
            .map(|s| point_along(line, s))
            .find(|q| !taken(*q))
    }

    /// The parapet a soldier stands to on a trench's fire step: in a trench and not ducked (a soldier
    /// lying down in one is crouched on its floor, out of sight).
    pub fn standing_to(&self, i: usize) -> Option<f32> {
        if self.units[i].stance == Stance::Prone {
            return None;
        }
        self.parapet(i)
    }

    /// How far above its position soldier `i` is drawn: up onto the fire step when he stands to in
    /// a trench (his eyes where the simulation has them), 0 elsewhere.
    pub fn fire_step_lift(&self, i: usize) -> f32 {
        self.standing_to(i).map_or(0.0, |p| {
            let u = &self.units[i];
            let eye = match u.stance {
                Stance::Stand => self.types[u.ty].eye_height,
                _ => super::infantry::CROUCH.eye,
            };
            (p + super::infantry::FIRE_STEP.eye - u.pos[1] - eye).max(0.0)
        })
    }

    /// The minefields as they stand.
    pub fn minefields(&self) -> &[Minefield] {
        &self.minefields
    }

    /// The buildings the works have ruined.
    pub fn ruins(&self) -> &[Ruin] {
        &self.ruins
    }

    /// Puts the works on a fresh copy of the terrain they started from. Minefields that are still
    /// among the works keep their state.
    pub(super) fn apply_works(&mut self) {
        self.works_dirty = false;
        match &self.works_base {
            Some(base) => self.terrain = base.clone(),
            None if self.works.is_empty() => return,
            None => self.works_base = Some(self.terrain.clone()),
        }
        let mut old = std::mem::take(&mut self.minefields);
        self.ruins.clear();
        for w in self.works.clone() {
            match &w {
                Work::Crater { at, radius_m } => crater(&mut self.terrain, *at, *radius_m),
                Work::Craters {
                    centre,
                    radius_m,
                    count,
                    size_m,
                } => {
                    let mut rng = Rng::new(w.seed());
                    for _ in 0..*count {
                        let r = radius_m * rng.next_f32().sqrt();
                        let a = rng.range(0.0, std::f32::consts::TAU);
                        let size = rng.range(1.5f32.min(*size_m), *size_m);
                        let at = [centre[0] + r * a.cos(), centre[1] + r * a.sin()];
                        crater(&mut self.terrain, at, size);
                    }
                }
                Work::Trench { line, depth_m } => cut(
                    &mut self.terrain,
                    line,
                    *depth_m,
                    TRENCH_HALF_WIDTH,
                    GOING_TRENCH,
                ),
                Work::Ditch { line, depth_m } => cut(
                    &mut self.terrain,
                    line,
                    *depth_m,
                    DITCH_HALF_WIDTH,
                    GOING_DITCH,
                ),
                Work::Teeth { line } => along(&mut self.terrain, line, GOING_TEETH),
                Work::Wire { line } => along(&mut self.terrain, line, GOING_WIRE),
                Work::Ruins {
                    centre,
                    radius_m,
                    share,
                } => {
                    let r = ruins(&mut self.terrain, *centre, *radius_m, *share, w.seed());
                    self.ruins.extend(r);
                }
                Work::Wreck {
                    at,
                    facing_deg,
                    unit,
                } => {
                    let size = self.type_index.get(unit).map_or(WRECK_SIZE, |t| {
                        [self.types[*t].size[0], self.types[*t].size[2]]
                    });
                    wreck(&mut self.terrain, *at, -facing_deg.to_radians(), size);
                }
                Work::Minefield { .. } => {
                    let kept = old.iter().position(|f| f.work == w);
                    let field = match kept {
                        Some(k) => old.swap_remove(k),
                        None => match Minefield::new(&w) {
                            Some(f) => f,
                            None => continue,
                        },
                    };
                    self.minefields.push(field);
                }
            }
        }
        // A route grid to mark the known fields on, even on a map with nothing else to plan round.
        if !self.minefields.is_empty() {
            self.terrain.layers_mut();
        }
        // Everyone stands on the ground as it now is.
        for u in &mut self.units {
            if u.aboard.is_none() {
                u.pos[1] = self.terrain.height_at(u.pos[0], u.pos[2]);
            }
        }
        if self.works.is_empty() {
            self.works_base = None;
        }
        self.nav_stale = true;
    }

    /// Marks the minefields each side knows on a fresh nav grid.
    pub(super) fn mark_known_mines(&mut self) {
        let Some(nav) = self.nav.as_mut() else {
            return;
        };
        for f in &self.minefields {
            for side in 0..2 {
                if f.known[side] {
                    nav.mark(f.centre, f.radius + 2.0, crate::nav::MINES_KNOWN[side]);
                }
            }
        }
    }

    /// Once per tick, after moving: mines under anyone who moved go off.
    pub(super) fn check_mines(&mut self) {
        if self.minefields.is_empty() {
            return;
        }
        let mut near = Vec::new();
        let mut mines = Vec::new();
        let mut blasts = Vec::new();
        for (fi, f) in self.minefields.iter().enumerate() {
            near.clear();
            self.grid
                .for_each_near(f.centre[0], f.centre[1], f.radius + 4.0, |u| {
                    near.push(u as usize)
                });
            for &u in &near {
                let unit = &self.units[u];
                if !unit.alive || unit.aboard.is_some() {
                    continue;
                }
                if unit.vel[0].abs() + unit.vel[2].abs() < 0.2 {
                    continue; // only a foot or a wheel coming down sets one off
                }
                let ty = &self.types[unit.ty];
                let at = [unit.pos[0], unit.pos[2]];
                match (f.mine, ty.vehicle) {
                    (Mine::AntiPersonnel, false) => {
                        f.live_near(at, AP_REACH, &mut mines);
                        if let Some(&m) = mines.first() {
                            blasts.push((fi, m, u));
                        }
                    }
                    (Mine::AntiTank, true) => {
                        let reach = 0.5 * ty.size[0].hypot(ty.size[2]);
                        f.live_near(at, reach, &mut mines);
                        let (s, c) = unit.heading.sin_cos();
                        let under = mines.iter().copied().find(|&m| {
                            let (dx, dz) = (f.mines[m][0] - at[0], f.mines[m][1] - at[1]);
                            (dx * c - dz * s).abs() <= ty.size[0] * 0.5
                                && (dx * s + dz * c).abs() <= ty.size[2] * 0.5
                        });
                        if let Some(m) = under {
                            blasts.push((fi, m, u));
                        }
                    }
                    // A vehicle crushes anti-personnel mines without harm; a man is too light
                    // for an anti-tank one.
                    (Mine::AntiPersonnel, true) => {
                        f.live_near(at, 0.5 * ty.size[0], &mut mines);
                        for &m in &mines {
                            blasts.push((fi, m, usize::MAX));
                        }
                    }
                    (Mine::AntiTank, false) => {}
                }
            }
        }
        for (fi, m, u) in blasts {
            if !self.minefields[fi].live[m] {
                continue; // two units over one mine in the same tick
            }
            self.minefields[fi].live[m] = false;
            let p = self.minefields[fi].mines[m];
            let pos = [p[0], self.terrain.height_at(p[0], p[1]), p[1]];
            let anti_tank = self.minefields[fi].mine == Mine::AntiTank;
            self.stats.mines += 1;
            self.events.push(Event::Mine {
                pos,
                unit: if u == usize::MAX { u32::MAX } else { u as u32 },
                anti_tank,
            });
            if u == usize::MAX {
                continue;
            }
            // Now that side knows the field is there.
            let side = (self.units[u].team & 1) as usize;
            if !self.minefields[fi].known[side] {
                self.minefields[fi].known[side] = true;
                self.nav_stale = true;
            }
            if anti_tank {
                self.mine_under_vehicle(u, pos);
            } else {
                self.mine_under_foot(u, pos);
            }
        }
    }

    /// An anti-tank mine under vehicle `u`: its running gear is gone; sometimes the blast gets
    /// through the belly into the crew compartment.
    fn mine_under_vehicle(&mut self, u: usize, pos: [f32; 3]) {
        if !self.units[u].vehicle.mobility_kill {
            self.units[u].vehicle.mobility_kill = true;
            self.stats.mobility_kills += 1;
        }
        let wheeled = self.types[self.units[u].ty].profile.mover == crate::nav::Mover::Wheeled;
        if self.rng.next_f32() < AT_BELLY[wheeled as usize] {
            let at = [pos[0], pos[1] + 0.4, pos[2]];
            self.penetrated(u, at, [0.0, 1.0, 0.0], 2.0);
        }
    }

    /// An anti-personnel mine under soldier `u`: badly hurt at least; those within a few metres may
    /// be hit too, and everyone near gets down.
    fn mine_under_foot(&mut self, u: usize, pos: [f32; 3]) {
        self.wound(u, 150.0);
        let mut near = Vec::new();
        self.grid
            .for_each_near(pos[0], pos[2], 12.0, |v| near.push(v as usize));
        for v in near {
            if v == u || !self.units[v].alive || self.types[self.units[v].ty].vehicle {
                continue;
            }
            let p = self.units[v].pos;
            let d = ((p[0] - pos[0]).powi(2) + (p[2] - pos[2]).powi(2)).sqrt();
            let s = &mut self.units[v].suppression;
            *s = (*s + 0.7 * (1.0 - d / 12.0).max(0.0)).min(1.5);
            if d < 3.0 && self.rng.next_f32() < 0.4 * (1.0 - d / 3.0) {
                self.wound(v, 40.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SimConfig;
    use crate::catalogue::Catalogue;
    use crate::sim::Order;
    use std::path::Path;

    fn cat() -> Catalogue {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game/data/catalogue");
        Catalogue::load_dir(&root).unwrap()
    }

    /// A flat 400 m map with a row of 10 m houses (6 m tall) along z = 0.
    fn village() -> Sim {
        let mut hf = Heightfield::flat(201, 201, 2.0, 100.0);
        let mut obs = vec![0u8; 201 * 201];
        for house in 0..8 {
            let x0 = 40 + house * 10;
            for iz in 98..103 {
                for ix in x0..x0 + 5 {
                    obs[iz * 201 + ix] = KIND_BUILDING << 6 | 6;
                }
            }
        }
        hf.set_obstacles(obs).unwrap();
        Sim::new(SimConfig::default(), hf, cat(), 7)
    }

    fn json(s: &str) -> Vec<Work> {
        serde_json::from_str(s).unwrap()
    }

    #[test]
    fn a_crater_is_a_bowl_with_a_lip_and_taking_it_away_restores_the_ground() {
        let mut s = village();
        s.set_works(json(r#"[{"kind":"crater","at":[0,60],"radius_m":4}]"#))
            .unwrap();
        let t = s.terrain();
        assert!(
            (t.height_at(0.0, 60.0) - 98.0).abs() < 0.05,
            "{}",
            t.height_at(0.0, 60.0)
        );
        assert!(
            t.height_at(4.0, 60.0) > 100.3,
            "lip {}",
            t.height_at(4.0, 60.0)
        );
        assert_eq!(t.height_at(10.0, 60.0), 100.0);
        // A man lying in it is out of sight of a man standing 100 m off.
        assert!(!t.line_of_sight([0.0, 98.4, 60.0], [0.0, 101.7, 160.0]));
        s.set_works(Vec::new()).unwrap();
        assert_eq!(s.terrain().height_at(0.0, 60.0), 100.0);
        assert!(
            s.terrain()
                .line_of_sight([0.0, 100.4, 60.0], [0.0, 101.7, 160.0])
        );
    }

    #[test]
    fn the_same_shelling_twice_gives_the_same_holes() {
        let w = json(r#"[{"kind":"craters","centre":[0,-100],"radius_m":40,"count":30}]"#);
        let mut a = village();
        let mut b = village();
        a.set_works(w.clone()).unwrap();
        b.set_works(w).unwrap();
        assert_eq!(a.terrain().heights(), b.terrain().heights());
        let low = a.terrain().heights().iter().filter(|h| **h < 99.5).count();
        assert!(low > 30, "{low} samples half a metre down");
    }

    /// Riflemen holding behind a trench (on a map's 4 m grid) get into it, spread along it, and
    /// fight from its fire step: eyes over the parapet when standing to, out of sight when ducked. Against riflemen
    /// 300 m out they lose far fewer men than in the open and hit about as many, and a burst in
    /// front of the trench misses them ducked.
    #[test]
    fn men_in_a_trench_man_it_and_fight_from_its_fire_step() {
        use crate::sim::Stance;
        let men_x: Vec<f32> = (0..8).map(|i| -10.5 + 3.0 * i as f32).collect();
        let make = |trench: bool, seed: u64| {
            let hf = Heightfield::flat(401, 401, 4.0, 100.0);
            let mut s = Sim::new(SimConfig::default(), hf, cat(), seed);
            let line = if trench { "trench" } else { "crater" };
            s.set_works(json(&format!(
                r#"[{{"kind":"{line}","{}":{}}}]"#,
                if trench { "line" } else { "at" },
                if trench {
                    "[[-100,-60],[100,-60]]"
                } else {
                    "[700,700]"
                }
            )))
            .unwrap();
            let blue: Vec<u32> = men_x
                .iter()
                .map(|x| s.spawn("us_rifleman", 0, *x, -45.0, 0.0).unwrap())
                .collect();
            (s, blue)
        };
        // Manning it: 15 m behind, in it within 30 s, standing to with eyes over the parapet.
        let (mut s, blue) = make(true, 1);
        for _ in 0..600 {
            s.step();
        }
        for &u in &blue {
            let p = s.parapet(u as usize).expect("in the trench");
            assert!((p - 100.5).abs() < 0.01, "parapet {p}");
            assert_eq!(s.standing_to(u as usize), Some(p));
            let eye = s.eye(u as usize);
            assert!((eye[1] - 100.75).abs() < 0.01, "eye {eye:?}");
            assert!(s.terrain().line_of_sight(eye, [eye[0], 101.0, -360.0]));
            assert!(s.fire_step_lift(u as usize) > 0.5);
        }
        // A file of men behind one point of it spread out along it.
        let (mut f, _) = make(true, 2);
        let file: Vec<usize> = (0..6)
            .map(|k| {
                f.spawn("us_rifleman", 0, 40.0, -50.0 + 3.0 * k as f32, 0.0)
                    .unwrap() as usize
            })
            .collect();
        for _ in 0..1200 {
            f.step();
        }
        for (n, &a) in file.iter().enumerate() {
            assert!(
                f.parapet(a).is_some(),
                "man {n} in the trench at {:?}",
                f.units[a].pos
            );
            for &b in &file[n + 1..] {
                let (pa, pb) = (f.units[a].pos, f.units[b].pos);
                let d = ((pa[0] - pb[0]).powi(2) + (pa[2] - pb[2]).powi(2)).sqrt();
                assert!(d > 2.0, "two men {d:.1} m apart");
            }
        }
        // Ducked on the floor: hidden, and a big burst 6 m in front hits nobody.
        for &u in &blue {
            s.units[u as usize].stance = Stance::Prone;
        }
        let eye = s.eye(blue[0] as usize);
        assert!(!s.terrain().line_of_sight(eye, [eye[0], 101.0, -360.0]));
        s.grid.rebuild(&s.units);
        let he = s.ammo_types().iter().position(|a| a.id == "3of26").unwrap();
        for _ in 0..20 {
            s.explode([0.0, 100.0, -66.0], he);
        }
        assert!(
            blue.iter()
                .all(|&u| s.units[u as usize].wound == crate::sim::Wound::None)
        );
        // The fight once they're in, trench against open ground (the open side gets a crater far away,
        // so both have works).
        let mut losses = [[0usize; 2]; 2];
        for (k, trench) in [false, true].into_iter().enumerate() {
            for seed in 0..20 {
                let (mut s, _) = make(trench, seed);
                for _ in 0..600 {
                    s.step(); // into the trench (or waiting in the open)
                }
                for x in &men_x {
                    s.spawn("ru_rifleman", 1, *x, -360.0, std::f32::consts::PI)
                        .unwrap();
                }
                for _ in 0..1200 {
                    s.step();
                }
                losses[k][0] += 8 - s.alive_count(0);
                losses[k][1] += 8 - s.alive_count(1);
            }
        }
        let [open, dug_in] = losses;
        assert!(
            dug_in[0] * 4 < open[0] * 3, // 44 against 66 over these seeds (69 against 127 over 40)
            "blue lost {} dug in, {} in the open",
            dug_in[0],
            open[0]
        );
        // ...and still fight: before the fire step, men in a trench neither saw nor were seen (0 and 0).
        assert!(
            dug_in[1] * 10 >= open[1] * 8,
            "red lost {} against the trench, {} against the open",
            dug_in[1],
            open[1]
        );
    }

    #[test]
    fn a_trench_hides_its_men_stops_wheels_and_slows_tracks() {
        let mut s = village();
        s.set_works(json(r#"[{"kind":"trench","line":[[-100,-60],[100,-60]]}]"#))
            .unwrap();
        let t = s.terrain();
        assert!(t.height_at(0.0, -60.0) < 99.0);
        assert!(
            t.height_at(0.0, -63.0) > 100.0,
            "spoil {}",
            t.height_at(0.0, -63.0)
        );
        // Crouched in it (eyes 1 m over its floor): hidden from a man standing 100 m out in front.
        assert!(!t.line_of_sight([0.0, 99.4, -60.0], [0.0, 101.7, -160.0]));
        let nav = s.nav().unwrap();
        let wheeled = crate::nav::Profile {
            mover: crate::nav::Mover::Wheeled,
            road: 2.0,
            avoid: 0,
        };
        let tracked = crate::nav::Profile {
            mover: crate::nav::Mover::Tracked,
            ..wheeled
        };
        assert_eq!(
            nav.line_min([0.0, -100.0], [0.0, -20.0], |c| crate::nav::factor(
                c, wheeled
            )),
            0.0
        );
        let f = nav.line_min([0.0, -100.0], [0.0, -20.0], |c| {
            crate::nav::factor(c, tracked)
        });
        assert!(f > 0.0 && f < 0.5, "{f}");
    }

    #[test]
    fn wire_slows_soldiers_tangles_wheels_and_tracks_roll_over_it() {
        let mut s = village();
        s.set_works(json(r#"[{"kind":"wire","line":[[-150,-30],[150,-29]]}]"#))
            .unwrap();
        // Wire leaves the ground as it was.
        assert!((s.terrain().height_at(0.0, -30.0) - 100.0).abs() < 1e-4);
        let nav = s.nav().unwrap();
        let across = |p: crate::nav::Profile| {
            nav.line_min([0.0, -60.0], [3.0, -12.0], |c| crate::nav::factor(c, p))
        };
        let wheeled = crate::nav::Profile {
            mover: crate::nav::Mover::Wheeled,
            road: 2.0,
            avoid: 0,
        };
        let tracked = crate::nav::Profile {
            mover: crate::nav::Mover::Tracked,
            ..wheeled
        };
        assert!((across(crate::nav::Profile::FOOT) - 0.1).abs() < 1e-6);
        assert!((across(wheeled) - 0.3).abs() < 1e-6);
        assert!((across(tracked) - 0.8).abs() < 1e-6);
    }

    #[test]
    fn a_ditch_stops_every_vehicle_and_soldiers_climb_through() {
        let mut s = village();
        s.set_works(json(r#"[{"kind":"ditch","line":[[-150,-40],[150,-40]]}]"#))
            .unwrap();
        let t = s.terrain();
        assert!(
            (t.height_at(0.0, -40.0) - 97.0).abs() < 1e-3,
            "{}",
            t.height_at(0.0, -40.0)
        );
        assert!((t.height_at(0.0, -42.0) - 97.0).abs() < 1e-3, "5 m wide");
        assert!(
            t.height_at(0.0, -44.0) > 100.0,
            "spoil {}",
            t.height_at(0.0, -44.0)
        );
        let nav = s.nav().unwrap();
        for mover in [crate::nav::Mover::Tracked, crate::nav::Mover::Wheeled] {
            let p = crate::nav::Profile {
                mover,
                road: 2.0,
                avoid: 0,
            };
            assert_eq!(
                nav.line_min([0.0, -70.0], [0.0, -10.0], |c| crate::nav::factor(c, p)),
                0.0
            );
        }
        let foot = nav.line_min([0.0, -70.0], [0.0, -10.0], |c| {
            crate::nav::factor(c, crate::nav::Profile::FOOT)
        });
        assert!((foot - 0.4).abs() < 1e-6, "{foot}");
        // Soldiers in it are in a hole, not on a fire step, and don't go to it for cover.
        let u = s.spawn("us_rifleman", 0, 0.0, -40.0, 0.0).unwrap() as usize;
        assert_eq!(s.parapet(u), None);
        let v = s.spawn("us_rifleman", 0, 0.0, -30.0, 0.0).unwrap() as usize;
        assert_eq!(s.trench_spot(v), None);
    }

    #[test]
    fn teeth_stop_vehicles_but_not_soldiers() {
        let mut s = village();
        s.set_works(json(r#"[{"kind":"teeth","line":[[-150,-30],[150,-29]]}]"#))
            .unwrap();
        let nav = s.nav().unwrap();
        let tracked = crate::nav::Profile {
            mover: crate::nav::Mover::Tracked,
            road: 2.0,
            avoid: 0,
        };
        for x in [-120.0, -37.0, 0.0, 55.5, 120.0] {
            assert_eq!(
                nav.line_min([x, -60.0], [x + 3.0, -12.0], |c| crate::nav::factor(
                    c, tracked
                )),
                0.0
            );
            let foot = nav.line_min([x, -60.0], [x + 3.0, -12.0], |c| {
                crate::nav::factor(c, crate::nav::Profile::FOOT)
            });
            assert!(foot > 0.5, "{foot}");
        }
        // The terrain's own line of sight is as it was.
        assert!(
            s.terrain()
                .line_of_sight([0.0, 101.0, -60.0], [0.0, 101.0, -12.0])
        );
    }

    #[test]
    fn ruins_take_their_share_of_houses_and_open_them_to_soldiers() {
        let mut s = village();
        s.set_works(json(
            r#"[{"kind":"ruins","centre":[0,0],"radius_m":200,"share":0.5}]"#,
        ))
        .unwrap();
        let n = s.ruins().len();
        assert!((2..=6).contains(&n), "{n} of 8 houses ruined");
        for r in s.ruins().to_vec() {
            let (kind, top) = s.terrain().obstacle_at(r.centre[0], r.centre[1]);
            assert_eq!(kind, crate::Obstacle::Building);
            assert!((top - 102.0).abs() < 0.01, "rubble {top}");
            let f = s
                .nav()
                .unwrap()
                .factor_at(r.centre, crate::nav::Profile::FOOT);
            assert!(f > 0.0 && f < 0.6, "{f}");
        }
        s.set_works(json(
            r#"[{"kind":"ruins","centre":[0,0],"radius_m":200,"share":1}]"#,
        ))
        .unwrap();
        assert_eq!(s.ruins().len(), 8);
        s.set_works(json(
            r#"[{"kind":"ruins","centre":[0,0],"radius_m":200,"share":0}]"#,
        ))
        .unwrap();
        assert_eq!(s.ruins().len(), 0);
    }

    #[test]
    fn a_wreck_stands_in_the_way() {
        let mut s = village();
        s.set_works(json(
            r#"[{"kind":"wreck","at":[0,-150],"facing_deg":90,"unit":"t_90m"}]"#,
        ))
        .unwrap();
        let (kind, top) = s.terrain().obstacle_at(2.0, -150.0);
        assert_eq!((kind, top), (crate::Obstacle::Building, 102.0));
        assert_eq!(
            s.terrain().obstacle_at(0.0, -147.0).0,
            crate::Obstacle::Open,
            "turned 90°: narrow along z"
        );
    }

    #[test]
    fn mines_stop_a_tank_and_hurt_a_soldier_and_then_the_side_goes_round() {
        let mut s = village();
        s.set_works(json(
            r#"[{"kind":"minefield","centre":[0,-120],"radius_m":30,"mine":"anti_tank","mines":400},
                {"kind":"minefield","centre":[150,-120],"radius_m":20,"mine":"anti_personnel","mines":600}]"#,
        ))
        .unwrap();
        assert_eq!(s.minefields()[0].mines.len(), 400);
        let tank = s.spawn("t_90m", 1, 0.0, -190.0, 0.0).unwrap();
        let man = s.spawn("ru_rifleman", 1, 150.0, -160.0, 0.0).unwrap();
        s.order(tank, Order::MoveTo { x: 0.0, z: -50.0 });
        s.order(man, Order::MoveTo { x: 150.0, z: -80.0 });
        let (tank, man) = (tank as usize, man as usize);
        for _ in 0..1800 {
            s.step();
        }
        assert!(s.stats().mines >= 2, "{} mines went off", s.stats().mines);
        assert!(
            s.units()[tank].vehicle.mobility_kill,
            "the tank lost its running gear"
        );
        assert!(
            s.units()[man].wound != crate::sim::Wound::None,
            "the soldier was hurt"
        );
        assert!(
            s.minefields()[0].known[1] && s.minefields()[1].known[1],
            "red knows both now"
        );
        // A second tank of that side plans its way round the field it now knows.
        let second = s.spawn("t_90m", 1, 0.0, -190.0, 0.0).unwrap();
        s.order(second, Order::MoveTo { x: 0.0, z: -50.0 });
        let second = second as usize;
        let fired = s.stats().mines;
        for _ in 0..3600 {
            s.step();
        }
        let p = s.units()[second].pos;
        assert!(
            (p[0]).abs() < 8.0 && (p[2] + 50.0).abs() < 8.0,
            "got there: {p:?}"
        );
        assert!(!s.units()[second].vehicle.mobility_kill);
        assert_eq!(s.stats().mines, fired, "no more mines");
    }
}
