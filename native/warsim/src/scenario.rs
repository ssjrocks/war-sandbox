// SPDX-License-Identifier: AGPL-3.0-or-later
//! Scenarios: a map, forces with positions and orders, and how long the battle runs. The game starts
//! its demo from one; the headless runner (`cargo run -p warsim --bin battle`) plays them many times
//! and checks the statistics against the scenario's `expect` ranges (regression scenarios in CI).
//!
//! Positions are map metres: x east, z south, from the map's centre. Facings are compass bearings in
//! degrees (0 north, 90 east).

use crate::Heightfield;
use crate::sim::{AfterOrders, Order, RoeSettings, Sim, Task, Trigger};
use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub map: MapRef,
    /// Where cameras look first (map metres, x east, z south).
    pub centre: [f32; 2],
    /// The battle ends after this many seconds, or earlier when one side has no one left.
    pub duration_s: f32,
    /// Daylight (night shortens what eyes and day optics see; thermal sights don't care).
    #[serde(default)]
    pub light: Light,
    /// Each side's rules of engagement (forces can override theirs).
    #[serde(default)]
    pub roe: SideRoe,
    pub forces: Vec<Force>,
    /// Conditions and what happens when they come true (see `sim/triggers.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub triggers: Vec<Trigger>,
    /// Changes to the map: craters, ruins, wrecks, trenches, dragon's teeth, minefields (see
    /// `sim/works.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub works: Vec<crate::sim::Work>,
    /// Ranges the runner's statistics must fall in (for regression scenarios).
    #[serde(default)]
    pub expect: Vec<Expect>,
}

/// The ground the battle is fought on.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum MapRef {
    /// A real map made by mapforge: game/assets/maps/<name>/ (meta.json, heights.f32).
    Real { name: String },
    /// Level ground, `size_m` square (tests and regression scenarios).
    Flat { size_m: f32 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SideRoe {
    #[serde(default)]
    pub blue: RoeSettings,
    #[serde(default)]
    pub red: RoeSettings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Light {
    #[default]
    Day,
    /// A moonlit night.
    Night,
}

impl Light {
    /// The simulation's daylight level (see `SimConfig::light`).
    pub fn level(self) -> f32 {
        match self {
            Light::Day => 1.0,
            Light::Night => 0.3,
        }
    }
}

/// A formation from the catalogue (`orbat`) or a single unit (`unit`), placed and given an order.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Force {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orbat: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// 0 = blue, 1 = red.
    pub team: u8,
    /// Centre of the formation (map metres).
    pub at: [f32; 2],
    /// Compass bearing the force faces: 0 north, 90 east.
    pub facing_deg: f32,
    #[serde(default)]
    pub order: ForceOrder,
    /// Rules of engagement for this force's group (over its side's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roe: Option<RoeSettings>,
    /// The force's script: tasks carried out in turn (see `sim/orders.rs`). When given, it takes over
    /// from `order` at the start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub orders: Vec<Task>,
    /// A name for scripts to refer to (e.g. `{"mount": {"into": "bradleys"}}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Start riding in the carriers of the force with this `name` (filled in turn).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mounted_in: Option<String>,
    /// Units placed one by one, as a single group (what the game saves); instead of `orbat` / `unit`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units: Vec<Placement>,
    /// Held back until a trigger's `activate` brings it in (needs a `name`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reserve: bool,
    /// Follow the orders exactly: no stopping when pinned, no cover, no breaking or pulling back
    /// (it still fires as its rules allow).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strict: bool,
    /// What it does when its `orders` run out: hold where it is, or advance with the group tactics.
    #[serde(default, skip_serializing_if = "is_default")]
    pub after_orders: AfterOrders,
}

/// One unit of a force given unit by unit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    pub unit: String,
    /// Map metres.
    pub at: [f32; 2],
    /// Compass bearing: 0 north, 90 east.
    pub facing_deg: f32,
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ForceOrder {
    /// Stay and fight from here.
    #[default]
    Hold,
    /// Close on the enemy until in contact.
    Advance,
    /// Go to a point (map metres), then hold.
    MoveTo { to: [f32; 2] },
}

/// A statistic over all runs and the range it must fall in.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    pub metric: Metric,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f32>,
}

