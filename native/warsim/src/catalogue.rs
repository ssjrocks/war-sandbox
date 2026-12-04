// SPDX-License-Identifier: AGPL-3.0-or-later
//! The catalogue: ammunition, weapons, units, factions and ORBAT templates as data.
//!
//! One JSON file per entry under `game/data/catalogue/<kind>/<id>.json`. These types are the single
//! source of truth: serde checks the files (unknown fields are errors) and `json_schemas()` produces
//! the JSON Schemas in `game/data/schemas/` for editors and contributors.

use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Kinds of catalogue entry, in load order (later kinds refer to earlier ones).
pub const KINDS: [&str; 5] = ["ammo", "weapons", "factions", "units", "orbats"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AmmoKind {
    /// Small-arms ball / full metal jacket.
    Ball,
    /// Armour-piercing fin-stabilised discarding sabot (kinetic energy penetrator).
    Apfsds,
    /// High-explosive anti-tank (shaped charge).
    Heat,
    /// High-explosive fragmentation.
    HeFrag,
}

/// A round of ammunition.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ammo {
    pub id: String,
    pub name: String,
    pub kind: AmmoKind,
    pub calibre_mm: f32,
    pub muzzle_velocity_mps: f32,
    /// How the round slows down in flight.
    pub drag: Drag,
    /// Damage to an unarmoured target, or to a vehicle when it penetrates (vehicle hit points).
    pub damage: f32,
    /// Penetration in mm RHA: for APFSDS and HE against the armour's `ke`, for HEAT against `ce`
    /// (APFSDS at the muzzle; HEAT doesn't fall off with range). 0 = can't hurt armour.
    #[serde(default)]
    pub penetration_mm: f32,
    /// Fraction of penetration lost per km of flight (kinetic penetrators).
    #[serde(default)]
    pub penetration_loss_per_km: f32,
    /// Blast and fragments where it bursts (high-explosive and multi-purpose rounds).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blast: Option<Blast>,
    /// A guided missile: flies at `speed_mps` and steers onto its target while the gunner can see it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guided: Option<Guidance>,
    /// Public references for the numbers.
    pub sources: Vec<String>,
}

