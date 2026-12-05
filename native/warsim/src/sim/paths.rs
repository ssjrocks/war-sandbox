// SPDX-License-Identifier: AGPL-3.0-or-later
//! Units finding their way round buildings, woods and water: the map's nav grid (`crate::nav`) and A*
//! paths, searched only when the straight way is blocked or slow, and spread over ticks by a budget.

use super::Sim;
use crate::nav::{Nav, Profile};

/// Cells path searches may expand per tick on average, and at most in one burst.
pub(super) const NODES_PER_TICK: f32 = 40_000.0;
pub(super) const NODES_BURST: f32 = 300_000.0;
/// Most cells one search may expand (a way round a few square kilometres of woods).
const MAX_NODES: usize = 250_000;

pub(super) fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// Speed factor of a nav class for planning: with `prefer_roads` roads count at their speed, else
/// as open ground (a tactical move goes across country, but a road still gets it through woods).
pub(super) fn plan_factor(class: crate::nav::Class, p: Profile, prefer_roads: bool) -> f32 {
    crate::nav::plan(class, p, prefer_roads)
}

impl Sim {
    /// Builds the nav grid again after the terrain's layers changed.
    pub(super) fn refresh_nav(&mut self) {
        if self.nav_stale {
            self.nav = Nav::build(&self.terrain);
            self.mark_known_mines();
            self.nav_stale = false;
            for u in &mut self.units {
                u.path.clear();
            }
        }
    }

    /// The profile of a group moving together: its most restricted mover and its slowest road gain.
    pub(super) fn group_profile(&self, members: &[usize]) -> Profile {
        members
            .iter()
            .map(|m| self.unit_profile(*m))
            .reduce(|a, b| Profile {
                mover: a.mover.worst(b.mover),
                road: a.road.min(b.road),
                avoid: a.avoid | b.avoid,
            })
            .unwrap_or(Profile::FOOT)
    }

    /// Unit `i`'s profile for planning: its type's, keeping out of the minefields its side knows.
    pub(super) fn unit_profile(&self, i: usize) -> Profile {
        let u = &self.units[i];
        Profile {
            avoid: crate::nav::MINES_KNOWN[(u.team & 1) as usize],
            ..self.types[u.ty].profile
        }
    }

    /// A path search, counted against the tick's budget and the stats.
    pub(super) fn search_path(
        &mut self,
        p: Profile,
        prefer_roads: bool,
        from: [f32; 2],
        to: [f32; 2],
    ) -> Option<Vec<[f32; 2]>> {
        let nav = self.nav.as_ref()?;
        let found = self
            .pathfinder
            .find(nav, p, prefer_roads, from, to, MAX_NODES);
        let n = self.pathfinder.expanded;
        self.path_budget -= n as f32;
        self.stats.paths += 1;
        self.stats.path_nodes += n as u64;
        if found.is_none() {
            self.stats.path_fails += 1;
        }
        found
    }