/// Statistics the runner reports. Shares are 0-1 over runs; the rest are means per run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    /// Runs where red had no one left and blue did.
    BlueWinShare,
    RedWinShare,
    /// Runs that hit the time limit with both sides standing.
    DrawShare,
    BlueLosses,
    RedLosses,
    BlueVehicleLosses,
    RedVehicleLosses,
    /// Seconds until the battle ended.
    Duration,
    Shots,
    Hits,
    /// Seconds until each side's first shot (the battle's length if it never fired).
    BlueFirstShot,
    RedFirstShot,
    /// Mines set off.
    Mines,
}

impl Metric {
    pub const ALL: [Metric; 13] = [
        Metric::BlueWinShare,
        Metric::RedWinShare,
        Metric::DrawShare,
        Metric::BlueLosses,
        Metric::RedLosses,
        Metric::BlueVehicleLosses,
        Metric::RedVehicleLosses,
        Metric::Duration,
        Metric::Shots,
        Metric::Hits,
        Metric::BlueFirstShot,
        Metric::RedFirstShot,
        Metric::Mines,
    ];

    pub fn name(&self) -> &'static str {
        match self {
            Metric::BlueWinShare => "blue_win_share",
            Metric::RedWinShare => "red_win_share",
            Metric::DrawShare => "draw_share",
            Metric::BlueLosses => "blue_losses",
            Metric::RedLosses => "red_losses",
            Metric::BlueVehicleLosses => "blue_vehicle_losses",
            Metric::RedVehicleLosses => "red_vehicle_losses",
            Metric::Duration => "duration",
            Metric::Shots => "shots",
            Metric::Hits => "hits",
            Metric::BlueFirstShot => "blue_first_shot",
            Metric::RedFirstShot => "red_first_shot",
            Metric::Mines => "mines",
        }
    }
}

impl Scenario {
    pub fn from_json(text: &str) -> Result<Self, String> {
        let s: Scenario = serde_json::from_str(text).map_err(|e| e.to_string())?;
        for (i, f) in s.forces.iter().enumerate() {
            let given =
                f.orbat.is_some() as u8 + f.unit.is_some() as u8 + !f.units.is_empty() as u8;
            if given != 1 {
                return Err(format!(
                    "force {i}: give exactly one of \"orbat\", \"unit\" or \"units\""
                ));
            }
            if f.team > 1 {
                return Err(format!("force {i}: team must be 0 (blue) or 1 (red)"));
            }
            for (k, t) in f.orders.iter().enumerate() {
                t.check()
                    .map_err(|e| format!("force {i}, order {k}: {e}"))?;
            }
            if let Some(n) = &f.mounted_in
                && !s
                    .forces
                    .iter()
                    .any(|o| o.name.as_ref() == Some(n) && o.team == f.team)
            {
                return Err(format!(
                    "force {i}: no force of its side named '{n}' to ride in"
                ));
            }
        }
        // Triggers may only name forces that exist, and reserves need a name to be brought in by.
        let names: Vec<&str> = s.forces.iter().filter_map(|f| f.name.as_deref()).collect();
        for (i, f) in s.forces.iter().enumerate() {
            if f.reserve && f.name.is_none() {
                return Err(format!("force {i}: a reserve needs a \"name\""));
            }
        }
        for (k, t) in s.triggers.iter().enumerate() {
            let mut used = Vec::new();
            t.when.forces(&mut used);
            for a in &t.actions {
                match a {
                    crate::sim::Action::Roe { force, .. } => used.push(force.clone()),
                    crate::sim::Action::Orders { force, tasks } => {
                        used.push(force.clone());
                        for task in tasks {
                            task.check().map_err(|e| format!("trigger {k}: {e}"))?;
                        }
                    }
                    crate::sim::Action::Activate(n)
                        if !s
                            .forces
                            .iter()
                            .any(|f| f.reserve && f.name.as_ref() == Some(n)) =>
                    {
                        return Err(format!("trigger {k}: no reserve force named '{n}'"));
                    }
                    _ => {}
                }
            }
            if let Some(n) = used.iter().find(|n| !names.contains(&n.as_str())) {
                return Err(format!("trigger {k}: no force named '{n}'"));
            }
        }
        for (k, w) in s.works.iter().enumerate() {
            w.check().map_err(|e| format!("work {k}: {e}"))?;
        }
        if s.duration_s.is_nan() || s.duration_s <= 0.0 {
            return Err("duration_s must be > 0".into());
        }
        Ok(s)
    }