/// Drag in flight: a standard drag function with the round's published ballistic coefficient
/// (`bc` in lb/in², as makers and testers publish it), or a plain constant for rounds that have
/// none (APFSDS darts).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "model", rename_all = "snake_case", deny_unknown_fields)]
pub enum Drag {
    /// G1 standard projectile (flat base).
    G1 { bc: f32 },
    /// G7 standard projectile (long boat-tail): the better fit for modern rifle bullets.
    G7 { bc: f32 },
    /// Deceleration k·v², k per metre (5.56 mm ball ≈ 0.0015, APFSDS ≈ 0.00004).
    Constant { k: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WeaponClass {
    Rifle,
    MachineGun,
    TankGun,
    /// Shoulder-fired anti-tank rocket or recoilless launcher.
    Launcher,
    /// A vehicle's 20-40 mm cannon (bursts of darts or high explosive).
    Autocannon,
    /// Anti-tank guided missile launcher (vehicle or crew-served).
    Atgm,
}

/// How a guided missile flies (command-guided: the gunner keeps the target in his sight).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Guidance {
    /// Average flight speed, m/s.
    pub speed_mps: f32,
    /// How hard it can turn, in g.
    pub turn_g: f32,
    /// Flies just above the line of sight and fires down into the roof as it passes over (TOW-2B).
    #[serde(default)]
    pub top_attack: bool,
}

/// A weapon. Fire is modelled as bursts: `burst` rounds at `cyclic_rpm`, averaging `rof_rpm`.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Weapon {
    pub id: String,
    pub name: String,
    pub class: WeaponClass,
    /// Ammunition this weapon can fire (ids).
    pub ammo: Vec<String>,
    /// Sustained, aimed rate of fire in rounds per minute.
    pub rof_rpm: f32,
    /// Rounds per burst (1 for aimed single shots).
    pub burst: u32,
    /// Rate of fire within a burst, rounds per minute.
    pub cyclic_rpm: f32,
    /// Rounds per magazine, belt or ready rack.
    pub magazine: u32,
    pub reload_s: f32,
    /// One-sigma aiming error in milliradians.
    pub dispersion_mrad: f32,
    /// Range the weapon is used at, metres.
    pub max_range_m: f32,
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Faction {
    pub id: String,
    pub name: String,
    /// Display colour (linear RGB 0..1) for stand-ins and markers.
    pub colour: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UnitClass {
    Rifleman,
    MachineGunner,
    Mbt,
    /// Infantry fighting vehicle: carries a squad and fights alongside it (autocannon, missiles).
    Ifv,
    /// Armoured personnel carrier: carries a squad, lighter armed and armoured.
    Apc,
}

impl UnitClass {
    pub fn is_vehicle(self) -> bool {
        matches!(self, UnitClass::Mbt | UnitClass::Ifv | UnitClass::Apc)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MobilityKind {
    Foot,
    Tracked,
    Wheeled,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Mobility {
    pub kind: MobilityKind,
    pub road_kmh: f32,
    pub offroad_kmh: f32,
}

/// Protection of one armour zone in mm of rolled homogeneous armour (RHA) equivalent: against
/// kinetic penetrators (`ke`: APFSDS darts, high-explosive shells) and chemical-energy warheads
/// (`ce`: HEAT shells and rockets), which composite and reactive armour stop differently.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Protection {
    pub ke: f32,
    pub ce: f32,
}

/// Armour by zone. The turret is everything above `hull_height_m` (metres above the ground).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Armour {
    pub hull_height_m: f32,
    pub hull_front: Protection,
    pub hull_side: Protection,
    pub hull_rear: Protection,
    pub turret_front: Protection,
    pub turret_side: Protection,
    pub turret_rear: Protection,
    /// Top of hull and turret.
    pub roof: Protection,
}

/// What a high-explosive round does around its burst: inside `lethal_radius_m` most exposed
/// soldiers are hit; fragments still reach out to `fragment_radius_m`, ever more thinly.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Blast {
    pub lethal_radius_m: f32,
    pub fragment_radius_m: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MountKind {
    /// The soldier's own weapon.
    Personal,
    /// A vehicle's main gun.
    Main,
    /// A machine gun aligned with the main gun.
    Coax,
    /// A soldier's second weapon (an anti-tank launcher).
    Secondary,
    /// A vehicle's missile launcher.
    Missile,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Mount {
    pub kind: MountKind,
    pub weapon: String,
    /// Rounds carried, by ammo id.
    pub ammo_load: BTreeMap<String, u32>,
    /// Tracer mix: 0 = none, 1 = every round (e.g. APFSDS-T), 5 = one in five (a machine-gun belt).
    #[serde(default)]
    pub tracer_every: u32,
    /// Colour the tracers burn (NATO small-arms tracers are red, Russian ones green).
    #[serde(default)]
    pub tracer_colour: TracerColour,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TracerColour {
    #[default]
    Red,
    Green,
    White,
}

/// A unit type: a soldier with a role, or a vehicle.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Unit {
    pub id: String,
    pub name: String,
    pub faction: String,
    pub class: UnitClass,
    pub mobility: Mobility,
    /// Hit points: soldiers 100; vehicles take penetrating hits' damage from this.
    pub hp: f32,
    #[serde(default)]
    pub armour: Option<Armour>,
    pub crew: u32,
    /// Seats for soldiers carried (troop carriers).
    #[serde(default)]
    pub passengers: u32,
    /// Width, height, length in metres (the hit volume).
    pub size_m: [f32; 3],
    /// Model id under game/assets/models/ (stand-ins until real models exist).
    pub model: String,
    pub mounts: Vec<Mount>,
    /// What the unit sees with (default: eyes only).
    #[serde(default = "eyes_only")]
    pub sensors: Vec<Sensor>,
    /// Salvos of smoke grenades a vehicle can fire to screen itself (0 = none).
    #[serde(default)]
    pub smoke_salvos: u32,
    /// Where a vehicle keeps its main-gun ammunition (what happens when it's hit).
    #[serde(default)]
    pub ammo_stowage: Stowage,
    /// First and last year in service (null = still in service).
    pub in_service: [Option<i32>; 2],
    pub sources: Vec<String>,
}

/// A way of seeing. Magnified optics reach further; thermal works at night and partly through smoke.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Sensor {
    Eyes,
    /// Magnified day sight (rifle scope, gunner's sight, binoculars).
    Optics,
    Thermal,
}

/// Main-gun ammunition stowage: a turret bustle behind blast doors with blow-out panels (the crew
/// survives a detonation), an autoloader carousel under the turret, or racks in the hull.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Stowage {
    Bustle,
    Carousel,
    #[default]
    Hull,
}

fn eyes_only() -> Vec<Sensor> {
    vec![Sensor::Eyes]
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OrbatEntry {
    pub unit: String,
    pub count: u32,
}

/// Smaller formations inside a bigger one (a company's platoons), each its own group.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OrbatSub {
    pub orbat: String,
    pub count: u32,
}

/// A formation template, e.g. a rifle platoon, or a company made of platoons.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Orbat {
    pub id: String,
    pub name: String,
    pub faction: String,
    /// Units of the formation itself (a platoon's soldiers, a company's headquarters).
    #[serde(default)]
    pub units: Vec<OrbatEntry>,
    /// Sub-formations, placed side by side across the frontage, each a group of its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subunits: Vec<OrbatSub>,
    /// Frontage of the formation's line, metres.
    pub frontage_m: f32,
    #[serde(default)]
    pub notes: String,
}

impl Catalogue {
    /// How deep an ORBAT's subunits nest (stops counting past 5, so a loop ends).
    fn orbat_depth(&self, id: &str, depth: u32) -> u32 {
        if depth > 5 {
            return depth;
        }
        self.orbats.get(id).map_or(depth, |o| {
            o.subunits
                .iter()
                .map(|s| self.orbat_depth(&s.orbat, depth + 1))
                .max()
                .unwrap_or(depth)
        })
    }

