// SPDX-License-Identifier: AGPL-3.0-or-later
//! Movement over a real map: how fast each kind of mover gets across each patch of ground, and A*
//! paths around what's in the way.
//!
//! The nav grid joins the heightfield's obstacles (woods, buildings) and going (roads, tracks, water,
//! wetland: mapforge's going.u8) into one class byte per cell of about 4 m. Buildings and water stop
//! everyone (bridges are road); woods slow soldiers, and stop wheeled vehicles and, once the trees are
//! tall, tracked ones; roads and tracks are faster and clear woods. A map with neither layer has no
//! nav grid, and units go straight to where they're sent.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::Heightfield;

/// What carries a unit over the ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mover {
    Foot,
    Wheeled,
    Tracked,
}

impl Mover {
    /// The one of the two stopped by more ground: wheeled, then tracked, then foot.
    pub fn worst(self, other: Mover) -> Mover {
        let rank = |m: Mover| match m {
            Mover::Foot => 0,
            Mover::Tracked => 1,
            Mover::Wheeled => 2,
        };
        if rank(other) > rank(self) {
            other
        } else {
            self
        }
    }
}

/// How a unit gets over the ground: what carries it, how many times its cross-country speed it
/// goes on a road, and class bits its routes keep out of (`MINES_KNOWN`: minefields its side knows).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Profile {
    pub mover: Mover,
    pub road: f32,
    pub avoid: Class,
}

impl Profile {
    pub const FOOT: Profile = Profile {
        mover: Mover::Foot,
        road: 1.2,
        avoid: 0,
    };
}

/// Class of a nav cell: its going (the low 4 bits) and flags.
pub type Class = u16;
// 0 open, 1 road, 2 track, 3 water, 4 wetland, 5 trench, 6 teeth, 7 rubble, 8 wire, 9 anti-tank ditch.
const GOING: Class = 0b1111;
const ROAD: Class = 1;
const TRACK: Class = 2;
const WATER: Class = 3;
const WETLAND: Class = 4;
const TRENCH: Class = 5;
const TEETH: Class = 6;
const RUBBLE: Class = 7;
const WIRE: Class = 8;
const DITCH: Class = 9;
const BUILDING: Class = 1 << 4;
const WOODS: Class = 1 << 5;
const TALL_WOODS: Class = 1 << 6;
/// Cells of a minefield known to blue (bit 7) and to red (bit 8): their routes keep out of them.
pub const MINES_KNOWN: [Class; 2] = [1 << 7, 1 << 8];

/// Canopy height (m) from which woods stop tracked vehicles; they push through younger trees.
pub const TALL_WOODS_M: u8 = 8;
/// About how big a nav cell is (a whole number of height cells).
pub const NAV_CELL_M: f32 = 4.0;

/// Speed on a cell of class `class`, as a share of the mover's cross-country speed (0: can't pass).
pub fn factor(class: Class, p: Profile) -> f32 {
    if class & BUILDING != 0 {
        return 0.0;
    }
    match class & GOING {
        ROAD => return p.road,
        TRACK => {
            return match p.mover {
                Mover::Foot => p.road,
                _ => (1.0 + p.road) * 0.5,
            };
        }
        WATER => return 0.0,
        // Climbing in and out of a trench, between the teeth, over rubble: slow on foot, slow or
        // impossible for tracks, impossible on wheels.
        TRENCH => {
            return match p.mover {
                Mover::Foot => 0.5,
                Mover::Tracked => 0.35,
                Mover::Wheeled => 0.0,
            };
        }
        TEETH => return if p.mover == Mover::Foot { 0.7 } else { 0.0 },
        // Barbed wire: soldiers have to cut or climb a way through; it tangles wheels, and tracks
        // roll over it.
        WIRE => {
            return match p.mover {
                Mover::Foot => 0.1,
                Mover::Tracked => 0.8,
                Mover::Wheeled => 0.3,
            };
        }
        // An anti-tank ditch: too wide and deep for any vehicle; soldiers climb down and up.
        DITCH => return if p.mover == Mover::Foot { 0.4 } else { 0.0 },
        RUBBLE => {
            return match p.mover {
                Mover::Foot => 0.45,
                Mover::Tracked => 0.3,
                Mover::Wheeled => 0.0,
            };
        }
        _ => {}
    }
    let mut f = 1.0;
    if class & GOING == WETLAND {
        f = match p.mover {
            Mover::Foot => 0.6,
            Mover::Tracked => 0.4,
            Mover::Wheeled => 0.2,
        };
    }
    if class & WOODS != 0 {
        f *= match p.mover {
            Mover::Foot => 0.75,
            Mover::Tracked if class & TALL_WOODS == 0 => 0.35,
            _ => 0.0,
        };
    }
    f
}

