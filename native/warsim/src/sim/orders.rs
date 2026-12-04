// SPDX-License-Identifier: AGPL-3.0-or-later
//! Order queues: a script of tasks for a group (a scenario force) or a single unit.
//!
//! - `move`: follow a route (map x, z). A group keeps a formation around an anchor that walks the route at
//!   the pace of its slowest member and waits for stragglers. Done on arrival at the last point.
//! - `hold`: stay and fight from here. `advance`: close on the enemy with the group tactics
//!   (`group_ai.rs`). Both last until their `until` condition, or for ever without one.
//! - `roe`: change the rules of engagement, then go straight on to the next task.
//! - `mount`: walk to the carriers of the group named `into` and get in; done when everyone is in (or
//!   there are no seats left). `dismount`: carriers in the group stop and let their riders out, and
//!   riders in the group get out; done when they're all out.
//! - A group riding in carriers waits with its script until it's out again.
//!
//! Any task can end early with `until`: after some seconds, on contact (shooting or being shot at), or once
//! the group has lost a share of its strength. When a move is the last task, the group holds at the end.
//! A broken or withdrawn group drops out of its script; a rallied one starts its current task again. A unit
//! given an order directly (`Sim::order`) leaves its group's script.

use super::{NO_TARGET, Order, RoeSettings, Sim};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// What a group does when its script runs out ("scripted, then automatic").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AfterOrders {
    /// Stay and fight where the script left it.
    #[default]
    Hold,
    /// Hand over to the group tactics: close on the enemy.
    Advance,
}

/// How a group lines up on the move.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Formation {
    /// Abreast, across the direction of travel.
    #[default]
    Line,
    /// One behind the other.
    Column,
    /// A V with its point forward.
    Wedge,
}

/// A condition that ends a task early.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Until {
    /// Seconds after the task started.
    AfterS(f32),
    /// Someone in the group is engaging an enemy or was shot at in the last 10 s.
    Contact,
    /// This share of the group (0-1) is out of action.
    Losses(f32),
    /// A trigger has set this flag.
    Flag(String),
}

/// One step of a script.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Task {
    /// Follow the route (map x, z metres); done on arrival at its last point.
    Move {
        route: Vec<[f32; 2]>,
        #[serde(default)]
        formation: Formation,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        until: Option<Until>,
        /// Keep to roads and tracks where they're quicker (a march), instead of heading straight for
        /// each point and going round only what's in the way.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        roads: bool,
    },
    /// Stay and fight from here.
    Hold {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        until: Option<Until>,
    },
    /// Close on the enemy (formations, bounding overwatch, assault).
    Advance {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        until: Option<Until>,
    },
    /// Set rules of engagement (fields left out stay as they are), then go on at once.
    Roe(RoeSettings),
    /// Get into the carriers of the group named `into` (a scenario force's `name`).
    Mount {
        into: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        until: Option<Until>,
    },
    /// Carriers stop and let their riders out; riders get out.
    Dismount {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        until: Option<Until>,
    },
}

impl Task {
    fn until(&self) -> Option<Until> {
        match self {
            Task::Move { until, .. }
            | Task::Hold { until }
            | Task::Advance { until }
            | Task::Mount { until, .. }
            | Task::Dismount { until } => until.clone(),
            Task::Roe(_) => None,
        }
    }

    /// Problems that make the task impossible to carry out.
    pub fn check(&self) -> Result<(), String> {
        match self {
            Task::Move { route, .. } if route.is_empty() => {
                Err("a move needs at least one point".into())
            }
            Task::Move { route, .. } if route.iter().flatten().any(|v| !v.is_finite()) => {
                Err("a move's route has a point that isn't a number".into())
            }
            _ => Ok(()),
        }
    }
}

/// A queue of tasks and where the front one has got to.
#[derive(Clone, Debug, Default)]
pub struct Script {
    pub tasks: VecDeque<Task>,
    /// Game time the front task started (None: not started yet).
    started: Option<f64>,
    /// Next route point of a move.
    pub leg: usize,
    /// A group move's formation anchor (map x, z) and direction of travel.
    pub anchor: [f32; 2],
    heading: [f32; 2],
    /// A group move's members in slot order (slot 0 first).
    ranks: Vec<u32>,
    /// The anchor's way to route point `way_leg` (round what's in the way), and its next point.
    way: Vec<[f32; 2]>,
    way_k: usize,
    way_leg: Option<usize>,
    /// Where the anchor has been (every 2 m), newest last: a column follows it round bends, and
    /// members of a line that can't take their slots fall in on it.
    trail: VecDeque<[f32; 2]>,
}

impl Script {
    pub fn is_empty(&self) -> bool {
        self.tasks.is_empty()
    }

    /// The tasks still to do, the current move cut to the points it hasn't reached (for saving).
    pub fn remaining(&self) -> Vec<Task> {
        let mut out: Vec<Task> = self.tasks.iter().cloned().collect();
        if let (Some(Task::Move { route, .. }), Some(_)) = (out.first_mut(), self.started) {
            let from = self.leg.min(route.len().saturating_sub(1));
            route.drain(..from);
        }
        out
    }