    /// Every unit in an ORBAT, subunits included.
    pub fn orbat_size(&self, id: &str) -> u32 {
        self.orbats.get(id).map_or(0, |o| {
            o.units.iter().map(|e| e.count).sum::<u32>()
                + o.subunits
                    .iter()
                    .map(|s| s.count * self.orbat_size(&s.orbat))
                    .sum::<u32>()
        })
    }
}

#[derive(Clone, Debug, Default)]
pub struct Catalogue {
    pub ammo: BTreeMap<String, Ammo>,
    pub weapons: BTreeMap<String, Weapon>,
    pub factions: BTreeMap<String, Faction>,
    pub units: BTreeMap<String, Unit>,
    pub orbats: BTreeMap<String, Orbat>,
}

/// One catalogue file: its kind (see [`KINDS`]), file name and JSON text.
pub struct Source<'a> {
    pub kind: &'a str,
    pub file_name: &'a str,
    pub text: &'a str,
}

impl Catalogue {
    /// Parses and cross-checks a set of files. Returns every problem found, not just the first.
    pub fn from_sources(sources: &[Source]) -> Result<Catalogue, Vec<String>> {
        let mut cat = Catalogue::default();
        let mut errors = Vec::new();
        for s in sources {
            let stem = s.file_name.trim_end_matches(".json");
            let res = match s.kind {
                "ammo" => parse_into(&mut cat.ammo, s, stem, |e: &Ammo| &e.id),
                "weapons" => parse_into(&mut cat.weapons, s, stem, |e: &Weapon| &e.id),
                "factions" => parse_into(&mut cat.factions, s, stem, |e: &Faction| &e.id),
                "units" => parse_into(&mut cat.units, s, stem, |e: &Unit| &e.id),
                "orbats" => parse_into(&mut cat.orbats, s, stem, |e: &Orbat| &e.id),
                k => Err(format!("{}: unknown catalogue kind '{k}'", s.file_name)),
            };
            if let Err(e) = res {
                errors.push(e);
            }
        }
        cat.check(&mut errors);
        if errors.is_empty() {
            Ok(cat)
        } else {
            Err(errors)
        }
    }