    /// Where unit `i` heads next on its way to `goal`: the goal itself while the straight way there is
    /// clear, else the next point of a path round what's in the way. None when it stands at the end of
    /// a path that couldn't take it to the goal itself (the goal is in a building, say).
    pub(super) fn nav_target(
        &mut self,
        i: usize,
        goal: [f32; 2],
        prefer_roads: bool,
    ) -> Option<[f32; 2]> {
        let Some(nav) = self.nav.as_ref() else {
            return Some(goal);
        };
        let dt = self.cfg.tick;
        let profile = self.unit_profile(i);
        let reach = if self.types[self.units[i].ty].vehicle {
            5.0
        } else {
            1.5
        };
        let plan = |c: crate::nav::Class| plan_factor(c, profile, prefer_roads);
        let u = &mut self.units[i];
        let here = [u.pos[0], u.pos[2]];
        let to_goal = dist(here, goal);
        if !u.path.is_empty() {
            // Still the same goal (it may creep, like a formation slot): follow the path.
            if dist(u.path_to, goal) <= (to_goal * 0.2).clamp(4.0, 25.0) {
                let last = u.path.len() - 1;
                while u.path_k < last && dist(here, u.path[u.path_k]) < reach {
                    u.path_k += 1;
                }
                if u.path_k < last {
                    return Some(u.path[u.path_k]);
                }
                // The last leg: to the goal if the way is clear, else to the path's end beside it.
                let end = u.path[last];
                if nav.line_min(here, goal, plan) > 0.0 {
                    return Some(goal);
                }
                return if dist(here, end) < 0.5 {
                    None
                } else {
                    Some(end)
                };
            }
            u.path.clear();
        }
        if u.nav_in > 0.0 {
            u.nav_in -= dt;
            return Some(goal);
        }
        u.nav_in = 1.0;
        // Search when something stops it on the straight way, when that way crosses slow ground (woods,
        // wetland) for a while, or when a vehicle on a long move could use the roads.
        let lowest = nav.line_min(here, goal, plan);
        let search = lowest <= 0.0
            || (lowest < 0.99 && to_goal > 40.0)
            || (prefer_roads && profile.road > 1.05 && to_goal > 150.0);
        if !search {
            return Some(goal);
        }
        if self.path_budget <= 0.0 {
            self.units[i].nav_in = 0.0; // the next tick
            return Some(goal);
        }
        match self.search_path(profile, prefer_roads, here, goal) {
            Some(path) => {
                let u = &mut self.units[i];
                u.path = path;
                u.path_k = 0;
                u.path_to = goal;
                Some(u.path[0])
            }
            None => {
                self.units[i].nav_in = 3.0;
                Some(goal)
            }
        }
    }

    /// The rest of the path unit `i` is following (empty: none, or it goes straight), for drawing.
    pub fn unit_path(&self, i: usize) -> &[[f32; 2]] {
        self.units
            .get(i)
            .map_or(&[], |u| &u.path[u.path_k.min(u.path.len())..])
    }
}

#[cfg(test)]
mod tests {
    use crate::catalogue::Catalogue;
    use crate::nav::{Mover, Pathfinder, Profile, factor};
    use crate::sim::{Formation, Order, Task};
    use crate::{Heightfield, Sim, SimConfig};
    use std::f32::consts::PI;
    use std::path::Path;

    /// A flat 600 x 600 m map at 2 m with layers from `paint(x, z)` -> (obstacle, going).
    fn world(paint: impl Fn(f32, f32) -> (u8, u8)) -> Sim {
        let cat = Catalogue::load_dir(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game/data/catalogue"),
        )
        .unwrap();
        let n = 301;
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
        Sim::new(SimConfig::default(), h, cat, 5)
    }

    #[test]
    fn a_tank_platoon_in_line_goes_round_tall_woods() {
        // 80 m of 20 m pines across the way, ending at x = 100.
        let mut s = world(|x, z| {
            (
                if z.abs() <= 40.0 && x <= 100.0 {
                    (1 << 6) | 20
                } else {
                    0
                },
                0,
            )
        });
        let ids = s
            .spawn_orbat("us_tank_platoon", 0, 0.0, -150.0, PI)
            .unwrap();
        let g = s.units()[ids[0] as usize].group;
        let mv = Task::Move {
            route: vec![[0.0, 150.0]],
            formation: Formation::Line,
            until: None,
            roads: false,
        };
        s.set_group_script(g, vec![mv]).unwrap();
        for _ in 0..(240.0 / 0.05) as usize {
            s.step();
            for &i in &ids {
                let p = s.units()[i as usize].pos;
                let tank = s.types()[s.units()[i as usize].ty].profile;
                let f = s.nav().unwrap().factor_at([p[0], p[2]], tank);
                assert!(f > 0.0, "a tank in the pines: {p:?}");
            }
        }
        assert!(s.groups()[g as usize].script.is_empty(), "arrived");
        for &i in &ids {
            let p = s.units()[i as usize].pos;
            assert!(p[2] > 100.0 && p[0].abs() < 60.0, "at the far side: {p:?}");
        }
    }