/// Speed for planning a route: `factor`, with the cells `p.avoid` names closed, and roads counting
/// above cross-country speed only when the route keeps to them.
pub fn plan(class: Class, p: Profile, prefer_roads: bool) -> f32 {
    if class & p.avoid != 0 {
        return 0.0;
    }
    let f = factor(class, p);
    if prefer_roads { f } else { f.min(1.0) }
}

/// The map's ground for movement, about 4 m a cell.
#[derive(Clone, Debug)]
pub struct Nav {
    width: usize,
    depth: usize,
    /// Height samples per nav cell along each axis.
    k: usize,
    cell: f32,
    /// Position of height sample (0, 0) and the spacing of samples.
    origin: [f32; 2],
    sample: f32,
    class: Vec<Class>,
}

impl Nav {
    /// The nav grid of a heightfield, or None if it has neither obstacles nor going.
    pub fn build(hf: &Heightfield) -> Option<Nav> {
        let (obs, going) = (hf.obstacles(), hf.going());
        if obs.is_empty() && going.is_empty() {
            return None;
        }
        let (hw, hd, hc) = (hf.width(), hf.depth(), hf.cell());
        let k = ((NAV_CELL_M / hc).round() as usize).max(1);
        let (width, depth) = (hw.div_ceil(k), hd.div_ceil(k));
        let mut class: Vec<Class> = vec![0; width * depth];
        for cz in 0..depth {
            for cx in 0..width {
                // Counts over the block's samples.
                let (mut n, mut building, mut water, mut wet, mut woods, mut tall) =
                    (0, 0, 0, 0, 0, 0);
                let (mut road, mut track) = (false, false);
                let (mut trench, mut teeth, mut rubble) = (false, false, false);
                let (mut wire, mut ditch) = (false, false);
                for iz in cz * k..((cz + 1) * k).min(hd) {
                    for ix in cx * k..((cx + 1) * k).min(hw) {
                        let i = iz * hw + ix;
                        n += 1;
                        if let Some(&o) = obs.get(i) {
                            match o >> 6 {
                                1 => {
                                    woods += 1;
                                    tall += ((o & 63) >= TALL_WOODS_M) as u32;
                                }
                                2 => building += 1,
                                _ => {}
                            }
                        }
                        match going.get(i).copied().unwrap_or(0) as Class {
                            ROAD => road = true,
                            TRACK => track = true,
                            WATER => water += 1,
                            WETLAND => wet += 1,
                            TRENCH => trench = true,
                            TEETH => teeth = true,
                            RUBBLE => rubble = true,
                            WIRE => wire = true,
                            DITCH => ditch = true,
                            _ => {}
                        }
                    }
                }
                // A ditch, teeth, wire, a trench or rubble anywhere in the cell make it one (a line of
                // teeth is narrower than a cell, and must have no gap), then a road or track
                // (likewise); buildings, water and wetland need most of it, so gaps between houses
                // stay open.
                let mut c = if ditch {
                    DITCH
                } else if teeth {
                    TEETH
                } else if wire {
                    WIRE
                } else if trench {
                    TRENCH
                } else if rubble {
                    RUBBLE
                } else if road {
                    ROAD
                } else if track {
                    TRACK
                } else if water * 2 > n {
                    WATER
                } else if wet * 2 > n {
                    WETLAND
                } else {
                    0
                };
                if building * 2 > n {
                    c |= BUILDING;
                }
                if woods * 2 >= n {
                    c |= WOODS;
                }
                if tall * 2 >= n {
                    c |= TALL_WOODS;
                }
                class[cz * width + cx] = c;
            }
        }
        Some(Nav {
            width,
            depth,
            k,
            cell: hc * k as f32,
            origin: [hf.min_x(), hf.min_z()],
            sample: hc,
            class,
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

    /// Cell holding map point (x, z) (clamped to the map).
    pub fn index(&self, p: [f32; 2]) -> usize {
        let ix = ((p[0] - self.origin[0]) / self.sample).round().max(0.0) as usize / self.k;
        let iz = ((p[1] - self.origin[1]) / self.sample).round().max(0.0) as usize / self.k;
        iz.min(self.depth - 1) * self.width + ix.min(self.width - 1)
    }

    /// Centre of cell `i` (map x, z).
    pub fn centre(&self, i: usize) -> [f32; 2] {
        let (ix, iz) = (i % self.width, i / self.width);
        let half = (self.k as f32 - 1.0) * 0.5;
        [
            self.origin[0] + (ix as f32 * self.k as f32 + half) * self.sample,
            self.origin[1] + (iz as f32 * self.k as f32 + half) * self.sample,
        ]
    }

    pub fn class(&self, i: usize) -> Class {
        self.class[i]
    }

    /// Speed factor for `p` at map point (x, z).
    pub fn factor_at(&self, at: [f32; 2], p: Profile) -> f32 {
        factor(self.class[self.index(at)], p)
    }

    /// The class at map point (x, z).
    pub fn class_at(&self, at: [f32; 2]) -> Class {
        self.class[self.index(at)]
    }

    /// Sets `bit` on every cell whose middle is within `radius` of `centre`, and on the cell holding
    /// the centre (a known minefield).
    pub fn mark(&mut self, centre: [f32; 2], radius: f32, bit: Class) {
        let c = self.index(centre);
        self.class[c] |= bit;
        let lo = self.index([centre[0] - radius, centre[1] - radius]);
        let hi = self.index([centre[0] + radius, centre[1] + radius]);
        for iz in lo / self.width..=hi / self.width {
            for ix in lo % self.width..=hi % self.width {
                let i = iz * self.width + ix;
                let m = self.centre(i);
                if (m[0] - centre[0]).powi(2) + (m[1] - centre[1]).powi(2) <= radius * radius {
                    self.class[i] |= bit;
                }
            }
        }
    }

    /// The lowest of `f` (a speed factor from a class) along the straight line from `a` to `b`
    /// (0: something on it stops the mover). Looks every quarter cell.
    pub fn line_min(&self, a: [f32; 2], b: [f32; 2], f: impl Fn(Class) -> f32) -> f32 {
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let steps = (((dx * dx + dz * dz).sqrt() / (self.cell * 0.25)).ceil() as usize).max(1);
        let mut lowest = f32::INFINITY;
        let mut last = usize::MAX;
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let i = self.index([a[0] + dx * t, a[1] + dz * t]);
            if i == last {
                continue;
            }
            last = i;
            lowest = lowest.min(f(self.class[i]));
            if lowest <= 0.0 {
                return 0.0;
            }
        }
        lowest
    }

    /// The nearest cell to `i` (within `radius` cells) that `f` lets a mover onto; of those as near,
    /// the one nearest `toward`.
    fn nearest_open(
        &self,
        i: usize,
        radius: usize,
        f: &impl Fn(Class) -> f32,
        toward: usize,
    ) -> Option<usize> {
        let (cx, cz) = ((i % self.width) as i64, (i / self.width) as i64);
        let (tx, tz) = ((toward % self.width) as i64, (toward / self.width) as i64);
        let mut best: Option<(i64, usize)> = None;
        for r in 1..=radius as i64 {
            for dz in -r..=r {
                for dx in -r..=r {
                    if dx.abs() != r && dz.abs() != r {
                        continue; // only the ring at distance r
                    }
                    let (x, z) = (cx + dx, cz + dz);
                    if x < 0 || z < 0 || x >= self.width as i64 || z >= self.depth as i64 {
                        continue;
                    }
                    let j = z as usize * self.width + x as usize;
                    let d2 = (x - tx).pow(2) + (z - tz).pow(2);
                    if f(self.class[j]) > 0.0 && best.is_none_or(|b| d2 < b.0) {
                        best = Some((d2, j));
                    }
                }
            }
            if best.is_some() {
                return best.map(|b| b.1);
            }
        }
        None
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Open {
    f: f32,
    i: u32,
}
impl Eq for Open {}
impl Ord for Open {
    fn cmp(&self, other: &Self) -> Ordering {
        other.f.total_cmp(&self.f).then(other.i.cmp(&self.i)) // a min-heap on f
    }
}
impl PartialOrd for Open {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The eight neighbours: (dx, dz, length in cells).
const DIRS: [(i32, i32, f32); 8] = [
    (1, 0, 1.0),
    (-1, 0, 1.0),
    (0, 1, 1.0),
    (0, -1, 1.0),
    (1, 1, std::f32::consts::SQRT_2),
    (-1, 1, std::f32::consts::SQRT_2),
    (1, -1, std::f32::consts::SQRT_2),
    (-1, -1, std::f32::consts::SQRT_2),
];

/// A* over a nav grid, keeping its working arrays between searches.
#[derive(Default)]
pub struct Pathfinder {
    g: Vec<f32>,
    /// Direction index + 1 that reached each cell (0: the start).
    came: Vec<u8>,
    /// Search stamp << 1 | closed, per cell; cells from older searches count as unseen.
    state: Vec<u32>,
    stamp: u32,
    heap: BinaryHeap<Open>,
    /// Cells expanded by the last search.
    pub expanded: usize,
    /// The last search went block by block (`block_route`).
    pub by_blocks: bool,
}

impl Pathfinder {
    /// A path for `p` from `from` to `to` (map x, z): the points to head for in turn, the last one
    /// `to` (or the nearest open spot to it if `to` can't be reached, e.g. inside a building). With
    /// `prefer_roads` the search counts road speed and so keeps to roads where they're faster; without,
    /// roads count as open ground (a tactical move across country). A way the search can't find within
    /// `max_nodes` expanded cells is looked for block by block (`block_route`). None if there's no way.
    pub fn find(
        &mut self,
        nav: &Nav,
        p: Profile,
        prefer_roads: bool,
        from: [f32; 2],
        to: [f32; 2],
        max_nodes: usize,
    ) -> Option<Vec<[f32; 2]>> {
        self.expanded = 0;
        self.by_blocks = false;
        let plan = |c: Class| plan(c, p, prefer_roads);
        let n = nav.width * nav.depth;
        if self.state.len() != n {
            self.g = vec![0.0; n];
            self.came = vec![0; n];
            self.state = vec![0; n];
            self.stamp = 0;
        }
        // Out of a building or water (placed there): from the nearest open cell. To one: the nearest
        // open cell beside it.
        let raw_start = nav.index(from);
        let start = if plan(nav.class[raw_start]) > 0.0 {
            raw_start
        } else {
            nav.nearest_open(raw_start, 8, &plan, nav.index(to))?
        };
        let raw_goal = nav.index(to);
        let goal = if plan(nav.class[raw_goal]) > 0.0 {
            raw_goal
        } else {
            nav.nearest_open(raw_goal, 12, &plan, start)?
        };
        let best = if prefer_roads { p.road.max(1.0) } else { 1.0 };
        // Octile distance at the best speed, a little inflated: much faster, rarely much longer. A search
        // that runs out of cells (a long way round woods on a big map) goes block by block instead.
        let found = self.search(nav, &plan, start, goal, best, 1.2, max_nodes);
        let cells = if found {
            self.trace(nav, goal)
        } else if self.expanded > max_nodes {
            let tried = self.expanded;
            self.by_blocks = true;
            let route = self.block_route(nav, &plan, start, goal, best, max_nodes);
            self.expanded += tried;
            route?
        } else {
            return None; // no way at all
        };
        let mut pts: Vec<[f32; 2]> = cells.iter().map(|c| nav.centre(*c)).collect();
        if start == raw_start {
            pts[0] = from;
        }
        let last = pts.len() - 1;
        if goal == raw_goal {
            pts[last] = to;
        }
        Some(smooth(nav, &cells, &pts, &plan, start == raw_start))
    }

    /// The cells of the way the last search found to `goal`, from its start.
    fn trace(&self, nav: &Nav, goal: usize) -> Vec<usize> {
        let mut cells = vec![goal];
        let mut i = goal;
        while self.came[i] != 0 {
            let (dx, dz, _) = DIRS[self.came[i] as usize - 1];
            let (x, z) = ((i % nav.width) as i32 - dx, (i / nav.width) as i32 - dz);
            i = z as usize * nav.width + x as usize;
            cells.push(i);
        }
        cells.reverse();
        cells
    }

    /// A way too long round for the cell-by-cell search (kilometres of woods for a wheeled vehicle on a
    /// big map), in two levels. First A* over blocks of `BLOCK` x `BLOCK` cells: a block leads to a
    /// neighbour where an open cell on its edge meets an open cell across it, and costs the mean time
    /// of its open cells. Then cell by cell from block to block, `LEG_BLOCKS` blocks a leg, each leg
    /// ending on the crossing into the next block of the route. The cells of the way, start to goal;
    /// None if no blocks lead there, or a leg finds no way. Counts its work in `expanded`.
    fn block_route(
        &mut self,
        nav: &Nav,
        plan: &impl Fn(Class) -> f32,
        start: usize,
        goal: usize,
        best: f32,
        max_nodes: usize,
    ) -> Option<Vec<usize>> {
        let mut blocks = Blocks::new(nav);
        let route = blocks.route(nav, plan, start, goal, best, &mut self.heap);
        let mut work = blocks.work;
        let Some(route) = route else {
            self.expanded = work;
            return None;
        };
        // Leg ends: the crossings out of every LEG_BLOCKS-th block of the route, then the goal.
        let mut ends: Vec<usize> = (1..route.len() / LEG_BLOCKS)
            .filter_map(|k| {
                let (a, b) = (route[k * LEG_BLOCKS], route[k * LEG_BLOCKS + 1]);
                blocks.crossing(nav, plan, a, b)
            })
            .collect();
        ends.push(goal);
        let mut cells = vec![start];
        for end in ends {
            let from = *cells.last().unwrap();
            if from == end {
                continue;
            }
            let found = self.search(nav, plan, from, end, best, 1.2, max_nodes);
            work += self.expanded;
            if !found {
                self.expanded = work;
                return None;
            }
            cells.extend(self.trace(nav, end).into_iter().skip(1));
        }
        self.expanded = work;
        Some(cells)
    }

    /// One A* search from `start` to `goal` (cells), its heuristic the octile distance at `best` times
    /// the cross-country speed, inflated by `weight`. Leaves the way in `came`; false if there's none, or
    /// none within `max_nodes` expanded cells (then `expanded` is over `max_nodes`).
    #[allow(clippy::too_many_arguments)]
    fn search(
        &mut self,
        nav: &Nav,
        plan: &impl Fn(Class) -> f32,
        start: usize,
        goal: usize,
        best: f32,
        weight: f32,
        max_nodes: usize,
    ) -> bool {
        self.expanded = 0;
        self.stamp += 1;
        if self.stamp >= u32::MAX >> 1 {
            self.state.iter_mut().for_each(|s| *s = 0);
            self.stamp = 1;
        }
        let seen = self.stamp << 1;
        let (gx, gz) = ((goal % nav.width) as f32, (goal / nav.width) as f32);
        let h = |i: usize| {
            let dx = ((i % nav.width) as f32 - gx).abs();
            let dz = ((i / nav.width) as f32 - gz).abs();
            (dx.max(dz) + (std::f32::consts::SQRT_2 - 1.0) * dx.min(dz)) * nav.cell / best * weight
        };
        self.heap.clear();
        self.g[start] = 0.0;
        self.came[start] = 0;
        self.state[start] = seen;
        self.heap.push(Open {
            f: h(start),
            i: start as u32,
        });
        while let Some(Open { i, .. }) = self.heap.pop() {
            let i = i as usize;
            if self.state[i] == seen | 1 {
                continue; // already closed via a better entry
            }
            self.state[i] = seen | 1;
            if i == goal {
                return true;
            }
            self.expanded += 1;
            if self.expanded > max_nodes {
                return false;
            }
            let (x, z) = ((i % nav.width) as i32, (i / nav.width) as i32);
            for (d, &(dx, dz, len)) in DIRS.iter().enumerate() {
                let (nx, nz) = (x + dx, z + dz);
                if nx < 0 || nz < 0 || nx >= nav.width as i32 || nz >= nav.depth as i32 {
                    continue;
                }
                let j = nz as usize * nav.width + nx as usize;
                if self.state[j] == seen | 1 {
                    continue;
                }
                let f = plan(nav.class[j]);
                if f <= 0.0 {
                    continue;
                }
                // No cutting a blocked corner.
                if dx != 0
                    && dz != 0
                    && (plan(nav.class[z as usize * nav.width + nx as usize]) <= 0.0
                        || plan(nav.class[nz as usize * nav.width + x as usize]) <= 0.0)
                {
                    continue;
                }
                let g = self.g[i] + len * nav.cell / f;
                if self.state[j] != seen || g < self.g[j] {
                    self.g[j] = g;
                    self.came[j] = d as u8 + 1;
                    self.state[j] = seen;
                    self.heap.push(Open {
                        f: g + h(j),
                        i: j as u32,
                    });
                }
            }
        }
        false
    }
}

/// Cells along a side of a block in a block-by-block route (32 m with 4 m cells).
const BLOCK: usize = 8;
/// Blocks of a block route each cell-by-cell leg covers.
const LEG_BLOCKS: usize = 6;
/// Fastest speed the block search's heuristic counts on: a block's mean speed is near cross-country
/// speed even with a road through it, so the road speed `best` would make it look everywhere.
const BLOCK_BEST: f32 = 1.0;

/// The nav grid in blocks of `BLOCK` x `BLOCK` cells, for long routes (`Pathfinder::block_route`).
struct Blocks {
    width: usize,
    depth: usize,
    /// Each block's planning speed once worked out (-1: not yet; 0: nothing in it is open).
    speed: Vec<f32>,
    /// Work done, in cell expansions' worth.
    work: usize,
}

impl Blocks {
    fn new(nav: &Nav) -> Self {
        let (width, depth) = (nav.width.div_ceil(BLOCK), nav.depth.div_ceil(BLOCK));
        Blocks {
            width,
            depth,
            speed: vec![-1.0; width * depth],
            work: 0,
        }
    }

    /// The block holding cell `cell`.
    fn of(&self, nav: &Nav, cell: usize) -> usize {
        (cell / nav.width / BLOCK) * self.width + (cell % nav.width) / BLOCK
    }

    /// Block `b`'s planning speed: the harmonic mean of its open cells' speeds (0 if none is open).
    fn speed(&mut self, nav: &Nav, plan: &impl Fn(Class) -> f32, b: usize) -> f32 {
        if self.speed[b] < 0.0 {
            let (bx, bz) = (b % self.width, b / self.width);
            let (mut open, mut time) = (0usize, 0.0f32);
            for z in bz * BLOCK..((bz + 1) * BLOCK).min(nav.depth) {
                for x in bx * BLOCK..((bx + 1) * BLOCK).min(nav.width) {
                    let f = plan(nav.class[z * nav.width + x]);
                    if f > 0.0 {
                        open += 1;
                        time += 1.0 / f;
                    }
                }
            }
            self.work += BLOCK;
            self.speed[b] = if open == 0 { 0.0 } else { open as f32 / time };
        }
        self.speed[b]
    }

    /// The cell on block `a`'s side of the way into `b`, one of its eight neighbours: of the open cells
    /// along the edge they share that meet an open cell across it, the one nearest the edge's middle
    /// (diagonally, the corner cell, if the corner isn't cut). None if there's no way across.
    fn crossing(
        &self,
        nav: &Nav,
        plan: &impl Fn(Class) -> f32,
        a: usize,
        b: usize,
    ) -> Option<usize> {
        let (ax, az) = ((a % self.width) as i64, (a / self.width) as i64);
        let (dx, dz) = ((b % self.width) as i64 - ax, (b / self.width) as i64 - az);
        let open = |x: i64, z: i64| plan(nav.class[z as usize * nav.width + x as usize]) > 0.0;
        let k = BLOCK as i64;
        let (x0, x1) = (ax * k, ((ax + 1) * k).min(nav.width as i64) - 1);
        let (z0, z1) = (az * k, ((az + 1) * k).min(nav.depth as i64) - 1);
        let ex = if dx > 0 { x1 } else { x0 };
        let ez = if dz > 0 { z1 } else { z0 };
        if dx != 0 && dz != 0 {
            let ok =
                open(ex, ez) && open(ex + dx, ez + dz) && open(ex + dx, ez) && open(ex, ez + dz);
            return ok.then_some(ez as usize * nav.width + ex as usize);
        }
        let (lo, hi) = if dx != 0 { (z0, z1) } else { (x0, x1) };
        let mid = (lo + hi) / 2;
        let mut best: Option<(i64, usize)> = None;
        for t in lo..=hi {
            let (x, z) = if dx != 0 { (ex, t) } else { (t, ez) };
            if (best.is_none_or(|b| (t - mid).abs() < b.0)) && open(x, z) && open(x + dx, z + dz) {
                best = Some(((t - mid).abs(), z as usize * nav.width + x as usize));
            }
        }
        best.map(|b| b.1)
    }

    /// A* over blocks, from the block of cell `start` to that of cell `goal`: the blocks in order.
    fn route(
        &mut self,
        nav: &Nav,
        plan: &impl Fn(Class) -> f32,
        start: usize,
        goal: usize,
        best: f32,
        heap: &mut BinaryHeap<Open>,
    ) -> Option<Vec<usize>> {
        let n = self.width * self.depth;
        let (s, g) = (self.of(nav, start), self.of(nav, goal));
        let mut cost = vec![f32::INFINITY; n];
        let mut came = vec![u32::MAX; n];
        let mut closed = vec![false; n];
        let side = nav.cell * BLOCK as f32;
        let w = self.width;
        let (gx, gz) = ((g % w) as f32, (g / w) as f32);
        let h = |b: usize| {
            let dx = ((b % w) as f32 - gx).abs();
            let dz = ((b / w) as f32 - gz).abs();
            (dx.max(dz) + (std::f32::consts::SQRT_2 - 1.0) * dx.min(dz)) * side
                / best.min(BLOCK_BEST)
                * 1.2
        };
        heap.clear();
        cost[s] = 0.0;
        heap.push(Open {
            f: h(s),
            i: s as u32,
        });
        while let Some(Open { i, .. }) = heap.pop() {
            let i = i as usize;
            if closed[i] {
                continue;
            }
            closed[i] = true;
            if i == g {
                let mut out = vec![g];
                while *out.last().unwrap() != s {
                    out.push(came[*out.last().unwrap()] as usize);
                }
                out.reverse();
                return Some(out);
            }
            self.work += BLOCK;
            let (x, z) = ((i % self.width) as i32, (i / self.width) as i32);
            for &(dx, dz, len) in &DIRS {
                let (nx, nz) = (x + dx, z + dz);
                if nx < 0 || nz < 0 || nx >= self.width as i32 || nz >= self.depth as i32 {
                    continue;
                }
                let j = nz as usize * self.width + nx as usize;
                if closed[j] {
                    continue;
                }
                let f = self.speed(nav, plan, j);
                if f <= 0.0 || self.crossing(nav, plan, i, j).is_none() {
                    continue;
                }
                let c = cost[i] + len * side / f;
                if c < cost[j] {
                    cost[j] = c;
                    came[j] = i as u32;
                    heap.push(Open {
                        f: c + h(j),
                        i: j as u32,
                    });
                }
            }
        }
        None
    }
}

/// Straightens a cell-by-cell path: from each point, on to the furthest later point the straight line
/// reaches over ground no slower than the path's own between them (so a road isn't cut across a field).
/// Returns the points to head for (the start left out).
fn smooth(
    nav: &Nav,
    cells: &[usize],
    pts: &[[f32; 2]],
    plan: &impl Fn(Class) -> f32,
    open_start: bool,
) -> Vec<[f32; 2]> {
    let last = pts.len() - 1;
    let mut out = Vec::new();
    let mut a = 0;
    // From inside a building: first out to the open cell the search started from.
    if !open_start && last > 0 {
        out.push(pts[0]);
    }
    while a < last {
        let mut best = a + 1;
        let mut worst = plan(nav.class[cells[a + 1]]);
        let mut k = a + 2;
        while k <= last && k - a <= 48 {
            worst = worst.min(plan(nav.class[cells[k]]));
            if nav.line_min(pts[a], pts[k], plan) + 1e-4 >= worst {
                best = k;
            } else {
                break;
            }
            k += 1;
        }
        out.push(pts[best]);
        a = best;
    }
    if out.is_empty() {
        out.push(pts[last]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat 400 x 400 m map at 2 m (nav cells of 4 m), with layers drawn by `paint(x, z)` returning
    /// (obstacle byte, going byte).
    fn map(paint: impl Fn(f32, f32) -> (u8, u8)) -> Nav {
        let n = 201;
        let mut h = Heightfield::flat(n, n, 2.0, 0.0);
        let (mut o, mut g) = (vec![0u8; n * n], vec![0u8; n * n]);
        for iz in 0..n {
            for ix in 0..n {
                let (x, z) = (h.min_x() + ix as f32 * 2.0, h.min_z() + iz as f32 * 2.0);
                (o[iz * n + ix], g[iz * n + ix]) = paint(x, z);
            }
        }
        h.set_obstacles(o).unwrap();
        h.set_going(g).unwrap();
        Nav::build(&h).unwrap()
    }

    const HOUSE: u8 = (2 << 6) | 6;
    const PINES: u8 = (1 << 6) | 20;
    const TANK: Profile = Profile {
        mover: Mover::Tracked,
        road: 1.6,
        avoid: 0,
    };
    const BTR: Profile = Profile {
        mover: Mover::Wheeled,
        road: 2.5,
        avoid: 0,
    };

    fn length(from: [f32; 2], path: &[[f32; 2]]) -> f32 {
        let mut at = from;
        let mut sum = 0.0;
        for p in path {
            sum += ((p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2)).sqrt();
            at = *p;
        }
        sum
    }

    /// Every leg of the path passes for `p` (nothing on it stops the mover).
    fn passable(nav: &Nav, from: [f32; 2], path: &[[f32; 2]], p: Profile) -> bool {
        let mut at = from;
        path.iter().all(|q| {
            let ok = nav.line_min(at, *q, |c| factor(c, p)) > 0.0;
            at = *q;
            ok
        })
    }

    #[test]
    fn ground_classes_slow_or_stop_each_mover() {
        assert_eq!(factor(BUILDING, Profile::FOOT), 0.0);
        assert_eq!(factor(BUILDING | ROAD, BTR), 0.0);
        assert_eq!(factor(WATER, TANK), 0.0);
        assert_eq!(factor(ROAD | WOODS | TALL_WOODS, BTR), 2.5); // a road through the woods
        assert_eq!(factor(WOODS | TALL_WOODS, TANK), 0.0);
        assert_eq!(factor(WOODS, TANK), 0.35);
        assert_eq!(factor(WOODS, BTR), 0.0);
        assert_eq!(factor(WOODS | TALL_WOODS, Profile::FOOT), 0.75);
        assert_eq!(factor(WETLAND, Profile::FOOT), 0.6);
        assert_eq!(factor(TRACK, BTR), 1.75);
        assert_eq!(factor(0, TANK), 1.0);
        assert_eq!(Mover::Foot.worst(Mover::Wheeled), Mover::Wheeled);
        assert_eq!(Mover::Tracked.worst(Mover::Foot), Mover::Tracked);
    }

    #[test]
    fn a_path_goes_through_the_gap_in_a_row_of_houses() {
        // Houses along z = 0 from x = -150 to 150, with a 10 m gap at x = 100.
        let nav = map(|x, z| {
            let wall = z.abs() <= 6.0 && x.abs() <= 150.0 && !(95.0..=105.0).contains(&x);
            (if wall { HOUSE } else { 0 }, 0)
        });
        let mut pf = Pathfinder::default();
        let (from, to) = ([0.0, -40.0], [0.0, 40.0]);
        assert_eq!(nav.line_min(from, to, |c| factor(c, Profile::FOOT)), 0.0);
        let path = pf
            .find(&nav, Profile::FOOT, false, from, to, 100_000)
            .unwrap();
        assert!(passable(&nav, from, &path, Profile::FOOT), "{path:?}");
        assert_eq!(*path.last().unwrap(), to);
        // Through the gap: up to it and back, about 2 x sqrt(100² + 40²) = 215 m, in a few legs.
        let len = length(from, &path);
        assert!((210.0..240.0).contains(&len), "{len} {path:?}");
        assert!(path.len() <= 5, "{path:?}");
        assert!(
            path.iter()
                .any(|p| (90.0..110.0).contains(&p[0]) && p[1].abs() < 10.0)
        );
    }

    #[test]
    fn tanks_go_round_tall_woods_and_soldiers_through_them() {
        // A 100 m deep band of pines across the map, ending at x = 120.
        let nav = map(|x, z| {
            (
                if z.abs() <= 50.0 && x <= 120.0 {
                    PINES
                } else {
                    0
                },
                0,
            )
        });
        let mut pf = Pathfinder::default();
        let (from, to) = ([0.0, -90.0], [0.0, 90.0]);
        let tank = pf.find(&nav, TANK, false, from, to, 100_000).unwrap();
        assert!(passable(&nav, from, &tank, TANK), "{tank:?}");
        assert!(tank.iter().any(|p| p[0] > 120.0), "{tank:?}");
        // On foot it's quicker to walk the 100 m of woods (at 0.75) than round them.
        let foot = pf
            .find(&nav, Profile::FOOT, false, from, to, 100_000)
            .unwrap();
        let len = length(from, &foot);
        assert!(len < 190.0, "{len} {foot:?}");
        // Wheeled can't get through young woods either; tracked can.
        let young = map(|x, z| {
            (
                if z.abs() <= 50.0 && x <= 120.0 {
                    (1 << 6) | 5
                } else {
                    0
                },
                0,
            )
        });
        assert!(nav.line_min(from, to, |c| factor(c, TANK)) == 0.0);
        assert!(young.line_min(from, to, |c| factor(c, TANK)) > 0.0);
        assert!(young.line_min(from, to, |c| factor(c, BTR)) == 0.0);
    }

    #[test]
    fn vehicles_keep_to_a_road_when_told_to_and_cross_a_bridge() {
        // A river along z = 0 (12 m wide) with a road bridge at x = -150; a road from (-150, -190)
        // up to the bridge and on to (-150, 190), then east along z = 190.
        let nav = map(|x, z| {
            let road = ((x + 150.0).abs() <= 2.0 && z.abs() <= 190.0)
                || ((z - 190.0).abs() <= 2.0 && x >= -150.0);
            let road = road || ((z + 190.0).abs() <= 2.0 && x >= -150.0);
            let going = if road {
                ROAD
            } else if z.abs() <= 6.0 {
                WATER
            } else {
                0
            };
            (0, going as u8)
        });
        let mut pf = Pathfinder::default();
        let (from, to) = ([100.0, -190.0], [100.0, 190.0]);
        // Over the bridge only: the river stops a straight run.
        assert_eq!(nav.line_min(from, to, |c| factor(c, BTR)), 0.0);
        let path = pf.find(&nav, BTR, true, from, to, 200_000).unwrap();
        assert!(passable(&nav, from, &path, BTR));
        assert!(path.iter().any(|p| (p[0] + 150.0).abs() < 4.0), "{path:?}");
        // Told to keep to roads it follows them all the way (corners at the road's turns); across
        // country it heads straight for the bridge.
        let on_road = |p: &[f32; 2]| (p[0] + 150.0).abs() < 4.0 || (p[1].abs() - 190.0).abs() < 4.0;
        assert!(path.iter().all(on_road), "{path:?}");
        let across = pf.find(&nav, BTR, false, from, to, 200_000).unwrap();
        assert!(!across.iter().all(on_road), "{across:?}");
        assert!(length(from, &across) < length(from, &path));
    }

    #[test]
    fn a_goal_inside_a_house_ends_beside_it_and_a_start_inside_one_gets_out() {
        let nav = map(|x, z| {
            (
                if x.abs() <= 10.0 && z.abs() <= 10.0 {
                    HOUSE
                } else {
                    0
                },
                0,
            )
        });
        let mut pf = Pathfinder::default();
        let path = pf
            .find(&nav, Profile::FOOT, false, [-60.0, 0.0], [0.0, 0.0], 50_000)
            .unwrap();
        let end = *path.last().unwrap();
        assert!(
            nav.factor_at(end, Profile::FOOT) > 0.0 && end[0] < -8.0,
            "{end:?}"
        );
        let out = pf
            .find(&nav, Profile::FOOT, false, [0.0, 0.0], [60.0, 0.0], 50_000)
            .unwrap();
        assert!(nav.factor_at(out[0], Profile::FOOT) > 0.0, "{out:?}");
        assert_eq!(*out.last().unwrap(), [60.0, 0.0]);
        // Nowhere to go: walled in.
        let boxed = map(|x, z| {
            let ring =
                (x.abs() <= 30.0 && z.abs() <= 30.0) && !(x.abs() <= 20.0 && z.abs() <= 20.0);
            (if ring { HOUSE } else { 0 }, 0)
        });
        assert!(
            pf.find(
                &boxed,
                Profile::FOOT,
                false,
                [0.0, 0.0],
                [90.0, 0.0],
                50_000
            )
            .is_none()
        );
    }

    #[test]
    fn no_layers_no_nav() {
        assert!(Nav::build(&Heightfield::flat(10, 10, 2.0, 0.0)).is_none());
        let mut h = Heightfield::flat(3, 3, 1.0, 0.0);
        assert!(h.set_going(vec![0; 8]).is_err());
        assert!(h.set_going(vec![9; 9]).is_err());
    }
}