    /// As pretty-printed JSON (what `from_json` reads back).
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default() + "\n"
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::from_json(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The scenario's terrain. Real maps are read from `maps_dir/<name>/`.
    pub fn terrain(&self, maps_dir: &Path) -> Result<Heightfield, String> {
        match &self.map {
            MapRef::Flat { size_m } => {
                let cell = 4.0;
                let n = ((size_m / cell).round() as usize).max(2) + 1;
                Ok(Heightfield::flat(n, n, cell, 0.0))
            }
            MapRef::Real { name } => load_map(&maps_dir.join(name)),
        }
    }

    /// Spawns the forces into `sim` and gives their orders; returns every unit spawned.
    pub fn apply(&self, sim: &mut Sim) -> Result<Vec<u32>, String> {
        sim.set_light(self.light.level());
        sim.set_team_roe(0, self.roe.blue);
        sim.set_team_roe(1, self.roe.red);
        // The ground first, so everyone stands on it as it is.
        sim.set_works(self.works.clone())?;
        let mut all = Vec::new();
        // Carriers before their riders, whatever the order in the file.
        let (mut first, mut riders) = (Vec::new(), Vec::new());
        for (i, f) in self.forces.iter().enumerate() {
            if f.reserve {
                continue;
            }
            if f.mounted_in.is_some() {
                riders.push(i);
            } else {
                first.push(i);
            }
        }
        for i in first.into_iter().chain(riders) {
            let ids = spawn_force(sim, &self.forces[i]).map_err(|e| format!("force {i}: {e}"))?;
            all.extend(ids);
        }
        sim.add_reserves(self.forces.iter().filter(|f| f.reserve).cloned().collect());
        sim.add_triggers(self.triggers.clone());
        Ok(all)
    }
}

/// Reads a mapforge map folder (meta.json + heights.f32, little-endian f32 rows of `width`).
pub fn load_map(dir: &Path) -> Result<Heightfield, String> {
    #[derive(Deserialize)]
    struct Meta {
        width: usize,
        depth: usize,
        cell_m: f32,
        origin_x: f32,
        origin_z: f32,
    }
    let meta_path = dir.join("meta.json");
    let meta: Meta = serde_json::from_str(
        &std::fs::read_to_string(&meta_path)
            .map_err(|e| format!("{}: {e}", meta_path.display()))?,
    )
    .map_err(|e| format!("{}: {e}", meta_path.display()))?;
    let h_path = dir.join("heights.f32");
    let bytes = std::fs::read(&h_path).map_err(|e| format!("{}: {e}", h_path.display()))?;
    if bytes.len() != meta.width * meta.depth * 4 {
        return Err(format!(
            "{}: {} bytes, expected {} (a Git LFS pointer? run git lfs pull)",
            h_path.display(),
            bytes.len(),
            meta.width * meta.depth * 4
        ));
    }
    let heights = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    let mut terrain = Heightfield::new(
        meta.width,
        meta.depth,
        meta.cell_m,
        meta.origin_x,
        meta.origin_z,
        heights,
    )?;
    // What stands on the ground (woods, buildings), when mapforge has made it.
    let o_path = dir.join("obstacles.u8");
    if o_path.exists() {
        let bytes = std::fs::read(&o_path).map_err(|e| format!("{}: {e}", o_path.display()))?;
        terrain.set_obstacles(bytes).map_err(|e| {
            format!(
                "{}: {e} (a Git LFS pointer? run git lfs pull)",
                o_path.display()
            )
        })?;
    }
    // The going for movement (roads, tracks, water, wetland), likewise.
    let g_path = dir.join("going.u8");
    if g_path.exists() {
        let bytes = std::fs::read(&g_path).map_err(|e| format!("{}: {e}", g_path.display()))?;
        terrain.set_going(bytes).map_err(|e| {
            format!(
                "{}: {e} (a Git LFS pointer? run git lfs pull)",
                g_path.display()
            )
        })?;
    }
    Ok(terrain)
}

/// The scenario JSON Schema (pretty JSON).
pub fn json_schema() -> String {
    serde_json::to_string_pretty(&schema_for!(Scenario)).unwrap() + "\n"
}

impl Scenario {
    /// The battle as it stands, as a scenario to save: each group a force of its units where they are
    /// now (riders as forces `mounted_in` their carriers), with its order, the rest of its script,
    /// rules, name and mode; reserves still held back; triggers that can still fire; flags already set
    /// (as triggers that set them at once). Wounds, suppression and ammunition used aren't kept.
    pub fn snapshot(
        sim: &Sim,
        id: &str,
        name: &str,
        map: MapRef,
        centre: [f32; 2],
        duration_s: f32,
    ) -> Scenario {
        use crate::sim::{Condition, Fire, Roe};
        let settings = |r: Roe| RoeSettings {
            fire: (r.fire != Fire::Free).then_some(r.fire),
            max_range_m: r.max_range_m.is_finite().then_some(r.max_range_m),
            retreat_at: (r.retreat_at < 1.0).then_some(r.retreat_at),
        };
        let facing = |h: f32| (-h.to_degrees()).rem_euclid(360.0).round();
        let type_id = |u: &crate::sim::Unit| sim.types()[u.ty].id.clone();
        // Groups that carry riders need a name for their riders to be `mounted_in`.
        let group_name = |g: usize| {
            let n = &sim.groups()[g].name;
            if n.is_empty() {
                format!("group_{g}")
            } else {
                n.clone()
            }
        };
        let mut forces = Vec::new();
        for (g, group) in sim.groups().iter().enumerate() {
            let alive: Vec<&crate::sim::Unit> = group
                .members
                .iter()
                .map(|m| &sim.units()[*m as usize])
                .filter(|u| u.alive)
                .collect();
            let on_foot: Vec<_> = alive.iter().filter(|u| u.aboard.is_none()).collect();
            let carries = alive.iter().any(|u| !u.riders.is_empty());
            let base = |units: Vec<Placement>,
                        mounted_in: Option<String>,
                        first: &crate::sim::Unit| Force {
                orbat: None,
                unit: None,
                units,
                team: group.team,
                at: [first.pos[0], first.pos[2]],
                facing_deg: facing(first.heading),
                order: match first.order {
                    Order::Advance => ForceOrder::Advance,
                    Order::MoveTo { x, z } if group.script.is_empty() => {
                        ForceOrder::MoveTo { to: [x, z] }
                    }
                    _ => ForceOrder::Hold,
                },
                roe: (group.roe != RoeSettings::default()).then_some(group.roe),
                orders: group.script.remaining(),
                name: if carries || !group.name.is_empty() {
                    Some(group_name(g))
                } else {
                    None
                },
                mounted_in,
                reserve: false,
                strict: group.strict,
                after_orders: group.after_orders,
            };
            if let Some(first) = on_foot.first() {
                let units = on_foot
                    .iter()
                    .map(|u| Placement {
                        unit: type_id(u),
                        at: [u.pos[0], u.pos[2]],
                        facing_deg: facing(u.heading),
                    })
                    .collect();
                forces.push(base(units, None, first));
            }
            // Riders, by the group of the carrier they're in.
            let mut by_carrier: Vec<(usize, Vec<&crate::sim::Unit>)> = Vec::new();
            for u in alive.iter().filter(|u| u.aboard.is_some()) {
                let cg = sim.units()[u.aboard.unwrap() as usize].group as usize;
                match by_carrier.iter_mut().find(|(c, _)| *c == cg) {
                    Some((_, v)) => v.push(u),
                    None => by_carrier.push((cg, vec![u])),
                }
            }
            for (cg, riders) in by_carrier {
                let units = riders
                    .iter()
                    .map(|u| Placement {
                        unit: type_id(u),
                        at: [u.pos[0], u.pos[2]],
                        facing_deg: facing(u.heading),
                    })
                    .collect();
                let mut f = base(units, Some(group_name(cg)), riders[0]);
                if on_foot.is_empty() {
                    f.name = (!group.name.is_empty()).then(|| group.name.clone());
                } else {
                    f.name = None; // the on-foot part keeps the name
                    f.orders.clear();
                }
                forces.push(f);
            }
        }
        forces.extend(sim.reserves().iter().cloned());
        let mut triggers: Vec<Trigger> = sim
            .triggers()
            .iter()
            .filter(|t| t.fired_at.is_none() || t.trigger.repeat)
            .map(|t| t.trigger.clone())
            .collect();
        for f in sim.flags() {
            triggers.push(Trigger {
                name: String::new(),
                when: Condition::TimeS(0.0),
                actions: vec![crate::sim::Action::SetFlag(f)],
                repeat: false,
            });
        }
        let light = sim.config().light;
        Scenario {
            id: id.to_string(),
            name: name.to_string(),
            description: format!("Saved at {:.0} s of game time.", sim.time()),
            map,
            centre,
            duration_s: (duration_s - sim.time() as f32).max(60.0),
            light: if light < 0.65 {
                Light::Night
            } else {
                Light::Day
            },
            roe: SideRoe {
                blue: settings(sim.team_roe(0)),
                red: settings(sim.team_roe(1)),
            },
            forces,
            triggers,
            works: sim.works().to_vec(),
            expect: Vec::new(),
        }
    }
}

/// Spawns one force: places it, gives its order, rules, script and name, and puts riders in the
/// carriers of the force they're `mounted_in` (which must exist already). Returns the units.
pub fn spawn_force(sim: &mut Sim, f: &Force) -> Result<Vec<u32>, String> {
    let heading = -f.facing_deg.to_radians();
    let ids = match (&f.orbat, &f.unit, f.units.is_empty()) {
        (Some(o), None, true) => sim.spawn_orbat(o, f.team, f.at[0], f.at[1], heading)?,
        (None, Some(u), true) => vec![sim.spawn(u, f.team, f.at[0], f.at[1], heading)?],
        (None, None, false) => {
            let list: Vec<(&str, f32, f32, f32)> = f
                .units
                .iter()
                .map(|p| {
                    (
                        p.unit.as_str(),
                        p.at[0],
                        p.at[1],
                        -p.facing_deg.to_radians(),
                    )
                })
                .collect();
            sim.spawn_group(f.team, &list)?
        }
        _ => return Err("give exactly one of \"orbat\", \"unit\" or \"units\"".into()),
    };
    let order = match f.order {
        ForceOrder::Hold => Order::Hold,
        ForceOrder::Advance => Order::Advance,
        ForceOrder::MoveTo { to } => Order::MoveTo { x: to[0], z: to[1] },
    };
    for &id in &ids {
        sim.order(id, order);
    }
    // A force can be several groups (a company's platoons): each gets the force's settings, and
    // its moves shifted by where it stands in the force, so the platoons keep their places.
    let mut groups: Vec<u32> = ids.iter().map(|i| sim.units()[*i as usize].group).collect();
    groups.dedup();
    for &g in &groups {
        if let Some(roe) = f.roe {
            sim.set_group_roe(g, roe);
        }
        if let Some(n) = &f.name {
            sim.set_group_name(g, n);
        }
        sim.set_group_mode(g, f.strict, f.after_orders);
        if !f.orders.is_empty() {
            let members: Vec<[f32; 3]> = sim.groups()[g as usize]
                .members
                .iter()
                .map(|m| sim.units()[*m as usize].pos)
                .collect();
            let n = members.len().max(1) as f32;
            let off = if groups.len() > 1 {
                [
                    members.iter().map(|p| p[0]).sum::<f32>() / n - f.at[0],
                    members.iter().map(|p| p[2]).sum::<f32>() / n - f.at[1],
                ]
            } else {
                [0.0, 0.0]
            };
            let tasks = f
                .orders
                .iter()
                .map(|t| match t {
                    Task::Move {
                        route,
                        formation,
                        until,
                        roads,
                    } => Task::Move {
                        roads: *roads,
                        route: route
                            .iter()
                            .map(|p| [p[0] + off[0], p[1] + off[1]])
                            .collect(),
                        formation: *formation,
                        until: until.clone(),
                    },
                    t => t.clone(),
                })
                .collect();
            sim.set_group_script(g, tasks)?;
        }
    }
    if let Some(n) = &f.mounted_in {
        // Fill the named force's carriers in turn.
        let carriers: Vec<u32> = sim
            .groups()
            .iter()
            .filter(|g| g.team == f.team && &g.name == n)
            .flat_map(|g| g.members.iter().copied())
            .collect();
        let mut c = 0;
        for &s in &ids {
            while c < carriers.len() && !sim.board(s, carriers[c]) {
                c += 1;
            }
            if c == carriers.len() {
                let seats: u32 = carriers
                    .iter()
                    .map(|c| sim.types()[sim.units()[*c as usize].ty].passengers)
                    .sum();
                return Err(format!(
                    "{} soldiers don't fit in the {seats} seats of '{n}'",
                    ids.len()
                ));
            }
        }
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Catalogue, SimConfig};

    fn repo() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn scenario_files_load_and_spawn() {
        let cat = Catalogue::load_dir(&repo().join("game/data/catalogue")).unwrap();
        let dir = repo().join("game/data/scenarios");
        let mut n = 0;
        for entry in std::fs::read_dir(&dir)
            .unwrap()
            .chain(std::fs::read_dir(dir.join("regression")).unwrap())
        {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let s = Scenario::load(&path).unwrap();
            assert_eq!(
                path.file_stem().unwrap().to_str().unwrap(),
                s.id,
                "id must match the file name"
            );
            // Real maps are checked by the runner in CI; spawn on flat ground of the same size here.
            let terrain = Heightfield::flat(1025, 1025, 4.0, 0.0);
            let mut sim = Sim::new(SimConfig::default(), terrain, cat.clone(), 1);
            let ids = s.apply(&mut sim).unwrap();
            assert!(!ids.is_empty(), "{} spawns nothing", s.id);
            n += 1;
        }
        assert!(
            n >= 5,
            "expected the demo and regression scenarios, found {n}"
        );
    }

    #[test]
    fn bad_scenarios_are_refused() {
        let base = r#"{"id":"x","name":"X","map":{"kind":"flat","size_m":1000},"centre":[0,0],"duration_s":60,"forces":[FORCE]}"#;
        let both = r#"{"orbat":"a","unit":"b","team":0,"at":[0,0],"facing_deg":0}"#;
        let team = r#"{"unit":"b","team":2,"at":[0,0],"facing_deg":0}"#;
        let typo = r#"{"unit":"b","team":0,"at":[0,0],"facing":0}"#;
        let no_route =
            r#"{"unit":"b","team":0,"at":[0,0],"facing_deg":0,"orders":[{"move":{"route":[]}}]}"#;
        let bad_task = r#"{"unit":"b","team":0,"at":[0,0],"facing_deg":0,"orders":[{"dance":{}}]}"#;
        for f in [both, team, typo, no_route, bad_task] {
            assert!(
                Scenario::from_json(&base.replace("FORCE", f)).is_err(),
                "{f}"
            );
        }
        let ok =
            r#"{"unit":"b","team":1,"at":[0,0],"facing_deg":270,"order":{"move_to":{"to":[5,5]}}}"#;
        let s = Scenario::from_json(&base.replace("FORCE", ok)).unwrap();
        assert_eq!(s.forces[0].order, ForceOrder::MoveTo { to: [5.0, 5.0] });
        let script = r#"{"unit":"b","team":0,"at":[0,0],"facing_deg":0,"orders":[
            {"roe":{"fire":"hold"}},
            {"move":{"route":[[0,100],[50,100]],"formation":"wedge","until":"contact"}},
            {"hold":{"until":{"after_s":30}}},
            {"advance":{}}]}"#;
        let s = Scenario::from_json(&base.replace("FORCE", script)).unwrap();
        assert_eq!(s.forces[0].orders.len(), 4);
        assert!(matches!(
            s.forces[0].orders[1],
            crate::sim::Task::Move {
                formation: crate::sim::Formation::Wedge,
                until: Some(crate::sim::Until::Contact),
                ..
            }
        ));
    }

    #[test]
    fn schema_up_to_date() {
        let path = repo().join("game/data/schemas/scenario.schema.json");
        if std::env::var_os("UPDATE_SCHEMAS").is_some() {
            std::fs::write(&path, json_schema()).unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(&path).unwrap_or_default(),
            json_schema(),
            "scenario.schema.json is stale: run `UPDATE_SCHEMAS=1 cargo test -p warsim`"
        );
    }
}

