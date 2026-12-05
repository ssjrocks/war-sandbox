// SPDX-License-Identifier: AGPL-3.0-or-later
//! The battle simulation: units from the catalogue, their weapons, projectiles, armour and damage.
//!
//! Phase 1 model: infantry and tracked vehicles; each weapon mount picks targets it can hurt (small
//! arms: soft targets; armour-piercing guns: vehicles), fires bursts with magazines and reloads;
//! projectiles fly with gravity and drag; vehicle hits compare penetration (falling off with range)
//! against the armour of the face that was hit, adjusted for impact angle.
//!
//! Godot conventions: X east, Y up, Z south, metres; a unit with yaw θ faces (-sin θ, 0, -cos θ).

use crate::Heightfield;
use crate::ballistics::{self, AimTable, Air, DragModel};
use crate::catalogue::{
    AmmoKind, Armour, Catalogue, Drag, MobilityKind, MountKind, TracerColour, UnitClass,
    WeaponClass,
};
use crate::rng::Rng;
use std::collections::HashMap;

pub const GRAVITY: f32 = 9.81;
const NO_TARGET: u32 = u32::MAX;
/// Armour facing struck (0 front, 1 side, 2 rear/top) and its outward normal in world space.
type Face = (u8, [f32; 3]);
/// Chance per metre that a round flying below a wood's canopy hits a trunk or branch.
const TRUNK_PER_M: f32 = 0.01;
/// How many nearest enemies a mount checks line of sight to when looking for a target.
const TARGET_CANDIDATES: usize = 4;

mod armour;
mod carriers;
pub mod damage;
mod editing;
mod group_ai;
mod infantry;
#[cfg(test)]
mod missile_tests;
mod orders;
mod paths;
mod roe;
mod sensors;
mod triggers;
mod works;
pub use armour::Zone;
pub use editing::UnitRecord;
pub use group_ai::{Activity, Advance, GroupConfig, Tactic};
use infantry::{CROUCH, FIRE_STEP, PRONE, near_miss};
pub use infantry::{Group, InfantryConfig, Morale, Stance, Wound};
pub use orders::{AfterOrders, Formation, Script, Task, Until};
pub use roe::{Fire, Roe, RoeSettings};
pub use sensors::{Contact, SensorConfig, Smoke};
pub use triggers::{Action, Condition, Outcome, Side, Trigger, TriggerState};
pub use works::{Mine, Minefield, Ruin, Work};

#[derive(Clone, Debug)]
pub struct SimConfig {
    /// Seconds per tick (0.05 = 20 Hz).
    pub tick: f32,
    /// Projectile integration steps per tick.
    pub projectile_substeps: u32,
    pub retarget_interval: f32,
    pub projectile_ttl: f32,
    pub grid_cell: f32,
    /// A soldier's aiming error in combat (radians), on top of the weapon's own dispersion.
    pub infantry_aim_error: f32,
    /// One-sigma error of a vehicle's fire control on top of its gun's dispersion, radians:
    /// ranging, cant, crosswind, boresight and ammunition temperature (1.5x on the move).
    pub vehicle_aim_error: f32,
    /// Seconds an advancing soldier stays down after losing sight of his target.
    pub stay_down: f32,
    /// How close advancing units that see nothing go to the nearest enemy (metres).
    pub standoff_vehicle: f32,
    pub standoff_foot: f32,
    pub infantry: InfantryConfig,
    pub sensors: SensorConfig,
    pub groups: GroupConfig,
    /// Daylight, 0-1: 1 = day, about 0.3 = a moonlit night. Eyes and optics reach scale with it.
    pub light: f32,
}