    /// Loads `<dir>/<kind>/*.json` for every kind.
    pub fn load_dir(dir: &Path) -> Result<Catalogue, Vec<String>> {
        let mut files = Vec::new();
        for kind in KINDS {
            let Ok(rd) = std::fs::read_dir(dir.join(kind)) else {
                continue;
            };
            let mut paths: Vec<_> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
            paths.sort();
            for p in paths
                .into_iter()
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
            {
                match std::fs::read_to_string(&p) {
                    Ok(text) => files.push((
                        kind,
                        p.file_name().unwrap().to_string_lossy().to_string(),
                        text,
                    )),
                    Err(e) => return Err(vec![format!("{}: {e}", p.display())]),
                }
            }
        }
        let sources: Vec<Source> = files
            .iter()
            .map(|(k, n, t)| Source {
                kind: k,
                file_name: n,
                text: t,
            })
            .collect();
        Catalogue::from_sources(&sources)
    }

    fn check(&self, errors: &mut Vec<String>) {
        let mut bad = |cond: bool, msg: String| {
            if cond {
                errors.push(msg);
            }
        };
        for a in self.ammo.values() {
            bad(
                a.muzzle_velocity_mps <= 0.0,
                format!("ammo {}: muzzle velocity must be > 0", a.id),
            );
            let drag_ok = match a.drag {
                Drag::G1 { bc } | Drag::G7 { bc } => (0.05..1.5).contains(&bc),
                Drag::Constant { k } => (0.0..0.01).contains(&k),
            };
            bad(!drag_ok, format!("ammo {}: drag out of range", a.id));
            bad(
                a.damage <= 0.0,
                format!("ammo {}: damage must be > 0", a.id),
            );
            bad(
                a.sources.is_empty(),
                format!("ammo {}: list at least one source", a.id),
            );
        }
        for w in self.weapons.values() {
            for id in &w.ammo {
                bad(
                    !self.ammo.contains_key(id),
                    format!("weapon {}: unknown ammo '{id}'", w.id),
                );
            }
            bad(
                w.rof_rpm <= 0.0 || w.cyclic_rpm < w.rof_rpm,
                format!("weapon {}: need 0 < rof_rpm <= cyclic_rpm", w.id),
            );
            bad(
                w.burst == 0 || w.magazine == 0,
                format!("weapon {}: burst and magazine must be >= 1", w.id),
            );
            bad(
                w.max_range_m <= 0.0,
                format!("weapon {}: max_range_m must be > 0", w.id),
            );
            bad(
                w.sources.is_empty(),
                format!("weapon {}: list at least one source", w.id),
            );
        }
        for u in self.units.values() {
            bad(
                !self.factions.contains_key(&u.faction),
                format!("unit {}: unknown faction '{}'", u.id, u.faction),
            );
            bad(u.hp <= 0.0, format!("unit {}: hp must be > 0", u.id));
            bad(
                u.size_m.iter().any(|v| *v <= 0.0),
                format!("unit {}: size_m must be positive", u.id),
            );
            bad(
                u.class.is_vehicle() && u.armour.is_none(),
                format!("unit {}: vehicles need armour", u.id),
            );
            bad(
                u.mounts.is_empty(),
                format!("unit {}: needs at least one mount", u.id),
            );
            bad(
                u.sources.is_empty(),
                format!("unit {}: list at least one source", u.id),
            );
            for m in &u.mounts {
                match self.weapons.get(&m.weapon) {
                    None => bad(
                        true,
                        format!("unit {}: unknown weapon '{}'", u.id, m.weapon),
                    ),
                    Some(w) => {
                        for a in m.ammo_load.keys() {
                            bad(
                                !w.ammo.contains(a),
                                format!("unit {}: weapon {} can't fire '{a}'", u.id, w.id),
                            );
                        }
                    }
                }
            }
        }
        for o in self.orbats.values() {
            bad(
                !self.factions.contains_key(&o.faction),
                format!("orbat {}: unknown faction '{}'", o.id, o.faction),
            );
            bad(
                o.units.is_empty() && o.subunits.is_empty(),
                format!("orbat {}: no units or subunits", o.id),
            );
            for s in &o.subunits {
                match self.orbats.get(&s.orbat) {
                    None => bad(
                        true,
                        format!("orbat {}: unknown subunit '{}'", o.id, s.orbat),
                    ),
                    Some(sub) => bad(
                        sub.faction != o.faction,
                        format!("orbat {}: {} is not {}", o.id, sub.id, o.faction),
                    ),
                }
            }
            bad(
                self.orbat_depth(&o.id, 0) > 4,
                format!("orbat {}: subunits nest too deep (or loop)", o.id),
            );
            for e in &o.units {
                match self.units.get(&e.unit) {
                    None => bad(true, format!("orbat {}: unknown unit '{}'", o.id, e.unit)),
                    Some(u) => bad(
                        u.faction != o.faction,
                        format!("orbat {}: {} is not {}", o.id, u.id, o.faction),
                    ),
                }
            }
        }
    }