    /// The points still to reach: the rest of the current move (all of it if not started yet), then
    /// every move queued after it.
    pub fn route_ahead(&self) -> Vec<[f32; 2]> {
        let mut pts = Vec::new();
        for (k, task) in self.tasks.iter().enumerate() {
            if let Task::Move { route, .. } = task {
                let from = if k == 0 && self.started.is_some() {
                    self.leg.min(route.len())
                } else {
                    0
                };
                pts.extend_from_slice(&route[from..]);
            }
        }
        pts
    }

    fn finish(&mut self) {
        self.tasks.pop_front();
        self.started = None;
        self.leg = 0;
        self.ranks.clear();
        self.way.clear();
        self.way_leg = None;
        self.trail.clear();
    }
}

fn merge(over: RoeSettings, base: RoeSettings) -> RoeSettings {
    RoeSettings {
        fire: over.fire.or(base.fire),
        max_range_m: over.max_range_m.or(base.max_range_m),
        retreat_at: over.retreat_at.or(base.retreat_at),
    }
}

/// Fastest a group marches (m/s, about 43 km/h: a convoy on a road).
const MARCH_SPEED: f32 = 12.0;

/// The point `back` metres behind the anchor along the trail it left (newest point last); past the
/// trail's start, straight back along `heading`.
fn along_trail(
    anchor: [f32; 2],
    trail: &VecDeque<[f32; 2]>,
    heading: [f32; 2],
    back: f32,
) -> [f32; 2] {
    let mut at = anchor;
    let mut left = back;
    for p in trail.iter().rev() {
        let d = super::paths::dist(at, *p);
        if d >= left && d > 0.0 {
            let t = left / d;
            return [at[0] + (p[0] - at[0]) * t, at[1] + (p[1] - at[1]) * t];
        }
        left -= d;
        at = *p;
    }
    [at[0] - heading[0] * left, at[1] - heading[1] * left]
}

/// Slot of member `k` of `n` in a formation: (metres to the right, metres back) from the anchor.
fn slot(formation: Formation, k: usize, n: usize, spacing: f32) -> (f32, f32) {
    match formation {
        Formation::Line => ((k as f32 - (n as f32 - 1.0) / 2.0) * spacing, 0.0),
        Formation::Column => (0.0, k as f32 * spacing),
        Formation::Wedge => {
            let rank = k.div_ceil(2);
            let side = if k % 2 == 1 { -1.0 } else { 1.0 };
            (side * rank as f32 * spacing, rank as f32 * spacing)
        }
    }
}

impl Sim {
    /// Gives a group a script, replacing any it had. Its members follow it (again).
    pub fn set_group_script(&mut self, group: u32, tasks: Vec<Task>) -> Result<(), String> {
        for t in &tasks {
            t.check()?;
        }
        let g = self.groups.get_mut(group as usize).ok_or("no such group")?;
        g.script = Script {
            tasks: tasks.into(),
            ..Default::default()
        };
        for m in g.members.clone() {
            let u = &mut self.units[m as usize];
            u.detached = false;
            u.script = Script::default();
        }
        Ok(())
    }

    /// How a group follows its script: `strict` (no stopping when pinned, no cover, no breaking or
    /// pulling back) and what it does once the script runs out.
    pub fn set_group_mode(&mut self, group: u32, strict: bool, after: AfterOrders) {
        if let Some(g) = self.groups.get_mut(group as usize) {
            g.strict = strict;
            g.after_orders = after;
        }
    }

    /// Names a group, so scripts can refer to it (`mount` into it).
    pub fn set_group_name(&mut self, group: u32, name: &str) {
        if let Some(g) = self.groups.get_mut(group as usize) {
            g.name = name.to_string();
        }
    }

    /// Adds a task to the end of a single unit's own script (it leaves its group's script).
    pub fn queue_task(&mut self, unit: u32, task: Task) -> Result<(), String> {
        task.check()?;
        let u = self.units.get_mut(unit as usize).ok_or("no such unit")?;
        if !u.detached {
            u.detached = true;
            u.script = Script::default();
        }
        // Another waypoint after a plain move extends its route.
        match (u.script.tasks.back_mut(), task) {
            (
                Some(Task::Move {
                    route, until: None, ..
                }),
                Task::Move {
                    route: more,
                    until: None,
                    ..
                },
            ) => route.extend(more),
            (_, task) => u.script.tasks.push_back(task),
        }
        Ok(())
    }

    /// Once per tick, before group tactics: runs group and unit scripts.
    pub(super) fn update_scripts(&mut self) {
        for g in 0..self.groups.len() {
            if !self.groups[g].script.is_empty() {
                self.run_group_script(g);
            }
        }
        for i in 0..self.units.len() {
            if self.units[i].alive && self.units[i].detached && !self.units[i].script.is_empty() {
                self.run_unit_script(i);
            }
        }
    }