impl Default for SimConfig {
    fn default() -> Self {
        Self {
            tick: 0.05,
            projectile_substeps: 4,
            retarget_interval: 1.0,
            projectile_ttl: 5.0,
            grid_cell: 100.0,
            infantry_aim_error: 0.004,
            vehicle_aim_error: 0.00035,
            stay_down: 6.0,
            standoff_vehicle: 30.0,
            standoff_foot: 25.0,
            infantry: InfantryConfig::default(),
            sensors: SensorConfig::default(),
            groups: GroupConfig::default(),
            light: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub ticks: u64,
    pub shots: u64,
    pub hits: u64,
    /// Units put out of action (soldiers incapacitated or killed, vehicles destroyed).
    pub kills: u64,
    /// Soldiers killed outright (part of `kills`).
    pub killed: u64,
    /// Light wounds (soldiers still fighting).
    pub wounded: u64,
    /// Soldiers who moved to better cover.
    pub cover_moves: u64,
    /// Enemies spotted (each new contact by each observer).
    pub detections: u64,
    /// Smoke salvos fired.
    pub smoke_salvos: u64,
    /// Groups that pulled back at their rules' casualty limit.
    pub retreats: u64,
    /// Bounds completed in bounding overwatch.
    pub bounds: u64,
    /// High-explosive bursts, and soldiers hit by their fragments.
    pub explosions: u64,
    pub fragment_hits: u64,
    /// Vehicle crew hit, vehicles left unable to move, catastrophic detonations, crews that bailed out.
    pub crew_casualties: u64,
    pub mobility_kills: u64,
    pub catastrophic: u64,
    pub bailouts: u64,
    pub penetrations: u64,
    pub non_penetrations: u64,
    pub ground_impacts: u64,
    /// Rounds stopped by a building or a tree.
    pub obstacle_hits: u64,
    /// Paths searched for units and group routes, searches that found no way, and cells expanded.
    pub paths: u64,
    pub path_fails: u64,
    pub path_nodes: u64,
    /// Mines set off.
    pub mines: u64,
    pub expired: u64,
    pub los_checks: u64,
}

/// A weapon ready for the simulation (times in seconds, angles in radians).
#[derive(Clone, Debug)]
pub struct WeaponType {
    pub id: String,
    pub class: WeaponClass,
    pub burst: u32,
    pub burst_gap: f32,
    pub burst_interval: f32,
    pub magazine: u32,
    pub reload: f32,
    pub dispersion: f32,
    pub range: f32,
    /// Seconds to lay the weapon on a new target before the first shot.
    pub lay: f32,
}

#[derive(Clone, Debug)]
pub struct AmmoType {
    pub id: String,
    pub kind: AmmoKind,
    pub calibre_mm: f32,
    pub muzzle_velocity: f32,
    pub drag: DragModel,
    /// Time of flight and drop by range, flown with the simulation's own integrator.
    pub aim: AimTable,
    pub damage: f32,
    pub penetration_mm: f32,
    pub penetration_loss_per_m: f32,
    pub blast: Option<crate::catalogue::Blast>,
    pub guided: Option<crate::catalogue::Guidance>,
}

#[derive(Clone, Debug)]
pub struct MountType {
    pub kind: MountKind,
    pub weapon: usize,
    /// (ammo index, rounds carried) for each kind of round the mount has.
    pub loads: Vec<(usize, u32)>,
    /// 0 = no tracers, 1 = every round, n = one round in n.
    pub tracer_every: u32,
    /// Tracer colour code: 1 red, 2 green, 3 white.
    pub tracer_colour: u8,
}

/// A unit type ready for the simulation (speeds in m/s).
#[derive(Clone, Debug)]
pub struct UnitType {
    pub id: String,
    pub name: String,
    pub faction: String,
    pub class: UnitClass,
    pub vehicle: bool,
    pub road_speed: f32,
    pub offroad_speed: f32,
    /// What carries it, and its road speed over its cross-country speed (for paths and going).
    pub profile: crate::nav::Profile,
    pub turn_rate: f32,
    pub hp: f32,
    pub armour: Armour,
    /// Width, height, length.
    pub size: [f32; 3],
    pub eye_height: f32,
    pub sensors: Vec<crate::catalogue::Sensor>,
    pub smoke_salvos: u32,
    pub crew: u32,
    /// Seats for soldiers carried.
    pub passengers: u32,
    pub ammo_stowage: crate::catalogue::Stowage,
    /// Crew and components inside (vehicles), in local coordinates.
    pub internals: Vec<(damage::Part, [f32; 3])>,
    pub model: String,
    pub mounts: Vec<MountType>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    /// Stay and fight from here.
    Hold,
    /// Go there, firing at what comes into view, then hold.
    MoveTo { x: f32, z: f32 },
    /// Move toward the enemy until something is in range and in sight, then fight.
    Advance,
    /// Keep to the slot its group's script gives it (a formation on the move).
    FollowGroup,
    /// Walk to this carrier and get in.
    Board { carrier: u32 },
}

#[derive(Clone, Debug)]
pub struct MountState {
    cooldown: f32,
    burst_left: u32,
    /// Rounds ready to fire (any kind).
    in_mag: u32,
    /// Rounds left of each load (including those ready), as in `MountType::loads`.
    stocks: Vec<u32>,
    target: u32,
    retarget_in: f32,
    fired: u32,
    /// Where this mount last aimed (for turret and weapon visuals).
    pub aim: [f32; 3],
    pub has_aim: bool,
}

impl MountState {
    /// The unit this mount is engaging, if any.
    pub fn target(&self) -> Option<u32> {
        (self.target != NO_TARGET).then_some(self.target)
    }
    /// Rounds fired so far.
    pub fn fired(&self) -> u32 {
        self.fired
    }
    /// Rounds left of each load (as in `MountType::loads`), ready ones included.
    pub fn rounds(&self) -> &[u32] {
        &self.stocks
    }
}

#[derive(Clone, Debug)]
pub struct Unit {
    pub ty: usize,
    pub team: u8,
    pub pos: [f32; 3],
    pub heading: f32,
    /// Velocity over the last tick (m/s), for leading moving targets.
    pub vel: [f32; 3],
    pub hp: f32,
    /// In action: not incapacitated, killed or destroyed.
    pub alive: bool,
    pub moving: bool,
    /// Soldiers lie down to fight or when pinned, crouch to move under fire.
    pub stance: Stance,
    pub wound: Wound,
    /// 0 = calm; at `infantry.suppressed` stays down, at `infantry.pinned` stops firing.
    pub suppression: f32,
    /// Index into `groups()`.
    pub group: u32,
    /// A better position nearby the soldier is crawling to, and when he looks again.
    cover_goal: Option<[f32; 2]>,
    cover_in: f32,
    /// Enemies this unit has spotted.
    pub known: Vec<Contact>,
    scan_in: f32,
    /// Game time of its last shot (firing gives a unit away).
    pub last_fired: f64,
    smoke_left: u32,
    smoke_ready: f64,
    /// Crew and components (vehicles).
    pub vehicle: damage::VehicleState,
    /// This unit's own rules of engagement (over its group's and side's).
    pub roe: RoeSettings,
    /// Where its group's tactics want it now (None: hold), when it advances with a group.
    pub plan_goal: Option<[f32; 2]>,
    pub in_plan: bool,
    down_for: f32,
    /// Where an advancing unit is heading (the nearest enemy when last looked), and when to look again.
    goal: Option<[f32; 2]>,
    goal_in: f32,
    /// A path around what's in the way (points to head for in turn), the goal it was found for, the
    /// next point, and when to look again whether the straight way is clear.
    path: Vec<[f32; 2]>,
    path_to: [f32; 2],
    path_k: usize,
    nav_in: f32,
    /// A move of its own script keeps to the roads (`Task::Move::roads`).
    roads: bool,
    pub order: Order,
    /// Its own order queue, used once it has left its group's script (`detached`).
    pub script: Script,
    /// Given orders of its own: its group's script no longer moves it.
    pub detached: bool,
    /// The carrier it rides in (hidden, can't fire or be hit, moves with it).
    pub aboard: Option<u32>,
    /// Taken out by the editor: no casualty, wreck or body.
    pub removed: bool,
    /// Soldiers riding in this vehicle.
    pub riders: Vec<u32>,
    /// Letting its riders out (one every `carriers::EXIT_EVERY` s once stopped).
    pub unloading: bool,
    unload_in: f32,
    pub mounts: Vec<MountState>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImpactKind {
    Ground,
    /// A soldier was hit.
    Soft,
    /// A round went through a vehicle's armour.
    Penetration,
    /// A round hit a vehicle but didn't get through.
    Ricochet,
}

/// Things presentation needs to show (muzzle flashes, impacts, deaths). Drained by `take_events`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Shot {
        unit: u32,
        mount: u8,
        pos: [f32; 3],
        dir: [f32; 3],
        ammo: u16,
    },
    Impact {
        pos: [f32; 3],
        kind: ImpactKind,
        ammo: u16,
    },
    /// Out of action. `how` for vehicles: 1 abandoned, 2 burning, 3 catastrophic (0 for soldiers).
    Killed { unit: u32, how: u8 },
    /// A high-explosive burst.
    Explosion { pos: [f32; 3], ammo: u16 },
    /// Trigger number `index` (in `Sim::triggers`) fired.
    Trigger { index: u32 },
    /// A mine went off under `unit` (u32::MAX: under a vehicle that crushed an anti-personnel mine).
    Mine {
        pos: [f32; 3],
        unit: u32,
        anti_tank: bool,
    },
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

    fn rebuild(&mut self, units: &[Unit]) {
        self.start.iter_mut().for_each(|s| *s = 0);
        // Riders are inside their carriers: nothing can see, hit or blast them there.
        for u in units.iter().filter(|u| u.alive && u.aboard.is_none()) {
            let (ix, iz) = self.cell_of(u.pos[0], u.pos[2]);
            self.start[iz * self.nx + ix + 1] += 1;
        }
        for i in 1..self.start.len() {
            self.start[i] += self.start[i - 1];
        }
        self.items.resize(*self.start.last().unwrap() as usize, 0);
        let mut fill = self.start.clone();
        for (i, u) in units
            .iter()
            .enumerate()
            .filter(|(_, u)| u.alive && u.aboard.is_none())
        {
            let (ix, iz) = self.cell_of(u.pos[0], u.pos[2]);
            let c = iz * self.nx + ix;
            self.items[fill[c] as usize] = i as u32;
            fill[c] += 1;
        }
    }

    /// Calls `f` for every unit in cells overlapping the square around (x, z).
    fn for_each_near(&self, x: f32, z: f32, r: f32, mut f: impl FnMut(u32)) {
        let (x0, z0) = self.cell_of(x - r, z - r);
        let (x1, z1) = self.cell_of(x + r, z + r);
        for iz in z0..=z1 {
            for ix in x0..=x1 {
                let c = iz * self.nx + ix;
                for &u in &self.items[self.start[c] as usize..self.start[c + 1] as usize] {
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
    pub(crate) weapons: Vec<WeaponType>,
    pub(crate) ammo: Vec<AmmoType>,
    types: Vec<UnitType>,
    type_index: HashMap<String, usize>,
    catalogue: Catalogue,
    units: Vec<Unit>,
    // Projectiles (structure of arrays)
    p_pos: Vec<[f32; 3]>,
    p_vel: Vec<[f32; 3]>,
    p_origin: Vec<[f32; 3]>,
    p_ttl: Vec<f32>,
    p_team: Vec<u8>,
    p_ammo: Vec<u16>,
    /// 0 = not a tracer, else the tracer's colour code (see MountType::tracer_colour).
    p_tracer: Vec<u8>,
    /// Unit that fired each projectile (u32::MAX: none).
    p_shooter: Vec<u32>,
    /// What a guided missile steers onto (NO_TARGET: unguided, or guidance lost).
    p_target: Vec<u32>,
    air: Air,
    team_roe: [Roe; 2],
    groups: Vec<Group>,
    /// Per team, the game time each unit was last spotted by that team.
    spotted: [Vec<f64>; 2],
    smokes: Vec<Smoke>,
    triggers: Vec<TriggerState>,
    /// Forces held back until a trigger activates them.
    reserves: Vec<crate::scenario::Force>,
    flags: std::collections::HashSet<String>,
    outcome: Option<Outcome>,
    /// Trigger actions that couldn't be carried out (e.g. an unknown force name).
    pub trigger_errors: Vec<String>,
    /// Near misses found this substep: (unit, suppression, position along the segment).
    near: Vec<(u32, f32, f32)>,
    grid: Grid,
    /// The map's ground for movement (None: no obstacle or going layers), rebuilt when the terrain
    /// changes; the A* search's working arrays; and how many cells searches may still expand (topped
    /// up each tick, so a burst of searches is spread over the next ticks).
    nav: Option<crate::nav::Nav>,
    nav_stale: bool,
    pathfinder: crate::nav::Pathfinder,
    path_budget: f32,
    /// The scenario's works; the terrain as it was before them (None: no works); whether they need
    /// putting on the map again (the terrain was changed under them); their minefields and ruins.
    works: Vec<Work>,
    works_base: Option<Heightfield>,
    works_dirty: bool,
    minefields: Vec<Minefield>,
    ruins: Vec<Ruin>,
    events: Vec<Event>,
    stats: Stats,
}

impl Sim {
    pub fn new(cfg: SimConfig, terrain: Heightfield, catalogue: Catalogue, seed: u64) -> Self {
        let grid = Grid::new(&terrain, cfg.grid_cell);
        let mean_height = |t: &Heightfield| {
            let n = 16;
            let mut sum = 0.0;
            for i in 0..n {
                for j in 0..n {
                    let x = t.min_x() + (t.max_x() - t.min_x()) * (i as f32 + 0.5) / n as f32;
                    let z = t.min_z() + (t.max_z() - t.min_z()) * (j as f32 + 0.5) / n as f32;
                    sum += t.height_at(x, z);
                }
            }
            sum / (n * n) as f32
        };
        let air = Air::standard_at(mean_height(&terrain));
        let mut sim = Self {
            cfg,
            terrain,
            rng: Rng::new(seed),
            time: 0.0,
            weapons: Vec::new(),
            ammo: Vec::new(),
            types: Vec::new(),
            type_index: HashMap::new(),
            catalogue: Catalogue::default(),
            units: Vec::new(),
            p_pos: Vec::new(),
            p_vel: Vec::new(),
            p_origin: Vec::new(),
            p_ttl: Vec::new(),
            p_team: Vec::new(),
            p_ammo: Vec::new(),
            p_tracer: Vec::new(),
            p_shooter: Vec::new(),
            p_target: Vec::new(),
            air,
            team_roe: [Roe::default(); 2],
            groups: Vec::new(),
            spotted: [Vec::new(), Vec::new()],
            smokes: Vec::new(),
            triggers: Vec::new(),
            reserves: Vec::new(),
            flags: Default::default(),
            outcome: None,
            trigger_errors: Vec::new(),
            near: Vec::new(),
            grid,
            nav: None,
            nav_stale: true,
            pathfinder: Default::default(),
            path_budget: 0.0,
            works: Vec::new(),
            works_base: None,
            works_dirty: false,
            minefields: Vec::new(),
            ruins: Vec::new(),
            events: Vec::new(),
            stats: Stats::default(),
        };
        sim.resolve(catalogue);
        sim
    }

    /// Turns catalogue entries into simulation-ready types.
    fn resolve(&mut self, cat: Catalogue) {
        let ammo_index: HashMap<&str, usize> = cat
            .ammo
            .keys()
            .enumerate()
            .map(|(i, k)| (k.as_str(), i))
            .collect();
        let weapon_index: HashMap<&str, usize> = cat
            .weapons
            .keys()
            .enumerate()
            .map(|(i, k)| (k.as_str(), i))
            .collect();
        // Aim tables reach a bit past the longest weapon that fires each round.
        let mut reach: HashMap<&str, f32> = HashMap::new();
        for w in cat.weapons.values() {
            for a in &w.ammo {
                let r = reach.entry(a.as_str()).or_insert(0.0);
                *r = r.max(w.max_range_m);
            }
        }
        let h = self.cfg.tick / self.cfg.projectile_substeps.max(1) as f32;
        let air = self.air;
        self.ammo = cat
            .ammo
            .values()
            .map(|a| {
                let drag = match a.drag {
                    Drag::G1 { bc } => DragModel::Standard {
                        table: ballistics::G1,
                        bc: bc * ballistics::BC_LB_PER_IN2_TO_KG_PER_M2,
                    },
                    Drag::G7 { bc } => DragModel::Standard {
                        table: ballistics::G7,
                        bc: bc * ballistics::BC_LB_PER_IN2_TO_KG_PER_M2,
                    },
                    Drag::Constant { k } => DragModel::Constant { k },
                };
                let max_range = reach
                    .get(a.id.as_str())
                    .copied()
                    .unwrap_or(1000.0)
                    .max(500.0)
                    * 1.3;
                AmmoType {
                    id: a.id.clone(),
                    kind: a.kind,
                    calibre_mm: a.calibre_mm,
                    muzzle_velocity: a.muzzle_velocity_mps,
                    drag,
                    aim: AimTable::build(a.muzzle_velocity_mps, &drag, &air, h, max_range, 10.0),
                    damage: a.damage,
                    penetration_mm: a.penetration_mm,
                    penetration_loss_per_m: a.penetration_loss_per_km / 1000.0,
                    blast: a.blast,
                    guided: a.guided,
                }
            })
            .collect();
        self.weapons = cat
            .weapons
            .values()
            .map(|w| WeaponType {
                id: w.id.clone(),
                class: w.class,
                burst: w.burst,
                burst_gap: 60.0 / w.cyclic_rpm,
                burst_interval: 60.0 * w.burst as f32 / w.rof_rpm,
                magazine: w.magazine,
                reload: w.reload_s,
                dispersion: w.dispersion_mrad * 1e-3,
                range: w.max_range_m,
                lay: match w.class {
                    WeaponClass::Rifle => 0.6,
                    WeaponClass::MachineGun => 1.0,
                    WeaponClass::TankGun => 3.0,
                    WeaponClass::Launcher => 2.0,
                    WeaponClass::Autocannon => 1.5,
                    WeaponClass::Atgm => 4.0,
                },
            })
            .collect();
        for u in cat.units.values() {
            let vehicle = u.class.is_vehicle();
            let mounts = u
                .mounts
                .iter()
                .map(|m| MountType {
                    kind: m.kind,
                    weapon: weapon_index[m.weapon.as_str()],
                    loads: m
                        .ammo_load
                        .iter()
                        .filter_map(|(id, n)| ammo_index.get(id.as_str()).map(|a| (*a, *n)))
                        .collect(),
                    tracer_every: m.tracer_every,
                    tracer_colour: match m.tracer_colour {
                        TracerColour::Red => 1,
                        TracerColour::Green => 2,
                        TracerColour::White => 3,
                    },
                })
                .collect();
            self.type_index.insert(u.id.clone(), self.types.len());
            self.types.push(UnitType {
                id: u.id.clone(),
                name: u.name.clone(),
                faction: u.faction.clone(),
                class: u.class,
                vehicle,
                road_speed: u.mobility.road_kmh / 3.6,
                offroad_speed: u.mobility.offroad_kmh / 3.6,
                profile: crate::nav::Profile {
                    mover: match u.mobility.kind {
                        MobilityKind::Foot => crate::nav::Mover::Foot,
                        MobilityKind::Tracked => crate::nav::Mover::Tracked,
                        MobilityKind::Wheeled => crate::nav::Mover::Wheeled,
                    },
                    road: (u.mobility.road_kmh / u.mobility.offroad_kmh.max(0.1)).max(1.0),
                    avoid: 0,
                },
                turn_rate: match u.mobility.kind {
                    MobilityKind::Foot => 6.0,
                    MobilityKind::Tracked => 0.6,
                    MobilityKind::Wheeled => 0.4,
                },
                hp: u.hp,
                armour: u.armour.unwrap_or_default(),
                size: u.size_m,
                eye_height: if vehicle { u.size_m[1] * 0.85 } else { 1.6 },
                sensors: u.sensors.clone(),
                smoke_salvos: u.smoke_salvos,
                crew: u.crew,
                passengers: u.passengers,
                ammo_stowage: u.ammo_stowage,
                internals: if vehicle {
                    damage::internals(
                        u.size_m,
                        u.armour.unwrap_or_default().hull_height_m,
                        u.crew,
                        u.ammo_stowage,
                        u.passengers,
                    )
                } else {
                    Vec::new()
                },
                model: u.model.clone(),
                mounts,
            });
        }
        self.catalogue = cat;
    }

    pub fn config(&self) -> &SimConfig {
        &self.cfg
    }
    pub fn terrain(&self) -> &Heightfield {
        &self.terrain
    }
    pub fn catalogue(&self) -> &Catalogue {
        &self.catalogue
    }
    pub fn time(&self) -> f64 {
        self.time
    }
    pub fn stats(&self) -> Stats {
        self.stats
    }
    pub fn units(&self) -> &[Unit] {
        &self.units
    }
    pub fn unit_count(&self) -> usize {
        self.units.len()
    }
    pub fn types(&self) -> &[UnitType] {
        &self.types
    }
    pub fn type_by_id(&self, id: &str) -> Option<usize> {
        self.type_index.get(id).copied()
    }
    /// The ground, to add what stands on it (`Heightfield::set_obstacles`, `set_going`).
    /// The terrain to change. With works on the map, it's the terrain from before them (they go
    /// back on at the next step).
    pub fn terrain_mut(&mut self) -> &mut Heightfield {
        self.nav_stale = true;
        if let Some(base) = self.works_base.take() {
            self.terrain = base;
            self.works_dirty = true;
        }
        &mut self.terrain
    }
    /// The ground for movement, if the map has obstacle or going layers.
    pub fn nav(&mut self) -> Option<&crate::nav::Nav> {
        self.refresh_nav();
        self.nav.as_ref()
    }
    pub fn weapon_types(&self) -> &[WeaponType] {
        &self.weapons
    }
    pub fn ammo_types(&self) -> &[AmmoType] {
        &self.ammo
    }
    /// Index of the ammunition with this catalogue id.
    pub fn ammo_index(&self, id: &str) -> Option<usize> {
        self.ammo.iter().position(|a| a.id == id)
    }
    pub fn alive_count(&self, team: u8) -> usize {
        self.units
            .iter()
            .filter(|u| u.team == team && u.alive)
            .count()
    }
    pub fn projectile_positions(&self) -> &[[f32; 3]] {
        &self.p_pos
    }
    pub fn projectile_velocities(&self) -> &[[f32; 3]] {
        &self.p_vel
    }
    pub fn projectile_ammo(&self) -> &[u16] {
        &self.p_ammo
    }
    /// Each projectile's tracer colour code: 0 = not a tracer (can't be seen in flight), 1 red,
    /// 2 green, 3 white.
    pub fn projectile_tracers(&self) -> &[u8] {
        &self.p_tracer
    }
    /// The air the rounds fly through.
    pub fn air(&self) -> Air {
        self.air
    }
    /// Events since the last call.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Adds a unit of catalogue type `type_id` standing on the terrain, as a group of its own.
    /// New units hold position.
    pub fn spawn(
        &mut self,
        type_id: &str,
        team: u8,
        x: f32,
        z: f32,
        heading: f32,
    ) -> Result<u32, String> {
        self.type_by_id(type_id)
            .ok_or_else(|| format!("unknown unit type '{type_id}'"))?;
        let g = self.new_group(team, [x, z]);
        self.spawn_into(type_id, team, x, z, heading, g)
    }

    fn spawn_into(
        &mut self,
        type_id: &str,
        team: u8,
        x: f32,
        z: f32,
        heading: f32,
        group: u32,
    ) -> Result<u32, String> {
        let ty = self
            .type_by_id(type_id)
            .ok_or_else(|| format!("unknown unit type '{type_id}'"))?;
        let t = &self.types[ty];
        let mounts = t
            .mounts
            .iter()
            .map(|m| {
                let w = &self.weapons[m.weapon];
                let total: u32 = m.loads.iter().map(|l| l.1).sum();
                let in_mag = total.min(w.magazine);
                MountState {
                    // Loaded and ready; the first shot waits only for laying on a target.
                    cooldown: self.rng.range(0.0, 0.5),
                    burst_left: 0,
                    in_mag,
                    stocks: m.loads.iter().map(|l| l.1).collect(),
                    target: NO_TARGET,
                    retarget_in: self.rng.range(0.0, self.cfg.retarget_interval),
                    fired: 0,
                    aim: [0.0; 3],
                    has_aim: false,
                }
            })
            .collect();
        let i = self.units.len() as u32;
        self.units.push(Unit {
            ty,
            team,
            pos: [x, self.terrain.height_at(x, z), z],
            heading,
            vel: [0.0; 3],
            hp: t.hp,
            alive: true,
            moving: false,
            stance: Stance::Stand,
            wound: Wound::None,
            suppression: 0.0,
            group,
            cover_goal: None,
            cover_in: 0.0,
            known: Vec::new(),
            scan_in: self.rng.range(0.0, self.cfg.sensors.scan_interval),
            last_fired: f64::NEG_INFINITY,
            smoke_left: t.smoke_salvos,
            smoke_ready: 0.0,
            vehicle: damage::VehicleState::new(),
            roe: RoeSettings::default(),
            plan_goal: None,
            in_plan: false,
            down_for: 0.0,
            goal: None,
            goal_in: 0.0,
            path: Vec::new(),
            path_to: [0.0; 2],
            path_k: 0,
            nav_in: 0.0,
            roads: false,
            order: Order::Hold,
            script: Script::default(),
            detached: false,
            aboard: None,
            removed: false,
            riders: Vec::new(),
            unloading: false,
            unload_in: 0.0,
            mounts,
        });
        let g = &mut self.groups[group as usize];
        g.members.push(i);
        g.start_strength += 1;
        for s in self.spotted.iter_mut() {
            s.push(f64::NEG_INFINITY);
        }
        Ok(i)
    }

    /// Spawns units as one group: (type id, x, z, heading) each.
    pub fn spawn_group(
        &mut self,
        team: u8,
        units: &[(&str, f32, f32, f32)],
    ) -> Result<Vec<u32>, String> {
        for (ty, ..) in units {
            self.type_by_id(ty)
                .ok_or_else(|| format!("unknown unit type '{ty}'"))?;
        }
        let at = units.first().map_or([0.0, 0.0], |u| [u.1, u.2]);
        let group = self.new_group(team, at);
        units
            .iter()
            .map(|(ty, x, z, h)| self.spawn_into(ty, team, *x, *z, *h, group))
            .collect()
    }

    /// Spawns an ORBAT template in a line across its frontage, centred on (x, z), facing `heading`.
    pub fn spawn_orbat(
        &mut self,
        orbat_id: &str,
        team: u8,
        x: f32,
        z: f32,
        heading: f32,
    ) -> Result<Vec<u32>, String> {
        let orbat = self
            .catalogue
            .orbats
            .get(orbat_id)
            .ok_or_else(|| format!("unknown ORBAT '{orbat_id}'"))?
            .clone();
        let right = [heading.cos(), -heading.sin()]; // (x, z) of the unit's right-hand side
        let mut ids = Vec::new();
        // Subunits side by side across the frontage, each its own group(s).
        let subs: Vec<&str> = orbat
            .subunits
            .iter()
            .flat_map(|s| std::iter::repeat_n(s.orbat.as_str(), s.count as usize))
            .collect();
        for (k, sub) in subs.iter().enumerate() {
            let along =
                -orbat.frontage_m * 0.5 + orbat.frontage_m * (k as f32 + 0.5) / subs.len() as f32;
            ids.extend(self.spawn_orbat(
                sub,
                team,
                x + right[0] * along,
                z + right[1] * along,
                heading,
            )?);
        }
        let list: Vec<&str> = orbat
            .units
            .iter()
            .flat_map(|e| std::iter::repeat_n(e.unit.as_str(), e.count as usize))
            .collect();
        if list.is_empty() {
            return Ok(ids);
        }
        // A formation's own units; with subunits in front, these are its headquarters 120 m behind.
        let (x, z, frontage) = if subs.is_empty() {
            (x, z, orbat.frontage_m)
        } else {
            let (s, c) = heading.sin_cos(); // forward is (-sin, -cos)
            (
                x + s * 120.0,
                z + c * 120.0,
                (list.len() as f32 * 25.0).min(orbat.frontage_m),
            )
        };
        let n = list.len().max(1) as f32;
        for ty in &list {
            self.type_by_id(ty)
                .ok_or_else(|| format!("ORBAT '{orbat_id}': unknown unit type '{ty}'"))?;
        }
        let group = self.new_group(team, [x, z]);
        for (k, ty) in list.iter().enumerate() {
            let along = -frontage * 0.5 + frontage * (k as f32 + 0.5) / n;
            let jitter = [self.rng.range(-2.0, 2.0), self.rng.range(-2.0, 2.0)];
            let px = x + right[0] * along + jitter[0];
            let pz = z + right[1] * along + jitter[1];
            ids.push(self.spawn_into(ty, team, px, pz, heading, group)?);
        }
        Ok(ids)
    }

    /// Two opposing lines across X (team 0 west, facing east; team 1 east, facing west), advancing.
    pub fn spawn_lines(
        &mut self,
        type_ids: [&str; 2],
        per_team: usize,
        separation: f32,
        front: f32,
    ) -> Result<(), String> {
        for team in 0..2u8 {
            let x = if team == 0 {
                -separation * 0.5
            } else {
                separation * 0.5
            };
            let group = self.new_group(team, [x, 0.0]);
            let heading = if team == 0 {
                -std::f32::consts::FRAC_PI_2
            } else {
                std::f32::consts::FRAC_PI_2
            };
            for k in 0..per_team {
                let z = -front * 0.5 + front * (k as f32 + 0.5) / per_team as f32;
                let jx = self.rng.range(-15.0, 15.0);
                let jz = self.rng.range(-2.0, 2.0);
                let id = self.spawn_into(
                    type_ids[team as usize],
                    team,
                    x + jx,
                    z + jz,
                    heading,
                    group,
                )?;
                self.units[id as usize].order = Order::Advance;
            }
        }
        Ok(())
    }

    /// Daylight, 0-1 (1 day; about 0.3 a moonlit night).
    pub fn set_light(&mut self, light: f32) {
        self.cfg.light = light.clamp(0.0, 1.0);
    }

    /// Gives a unit an order of its own: it drops its queued tasks and leaves its group's script.
    pub fn order(&mut self, unit: u32, order: Order) {
        if let Some(u) = self.units.get_mut(unit as usize) {
            u.order = order;
            u.roads = false;
            u.cover_goal = None; // an order beats looking for cover
            u.detached = true;
            u.script = Script::default();
            u.plan_goal = None;
        }
    }

    /// Advances the simulation by one tick.
    pub fn step(&mut self) {
        if self.works_dirty {
            self.apply_works();
        }
        self.refresh_nav();
        self.path_budget = (self.path_budget + paths::NODES_PER_TICK).min(paths::NODES_BURST);
        self.grid.rebuild(&self.units);
        self.update_targets();
        self.update_infantry();
        self.update_triggers();
        self.update_scripts();
        self.update_carriers();
        self.update_groups();
        let before: Vec<[f32; 3]> = self.units.iter().map(|u| u.pos).collect();
        self.move_units();
        let dt = self.cfg.tick;
        for (u, b) in self.units.iter_mut().zip(before) {
            u.vel = [
                (u.pos[0] - b[0]) / dt,
                (u.pos[1] - b[1]) / dt,
                (u.pos[2] - b[2]) / dt,
            ];
        }
        self.check_mines();
        self.fire_mounts();
        self.update_projectiles();
        self.time += self.cfg.tick as f64;
        self.stats.ticks += 1;
        let now = self.time;
        self.smokes.retain(|s| (now - s.born) < s.life as f64);
    }

    /// Position of the nearest living enemy, searching outward through the grid.
    fn nearest_enemy(&self, i: usize) -> Option<[f32; 2]> {
        let (me, team) = (self.units[i].pos, self.units[i].team);
        let span = (self.terrain.max_x() - self.terrain.min_x())
            .max(self.terrain.max_z() - self.terrain.min_z());
        let mut r = 250.0f32;
        loop {
            let mut best = (r * r, None);
            self.grid.for_each_near(me[0], me[2], r, |u| {
                let o = &self.units[u as usize];
                if o.team == team || !o.alive {
                    return;
                }
                let d2 = (o.pos[0] - me[0]).powi(2) + (o.pos[2] - me[2]).powi(2);
                if d2 < best.0 {
                    best = (d2, Some([o.pos[0], o.pos[2]]));
                }
            });
            if best.1.is_some() || r > span * 1.5 {
                return best.1;
            }
            r *= 2.0;
        }
    }

    fn eye(&self, i: usize) -> [f32; 3] {
        let u = &self.units[i];
        if let Some(p) = self.standing_to(i) {
            return [u.pos[0], p + FIRE_STEP.eye, u.pos[2]];
        }
        let h = match u.stance {
            Stance::Prone => PRONE.eye,
            Stance::Crouch => CROUCH.eye,
            Stance::Stand => self.types[u.ty].eye_height,
        };
        [u.pos[0], u.pos[1] + h, u.pos[2]]
    }

    /// The point enemies aim at.
    fn centre(&self, i: usize) -> [f32; 3] {
        self.target_sphere(i).0
    }

    /// A soldier's aim point and hit radius: by stance, or his head and shoulders over the parapet
    /// when he stands to in a trench.
    fn target_sphere(&self, i: usize) -> ([f32; 3], f32) {
        let u = &self.units[i];
        if let Some(p) = self.standing_to(i) {
            return ([u.pos[0], p + FIRE_STEP.centre, u.pos[2]], FIRE_STEP.radius);
        }
        let ty = &self.types[u.ty];
        let (h, r) = match u.stance {
            Stance::Prone => (PRONE.centre, PRONE.radius),
            Stance::Crouch => (CROUCH.centre, CROUCH.radius),
            Stance::Stand => (ty.size[1] * 0.55, ty.size[0] * 0.75),
        };
        ([u.pos[0], u.pos[1] + h, u.pos[2]], r)
    }

    /// Detection scans (each unit on its own timer), then each mount picks the nearest enemy it can
    /// hurt among those its unit has spotted and still sees.
    fn update_targets(&mut self) {
        let dt = self.cfg.tick;
        let now = self.time;
        let fresh = self.cfg.sensors.scan_interval as f64 * 1.5;
        for i in 0..self.units.len() {
            if !self.units[i].alive
                || self.broken(self.units[i].group)
                || self.units[i].aboard.is_some()
            {
                continue;
            }
            let ty = self.units[i].ty;
            self.units[i].scan_in -= dt;
            if self.units[i].scan_in <= 0.0 {
                self.units[i].scan_in += self.cfg.sensors.scan_interval;
                // Look as far as the longest weapon, and at least 800 m (to see what's coming).
                let look = self.types[ty]
                    .mounts
                    .iter()
                    .map(|m| self.weapons[m.weapon].range)
                    .fold(800.0f32, f32::max);
                self.scan(i, look);
            }
            let me = self.units[i].pos;
            for m in 0..self.units[i].mounts.len() {
                let mt = self.types[ty].mounts[m].clone();
                let t = self.units[i].mounts[m].target;
                let lost = t != NO_TARGET && !self.units[t as usize].alive;
                let st = &mut self.units[i].mounts[m];
                st.retarget_in -= dt;
                if (st.retarget_in > 0.0 && !lost) || st.stocks.iter().all(|n| *n == 0) {
                    continue;
                }
                st.retarget_in = self.cfg.retarget_interval;
                let range = self.weapons[mt.weapon].range;
                let st = &self.units[i].mounts[m];
                let (can_vehicle, can_soft) = (
                    self.pick_load(&mt, st, true).is_some(),
                    self.pick_load(&mt, st, false).is_some(),
                );
                let mut best = [(f32::MAX, NO_TARGET); TARGET_CANDIDATES];
                for c in &self.units[i].known {
                    let other = &self.units[c.unit as usize];
                    let vehicle = self.types[other.ty].vehicle;
                    if now - c.seen > fresh
                        || !other.alive
                        || other.aboard.is_some()
                        || (vehicle && !can_vehicle)
                        || (!vehicle && !can_soft)
                    {
                        continue;
                    }
                    let d2 = (other.pos[0] - me[0]).powi(2) + (other.pos[2] - me[2]).powi(2);
                    if d2 > range * range || !self.may_engage(i, c.unit as usize, d2.sqrt()) {
                        continue;
                    }
                    // Target value: armour first (for anti-armour weapons), then whoever is shooting
                    // at us, machine guns and anti-tank teams; exposed targets over hidden or pinned ones.
                    let mut f = if vehicle { 0.25 } else { 1.0 };
                    if self.has_fired_on_us(i, c.unit as usize) {
                        f *= 0.5;
                    }
                    if !vehicle {
                        let oty = &self.types[other.ty];
                        let dangerous = oty.class == UnitClass::MachineGunner
                            || oty.mounts.iter().any(|m| {
                                matches!(
                                    self.weapons[m.weapon].class,
                                    WeaponClass::Launcher | WeaponClass::Atgm
                                )
                            });
                        if dangerous {
                            f *= 0.6;
                        }
                        if other.stance == Stance::Prone {
                            f *= 1.5;
                        }
                        if other.suppression >= self.cfg.infantry.pinned {
                            f *= 1.3;
                        }
                    }
                    let d2 = d2 * f;
                    if d2 >= best[TARGET_CANDIDATES - 1].0 {
                        continue;
                    }
                    let mut k = TARGET_CANDIDATES - 1;
                    while k > 0 && best[k - 1].0 > d2 {
                        best[k] = best[k - 1];
                        k -= 1;
                    }
                    best[k] = (d2, c.unit);
                }
                let mut chosen = NO_TARGET;
                for &(_, u) in best.iter().take_while(|(_, u)| *u != NO_TARGET) {
                    self.stats.los_checks += 1;
                    if self.sight(i, u as usize) > 0.0 {
                        chosen = u;
                        break;
                    }
                }
                let lay = self.weapons[mt.weapon].lay;
                let st = &mut self.units[i].mounts[m];
                if chosen != NO_TARGET && chosen != st.target {
                    // Laying on a new target takes a moment.
                    st.cooldown = st.cooldown.max(lay);
                }
                st.target = chosen;
                if chosen == NO_TARGET {
                    st.burst_left = 0;
                }
            }
        }
    }

    fn engaged(&self, i: usize) -> bool {
        self.units[i].mounts.iter().any(|m| m.target != NO_TARGET)
    }

    fn move_units(&mut self) {
        let dt = self.cfg.tick;
        let inf = self.cfg.infantry.clone();
        // A side that has seen an enemy in the last 20 s is alert: its soldiers holding a position
        // lie down instead of standing in the open.
        let now = self.time;
        let alert: [bool; 2] = [0, 1].map(|team| {
            self.spotted[team].iter().enumerate().any(|(k, &seen)| {
                now - seen < 20.0
                    && self.units[k].alive
                    && self.units[k].team.min(1) as usize != team
            })
        });
        for i in 0..self.units.len() {
            if !self.units[i].alive {
                continue;
            }
            if let Some(c) = self.units[i].aboard {
                // Riding: wherever the carrier goes.
                let (p, h) = (self.units[c as usize].pos, self.units[c as usize].heading);
                let u = &mut self.units[i];
                u.pos = p;
                u.heading = h;
                u.moving = false;
                continue;
            }
            let ty = &self.types[self.units[i].ty];
            let soldier = !ty.vehicle;
            if ty.vehicle && self.units[i].vehicle.mobility_kill {
                self.units[i].moving = false;
                continue;
            }
            let engaged = self.engaged(i);
            let state = self
                .groups
                .get(self.units[i].group as usize)
                .map_or(Morale::Steady, |g| g.state);
            let rally = self
                .groups
                .get(self.units[i].group as usize)
                .map(|g| g.rally);
            // In a group's fight (bounding or engaged up close): those not moving cover the others
            // from the ground; those moving rush.
            let fighting_advance = self.units[i].in_plan
                && self.units[i].order == Order::Advance
                && self
                    .groups
                    .get(self.units[i].group as usize)
                    .is_some_and(|g| {
                        matches!(
                            g.advance.tactic,
                            Tactic::Bounding | Tactic::Engaged | Tactic::Assault
                        )
                    });
            let s = self.units[i].suppression;
            // A strict group keeps to its script whatever comes in.
            let strict = self
                .groups
                .get(self.units[i].group as usize)
                .is_some_and(|g| g.strict);
            let suppressed = soldier && !strict && s >= inf.suppressed;
            let pinned = soldier && !strict && s >= inf.pinned;
            if soldier {
                let u = &mut self.units[i];
                if engaged || suppressed {
                    u.down_for = self.cfg.stay_down;
                } else {
                    u.down_for -= dt;
                }
            }
            let u = &self.units[i];
            let mut crouch = false;
            let mut speed = 1.0;
            let (goal, arrive) = if state == Morale::Broken {
                // Run for the rally point, heads down if rounds are still coming in.
                speed = if soldier { inf.run_speed } else { 1.0 };
                crouch = suppressed;
                (rally, 5.0)
            } else if soldier && u.cover_goal.is_some() && !pinned {
                // Heads down under fire or with the enemy about; walking into a trench before then.
                let alerted = alert[u.team.min(1) as usize];
                crouch = engaged || suppressed || alerted;
                speed = if crouch { inf.crouch_speed } else { 1.0 };
                (u.cover_goal, 0.25) // crawl right into the spot: a metre short can be in view
            } else {
                match u.order {
                    Order::Hold => (None, 0.0),
                    Order::Board { carrier } => {
                        // Head for the carrier's back door (getting in happens in update_carriers).
                        let c = &self.units[carrier as usize];
                        crouch = suppressed;
                        if !pinned {
                            speed = inf.run_speed;
                        }
                        if pinned {
                            (None, 0.0)
                        } else {
                            (Some([c.pos[0], c.pos[2]]), 2.0)
                        }
                    }
                    Order::FollowGroup => match u.plan_goal {
                        // Walk with the formation's slot; a tiny arrival radius keeps it walking
                        // instead of stop-start, as the slot moves a few centimetres a tick. Soldiers
                        // well out of place close up at a run.
                        Some(g) if !pinned => {
                            crouch = suppressed;
                            let off = (g[0] - u.pos[0]).powi(2) + (g[1] - u.pos[2]).powi(2);
                            if suppressed {
                                speed = inf.crouch_speed;
                            } else if soldier && off > 10.0 * 10.0 {
                                speed = inf.run_speed;
                            }
                            (Some(g), if ty.vehicle { 0.2 } else { 0.05 })
                        }
                        _ => (None, 0.0),
                    },
                    Order::MoveTo { .. } if pinned => (None, 0.0),
                    Order::MoveTo { x, z } => {
                        crouch = suppressed;
                        if suppressed {
                            speed = inf.crouch_speed;
                        }
                        (Some([x, z]), if ty.vehicle { 6.0 } else { 2.0 })
                    }
                    Order::Advance if u.in_plan && state == Morale::Steady => match u.plan_goal {
                        Some(g) if !pinned => {
                            // With the group: keep moving under fire. In contact, a rush at a run
                            // (heads down if rounds are close); otherwise a walk, crouched if engaged.
                            if fighting_advance && soldier {
                                speed = inf.run_speed;
                                crouch = suppressed;
                            } else {
                                crouch = soldier && (suppressed || engaged);
                                if crouch {
                                    speed = inf.crouch_speed;
                                }
                            }
                            (Some(g), if ty.vehicle { 6.0 } else { 2.0 })
                        }
                        _ => (None, 0.0),
                    },
                    Order::Advance
                        if engaged
                            || suppressed
                            || state == Morale::Shaken
                            || (u.stance == Stance::Prone && u.down_for > 0.0) =>
                    {
                        (None, 0.0)
                    }
                    Order::Advance => {
                        // Close on the nearest enemy until something comes into sight.
                        if u.goal_in <= 0.0 {
                            let g = self.nearest_enemy(i);
                            let u = &mut self.units[i];
                            u.goal = g;
                            u.goal_in = self.cfg.retarget_interval;
                        } else {
                            self.units[i].goal_in -= dt;
                        }
                        let standoff = if ty.vehicle {
                            self.cfg.standoff_vehicle
                        } else {
                            self.cfg.standoff_foot
                        };
                        (self.units[i].goal, standoff)
                    }
                }
            };
            let u = &self.units[i];
            let alerted = alert[self.units[i].team.min(1) as usize];
            let stop = |sim: &mut Sim, arrived: bool| {
                let in_trench = soldier && sim.parapet(i).is_some();
                let u = &mut sim.units[i];
                u.moving = false;
                if arrived {
                    if u.cover_goal.take().is_some() {
                        u.stance = Stance::Prone;
                    } else if matches!(u.order, Order::MoveTo { .. }) && state != Morale::Broken {
                        u.order = Order::Hold;
                    }
                }
                if in_trench {
                    // In a trench: stand to on its fire step, or duck while pinned down.
                    if suppressed {
                        u.stance = Stance::Prone;
                    } else if u.stance == Stance::Prone || engaged || alerted || fighting_advance {
                        u.stance = Stance::Crouch;
                    }
                } else if soldier && fighting_advance {
                    // Covering the group's bound, or fighting it out: from the ground.
                    u.stance = Stance::Prone;
                } else if soldier && (engaged || suppressed || alerted || u.stance != Stance::Stand)
                {
                    // Fighting, under fire, the enemy about, or already down: lie (or stay) down.
                    u.stance = if engaged || suppressed || alerted || u.stance == Stance::Prone {
                        Stance::Prone
                    } else {
                        Stance::Stand
                    };
                }
            };
            let Some(goal) = goal else {
                stop(self, false);
                continue;
            };
            let (gx, gz) = (goal[0] - u.pos[0], goal[1] - u.pos[2]);
            if gx * gx + gz * gz < arrive * arrive {
                stop(self, true);
                continue;
            }
            // Round what's in the way: head for the next point of a path to the goal (along the roads
            // where quicker, on a scripted march).
            let prefer_roads = u.roads && matches!(u.order, Order::MoveTo { .. });
            let Some(target) = self.nav_target(i, goal, prefer_roads) else {
                stop(self, true); // as near as it can get
                continue;
            };
            let ty = &self.types[self.units[i].ty];
            let u = &self.units[i];
            let (dx, dz) = (target[0] - u.pos[0], target[1] - u.pos[2]);
            let dist = (dx * dx + dz * dz).sqrt();
            if dist < 1e-3 {
                stop(self, true);
                continue;
            }
            // Yaw that faces (dx, dz): forward is (-sin θ, -cos θ).
            let want = (-dx).atan2(-dz);
            let diff = wrap_angle(want - u.heading);
            let turn = ty.turn_rate * dt;
            let heading = u.heading + diff.clamp(-turn, turn);
            let facing = if ty.vehicle { diff.abs() < 0.5 } else { true };
            if u.wound == Wound::Light {
                speed *= inf.wounded_speed;
            }
            // The going: faster on roads, slower in woods and wetland. Nothing steps into a building or
            // water, but slides along it (from inside one, placed there, anything goes).
            let here = [u.pos[0], u.pos[2]];
            let going = self
                .nav
                .as_ref()
                .map_or(1.0, |n| n.factor_at(here, ty.profile));
            let pace = if going > 0.0 { going } else { 1.0 };
            let step = (ty.offroad_speed * speed * pace * dt).min(dist);
            let (mut fx, mut fz) = (dx / dist, dz / dist);
            // Slope: slower uphill.
            let ahead = self
                .terrain
                .height_at(u.pos[0] + fx * 2.0, u.pos[2] + fz * 2.0);
            let grade = (ahead - u.pos[1]) / 2.0;
            let slope_factor = (1.0 - grade.max(0.0) * 3.0).clamp(0.25, 1.0);
            let mut mv = if facing { step * slope_factor } else { 0.0 };
            if let Some(nav) = self.nav.as_ref()
                && mv > 0.0
                && going > 0.0
            {
                let blocked = |(a, b): (f32, f32)| {
                    nav.factor_at([here[0] + a * mv, here[1] + b * mv], ty.profile) <= 0.0
                };
                if blocked((fx, fz)) {
                    let slide = [0.5f32, -0.5, 1.0, -1.0, 1.5, -1.5]
                        .iter()
                        .map(|a| (fx * a.cos() - fz * a.sin(), fx * a.sin() + fz * a.cos()))
                        .find(|d| !blocked(*d));
                    match slide {
                        Some(d) => (fx, fz) = d,
                        None => mv = 0.0,
                    }
                }
            }
            let x = (u.pos[0] + fx * mv).clamp(self.terrain.min_x(), self.terrain.max_x());
            let z = (u.pos[2] + fz * mv).clamp(self.terrain.min_z(), self.terrain.max_z());
            let y = self.terrain.height_at(x, z);
            let u = &mut self.units[i];
            u.heading = if ty.vehicle { heading } else { want };
            u.pos = [x, y, z];
            u.moving = mv > 0.0;
            if u.moving && soldier {
                u.stance = if crouch {
                    Stance::Crouch
                } else {
                    Stance::Stand
                };
            }
        }
    }

    fn fire_mounts(&mut self) {
        let dt = self.cfg.tick;
        for i in 0..self.units.len() {
            if !self.units[i].alive
                || self.broken(self.units[i].group)
                || self.units[i].aboard.is_some()
            {
                continue;
            }
            // Pinned soldiers keep their heads down; suppressed ones fire less often.
            let s = self.units[i].suppression;
            let soldier = !self.types[self.units[i].ty].vehicle;
            if soldier && s >= self.cfg.infantry.pinned {
                for st in self.units[i].mounts.iter_mut() {
                    st.cooldown = (st.cooldown - dt).max(0.0);
                }
                continue;
            }
            if !soldier && self.units[i].vehicle.firepower_kill {
                continue;
            }
            let slow = if soldier { 1.0 + s } else { 1.0 };
            let reload_factor = self.units[i].vehicle.reload_factor;
            for m in 0..self.units[i].mounts.len() {
                let mt = self.types[self.units[i].ty].mounts[m].clone();
                let w = self.weapons[mt.weapon].clone();
                let st = &mut self.units[i].mounts[m];
                st.cooldown -= dt;
                let t = st.target;
                if t == NO_TARGET || !self.units[t as usize].alive {
                    continue;
                }
                let st = &self.units[i].mounts[m];
                if st.cooldown > 0.0 || st.in_mag == 0 {
                    continue;
                }
                let vehicle = self.types[self.units[t as usize].ty].vehicle;
                let Some(load) = self.pick_load(&mt, st, vehicle) else {
                    continue;
                };
                let ammo_i = mt.loads[load].0;
                self.fire(i, m, t as usize, &mt, &w, ammo_i);
                // A missile gunner is busy guiding until it arrives.
                let guiding = self.ammo[ammo_i].guided.map_or(0.0, |g| {
                    let (a, b) = (self.units[i].pos, self.units[t as usize].pos);
                    ((a[0] - b[0]).hypot(a[2] - b[2])) / g.speed_mps + 1.0
                });
                let jitter = self.rng.range(0.85, 1.15);
                let st = &mut self.units[i].mounts[m];
                st.in_mag -= 1;
                st.stocks[load] -= 1;
                if st.burst_left == 0 {
                    st.burst_left = w.burst;
                }
                st.burst_left -= 1;
                st.cooldown = if st.burst_left > 0 {
                    w.burst_gap
                } else {
                    (w.burst_interval - (w.burst - 1) as f32 * w.burst_gap).max(w.burst_gap)
                        * jitter
                        * slow
                };
                st.cooldown = st.cooldown.max(guiding);
                let left: u32 = st.stocks.iter().sum();
                if st.in_mag == 0 && left > 0 {
                    st.in_mag = left.min(w.magazine);
                    st.burst_left = 0;
                    st.cooldown += w.reload * reload_factor;
                }
            }
        }
    }

    /// Which of a mount's loads to fire at a vehicle or at a soft target: against vehicles the
    /// dart if there is one, else the deepest penetrator; against people high explosive, else ball.
    /// None if nothing it has can hurt that kind of target.
    fn pick_load(&self, mt: &MountType, st: &MountState, vehicle: bool) -> Option<usize> {
        let mut best: Option<(usize, f32)> = None;
        for (k, &(a, _)) in mt.loads.iter().enumerate() {
            if st.stocks[k] == 0 {
                continue;
            }
            let am = &self.ammo[a];
            let score = if vehicle {
                if am.penetration_mm <= 0.0 {
                    continue;
                }
                am.penetration_mm
                    + if am.kind == AmmoKind::Apfsds {
                        1e4
                    } else {
                        0.0
                    }
            } else {
                match (am.blast, am.kind) {
                    (Some(b), _) => 1000.0 + b.lethal_radius_m,
                    (None, AmmoKind::Ball) => 500.0,
                    _ => continue,
                }
            };
            if best.is_none_or(|(_, s)| score > s) {
                best = Some((k, score));
            }
        }
        best.map(|(k, _)| k)
    }

    /// Aims at the target's centre with drop compensation (drag included) plus random error.
    fn fire(
        &mut self,
        shooter: usize,
        mount: usize,
        target: usize,
        mt: &MountType,
        w: &WeaponType,
        ammo_i: usize,
    ) {
        let ty = &self.types[self.units[shooter].ty];
        let mut to = self.centre(target);
        let eye = self.eye(shooter);
        let a = &self.ammo[ammo_i];
        // Lead a moving target by where it will be when the round arrives: fire control does it
        // fully, a soldier's estimate gets about 70 % of it.
        let range0 = ((to[0] - eye[0]).powi(2) + (to[2] - eye[2]).powi(2)).sqrt();
        let (tof, _, _) = a.aim.at(range0);
        let lead = if ty.vehicle { 1.0 } else { 0.7 } * tof;
        let tv = self.units[target].vel;
        to = [
            to[0] + tv[0] * lead,
            to[1] + tv[1] * lead,
            to[2] + tv[2] * lead,
        ];
        let (dx, dy, dz) = (to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]);
        let range = (dx * dx + dz * dz).sqrt().max(0.1);
        let v = a.muzzle_velocity;
        // Fire control knows the round's drop at this range (from its aim table).
        let (_, drop, _) = a.aim.at(range);
        // Soldiers add their own aiming error, more on the move; vehicle guns are stabilised.
        let err = if ty.vehicle {
            let moving = if self.units[shooter].moving { 1.5 } else { 1.0 };
            w.dispersion.hypot(self.cfg.vehicle_aim_error) * moving
        } else {
            let u = &self.units[shooter];
            let mut e = w.dispersion.hypot(self.cfg.infantry_aim_error);
            if u.moving {
                e *= 2.5;
            }
            if u.wound == Wound::Light {
                e *= 1.5;
            }
            if !ty.sensors.contains(&crate::catalogue::Sensor::Thermal) {
                // Aiming in the dark: about twice the error on a moonlit night.
                e *= 1.0 + (1.0 - self.cfg.light.clamp(0.0, 1.0)) * 1.5;
            }
            e * (1.0 + 2.0 * u.suppression.min(1.0))
        };
        let guided = a.guided;
        let (pitch, yaw) = if guided.is_some() {
            // A missile leaves toward the target and steers itself; no drop or lead to allow for.
            let c = self.centre(target);
            let (gx, gy, gz) = (c[0] - eye[0], c[1] - eye[1], c[2] - eye[2]);
            ((gy + 1.0).atan2(gx.hypot(gz)), gz.atan2(gx))
        } else {
            (
                (dy + drop).atan2(range) + self.rng.normal() * err,
                dz.atan2(dx) + self.rng.normal() * err,
            )
        };
        let v = guided.map_or(v, |g| g.speed_mps);
        let dir = [
            pitch.cos() * yaw.cos(),
            pitch.sin(),
            pitch.cos() * yaw.sin(),
        ];
        // Muzzle a little ahead of the sight (a tank's barrel), so rounds start outside the shooter.
        let reach = if ty.vehicle { ty.size[2] * 0.6 } else { 0.6 };
        let vehicle = ty.vehicle;
        let pos = [
            eye[0] + dir[0] * reach,
            eye[1] + dir[1] * reach,
            eye[2] + dir[2] * reach,
        ];
        let vel = [dir[0] * v, dir[1] * v, dir[2] * v];
        let team = self.units[shooter].team;
        let st = &mut self.units[shooter].mounts[mount];
        st.fired += 1;
        let tracer = if mt.tracer_every > 0 && st.fired.is_multiple_of(mt.tracer_every) {
            mt.tracer_colour
        } else {
            0
        };
        self.spawn_projectile(pos, vel, team, ammo_i as u16, tracer, shooter as u32);
        if let Some(g) = guided {
            let k = self.p_target.len() - 1;
            self.p_target[k] = target as u32;
            // Long enough to fly its weapon's whole range.
            self.p_ttl[k] = w.range / g.speed_mps + 3.0;
        }
        if !vehicle {
            self.units[shooter].heading = (-dx).atan2(-dz); // soldiers face what they shoot at
        }
        self.units[shooter].last_fired = self.time;
        let st = &mut self.units[shooter].mounts[mount];
        st.aim = to;
        st.has_aim = true;
        self.events.push(Event::Shot {
            unit: shooter as u32,
            mount: mount as u8,
            pos,
            dir,
            ammo: ammo_i as u16,
        });
        self.stats.shots += 1;
    }

    pub(crate) fn spawn_projectile(
        &mut self,
        pos: [f32; 3],
        vel: [f32; 3],
        team: u8,
        ammo: u16,
        tracer: u8,
        shooter: u32,
    ) {
        self.p_pos.push(pos);
        self.p_vel.push(vel);
        self.p_origin.push(pos);
        self.p_ttl.push(self.cfg.projectile_ttl);
        self.p_team.push(team);
        self.p_ammo.push(ammo);
        self.p_tracer.push(tracer);
        self.p_shooter.push(shooter);
        self.p_target.push(NO_TARGET);
    }

    /// Guides missile `j` (at `p`, velocity `v`) for this tick: while its gunner is in action, not
    /// pinned and can still see the target, it turns toward the target (a top-attack missile aims
    /// 2 m above it until close) at up to `turn_g`. Otherwise guidance is lost for good.
    fn steer_missile(
        &mut self,
        j: usize,
        p: [f32; 3],
        v: [f32; 3],
        g: crate::catalogue::Guidance,
    ) -> [f32; 3] {
        let t = self.p_target[j];
        if t == NO_TARGET {
            return v;
        }
        let s = self.p_shooter[j] as usize;
        let gunner_ok = self.units[s].alive
            && self.units[s].suppression < self.cfg.infantry.pinned
            && self.units[t as usize].alive
            && self.sight(s, t as usize) > 0.0;
        if !gunner_ok {
            self.p_target[j] = NO_TARGET;
            return v;
        }
        let mut aim = self.centre(t as usize);
        let tp = self.units[t as usize].pos;
        let ahead = (tp[0] - p[0]).hypot(tp[2] - p[2]);
        if g.top_attack {
            let top = tp[1] + self.types[self.units[t as usize].ty].size[1];
            // Over the line of sight, then level across the roof.
            aim[1] = if ahead > 30.0 { top + 2.0 } else { top + 1.5 };
        }
        let want = [aim[0] - p[0], aim[1] - p[1], aim[2] - p[2]];
        let wl = (want[0] * want[0] + want[1] * want[1] + want[2] * want[2])
            .sqrt()
            .max(1e-3);
        let speed = g.speed_mps;
        let cur = [v[0] / speed, v[1] / speed, v[2] / speed];
        let des = [want[0] / wl, want[1] / wl, want[2] / wl];
        let cos = (cur[0] * des[0] + cur[1] * des[1] + cur[2] * des[2]).clamp(-1.0, 1.0);
        let angle = cos.acos();
        let max_turn = g.turn_g * 9.81 / speed * self.cfg.tick;
        let f = if angle <= max_turn {
            1.0
        } else {
            max_turn / angle
        };
        let d = [
            cur[0] + (des[0] - cur[0]) * f,
            cur[1] + (des[1] - cur[1]) * f,
            cur[2] + (des[2] - cur[2]) * f,
        ];
        let dl = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-6);
        [d[0] / dl * speed, d[1] / dl * speed, d[2] / dl * speed]
    }

    /// A top-attack missile at `p` passing over its target: the target and the point on its roof.
    fn over_target(&self, j: usize, p: [f32; 3]) -> Option<(usize, [f32; 3])> {
        let t = self.p_target[j];
        if t == NO_TARGET {
            return None;
        }
        let u = &self.units[t as usize];
        let size = self.types[u.ty].size;
        let top = u.pos[1] + size[1];
        let close = (u.pos[0] - p[0]).hypot(u.pos[2] - p[2]) < size[0].min(size[2]) * 0.5;
        (u.alive && close && p[1] > top && p[1] < top + 6.0)
            .then_some((t as usize, [u.pos[0], top, u.pos[2]]))
    }

    fn update_projectiles(&mut self) {
        let dt = self.cfg.tick;
        let n_sub = self.cfg.projectile_substeps.max(1);
        let h = dt / n_sub as f32;
        let mut j = 0;
        while j < self.p_pos.len() {
            let mut remove = false;
            let mut p = self.p_pos[j];
            let mut v = self.p_vel[j];
            let ammo = self.p_ammo[j] as usize;
            let drag = self.ammo[ammo].drag;
            let guided = self.ammo[ammo].guided;
            if let Some(g) = guided {
                v = self.steer_missile(j, p, v, g);
            }
            let steering = guided.is_some() && self.p_target[j] != NO_TARGET;
            for _ in 0..n_sub {
                let np;
                if steering {
                    np = [p[0] + v[0] * h, p[1] + v[1] * h, p[2] + v[2] * h];
                    // Top attack: fire straight down into the roof when passing over the target.
                    if guided.is_some_and(|g| g.top_attack)
                        && let Some((u, at)) = self.over_target(j, np)
                    {
                        let speed = guided.map_or(200.0, |g| g.speed_mps);
                        self.apply_hit(
                            u,
                            j,
                            at,
                            (armour::FACE_TOP, [0.0, 1.0, 0.0]),
                            [0.0, -speed, 0.0],
                        );
                        remove = true;
                        break;
                    }
                } else {
                    (np, v) = ballistics::step(p, v, &drag, &self.air, h);
                }
                let mut near = std::mem::take(&mut self.near);
                near.clear();
                let calibre = self.ammo[ammo].calibre_mm;
                let hit = self.find_hit(p, np, self.p_team[j], calibre, &mut near);
                // Rounds passing close suppress, up to where the round hits something.
                let stop = hit.map_or(f32::MAX, |h| h.3);
                let shooter = self.p_shooter[j];
                for &(u, amount, t) in &near {
                    if t < stop {
                        let s = &mut self.units[u as usize].suppression;
                        *s = (*s + amount).min(1.5);
                        self.fired_on(u as usize, shooter);
                    }
                }
                self.near = near;
                if let Some((u, at, face, _)) = hit {
                    self.apply_hit(u, j, at, face, v);
                    remove = true;
                    break;
                }
                if !self.terrain.contains(np[0], np[2]) {
                    self.stats.expired += 1;
                    remove = true;
                    break;
                }
                // Buildings stop rounds; below a wood's canopy each metre can end on a trunk.
                let struck = match self.terrain.obstacle_at(np[0], np[2]) {
                    (crate::Obstacle::Building, top) if np[1] < top => true,
                    (crate::Obstacle::Woods, top) if np[1] < top => {
                        let seg = ((np[0] - p[0]).powi(2)
                            + (np[1] - p[1]).powi(2)
                            + (np[2] - p[2]).powi(2))
                        .sqrt();
                        self.rng.next_f32() < seg * TRUNK_PER_M
                    }
                    _ => false,
                };
                if struck {
                    self.stats.obstacle_hits += 1;
                }
                if struck || np[1] < self.terrain.height_at(np[0], np[2]) {
                    self.stats.ground_impacts += (!struck) as u64;
                    self.events.push(Event::Impact {
                        pos: np,
                        kind: ImpactKind::Ground,
                        ammo: ammo as u16,
                    });
                    if self.ammo[ammo].blast.is_some() {
                        self.explode(np, ammo);
                    }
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
                self.p_origin.swap_remove(j);
                self.p_ttl.swap_remove(j);
                self.p_team.swap_remove(j);
                self.p_ammo.swap_remove(j);
                self.p_tracer.swap_remove(j);
                self.p_shooter.swap_remove(j);
                self.p_target.swap_remove(j);
            } else {
                self.p_pos[j] = p;
                self.p_vel[j] = v;
                j += 1;
            }
        }
    }

    /// First enemy hit by the segment a→b: (unit, hit point, face) where face is the armour facing
    /// struck (0 front, 1 side, 2 rear/top) and its world-space normal.
    /// First enemy hit by the segment a→b: (unit, hit point, face, position along the segment).
    /// Soldiers the segment passes close to without hitting go into `near` with the suppression it
    /// causes (see `infantry::near_miss`).
    fn find_hit(
        &self,
        a: [f32; 3],
        b: [f32; 3],
        team: u8,
        calibre_mm: f32,
        near: &mut Vec<(u32, f32, f32)>,
    ) -> Option<(usize, [f32; 3], Face, f32)> {
        let mid = [(a[0] + b[0]) * 0.5, (a[2] + b[2]) * 0.5];
        let half = ((b[0] - a[0]).powi(2) + (b[2] - a[2]).powi(2)).sqrt() * 0.5 + 6.0;
        let mut best: Option<(f32, usize, [f32; 3], Face)> = None;
        self.grid.for_each_near(mid[0], mid[1], half, |u| {
            let u = u as usize;
            let unit = &self.units[u];
            if unit.team == team || !unit.alive {
                return;
            }
            let ty = &self.types[unit.ty];
            let hit = if ty.vehicle {
                let c = [unit.pos[0], unit.pos[1] + ty.size[1] * 0.5, unit.pos[2]];
                let half = [ty.size[0] * 0.5, ty.size[1] * 0.5, ty.size[2] * 0.5];
                segment_obb(a, b, c, half, unit.heading)
            } else {
                let (c, r) = self.target_sphere(u);
                let (t, d2) = closest_approach(a, b, c);
                if d2 <= r * r {
                    Some((t, (1u8, [0.0, 0.0, 0.0])))
                } else {
                    // Count the pass once: where it's closest, strictly inside this segment.
                    let s = near_miss(calibre_mm, d2.sqrt());
                    if s > 0.0 && t > 0.0 && t < 1.0 {
                        near.push((u as u32, s, t));
                    }
                    None
                }
            };
            if let Some((t, face)) = hit
                && best.as_ref().is_none_or(|b| t < b.0)
            {
                let at = [
                    a[0] + (b[0] - a[0]) * t,
                    a[1] + (b[1] - a[1]) * t,
                    a[2] + (b[2] - a[2]) * t,
                ];
                best = Some((t, u, at, face));
            }
        });
        best.map(|(t, u, at, face)| (u, at, face, t))
    }

    fn apply_hit(&mut self, u: usize, projectile: usize, at: [f32; 3], face: Face, vel: [f32; 3]) {
        self.stats.hits += 1;
        self.fired_on(u, self.p_shooter[projectile]);
        let ammo_i = self.p_ammo[projectile] as usize;
        let ammo = self.ammo[ammo_i].clone();
        let ty = &self.types[self.units[u].ty];
        let kind = if ty.vehicle {
            self.hit_vehicle(u, ammo_i, self.p_origin[projectile], at, face, vel)
        } else {
            self.wound(u, ammo.damage);
            ImpactKind::Soft
        };
        self.events.push(Event::Impact {
            pos: at,
            kind,
            ammo: ammo_i as u16,
        });
        if ammo.blast.is_some() {
            self.explode(at, ammo_i);
        }
    }

    /// A vehicle under fire fires a smoke salvo between itself and the shooter (if it has any left
    /// and hasn't just fired one).
    fn screen_with_smoke(&mut self, u: usize, from: [f32; 3]) {
        let unit = &self.units[u];
        if unit.smoke_left == 0 || self.time < unit.smoke_ready {
            return;
        }
        let p = unit.pos;
        let (dx, dz) = (from[0] - p[0], from[2] - p[2]);
        let l = (dx * dx + dz * dz).sqrt().max(1e-3);
        let (fx, fz) = (dx / l, dz / l);
        for k in [-1.0f32, 0.0, 1.0] {
            let (x, z) = (
                p[0] + fx * 35.0 - fz * 18.0 * k,
                p[2] + fz * 35.0 + fx * 18.0 * k,
            );
            let y = self.terrain.height_at(x, z) + 3.0;
            self.add_smoke([x, y, z], 14.0, 75.0);
        }
        let unit = &mut self.units[u];
        unit.smoke_left -= 1;
        unit.smoke_ready = self.time + 20.0;
        self.stats.smoke_salvos += 1;
    }
}

fn wrap_angle(a: f32) -> f32 {
    let t = std::f32::consts::TAU;
    (a + std::f32::consts::PI).rem_euclid(t) - std::f32::consts::PI
}

/// Where segment a→b comes closest to `c`: (parameter t in [0, 1], squared distance).
fn closest_approach(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> (f32, f32) {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let len2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
    let t = if len2 > 0.0 {
        ((ac[0] * ab[0] + ac[1] * ab[1] + ac[2] * ab[2]) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let d = [ac[0] - ab[0] * t, ac[1] - ab[1] * t, ac[2] - ab[2] * t];
    (t, d[0] * d[0] + d[1] * d[1] + d[2] * d[2])
}

/// Where segment a→b enters a box (centre c, half-extents `half` in its own frame, turned by `yaw`
/// about +Y). Returns t in [0, 1] and the face: 0 front (local -Z), 1 side (±X), 2 rear/top/bottom,
/// with the face's outward normal in world space.
pub(crate) fn segment_obb(
    a: [f32; 3],
    b: [f32; 3],
    c: [f32; 3],
    half: [f32; 3],
    yaw: f32,
) -> Option<(f32, Face)> {
    let (s, co) = yaw.sin_cos();
    // World -> local (inverse of rotating by yaw about +Y).
    let to_local = |p: [f32; 3]| {
        let (x, y, z) = (p[0] - c[0], p[1] - c[1], p[2] - c[2]);
        [x * co - z * s, y, x * s + z * co]
    };
    let (la, lb) = (to_local(a), to_local(b));
    let d = [lb[0] - la[0], lb[1] - la[1], lb[2] - la[2]];
    let (mut t_enter, mut t_exit) = (0.0f32, 1.0f32);
    let mut axis = usize::MAX;
    let mut sign = 0.0f32;
    for i in 0..3 {
        if d[i].abs() < 1e-9 {
            if la[i] < -half[i] || la[i] > half[i] {
                return None;
            }
            continue;
        }
        let t1 = (-half[i] - la[i]) / d[i];
        let t2 = (half[i] - la[i]) / d[i];
        let (enter, exit, s) = if t1 < t2 {
            (t1, t2, -1.0)
        } else {
            (t2, t1, 1.0)
        };
        if enter > t_enter {
            t_enter = enter;
            axis = i;
            sign = s;
        }
        t_exit = t_exit.min(exit);
        if t_enter > t_exit {
            return None;
        }
    }
    if axis == usize::MAX {
        // Started inside the box: call it the face the round is heading away from.
        axis = 2;
        sign = if d[2] > 0.0 { -1.0 } else { 1.0 };
    }
    let mut n = [0.0f32; 3];
    n[axis] = sign;
    let face = match (axis, sign < 0.0) {
        (2, true) => armour::FACE_FRONT,
        (2, false) => armour::FACE_REAR,
        (0, _) => armour::FACE_SIDE,
        (1, false) => armour::FACE_TOP,
        _ => 4, // underside
    };
    // Local -> world normal (rotate by yaw).
    let world = [n[0] * co + n[2] * s, n[1], -n[0] * s + n[2] * co];
    Some((t_enter, (face, world)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn real_catalogue() -> Catalogue {
        Catalogue::load_dir(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game/data/catalogue"),
        )
        .unwrap()
    }

    fn flat_sim(cat: Catalogue) -> Sim {
        Sim::new(
            SimConfig::default(),
            Heightfield::flat(1001, 1001, 4.0, 0.0),
            cat,
            1,
        )
    }

    const TEST_TYPES: [&str; 2] = ["test_rifleman_blue", "test_rifleman_red"];

    #[test]
    fn riflemen_pick_the_machine_gun_over_a_nearer_rifleman() {
        let mut s = flat_sim(real_catalogue());
        let blue = s
            .spawn("us_rifleman", 0, 0.0, 0.0, -std::f32::consts::FRAC_PI_2)
            .unwrap() as usize;
        let rifle = s
            .spawn("ru_rifleman", 1, 200.0, 5.0, std::f32::consts::FRAC_PI_2)
            .unwrap();
        let mg = s
            .spawn(
                "ru_machine_gunner",
                1,
                225.0,
                -5.0,
                std::f32::consts::FRAC_PI_2,
            )
            .unwrap();
        s.set_team_roe(
            1,
            RoeSettings {
                fire: Some(Fire::Hold),
                ..Default::default()
            },
        );
        let mut on = [0u32; 2];
        for _ in 0..(20.0 / 0.05) as usize {
            // Both stand (holding soldiers lie down once they've seen an enemy): only value differs.
            for u in [rifle, mg] {
                s.units[u as usize].stance = Stance::Stand;
            }
            s.step();
            match s.units[blue].mounts[0].target {
                t if t == rifle => on[0] += 1,
                t if t == mg => on[1] += 1,
                _ => {}
            }
        }
        assert!(
            on[1] > on[0] * 3,
            "ticks on rifleman, machine gunner: {on:?}"
        );
    }

    #[test]
    fn same_seed_same_battle() {
        let run = || {
            let mut s = Sim::new(
                SimConfig::default(),
                Heightfield::test_hills(2000.0, 4.0),
                Catalogue::builtin_test(),
                99,
            );
            s.spawn_lines(TEST_TYPES, 60, 500.0, 400.0).unwrap();
            for _ in 0..400 {
                s.step();
            }
            let snapshot: Vec<_> = s.units().iter().map(|u| (u.pos, u.alive)).collect();
            (s.stats(), snapshot)
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn projectile_drops_like_gravity_without_drag() {
        let mut s = flat_sim(Catalogue::builtin_test());
        s.ammo[0].drag = DragModel::Constant { k: 0.0 };
        s.cfg.projectile_substeps = 8;
        s.spawn_projectile([-900.0, 100.0, 0.0], [800.0, 0.0, 0.0], 0, 0, 0, u32::MAX);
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
        let mut s = flat_sim(Catalogue::builtin_test());
        s.spawn_projectile([-900.0, 100.0, 0.0], [900.0, 0.0, 0.0], 0, 0, 0, u32::MAX);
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
        let mut s = flat_sim(Catalogue::builtin_test());
        s.spawn_lines(TEST_TYPES, 10, 300.0, 100.0).unwrap();
        for _ in 0..600 {
            s.step(); // 30 s
        }
        let st = s.stats();
        assert!(st.shots > 100, "{st:?}");
        assert!(st.hits >= 5, "{st:?}"); // both sides go prone once the groups are in contact
        assert!(st.kills > 0, "{st:?}");
        assert_eq!(st.kills as usize, 20 - s.alive_count(0) - s.alive_count(1));
        let events = s.take_events();
        assert!(events.iter().any(|e| matches!(e, Event::Shot { .. })));
        assert!(events.iter().any(|e| matches!(e, Event::Killed { .. })));
    }

    #[test]
    fn ridge_blocks_fire() {
        let terrain = Heightfield::from_fn(1001, 1001, 2.0, |x, _| (25.0 - x.abs() * 0.5).max(0.0));
        let mut s = Sim::new(SimConfig::default(), terrain, Catalogue::builtin_test(), 3);
        s.spawn_lines(TEST_TYPES, 10, 400.0, 100.0).unwrap();
        for _ in 0..100 {
            s.step(); // 5 s
        }
        assert_eq!(s.stats().shots, 0);
        assert!(s.stats().los_checks > 0);
    }

    #[test]
    fn move_order_arrives_and_holds() {
        let mut s = flat_sim(real_catalogue());
        let u = s.spawn("us_rifleman", 0, 0.0, 0.0, 0.0).unwrap();
        s.order(u, Order::MoveTo { x: 60.0, z: -80.0 });
        // 100 m at 5 km/h off road takes ~72 s.
        for _ in 0..(90.0 / 0.05) as usize {
            s.step();
        }
        let p = s.units()[u as usize].pos;
        assert!(
            (p[0] - 60.0).abs() < 2.5 && (p[2] + 80.0).abs() < 2.5,
            "at {p:?}"
        );
        assert_eq!(s.units()[u as usize].order, Order::Hold);
    }

    #[test]
    fn perfect_shooters_hit_at_range() {
        // No dispersion and no aiming error: fire control must put rounds on standing targets at
        // every range, on flat ground and up a slope rising 30 m. A hit puts a soldier out of action
        // or down, so there's a row of quiet targets to shoot at.
        for (range, rise) in [(150.0f32, 0.0f32), (450.0, 0.0), (480.0, 30.0)] {
            let terrain = Heightfield::from_fn(1001, 1001, 2.0, move |x, _| {
                ((x + range / 2.0) / range).clamp(0.0, 1.0) * rise
            });
            let cfg = SimConfig {
                infantry_aim_error: 0.0,
                vehicle_aim_error: 0.00035,
                ..SimConfig::default()
            };
            let mut s = Sim::new(cfg, terrain, real_catalogue(), 5);
            for w in &mut s.weapons {
                w.dispersion = 0.0;
            }
            s.spawn(
                "us_rifleman",
                0,
                -range / 2.0,
                0.0,
                -std::f32::consts::FRAC_PI_2,
            )
            .unwrap();
            for k in 0..8 {
                let t = s
                    .spawn(
                        "ru_rifleman",
                        1,
                        range / 2.0,
                        k as f32 * 4.0,
                        std::f32::consts::FRAC_PI_2,
                    )
                    .unwrap();
                s.units[t as usize].mounts.clear();
            }
            for _ in 0..400 {
                s.step();
            }
            let st = s.stats();
            assert!(st.shots >= 5, "{range} m: {st:?}");
            assert!(
                st.hits * 10 >= st.shots * 9,
                "{range} m, rise {rise} m: {} of {} shots hit",
                st.hits,
                st.shots
            );
        }
    }

    #[test]
    fn tracers_follow_the_belt_mix() {
        let mut s = flat_sim(real_catalogue());
        s.spawn(
            "us_machine_gunner",
            0,
            -150.0,
            0.0,
            -std::f32::consts::FRAC_PI_2,
        )
        .unwrap();
        let target = s
            .spawn("ru_rifleman", 1, 150.0, 0.0, std::f32::consts::FRAC_PI_2)
            .unwrap();
        s.units[target as usize].mounts.clear(); // only the machine gun\'s rounds in the air
        let (mut rounds, mut tracers) = (0, 0);
        for _ in 0..200 {
            s.step();
            rounds += s.projectile_tracers().len();
            tracers += s.projectile_tracers().iter().filter(|t| **t > 0).count();
        }
        assert!(rounds > 0);
        let share = tracers as f32 / rounds as f32;
        assert!((0.12..0.3).contains(&share), "tracer share {share}");
    }

    #[test]
    fn platoons_trade_fire() {
        use std::f32::consts::FRAC_PI_2;
        let mut s = flat_sim(real_catalogue());
        s.spawn_orbat("us_rifle_platoon", 0, -225.0, 0.0, -FRAC_PI_2)
            .unwrap();
        s.spawn_orbat("ru_motor_rifle_platoon", 1, 225.0, 0.0, FRAC_PI_2)
            .unwrap();
        let (blue0, red0) = (s.alive_count(0), s.alive_count(1));
        for _ in 0..(120.0 / 0.05) as usize {
            s.step();
        }
        let (blue, red) = (blue0 - s.alive_count(0), red0 - s.alive_count(1));
        let st = s.stats();
        // A firefight at 450 m takes minutes, not seconds; both sides lose men, and the bigger
        // platoon wins. Engaged soldiers lie down.
        assert!(blue > 0 && red > 0, "losses blue {blue} red {red}: {st:?}");
        assert!(red > blue, "losses blue {blue} red {red}: {st:?}");
        assert!(
            s.alive_count(1) > 0,
            "red wiped out within 2 minutes: {st:?}"
        );
        assert!(
            s.units()
                .iter()
                .any(|u| u.alive && u.stance == Stance::Prone)
        );
    }

    #[test]
    fn small_arms_leave_tanks_alone() {
        let mut s = flat_sim(real_catalogue());
        let tank = s.spawn("t_90m", 1, 200.0, 0.0, 0.0).unwrap();
        for k in 0..10 {
            s.spawn("us_rifleman", 0, -100.0, k as f32 * 5.0, 0.0)
                .unwrap();
        }
        for _ in 0..1200 {
            s.step();
        }
        // Riflemen don't waste rounds on armour; the tank's coax does the shooting.
        assert_eq!(
            s.units()[tank as usize].hp,
            s.types()[s.units()[tank as usize].ty].hp
        );
        assert!(
            s.stats().kills > 0,
            "the tank's coax should hit someone: {:?}",
            s.stats()
        );
    }

    #[test]
    fn tank_duel_at_2km_is_decided_by_the_first_hit() {
        // Both darts beat the other's hull front at 2 km (armour zones are tested in armour.rs):
        // within a minute one tank is out, and only one.
        let mut s = flat_sim(real_catalogue());
        let abrams = s
            .spawn("m1a2_sepv3", 0, -1000.0, 0.0, -std::f32::consts::FRAC_PI_2)
            .unwrap();
        let t90 = s
            .spawn("t_90m", 1, 1000.0, 0.0, std::f32::consts::FRAC_PI_2)
            .unwrap();
        for _ in 0..(60.0 / 0.05) as usize {
            s.step();
        }
        let st = s.stats();
        let out = [abrams, t90]
            .iter()
            .filter(|u| !s.units()[**u as usize].alive)
            .count();
        assert!(out >= 1, "nobody knocked out in a minute: {st:?}");
        assert!(st.hits >= 1 && st.penetrations >= 1, "{st:?}");
    }

    #[test]
    fn obb_faces() {
        let c = [0.0, 1.0, 0.0];
        let half = [1.5, 1.0, 3.5];
        // Facing north (yaw 0 => forward -Z): a round from the north hits the front.
        let (_, (face, n)) =
            segment_obb([0.0, 1.0, -50.0], [0.0, 1.0, 50.0], c, half, 0.0).unwrap();
        assert_eq!(face, 0);
        assert!((n[2] + 1.0).abs() < 1e-5, "{n:?}");
        // From the east: side.
        assert_eq!(
            segment_obb([50.0, 1.0, 0.0], [-50.0, 1.0, 0.0], c, half, 0.0)
                .unwrap()
                .1
                .0,
            1
        );
        // From the south: rear.
        assert_eq!(
            segment_obb([0.0, 1.0, 50.0], [0.0, 1.0, -50.0], c, half, 0.0)
                .unwrap()
                .1
                .0,
            2
        );
        // Turned to face east (yaw -90°): a round from the east now hits the front.
        let (_, (face, _)) = segment_obb(
            [50.0, 1.0, 0.0],
            [-50.0, 1.0, 0.0],
            c,
            half,
            -std::f32::consts::FRAC_PI_2,
        )
        .unwrap();
        assert_eq!(face, 0);
        // Misses pass by.
        assert!(segment_obb([0.0, 10.0, -50.0], [0.0, 10.0, 50.0], c, half, 0.0).is_none());
    }

    #[test]
    fn orbat_spawns_its_units() {
        let mut s = flat_sim(real_catalogue());
        let ids = s.spawn_orbat("us_rifle_platoon", 0, 0.0, 0.0, 0.0).unwrap();
        assert_eq!(ids.len(), 36);
        assert!(s.spawn_orbat("nope", 0, 0.0, 0.0, 0.0).is_err());
    }
}