    /// A minimal catalogue (one rifleman per side) for tests and the benchmark.
    pub fn builtin_test() -> Catalogue {
        let ammo = r#"{"id":"test_ball","name":"Test ball","kind":"ball","calibre_mm":5.56,
            "muzzle_velocity_mps":900,"drag":{"model":"constant","k":0.0015},"damage":35,"sources":["test"]}"#;
        let rifle = r#"{"id":"test_rifle","name":"Test rifle","class":"rifle","ammo":["test_ball"],
            "rof_rpm":150,"burst":1,"cyclic_rpm":600,"magazine":30,"reload_s":3,"dispersion_mrad":2.5,
            "max_range_m":800,"sources":["test"]}"#;
        let blue = r#"{"id":"blue","name":"Blue","colour":[0.25,0.45,0.95]}"#;
        let red = r#"{"id":"red","name":"Red","colour":[0.9,0.25,0.2]}"#;
        let unit = |id: &str, faction: &str| {
            format!(
                r#"{{"id":"{id}","name":"Test rifleman","faction":"{faction}","class":"rifleman",
                "mobility":{{"kind":"foot","road_kmh":5.4,"offroad_kmh":5.4}},"hp":100,"crew":1,
                "size_m":[0.6,1.8,0.4],"model":"soldier","in_service":[null,null],"sources":["test"],
                "mounts":[{{"kind":"personal","weapon":"test_rifle","ammo_load":{{"test_ball":100000}}}}]}}"#
            )
        };
        let (ub, ur) = (
            unit("test_rifleman_blue", "blue"),
            unit("test_rifleman_red", "red"),
        );
        let sources = [
            Source {
                kind: "ammo",
                file_name: "test_ball.json",
                text: ammo,
            },
            Source {
                kind: "weapons",
                file_name: "test_rifle.json",
                text: rifle,
            },
            Source {
                kind: "factions",
                file_name: "blue.json",
                text: blue,
            },
            Source {
                kind: "factions",
                file_name: "red.json",
                text: red,
            },
            Source {
                kind: "units",
                file_name: "test_rifleman_blue.json",
                text: &ub,
            },
            Source {
                kind: "units",
                file_name: "test_rifleman_red.json",
                text: &ur,
            },
        ];
        Catalogue::from_sources(&sources).expect("built-in test catalogue is valid")
    }
}