    #[test]
    fn a_road_march_keeps_to_the_road_and_a_plain_move_goes_straight() {
        // A road round three sides of a box: west along z = -250, north along x = -100, east along
        // z = 250. By road 1,100 m at 2.5 times the BTR's cross-country speed beats 500 m straight.
        let on_road = |x: f32, z: f32| {
            ((z + 250.0).abs() <= 2.0 && (-100.0..=250.0).contains(&x))
                || ((x + 100.0).abs() <= 2.0 && z.abs() <= 250.0)
                || ((z - 250.0).abs() <= 2.0 && (-100.0..=250.0).contains(&x))
        };
        let mut s = world(|x, z| (0, if on_road(x, z) { 1 } else { 0 }));
        let march = s.spawn("btr_82a", 1, 200.0, -250.0, PI / 2.0).unwrap();
        let plain = s.spawn("btr_82a", 1, 220.0, -250.0, PI).unwrap();
        let task = Task::Move {
            route: vec![[200.0, 250.0]],
            formation: Formation::Line,
            until: None,
            roads: true,
        };
        s.queue_task(march, task).unwrap();
        s.order(plain, Order::MoveTo { x: 220.0, z: 250.0 });
        let (mut ticks, mut road_ticks, mut plain_x) = (0, 0, 0.0f32);
        for _ in 0..(150.0 / 0.05) as usize {
            s.step();
            let u = &s.units()[march as usize];
            if u.moving {
                ticks += 1;
                // Within a nav cell of the road (the path's corners are cut by a cell or so).
                let near = (-1..=1).any(|a| {
                    (-1..=1).any(|b| on_road(u.pos[0] + a as f32 * 4.0, u.pos[2] + b as f32 * 4.0))
                });
                road_ticks += near as u32;
            }
            plain_x = plain_x.max((s.units()[plain as usize].pos[0] - 220.0).abs());
        }
        let u = &s.units()[march as usize];
        assert!(
            (u.pos[0] - 200.0).abs() < 8.0 && (u.pos[2] - 250.0).abs() < 8.0,
            "arrived: {:?}",
            u.pos
        );
        assert!(
            road_ticks as f32 > 0.9 * ticks as f32,
            "on the road {road_ticks} of {ticks} ticks"
        );
        let p = s.units()[plain as usize].pos;
        assert!(
            (p[2] - 250.0).abs() < 8.0 && plain_x < 3.0,
            "straight there: {p:?} {plain_x}"
        );
    }

    /// Long searches on the real maps (their layers come from Git LFS): they find their way, and stay
    /// within the search budget.
    #[test]
    fn long_paths_on_the_sejny_map_stay_in_budget() {
        long_paths("suwalki_4km", 1800.0, 30);
    }

    #[test]
    fn long_paths_on_the_budzisko_map_stay_in_budget() {
        long_paths("budzisko_8km", 3800.0, 30);
    }