    /// A group's members following its script: in slot order during a move (the survivors close up).
    fn script_members(&self, g: usize) -> Vec<usize> {
        let group = &self.groups[g];
        let ranks = &group.script.ranks;
        let list: &[u32] = if ranks.is_empty() {
            &group.members
        } else {
            ranks
        };
        list.iter()
            .map(|m| *m as usize)
            .filter(|m| {
                let u = &self.units[*m];
                u.alive && !u.detached && u.aboard.is_none()
            })
            .collect()
    }

    /// The group named `name` on `team`.
    fn group_named(&self, name: &str, team: u8) -> Option<usize> {
        self.groups
            .iter()
            .position(|g| g.team == team && !name.is_empty() && g.name == name)
    }

    fn spacing(&self, vehicle: bool, formation: Formation) -> f32 {
        let cfg = &self.cfg.groups;
        match (vehicle, formation) {
            (true, Formation::Column) => cfg.spacing_vehicle * 1.25,
            (true, _) => cfg.spacing_vehicle,
            (false, Formation::Column) => cfg.spacing_foot * 0.75,
            (false, _) => cfg.spacing_foot,
        }
    }

    /// Starts a group move: centres the formation on the group and gives each member the slot nearest
    /// it (sorted across the direction of travel, or along it for a column), so it forms up quickly.
    fn start_move(
        &mut self,
        g: usize,
        members: &[usize],
        route: &[[f32; 2]],
        formation: Formation,
    ) {
        let n = members.len();
        let c = members.iter().fold([0.0f32; 2], |c, m| {
            [
                c[0] + self.units[*m].pos[0] / n as f32,
                c[1] + self.units[*m].pos[2] / n as f32,
            ]
        });
        let (dx, dz) = (route[0][0] - c[0], route[0][1] - c[1]);
        let d = (dx * dx + dz * dz).sqrt();
        let h = if d > 0.5 {
            [dx / d, dz / d]
        } else {
            [0.0, -1.0]
        };
        let r = [-h[1], h[0]];
        let spacing = self.spacing(self.types[self.units[members[0]].ty].vehicle, formation);
        let offs: Vec<(f32, f32)> = (0..n).map(|k| slot(formation, k, n, spacing)).collect();
        let mean_back = offs.iter().map(|o| o.1).sum::<f32>() / n as f32;
        // Sort key: across the direction of travel (along it for a column), front first.
        let key = |lateral: f32, forward: f32| match formation {
            Formation::Column => (-forward, 0.0),
            _ => (lateral, -forward),
        };
        let mut by_member: Vec<(usize, (f32, f32))> = members
            .iter()
            .map(|&m| {
                let p = self.units[m].pos;
                let (ox, oz) = (p[0] - c[0], p[2] - c[1]);
                (m, key(ox * r[0] + oz * r[1], ox * h[0] + oz * h[1]))
            })
            .collect();
        let mut by_slot: Vec<(usize, (f32, f32))> = offs
            .iter()
            .enumerate()
            .map(|(k, o)| (k, key(o.0, mean_back - o.1)))
            .collect();
        let cmp = |a: &(usize, (f32, f32)), b: &(usize, (f32, f32))| {
            a.1.0.total_cmp(&b.1.0).then(a.1.1.total_cmp(&b.1.1))
        };
        by_member.sort_by(cmp);
        by_slot.sort_by(cmp);
        let mut ranks = vec![0u32; n];
        for (m, s) in by_member.iter().zip(&by_slot) {
            ranks[s.0] = m.0 as u32;
        }
        let sc = &mut self.groups[g].script;
        sc.anchor = [c[0] + h[0] * mean_back, c[1] + h[1] * mean_back];
        sc.leg = 0;
        sc.heading = h;
        sc.ranks = ranks;
        sc.way_leg = None;
        sc.trail.clear();
        for &m in members {
            self.units[m].order = Order::FollowGroup;
            self.units[m].cover_goal = None;
        }
    }

    /// Whether a group (its own script) has met `until`, for a task started at `started`.
    fn until_met(&self, g: usize, members: &[usize], until: Until, started: f64) -> bool {
        let group = &self.groups[g];
        match until {
            Until::AfterS(s) => self.time - started >= s as f64,
            Until::Contact => {
                group
                    .fired_on_by
                    .iter()
                    .any(|(_, t)| self.time - t < self.cfg.groups.contact_for)
                    || members
                        .iter()
                        .any(|m| self.units[*m].mounts.iter().any(|s| s.target != NO_TARGET))
            }
            Until::Losses(share) => {
                group.casualties as f32 >= share * group.start_strength.max(1) as f32
            }
            Until::Flag(f) => self.flag(&f),
        }
    }