fn parse_into<T: for<'de> Deserialize<'de>>(
    map: &mut BTreeMap<String, T>,
    s: &Source,
    stem: &str,
    id_of: impl Fn(&T) -> &String,
) -> Result<(), String> {
    let entry: T =
        serde_json::from_str(s.text).map_err(|e| format!("{}/{}: {e}", s.kind, s.file_name))?;
    let id = id_of(&entry).clone();
    if id != stem {
        return Err(format!(
            "{}/{}: id '{id}' must match the file name",
            s.kind, s.file_name
        ));
    }
    if map.insert(id.clone(), entry).is_some() {
        return Err(format!("{}/{}: duplicate id '{id}'", s.kind, s.file_name));
    }
    Ok(())
}

/// JSON Schemas for every kind, as (file name, pretty JSON).
pub fn json_schemas() -> Vec<(&'static str, String)> {
    let pretty = |v: schemars::Schema| serde_json::to_string_pretty(&v).unwrap() + "\n";
    vec![
        ("ammo.schema.json", pretty(schema_for!(Ammo))),
        ("weapon.schema.json", pretty(schema_for!(Weapon))),
        ("faction.schema.json", pretty(schema_for!(Faction))),
        ("unit.schema.json", pretty(schema_for!(Unit))),
        ("orbat.schema.json", pretty(schema_for!(Orbat))),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_data() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game/data")
    }

    /// Every file in the real catalogue parses and cross-checks.
    #[test]
    fn real_catalogue_loads() {
        let cat = Catalogue::load_dir(&repo_data().join("catalogue"))
            .unwrap_or_else(|e| panic!("{e:#?}"));
        assert!(cat.units.len() >= 6, "expected the Phase 1 units");
        assert!(cat.orbats.len() >= 2);
    }

    /// game/data/schemas matches these types. Run with UPDATE_SCHEMAS=1 to rewrite them.
    #[test]
    fn schemas_up_to_date() {
        let dir = repo_data().join("schemas");
        for (name, text) in json_schemas() {
            let path = dir.join(name);
            if std::env::var_os("UPDATE_SCHEMAS").is_some() {
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(&path, &text).unwrap();
            }
            let on_disk = std::fs::read_to_string(&path).unwrap_or_default();
            assert_eq!(
                on_disk, text,
                "{name} is stale: run `UPDATE_SCHEMAS=1 cargo test -p warsim`"
            );
        }
    }

    #[test]
    fn errors_are_reported() {
        let bad_unit = r#"{"id":"x","name":"X","faction":"nobody","class":"rifleman",
            "mobility":{"kind":"foot","road_kmh":5,"offroad_kmh":5},"hp":100,"crew":1,"size_m":[1,1,1],
            "model":"m","in_service":[null,null],"sources":["s"],
            "mounts":[{"kind":"personal","weapon":"nope","ammo_load":{}}]}"#;
        let wrong_name = r#"{"id":"y","name":"Y","colour":[1,1,1]}"#;
        let unknown_field = r#"{"id":"z","name":"Z","colour":[1,1,1],"flavour":"x"}"#;
        let errs = Catalogue::from_sources(&[
            Source {
                kind: "units",
                file_name: "x.json",
                text: bad_unit,
            },
            Source {
                kind: "factions",
                file_name: "not_y.json",
                text: wrong_name,
            },
            Source {
                kind: "factions",
                file_name: "z.json",
                text: unknown_field,
            },
        ])
        .unwrap_err();
        let all = errs.join("\n");
        assert!(all.contains("unknown faction 'nobody'"), "{all}");
        assert!(all.contains("unknown weapon 'nope'"), "{all}");
        assert!(all.contains("must match the file name"), "{all}");
        assert!(all.contains("unknown field"), "{all}");
    }

    #[test]
    fn builtin_test_catalogue_is_valid() {
        let c = Catalogue::builtin_test();
        assert_eq!(c.units.len(), 2);
    }
}