    /// The way a BTR has to go round kilometres of woods across the 8 km map, more than the cell-by-cell
    /// search can cover: found block by block, over ground it can cross, and not far longer than straight.
    #[test]
    fn a_btr_finds_its_way_across_the_budzisko_map() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game/assets/maps/budzisko_8km");
        let Ok(h) = crate::scenario::load_map(&dir) else {
            eprintln!("budzisko_8km not loadable (no LFS?): skipped");
            return;
        };
        let nav = crate::nav::Nav::build(&h).unwrap();
        let btr = Profile {
            mover: Mover::Wheeled,
            road: 2.5,
            avoid: 0,
        };
        let (a, b) = ([-1611.2, -2734.5], [2612.8, 3190.3]);
        let mut pf = Pathfinder::default();
        let mut blocks = 0;
        for roads in [false, true] {
            let t0 = std::time::Instant::now();
            let path = pf.find(&nav, btr, roads, a, b, super::MAX_NODES);
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            let path = path.expect("a way across");
            let (mut at, mut length) = (a, 0.0);
            for q in &path {
                assert!(
                    nav.line_min(at, *q, |c| factor(c, btr)) > 0.0,
                    "{at:?} -> {q:?}"
                );
                length += super::dist(at, *q);
                at = *q;
            }
            let straight = super::dist(a, b);
            eprintln!(
                "budzisko BTR (roads {roads}): {length:.0} m for {straight:.0} m straight, {} points, \
                 {} cells, {ms:.1} ms, by blocks {}",
                path.len(),
                pf.expanded,
                pf.by_blocks
            );
            assert!(super::dist(at, b) < 1.0 && length < straight * 1.6);
            blocks += pf.by_blocks as u32;
        }
        assert!(blocks > 0, "one of them needs the block route");
    }

    #[test]
    fn long_paths_in_suwalki_town_stay_in_budget() {
        long_paths("suwalki_town_4km", 1800.0, 30);
    }

    /// 40 searches between random passable points within `half` metres of the map's centre, half on
    /// foot and half by BTR: at least `min_found` find a way, and they expand under half the cap.
    fn long_paths(map: &str, half: f32, min_found: usize) {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../game/assets/maps")
            .join(map);
        let Ok(h) = crate::scenario::load_map(&dir) else {
            eprintln!("{map} not loadable (no LFS?): skipped");
            return;
        };
        let Some(nav) = crate::nav::Nav::build(&h) else {
            eprintln!("{map} has no layers: skipped");
            return;
        };
        let mut pf = Pathfinder::default();
        let mut rng = crate::rng::Rng::new(9);
        let btr = Profile {
            mover: Mover::Wheeled,
            road: 2.5,
            avoid: 0,
        };
        let (mut found, mut tried, mut nodes, mut capped) = (0, 0, 0usize, 0);
        let t0 = std::time::Instant::now();
        for k in 0..40 {
            let p = if k % 2 == 0 { Profile::FOOT } else { btr };
            let pick = |rng: &mut crate::rng::Rng| loop {
                let q = [rng.range(-half, half), rng.range(-half, half)];
                if nav.factor_at(q, p) > 0.0 {
                    return q;
                }
            };
            let (a, b) = (pick(&mut rng), pick(&mut rng));
            tried += 1;
            if let Some(path) = pf.find(&nav, p, k % 4 == 1, a, b, super::MAX_NODES) {
                found += 1;
                let mut at = a;
                for q in &path {
                    assert!(
                        nav.line_min(at, *q, |c| factor(c, p).min(9.0)) > 0.0,
                        "{at:?} -> {q:?}"
                    );
                    at = *q;
                }
            } else if pf.expanded >= super::MAX_NODES {
                capped += 1;
                eprintln!("{map}: gave up {a:?} -> {b:?} ({:?})", p.mover);
            }
            nodes += pf.expanded;
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        eprintln!(
            "{map} paths: {found} of {tried} found ({capped} gave up), {} cells and {:.1} ms a search",
            nodes / tried,
            ms / tried as f64
        );
        // Wheeled vehicles can't reach some spots (inside woods, across lakes): most still have a way.
        assert!(found >= min_found, "{map}: {found} of {tried}");
        assert!(
            nodes / tried < super::MAX_NODES / 2,
            "{map}: {} cells a search",
            nodes / tried
        );
    }

    #[test]
    fn a_soldier_walks_round_a_row_of_houses_through_the_gap() {
        let cat = Catalogue::load_dir(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game/data/catalogue"),
        )
        .unwrap();
        let n = 201;
        let mut h = Heightfield::flat(n, n, 2.0, 0.0);
        // Houses along z = 0 from x = -150 to 150, a 10 m gap at x = 100.
        let mut o = vec![0u8; n * n];
        for iz in 0..n {
            for ix in 0..n {
                let (x, z) = (h.min_x() + ix as f32 * 2.0, h.min_z() + iz as f32 * 2.0);
                if z.abs() <= 6.0 && x.abs() <= 150.0 && !(95.0..=105.0).contains(&x) {
                    o[iz * n + ix] = (2 << 6) | 6;
                }
            }
        }
        h.set_obstacles(o).unwrap();
        let mut s = Sim::new(SimConfig::default(), h, cat, 3);
        let id = s.spawn("us_rifleman", 0, 0.0, -40.0, 0.0).unwrap();
        s.order(id, Order::MoveTo { x: 0.0, z: 40.0 });
        for _ in 0..(300.0 / 0.05) as usize {
            s.step();
            let p = s.units()[id as usize].pos;
            let nav = s.nav().unwrap();
            assert!(
                nav.factor_at([p[0], p[2]], Profile::FOOT) > 0.0,
                "in a house: {p:?}"
            );
        }
        let p = s.units()[id as usize].pos;
        assert!(
            (p[0]).abs() < 3.0 && (p[2] - 40.0).abs() < 3.0,
            "arrived: {p:?}"
        );
        assert!(s.stats().paths >= 1);
    }
}