    fn run_group_script(&mut self, g: usize) {
        let group = &self.groups[g];
        if group.withdrawn || group.state == super::Morale::Broken {
            // Running or pulling back: the script waits; a rallied group starts its task again.
            self.groups[g].script.started = None;
            return;
        }
        let members = self.script_members(g);
        let riding = self.groups[g]
            .members
            .iter()
            .any(|m| self.units[*m as usize].alive && self.units[*m as usize].aboard.is_some());
        let front = self.groups[g].script.tasks.front().cloned();
        if riding
            && !matches!(
                front,
                Some(Task::Mount { .. }) | Some(Task::Dismount { .. })
            )
        {
            return; // wait until everyone is out
        }
        if members.is_empty() {
            match front {
                // Everyone got in.
                Some(Task::Mount { .. }) if riding => self.groups[g].script.finish(),
                // Riding: only getting out can happen now.
                Some(Task::Dismount { .. }) if riding => self.run_dismount(g),
                _ => {}
            }
            return;
        }
        if matches!(front, Some(Task::Dismount { .. })) {
            self.run_dismount(g);
            return;
        }
        // Start the front task (instant ones run straight through).
        while self.groups[g].script.started.is_none() {
            let Some(task) = self.groups[g].script.tasks.front().cloned() else {
                return;
            };
            match task {
                Task::Roe(s) => {
                    let gr = &mut self.groups[g];
                    gr.roe = merge(s, gr.roe);
                    gr.script.finish();
                    continue;
                }
                Task::Move {
                    ref route,
                    formation,
                    ..
                } => self.start_move(g, &members, route, formation),
                Task::Hold { .. } => {
                    for &m in &members {
                        self.units[m].order = Order::Hold;
                    }
                }
                Task::Advance { .. } => {
                    for &m in &members {
                        self.units[m].order = Order::Advance;
                    }
                }
                Task::Mount { ref into, .. } => {
                    let team = self.groups[g].team;
                    let carriers: Vec<usize> = self
                        .group_named(into, team)
                        .map(|cg| {
                            self.groups[cg]
                                .members
                                .iter()
                                .map(|m| *m as usize)
                                .filter(|m| self.seats_free(*m) > 0)
                                .collect()
                        })
                        .unwrap_or_default();
                    // Fill the carriers in turn, each soldier to the nearest one with a seat left.
                    let mut seats: Vec<u32> =
                        carriers.iter().map(|c| self.seats_free(*c)).collect();
                    for &m in &members {
                        let p = self.units[m].pos;
                        let pick = carriers
                            .iter()
                            .enumerate()
                            .filter(|(k, _)| seats[*k] > 0)
                            .min_by(|a, b| {
                                let da = (self.units[*a.1].pos[0] - p[0]).powi(2)
                                    + (self.units[*a.1].pos[2] - p[2]).powi(2);
                                let db = (self.units[*b.1].pos[0] - p[0]).powi(2)
                                    + (self.units[*b.1].pos[2] - p[2]).powi(2);
                                da.total_cmp(&db)
                            })
                            .map(|(k, c)| (k, *c));
                        let u = &mut self.units[m];
                        u.cover_goal = None;
                        match pick {
                            Some((k, c)) => {
                                seats[k] -= 1;
                                u.order = Order::Board { carrier: c as u32 };
                            }
                            None => u.order = Order::Hold, // no seat for this one
                        }
                    }
                }
                // Reached straight after an instant task (e.g. `roe`).
                Task::Dismount { .. } => {
                    self.run_dismount(g);
                    return;
                }
            }
            self.groups[g].script.started = Some(self.time);
        }
        // A move just started puts its members in slot order.
        let members = self.script_members(g);
        let script = &self.groups[g].script;
        let (Some(task), Some(started)) = (script.tasks.front().cloned(), script.started) else {
            return;
        };
        let mut done = task
            .until()
            .is_some_and(|u| self.until_met(g, &members, u, started));
        if let Task::Move {
            route,
            formation,
            roads,
            ..
        } = &task
            && !done
        {
            done = self.move_formation(g, &members, route, *formation, *roads);
        }
        if matches!(task, Task::Mount { .. }) && !done {
            // Done when nobody is still walking to a carrier (the rest are in, or had no seat).
            done = members
                .iter()
                .all(|m| !matches!(self.units[*m].order, Order::Board { .. }));
        }
        if done {
            let last_move = matches!(task, Task::Move { .. });
            self.groups[g].script.finish();
            let ended = self.groups[g].script.is_empty();
            let after = self.groups[g].after_orders;
            for &m in &members {
                self.units[m].plan_goal = None;
                if !ended {
                    continue;
                }
                match after {
                    // Scripted, then automatic: the group tactics take over.
                    AfterOrders::Advance => self.units[m].order = Order::Advance,
                    AfterOrders::Hold => {
                        if last_move || self.units[m].order == Order::FollowGroup {
                            self.units[m].order = Order::Hold;
                        }
                    }
                }
            }
        }
    }