#[cfg(test)]
mod save_tests {
    use super::{MapRef, Scenario};
    use crate::catalogue::Catalogue;
    use crate::{Heightfield, Sim, SimConfig};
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

    fn save_and_reload(s: &Sim) -> (Scenario, Sim) {
        let snap = Scenario::snapshot(
            s,
            "save",
            "Save",
            MapRef::Flat { size_m: 3000.0 },
            [0.0, 0.0],
            900.0,
        );
        let json = serde_json::to_string_pretty(&snap).unwrap();
        let back = Scenario::from_json(&json).unwrap_or_else(|e| panic!("{e}\n{json}"));
        let mut s2 = sim(9);
        back.apply(&mut s2).unwrap();
        (back, s2)
    }

    const BATTLE: &str = r#"{"id":"b","name":"B","map":{"kind":"flat","size_m":3000},"centre":[0,0],"duration_s":900,
      "roe":{"red":{"fire":"tight"}},
      "forces":[
        {"name":"ambush","orbat":"us_rifle_platoon","team":0,"at":[0,0],"facing_deg":90,"roe":{"max_range_m":250}},
        {"name":"btrs","orbat":"ru_btr_platoon_vehicles","team":1,"at":[300,-600],"facing_deg":180,"strict":true,
         "orders":[{"move":{"route":[[300,-400],[300,600]],"formation":"column"}},{"dismount":{}}]},
        {"name":"squads","orbat":"ru_btr_platoon_dismounts","team":1,"at":[300,-650],"facing_deg":180,"mounted_in":"btrs",
         "after_orders":"advance","orders":[{"hold":{"until":{"after_s":5}}}]},
        {"name":"qrf","orbat":"us_tank_section","team":0,"at":[-500,0],"facing_deg":90,"reserve":true}],
      "triggers":[
        {"name":"sprung","when":{"area":{"centre":[300,0],"radius_m":80,"side":"red"}},"do":[{"activate":"qrf"}]},
        {"name":"start","when":{"time_s":1},"do":[{"set_flag":"started"}]}]}"#;

    #[test]
    fn a_saved_battle_comes_back_as_it_was() {
        let mut s = sim(1);
        Scenario::from_json(BATTLE).unwrap().apply(&mut s).unwrap();
        for _ in 0..(20.0 / 0.05) as usize {
            s.step();
        }
        let (snap, s2) = save_and_reload(&s);
        // Same units in action, in the same places.
        let mut a: Vec<(String, [i32; 2])> = s
            .units()
            .iter()
            .filter(|u| u.alive)
            .map(|u| {
                (
                    s.types()[u.ty].id.clone(),
                    [u.pos[0].round() as i32, u.pos[2].round() as i32],
                )
            })
            .collect();
        let mut b: Vec<(String, [i32; 2])> = s2
            .units()
            .iter()
            .filter(|u| u.alive)
            .map(|u| {
                (
                    s2.types()[u.ty].id.clone(),
                    [u.pos[0].round() as i32, u.pos[2].round() as i32],
                )
            })
            .collect();
        a.sort();
        b.sort();
        assert_eq!(a, b);
        // Riders still in their carriers, the column still strict and on its way, the reserve held back.
        let riders = |s: &Sim| s.units().iter().filter(|u| u.aboard.is_some()).count();
        assert_eq!(riders(&s), 21);
        assert_eq!(riders(&s2), 21);
        let btrs = snap
            .forces
            .iter()
            .find(|f| f.name.as_deref() == Some("btrs"))
            .unwrap();
        assert!(btrs.strict);
        assert!(
            matches!(btrs.orders.first(), Some(crate::sim::Task::Move { route, .. }) if route.len() <= 2)
        );
        assert!(
            snap.forces
                .iter()
                .any(|f| f.reserve && f.name.as_deref() == Some("qrf"))
        );
        assert_eq!(snap.roe.red.fire, Some(crate::sim::Fire::Tight));
        // The fired once-only trigger is gone, its flag kept; the other is still waiting.
        assert!(snap.triggers.iter().any(|t| t.name == "sprung"));
        assert!(!snap.triggers.iter().any(|t| t.name == "start"));
        let mut s2 = s2;
        s2.step();
        assert!(s2.flag("started"), "flags come back");
    }

    #[test]
    fn a_company_spawns_as_platoons_that_keep_their_places() {
        let json = r#"{"id":"c","name":"C","map":{"kind":"flat","size_m":3000},"centre":[0,0],"duration_s":600,
          "forces":[{"name":"coy","orbat":"us_rifle_company","team":0,"at":[0,0],"facing_deg":0,
            "orders":[{"move":{"route":[[0,-400]]}}]}]}"#;
        let mut s = sim(2);
        let ids = Scenario::from_json(json).unwrap().apply(&mut s).unwrap();
        assert_eq!(ids.len(), 108);
        let mut groups: Vec<u32> = ids.iter().map(|i| s.units()[*i as usize].group).collect();
        groups.dedup();
        assert_eq!(groups.len(), 3, "three platoons, three groups");
        let ends: Vec<[f32; 2]> = groups
            .iter()
            .map(|g| *s.groups()[*g as usize].script.route_ahead().last().unwrap())
            .collect();
        let spread = ends.iter().map(|e| e[0]).fold(f32::MIN, f32::max)
            - ends.iter().map(|e| e[0]).fold(f32::MAX, f32::min);
        assert!(
            (spread - 600.0).abs() < 30.0,
            "routes 300 m apart, as the platoons are: {ends:?}"
        );
        assert!(groups.iter().all(|g| s.groups()[*g as usize].name == "coy"));
    }
}