    /// A group's `dismount`: its carriers let their riders out and its riders get out.
    fn run_dismount(&mut self, g: usize) {
        if self.groups[g].script.started.is_none() {
            self.groups[g].script.started = Some(self.time);
        }
        let all: Vec<usize> = self.groups[g]
            .members
            .iter()
            .map(|m| *m as usize)
            .filter(|m| self.units[*m].alive && !self.units[*m].detached)
            .collect();
        let mut waiting = false;
        for &m in &all {
            let (has_riders, unloading, aboard) = {
                let u = &self.units[m];
                (!u.riders.is_empty(), u.unloading, u.aboard)
            };
            if has_riders {
                waiting = true;
                if !unloading {
                    self.unload(m as u32);
                }
            }
            if let Some(c) = aboard {
                waiting = true;
                if !self.units[c as usize].unloading {
                    self.unload(c);
                }
            }
        }
        let started = self.groups[g].script.started.unwrap_or(self.time);
        let task = self.groups[g].script.tasks.front().cloned();
        let cut = task
            .and_then(|t| t.until())
            .is_some_and(|u| self.until_met(g, &all, u, started));
        if !waiting || cut {
            self.groups[g].script.finish();
        }
    }

    /// Walks a group's formation anchor along its route and gives members their slots. True on arrival.
    fn move_formation(
        &mut self,
        g: usize,
        members: &[usize],
        route: &[[f32; 2]],
        formation: Formation,
        roads: bool,
    ) -> bool {
        let dt = self.cfg.tick;
        let vehicle = self.types[self.units[members[0]].ty].vehicle;
        let spacing = self.spacing(vehicle, formation);
        let straggle = if vehicle { 60.0 } else { 15.0 };
        let near = if vehicle { 10.0 } else { 3.0 };
        let column = formation == Formation::Column;
        let mut leg = self.groups[g].script.leg.min(route.len() - 1);
        if self.groups[g].script.way_leg != Some(leg) {
            self.plan_way(g, members, leg, route[leg], roads);
        }
        let mut sc = self.groups[g].script.clone();
        let mut anchor = sc.anchor;
        let mut heading = sc.heading;
        // Direction of travel: toward the next point of its way (kept when the last one is reached).
        let to = sc.way[sc.way_k];
        let way_end = sc.way_k + 1 >= sc.way.len();
        let (dx, dz) = (to[0] - anchor[0], to[1] - anchor[1]);
        let d = (dx * dx + dz * dz).sqrt();
        if d > 0.5 {
            heading = [dx / d, dz / d];
        } else if heading == [0.0, 0.0] {
            heading = [0.0, -1.0];
        }
        let right = [-heading[1], heading[0]];
        let n = members.len();
        // A member whose slot is in a building, water or woods it can't enter, or cut off from the
        // anchor by them, falls in behind the anchor on its trail: the line closes up into a file to
        // get past, and opens out again beyond.
        let mut behind = 0;
        let slots: Vec<[f32; 2]> = (0..n)
            .map(|k| {
                let (r, back) = slot(formation, k, n, spacing);
                if column {
                    return along_trail(anchor, &sc.trail, heading, back);
                }
                let s = [
                    anchor[0] + right[0] * r - heading[0] * back,
                    anchor[1] + right[1] * r - heading[1] * back,
                ];
                let p = self.types[self.units[members[k]].ty].profile;
                let cut_off = self.nav.as_ref().is_some_and(|nav| {
                    nav.line_min(anchor, s, |c| crate::nav::factor(c, p)) <= 0.0
                });
                if cut_off {
                    behind += 1;
                    return along_trail(anchor, &sc.trail, heading, spacing * behind as f32);
                }
                s
            })
            .collect();
        let lag = members
            .iter()
            .zip(&slots)
            .map(|(m, s)| {
                let p = self.units[*m].pos;
                ((p[0] - s[0]).powi(2) + (p[2] - s[1]).powi(2)).sqrt()
            })
            .fold(0.0f32, f32::max);
        // The anchor goes at the slowest member's pace over the ground under it (faster on roads, up
        // to a convoy's speed), a little under it, and waits for stragglers.
        let pace = members
            .iter()
            .map(|m| {
                let ty = &self.types[self.units[*m].ty];
                let going = self
                    .nav
                    .as_ref()
                    .map_or(1.0, |nav| nav.factor_at(anchor, ty.profile));
                ty.offroad_speed * if going > 0.0 { going } else { 1.0 }
            })
            .fold(f32::INFINITY, f32::min)
            .min(MARCH_SPEED)
            * 0.85;
        let last = leg == route.len() - 1;
        if lag < straggle {
            let step = pace * dt;
            if d <= step {
                anchor = to;
                if !way_end {
                    sc.way_k += 1;
                } else if !last {
                    leg += 1;
                }
            } else {
                anchor = [anchor[0] + dx / d * step, anchor[1] + dz / d * step];
            }
        }
        if sc
            .trail
            .back()
            .is_none_or(|b| super::paths::dist(*b, anchor) >= 2.0)
        {
            sc.trail.push_back(anchor);
            let keep = (n as f32 * spacing / 2.0) as usize + 8;
            while sc.trail.len() > keep {
                sc.trail.pop_front();
            }
        }
        for (m, s) in members.iter().zip(&slots) {
            self.units[*m].plan_goal = Some(*s);
        }
        sc.anchor = anchor;
        sc.leg = leg;
        sc.heading = heading;
        self.groups[g].script = sc;
        last && way_end && d <= 0.5 && lag < near
    }

    /// The anchor's way from where it is to `to`: straight when nothing is in the way, else a path for
    /// the group's most restricted member (along the roads where quicker, with `roads`).
    fn plan_way(&mut self, g: usize, members: &[usize], leg: usize, to: [f32; 2], roads: bool) {
        let from = self.groups[g].script.anchor;
        let profile = self.group_profile(members);
        let clear = self.nav.as_ref().is_none_or(|nav| {
            nav.line_min(from, to, |c| super::paths::plan_factor(c, profile, roads)) >= 0.99
                && !(roads && profile.road > 1.05)
        });
        let way = if clear {
            vec![to]
        } else {
            self.search_path(profile, roads, from, to)
                .unwrap_or_else(|| vec![to])
        };
        let sc = &mut self.groups[g].script;
        sc.way = way;
        sc.way_k = 0;
        sc.way_leg = Some(leg);
    }

    fn run_unit_script(&mut self, i: usize) {
        while self.units[i].script.started.is_none() {
            let Some(task) = self.units[i].script.tasks.front().cloned() else {
                return;
            };
            let u = &mut self.units[i];
            match task {
                Task::Roe(s) => {
                    u.roe = merge(s, u.roe);
                    u.script.finish();
                    continue;
                }
                Task::Move {
                    ref route, roads, ..
                } => {
                    u.order = Order::MoveTo {
                        x: route[0][0],
                        z: route[0][1],
                    };
                    u.roads = roads;
                    u.cover_goal = None;
                }
                Task::Hold { .. } => u.order = Order::Hold,
                Task::Advance { .. } => u.order = Order::Advance,
                Task::Mount { ref into, .. } => {
                    let team = u.team;
                    let target = self.group_named(into, team).and_then(|cg| {
                        let p = self.units[i].pos;
                        self.groups[cg]
                            .members
                            .iter()
                            .map(|c| *c as usize)
                            .filter(|c| self.seats_free(*c) > 0)
                            .min_by(|a, b| {
                                let d = |c: usize| {
                                    (self.units[c].pos[0] - p[0]).powi(2)
                                        + (self.units[c].pos[2] - p[2]).powi(2)
                                };
                                d(*a).total_cmp(&d(*b))
                            })
                    });
                    if let Some(c) = target {
                        self.units[i].order = Order::Board { carrier: c as u32 };
                    }
                }
                Task::Dismount { .. } => {
                    if let Some(c) = u.aboard {
                        self.unload(c);
                    } else {
                        self.unload(i as u32);
                    }
                }
            }
            self.units[i].script.started = Some(self.time);
        }
        let u = &self.units[i];
        let (Some(task), Some(started)) = (u.script.tasks.front().cloned(), u.script.started)
        else {
            return;
        };
        let g = u.group as usize;
        let mut done = task
            .until()
            .is_some_and(|c| self.until_met(g, &[i], c, started));
        if let Task::Move { route, .. } = &task
            && !done
            && self.units[i].order == Order::Hold
        {
            // Arrived at a waypoint (moves turn into holds on arrival).
            let u = &mut self.units[i];
            u.script.leg += 1;
            match route.get(u.script.leg) {
                Some(p) => u.order = Order::MoveTo { x: p[0], z: p[1] },
                None => done = true,
            }
        }
        match task {
            Task::Mount { .. } => done |= !matches!(self.units[i].order, Order::Board { .. }),
            Task::Dismount { .. } => {
                done |= self.units[i].aboard.is_none() && self.units[i].riders.is_empty()
            }
            _ => {}
        }
        if done {
            let u = &mut self.units[i];
            u.script.finish();
            if matches!(u.order, Order::MoveTo { .. }) && u.script.is_empty() {
                u.order = Order::Hold;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Formation, Task, Until};
    use crate::catalogue::Catalogue;
    use crate::sim::{Fire, Order, RoeSettings};
    use crate::{Heightfield, Sim, SimConfig};
    use std::f32::consts::FRAC_PI_2;
    use std::path::Path;

    fn sim(seed: u64) -> Sim {
        let cat = Catalogue::load_dir(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game/data/catalogue"),
        )
        .unwrap();
        Sim::new(
            SimConfig::default(),
            Heightfield::flat(1501, 1501, 2.0, 0.0),
            cat,
            seed,
        )
    }

    fn mv(route: &[[f32; 2]], formation: Formation, until: Option<Until>) -> Task {
        Task::Move {
            route: route.to_vec(),
            formation,
            until,
            roads: false,
        }
    }

    #[test]
    fn a_column_follows_its_route_and_holds_at_the_end() {
        let mut s = sim(1);
        let ids = s
            .spawn_orbat("us_rifle_platoon", 0, -300.0, 0.0, -FRAC_PI_2)
            .unwrap();
        let g = s.units()[ids[0] as usize].group;
        s.set_group_script(
            g,
            vec![mv(
                &[[-100.0, 0.0], [-100.0, 200.0]],
                Formation::Column,
                None,
            )],
        )
        .unwrap();
        let mut deepest = 0.0f32;
        for k in 0..(900.0 / 0.05) as usize {
            s.step();
            if k == (90.0 / 0.05) as usize {
                // On the first leg, eastward: one behind the other, not abreast.
                let zs: Vec<f32> = ids.iter().map(|i| s.units()[*i as usize].pos[2]).collect();
                let wide = zs.iter().cloned().fold(f32::MIN, f32::max)
                    - zs.iter().cloned().fold(f32::MAX, f32::min);
                assert!(wide < 20.0, "a column is narrow: {wide:.0} m");
            }
            for &i in &ids {
                deepest = deepest.max(s.units()[i as usize].pos[2]);
            }
        }
        assert!(s.groups()[g as usize].script.is_empty(), "script done");
        for &i in &ids {
            let u = &s.units()[i as usize];
            assert_eq!(u.order, Order::Hold);
            // 36 soldiers 6 m apart: the column is 210 m long, its tail round the corner on the
            // first leg (it follows the head's trail).
            let second = (u.pos[0] + 100.0).abs() < 3.0 && u.pos[2] > -3.0 && u.pos[2] < 203.0;
            let first = u.pos[2].abs() < 3.0 && u.pos[0] > -125.0 && u.pos[0] < -97.0;
            assert!(second || first, "on the route: {:?}", u.pos);
        }
        assert!(deepest > 190.0, "the head reached the end: {deepest:.0}");
    }

    #[test]
    fn until_contact_a_move_gives_way_to_the_next_task() {
        // A column marches past a platoon that holds fire inside 350 m; when it's fired on, it attacks.
        let mut s = sim(2);
        let red = s
            .spawn_orbat("ru_motor_rifle_platoon", 1, 300.0, -600.0, FRAC_PI_2)
            .unwrap();
        let blue = s
            .spawn_orbat("us_rifle_platoon", 0, 0.0, 0.0, -FRAC_PI_2)
            .unwrap();
        let bg = s.units()[blue[0] as usize].group;
        s.set_group_roe(
            bg,
            RoeSettings {
                max_range_m: Some(350.0),
                ..Default::default()
            },
        );
        let g = s.units()[red[0] as usize].group;
        s.set_group_script(
            g,
            vec![
                Task::Roe(RoeSettings {
                    fire: Some(Fire::ReturnFire),
                    ..Default::default()
                }),
                mv(&[[300.0, 600.0]], Formation::Column, Some(Until::Contact)),
                Task::Advance { until: None },
            ],
        )
        .unwrap();
        assert_eq!(s.roe_of(red[0] as usize).fire, Fire::Free);
        let mut contact_at = None;
        for k in 0..(600.0 / 0.05) as usize {
            s.step();
            if k == 2 {
                assert_eq!(
                    s.roe_of(red[0] as usize).fire,
                    Fire::ReturnFire,
                    "roe task ran at once"
                );
                assert_eq!(s.units()[red[0] as usize].order, Order::FollowGroup);
            }
            if contact_at.is_none() && s.units()[red[0] as usize].order == Order::Advance {
                contact_at = Some(k as f32 * 0.05);
            }
        }
        let t = contact_at.expect("contact switched the column to an advance");
        // About 300 m of marching before anyone is within 350 m of the ambush.
        assert!(t > 120.0, "not before the ambush could fire: {t} s");
    }

    #[test]
    fn hold_after_s_then_move_and_own_orders_leave_the_script() {
        let mut s = sim(3);
        let ids = s.spawn_orbat("us_tank_section", 0, 0.0, 0.0, 0.0).unwrap();
        let g = s.units()[ids[0] as usize].group;
        s.set_group_script(
            g,
            vec![
                Task::Hold {
                    until: Some(Until::AfterS(10.0)),
                },
                mv(&[[0.0, -300.0]], Formation::Wedge, None),
            ],
        )
        .unwrap();
        for _ in 0..(8.0 / 0.05) as usize {
            s.step();
        }
        assert!(
            ids.iter()
                .all(|i| s.units()[*i as usize].order == Order::Hold)
        );
        for _ in 0..(5.0 / 0.05) as usize {
            s.step();
        }
        assert!(
            ids.iter()
                .all(|i| s.units()[*i as usize].order == Order::FollowGroup)
        );
        // The player sends one tank elsewhere: it leaves the script; the other carries on.
        s.order(ids[1], Order::MoveTo { x: 200.0, z: 0.0 });
        for _ in 0..(60.0 / 0.05) as usize {
            s.step();
        }
        let (a, b) = (&s.units()[ids[0] as usize], &s.units()[ids[1] as usize]);
        assert!(
            a.pos[2] < -150.0,
            "the scripted tank went north: {:?}",
            a.pos
        );
        assert!(
            b.pos[0] > 150.0,
            "the other went where it was sent: {:?}",
            b.pos
        );
    }

    #[test]
    fn queued_waypoints_extend_a_units_route() {
        let mut s = sim(4);
        let u = s.spawn("us_rifleman", 0, 0.0, 0.0, 0.0).unwrap();
        s.queue_task(u, mv(&[[20.0, 0.0]], Formation::Line, None))
            .unwrap();
        s.queue_task(u, mv(&[[20.0, 20.0]], Formation::Line, None))
            .unwrap();
        assert_eq!(
            s.units()[u as usize].script.tasks.len(),
            1,
            "one move, two points"
        );
        assert!(s.queue_task(u, mv(&[], Formation::Line, None)).is_err());
        for _ in 0..(60.0 / 0.05) as usize {
            s.step();
        }
        let p = s.units()[u as usize].pos;
        assert!(
            (p[0] - 20.0).abs() < 2.5 && (p[2] - 20.0).abs() < 2.5,
            "at {p:?}"
        );
        assert_eq!(s.units()[u as usize].order, Order::Hold);
        assert!(s.units()[u as usize].script.is_empty());
    }
}

#[cfg(test)]
mod mixed_tests {
    use crate::catalogue::Catalogue;
    use crate::scenario::Scenario;
    use crate::sim::{Morale, Order};
    use crate::{Heightfield, Sim, SimConfig};
    use std::path::Path;

    fn run(json: &str, secs: f32, seed: u64) -> (Sim, Vec<u32>) {
        let cat = Catalogue::load_dir(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game/data/catalogue"),
        )
        .unwrap();
        let sc = Scenario::from_json(json).unwrap();
        let mut s = Sim::new(
            SimConfig::default(),
            Heightfield::flat(1501, 1501, 2.0, 0.0),
            cat,
            seed,
        );
        let ids = sc.apply(&mut s).unwrap();
        for _ in 0..(secs / 0.05) as usize {
            s.step();
        }
        (s, ids)
    }

    /// A Russian column marching south past a US platoon that fires at will from 350 m.
    fn column(strict: bool) -> String {
        format!(
            r#"{{"id":"m","name":"M","map":{{"kind":"flat","size_m":3000}},"centre":[0,0],"duration_s":600,
              "forces":[
               {{"orbat":"us_rifle_platoon","team":0,"at":[0,0],"facing_deg":90}},
               {{"name":"col","orbat":"ru_motor_rifle_platoon","team":1,"at":[350,-300],"facing_deg":180,"strict":{strict},
                 "roe":{{"fire":"hold"}},"orders":[{{"move":{{"route":[[350,-200],[350,700]],"formation":"column"}}}}]}}]}}"#
        )
    }

    #[test]
    fn a_strict_column_keeps_marching_under_fire() {
        // Red ids follow Blue's 36.
        let (strict, ids) = run(&column(true), 150.0, 1);
        let (normal, _) = run(&column(false), 150.0, 1);
        let mean_z = |s: &Sim| {
            let red: Vec<_> = ids[36..]
                .iter()
                .map(|i| &s.units()[*i as usize])
                .filter(|u| u.alive)
                .collect();
            red.iter().map(|u| u.pos[2]).sum::<f32>() / red.len().max(1) as f32
        };
        let g = strict.units()[ids[36] as usize].group as usize;
        assert_eq!(
            strict.groups()[g].state,
            Morale::Steady,
            "a strict group doesn't break"
        );
        assert!(
            mean_z(&strict) > mean_z(&normal) + 40.0,
            "strict {:.0} vs normal {:.0}: the strict column pressed on",
            mean_z(&strict),
            mean_z(&normal)
        );
    }

    #[test]
    fn after_its_orders_a_group_can_hand_over_to_the_tactics() {
        let json = |after: &str| {
            format!(
                r#"{{"id":"m","name":"M","map":{{"kind":"flat","size_m":3000}},"centre":[0,0],"duration_s":600,
                  "forces":[
                   {{"orbat":"us_tank_section","team":0,"at":[0,0],"facing_deg":90,"after_orders":"{after}",
                     "orders":[{{"move":{{"route":[[100,0]]}}}}]}},
                   {{"unit":"t_90m","team":1,"at":[1400,1400],"facing_deg":0,"roe":{{"fire":"hold"}}}}]}}"#
            )
        };
        let (hold, ids) = run(&json("hold"), 60.0, 2);
        let (adv, _) = run(&json("advance"), 60.0, 2);
        assert_eq!(hold.units()[ids[0] as usize].order, Order::Hold);
        assert_eq!(adv.units()[ids[0] as usize].order, Order::Advance);
    }
}
