# War Sandbox: Build Plan

A sandbox where you spawn real-world soldiers, vehicles, aircraft and ships on real-world maps and let
battles play out: scripted unit by unit, run automatically by teams with rules of engagement, or a mix of
both. You set it up, watch from any camera, tweak and run it again.

Working name: **war-sandbox**. Written 2026-12-02.

---

## 1. Decisions

| Topic | Decision |
|---|---|
| Engine | **Godot 4** (latest 4.7.x stable at start; 4.7.2 today). MIT licence. |
| Code languages | Rust (sim core + GDExtension via godot-rust) for anything heavy; GDScript for UI, tools and glue. Chosen over C++ on 2026-12-02 for memory safety. |
| Licence | Code **AGPL-3.0-or-later** (`SPDX-License-Identifier: AGPL-3.0-or-later` in every source file) |
| Art licence | **Open art only**: CC0, CC-BY, CC-BY-SA, public domain or our own work, all in the public repo. No NC/ND, no store licences, no Mixamo, no "Sketchfab Standard". |
| Money | **$0**: free software, free and open assets, no paid services. |
| Platforms | Linux x86_64 and Windows x86_64 releases, built by GitHub Actions |
| Repo | **Public** GitHub repo under `ssjrocks` from day one |
| Player role | Commander and spectator first. Taking direct control of a unit comes as a later phase (Phase 9); units are built so that can be added. |
| Add-ons | Update check from GitHub Releases; error reports to the VPS via `~/dev/app-reports` (C++), with a "Report a problem" button. The README says what each one sends. |
| First content | **Fictional NATO vs Russia** on a real-world map (proposed: the Suwałki Gap, on the Poland–Lithuania border) |

Defaults I picked (say if any are wrong):
- Era: modern (about 1980 to today). The data has `in_service` years, so Cold War or WW2 packs can come later.
- Scale: hundreds of fully simulated units first, thousands later via level of detail (Phase 8).
- No multiplayer in this plan. If it's ever added, AGPL's network clause applies to any server we run.
- Error reports: a notice on first start says what is sent, with a setting to turn reports off.

---

## 2. Reality check

1. **Visuals.** Godot 4.7's Forward+ renderer can look very good. It has real-time GI, SSR/SSIL,
   volumetric fog, decals, GPU particles, TAA/FSR, and HDR output on Wayland (new in 4.7). It is still not
   Unreal 5 with Nanite and Lumen. Much of the "wow" will come from lighting, effects, smoke, cameras and
   terrain, not polygon counts. Models need LODs (Godot generates them on import).
2. **Art is the bottleneck, not code.** With $0 and open art only, models come from CC-licensed Sketchfab
   uploads, CC0 libraries, our own Blender work (much of it script-generated), AI generation and
   contributors. So the **catalogue is data-first**: every unit exists as stats plus an automatic
   stand-in model from day one, and real models replace stand-ins as they arrive. Expect the stats
   catalogue to be much wider than the set of unique models for a long time.
3. **Real-world maps.** The core is a pipeline that builds a game-ready "battle box" (up to about
   16 × 16 km) from open data: elevation, land cover, OpenStreetMap roads and buildings. These maps
   can be destroyed, navigated and released freely. Google Earth-style photogrammetry (Google 3D Tiles)
   is an **optional** extra: the player has to supply their own API key, the free tier is 1,000 sessions
   a month, it looks lumpy at ground level, and it can't be destroyed or cached.
4. **Scale.** Godot has no built-in system for thousands of agents (like Unreal's Mass), so the simulation
   is our own data-oriented Rust library, and distant units are drawn in bulk (MultiMesh).
5. **Size.** Phases 0–3 give a fun sandbox. The full vision (air, naval, huge catalogue, direct control)
   is a long-running hobby project. Each phase ends with something playable and a tagged release.

---

## 3. Tech stack (all free)

| Need | Tool | Licence |
|---|---|---|
| Engine | Godot 4.7.x + export templates | MIT |
| Native code | Rust 1.98.1 (pinned in `native/rust-toolchain.toml`) + godot-rust 0.5.6; Windows cross-compiled from Linux with the `x86_64-pc-windows-gnu` target and MinGW-w64 | MPL-2.0 / MIT+Apache |
| Physics | Jolt (Godot's default since 4.6), mostly for visuals: debris, ragdolls, possessed vehicles | MIT |
| Terrain | Terrain3D (GDExtension; clipmap terrain, texture painting, foliage instancing) | MIT |
| Globe / 3D Tiles (optional layer) | 3D Tiles for Godot (Battle Road, built on Cesium Native) | Apache-2.0 |
| Map pipeline | Python 3 venv: GDAL/rasterio, pyproj, pyosmium, shapely, numpy | open |
| Asset prep | Blender (official build) + our Python scripts; MPFB (MakeHuman for Blender) for soldier bodies | GPL tool, CC0 outputs |
| Tests | `cargo test` (sim core), GUT (GDScript), headless Godot scenario runs | MIT/Apache |
| CI and releases | GitHub Actions (free for public repos), GitHub Releases | — |
| Release signing | minisign for update checksums; Windows code signing via SignPath Foundation (free for open source; apply), otherwise unsigned with a SmartScreen warning | ISC / free |

---

## 4. Architecture

```
 data/catalogue/*.json ─┐            scenarios/*.json ─┐
                        ▼                              ▼
 ┌───────────────────────────── warsim (Rust crate, no Godot dependency) ──────────────────────────────┐
 │ World: heightfield, building/forest LOS data, road graph, nav grid, cover points                     │
 │ Entities in flat arrays: units, weapons/mounts, projectiles, groups, teams                           │
 │ Systems (fixed tick): orders → AI → movement → sensors → fire control → ballistics → damage → morale │
 │ Triggers / scenario script, ROE, time control                                                        │
 │ Output: state snapshots + event stream (shot, hit, kill, detect, order done)                         │
 └──────────────────────────────▲──────────────────────────────────────┬────────────────────────────────┘
                     commands   │                                      │ snapshots + events
 ┌──────────────────────────────┴──── Godot (GDExtension + GDScript) ──▼────────────────────────────────┐
 │ Presentation: full scenes near the camera, MultiMesh far away, animation, VFX, audio                 │
 │ Cameras: RTS, free, follow, orbit, weapon/missile cam, kill cam, auto "director"                     │
 │ In-game editor: spawn palette, placement, orders, routes, triggers, ROE, timeline                    │
 │ Map loader: Terrain3D, buildings, vegetation, roads, water, far terrain, optional 3D Tiles           │
 │ Replays, after-action report, settings, update check, error reports                                  │
 └──────────────────────────────────────────────────────────────────────────────────────────────────────┘
```

Why the simulation is a separate Rust crate:
- It is testable and fast without the engine. CI can run hundreds of headless battles for balance and
  regression checks.
- Line-of-sight, movement and ballistics run on the sim's own map data (heightfield, building heights,
  forest density), not engine raycasts. That's what lets it scale.
- Replays become cheap: record snapshots and events, then play them back.
- It stays engine-independent if Godot ever needs replacing.

Core models:
- **Time**: fixed sim tick (20 Hz), with substeps for projectiles. Pause, 0.1×–8× speed; the presentation
  interpolates between ticks.
- **Movement**: infantry (stances: stand/crouch/prone), wheeled, tracked, rotary wing, fixed wing, surface
  ship, submarine. Ground vehicles move kinematically with slope, soil and road speed factors (not full
  physics), which keeps them deterministic and cheap.
- **Ballistics**: point mass with drag (G1/G7 coefficients), gravity, optional wind, dispersion. Penetration
  as effective mm of rolled steel armour (RHA) against plate thickness ÷ cos(impact angle), per ammo type
  and range. High explosive does blast plus fragments by radius.
- **Damage**: vehicles have armour by facing and zone, plus components (engine, tracks, turret drive,
  gun, optics, ammo stowage, fuel) and crew. Results: mobility kill, firepower kill, catastrophic kill,
  crew bail-out. Infantry have wounds, suppression and morale.
- **Sensors**: eyes, magnified optics, thermal, radar, sonar. Detection chance per tick from range, target
  size, motion, firing, cover, light, smoke and weather. Contacts are shared within a group and then a
  team, with delays. A fog-of-war view toggle for spectating.
- **AI**, in three layers:
  - *Commander* (per team): splits forces across objectives, commits reserves, calls in fire support.
  - *Group* (squad, platoon, section, flight): formations, bounding overwatch, assault, defend, withdraw.
  - *Unit*: picks targets by a threat/value score, uses cover, keeps fire discipline, reacts to suppression.
- **ROE**: Weapons Hold, Return Fire, Weapons Tight (only engage identified hostiles) or Weapons Free.
  Parameters: max engagement range, allowed weapon classes, target priorities, casualty level that
  triggers a retreat, and civilian avoidance. Set per team, overridable per group and per unit.
- **Orders and scripting**: each unit and group has an order queue (move, attack, defend, hold, fire at
  target or area, fire mission, mount/dismount, air strike, patrol, wait, set ROE, retreat), each with a
  completion condition. Triggers (time, area, losses, detection, flags) fire actions (activate a group,
  change ROE, spawn reinforcements, barrage, camera cut, slow-mo, end the scenario).
  - **Mixed mode**: a unit follows its scripted orders and defends itself as its ROE allows. When the
    queue is done, it hands over to the group AI. A "strict" flag forbids deviating at all.

---

## 5. Data formats (so Claude can grow the catalogue at scale)

Everything gameplay-related is plain JSON, checked against JSON Schemas in CI.

```jsonc
// data/catalogue/weapons/2a46m-5.json
{ "id": "2a46m-5", "name": "2A46M-5 125 mm", "class": "tank_gun",
  "ammo": ["3bm60", "3bk31", "3of26", "9m119m"], "rof_rpm": 8, "reload_s": 7.1,
  "in_service": [2016, null], "sources": ["…public reference used…"] }

// data/catalogue/units/t-90m.json
{ "id": "t-90m", "name": "T-90M", "faction": "ru", "class": "mbt",
  "model": "t-90", "stand_in": "mbt_generic", "crew": 3, "mass_t": 48,
  "mobility": { "type": "tracked", "road_kmh": 60, "offroad_kmh": 40 },
  "armour": { "hull_front": { "ke": 650, "ce": 1000 }, "...": "..." },
  "mounts": [ { "slot": "main", "weapon": "2a46m-5", "ammo_load": { "3bm60": 14, "3of26": 14 } } ],
  "sensors": ["sosna-u", "eyes"] }
```

- **Families and variants**: a unit can `extend` another (T-72B3 → T-72B3M) and override data or
  model attachments, so one good model covers several catalogue entries.
- **Every entry lists `sources`**, so stats stay traceable to public references.
- **Scenarios** are JSON: map, time and weather, teams, groups (from ORBAT templates or unit by unit),
  positions in lat/lon or map metres, orders, triggers. Saved and loaded by the in-game editor;
  Claude can also write them from a text description.

---

## 6. Real-world maps ("mapforge")

### Pipeline (Python, `tools/mapforge`)
1. **Input**: centre lat/lon + size (e.g. 8 × 8 km), or a bounding box.
2. **Fetch** (all free, no accounts):
   - Elevation: Copernicus DEM GLO-30 (30 m, global). Use better national LiDAR where it's open.
   - Land cover: ESA WorldCover (10 m: forest, crops, grass, built-up, water, wetland).
   - OpenStreetMap extract (Geofabrik): roads, rail, rivers, buildings, walls/fences, power lines, bridges.
   - Overture Maps buildings, for heights and better footprints where OSM lacks them.
   - Sea: GEBCO bathymetry and the coastline.
   - Optional: Sentinel-2 imagery, as a far-distance colour tint only.
3. **Process** into a local metric grid centred on the box:
   - Heightmap at 1 m: the 30 m DEM upsampled with procedural detail; roads flattened with embankments,
     riverbeds carved.
   - Splat maps (which ground texture goes where) from land cover, slope and roads.
   - Vegetation instance lists per land-cover class.
   - Road splines, with widths from the OSM road type.
   - Buildings: footprint plus height/levels plus roof type, turned into procedural meshes from modular
     facade kits.
   - Water bodies.
   - Far terrain: a low-resolution DEM mesh out to about 50–100 km for the horizon and aircraft.
4. **Sim data**: line-of-sight heightfield including buildings and forest, obstacle polygons, a road graph,
   a navigation grid and cover points.
5. **Output**: `maps/<name>/` package plus `ATTRIBUTION.txt` (OSM is ODbL, WorldCover is CC-BY 4.0,
   and the Copernicus DEM and GEBCO need credit lines).

### In game
- A Terrain3D landscape, MultiMesh vegetation, road meshes and procedural buildings (destructible, with
  pre-fractured damage states; interiors come later). The battle box is centred on the world origin, so
  float precision is no problem.
- **Optional globe layer** via 3D Tiles for Godot, with the player's own free token:
  - Cesium ion Community (free for non-commercial use): world terrain and imagery.
  - Google Photorealistic 3D Tiles: the player's own Maps key, 1,000 free sessions a month, then paid.
  - Used for a globe location picker and as a horizon beyond the battle box. The game works fully
    without it.
- **Conflict dressing**: OSM shows places as they were before any war, so editor tools add damage:
  craters, ruined buildings by percentage, burnt wrecks, trench lines, dragon's teeth, minefields.

---

## 7. Art plan (open licences, $0)

**Licence gate.** Every file under `assets/` has a row in `assets/MANIFEST.csv`: path, title, author,
source URL, licence, and changes made. CI fails if a file has no row or uses a licence that isn't allowed.
The in-game Credits screen is generated from the manifest.

| Need | Sources |
|---|---|
| Vehicles, aircraft, ships, weapons | Sketchfab (filter: downloadable + CC0/CC-BY/CC-BY-SA); NASA / Smithsonian public-domain models; our own Blender models; contributors |
| Soldiers | MPFB/MakeHuman bodies (CC0) + modelled uniforms and gear; two uniform sets for the first content (NATO, Russian) |
| Animation | CMU motion-capture database (free to use); Quaternius Universal Animation Library (CC0); procedural IK for aiming, recoil and foot placement (IK is back in Godot 4.6+); later, our own mocap from video |
| Materials, props, sky | Poly Haven (CC0), ambientCG (CC0), Kenney/Quaternius (CC0, selectively) |
| Trees and plants | Blender-generated trees (Sapling) with CC0 textures; CC-licensed scans |
| Buildings, fortifications | Our own modular kits, built by Blender scripts (walls, windows, roofs, sandbags, trenches, HESCO barriers) |
| Effects | Godot GPU particles + flipbooks rendered from Blender smoke and fire simulations |
| Sound | freesound.org CC0/CC-BY only; our own recordings; synthesised layers |
| Fillers (crates, debris, clutter) | AI image-to-3D with an MIT-licensed model (TRELLIS family). TRELLIS.2 reportedly needs about 24 GB VRAM, so test what fits in 16 GB first. |

**Model convention**, so any model plugs into the same code:
- Models are glTF 2.0 `.glb` files. Nodes are named `hull`, `turret`, `gun`, `muzzle_0`, `wheel_L_01`,
  `track_L`, `seat_driver`, and `hit_<zone>` boxes for damage zones.
- A Blender validator script checks the naming and sizes. A Godot import script builds the unit scene
  from them.
- Each unit class has a polygon budget and LODs; distant units use impostors or MultiMesh.

**Stand-ins**: generated per class from catalogue dimensions (hull + turret + gun box for a tank, and so
on), so every entry is playable before its model exists.

**Avoid trademarks**: use military designations (M1A2 SEPv3, T-90M, AH-64E), not manufacturer names or
logos. Bell sued EA over helicopters in 2012. Use original camouflage patterns, not proprietary ones like
MultiCam.

### First content set: fictional NATO vs Russia (about 20 entries per side)

| Category | NATO (US / German / Polish mix) | Russia |
|---|---|---|
| Infantry roles | rifleman, automatic rifleman, MG team, grenadier, marksman, AT, MANPADS, 81 mm mortar team, squad leader, medic, drone operator | rifleman, MG, grenadier, marksman, RPG, ATGM team, MANPADS, 82 mm mortar team, squad leader, medic, FPV operator |
| Small arms | M4A1, HK416/G95, M249, M240B, M320, M110 | AK-12, AK-74M, PKP, GP-34, SVD/SVCh |
| Anti-tank / air defence (infantry) | Javelin, Carl Gustaf M4, AT4, Stinger | RPG-7V2, 9M133 Kornet, 9K333 Verba |
| Armour | M1A2 SEPv3, Leopard 2A7, M2A3 Bradley, Puma, Boxer, M1126 Stryker | T-90M, T-72B3M, BMP-3, BMP-2, BTR-82A |
| Utility | JLTV, truck | Tigr-M, Ural-4320 |
| Fires | M109A7, M142 HIMARS | 2S19M2, BM-21 Grad |
| Air defence | M-SHORAD (Stryker) | Tor-M2, Pantsir-S1 |
| Air | AH-64E, UH-60M, F-16C, RQ-11 Raven, Switchblade 600 | Ka-52, Mi-8AMTSh, Su-25SM3, Su-34 (FAB + UMPK glide kits), Orlan-10, Lancet, Geran-2 |

The ammunition for these (APFSDS, HEAT, HE, ATGMs, artillery HE and smoke, rockets, glide bombs) is
included in the catalogue.

---

## 8. Step-by-step roadmap

Sizes are relative effort (S < M < L < XL), not dates. Every phase ends with a tagged release that has
Linux and Windows builds.

### Phase 0: Foundation and spikes (M)
1. **Install tools** (Claude does it, after your OK): Godot 4.7.x + export templates, git-lfs, Blender
   (official build), mingw-w64 + the Rust Windows target, and a Python venv with
   GDAL/rasterio/pyosmium/shapely.
2. **Create the public repo** `ssjrocks/war-sandbox`:
   - LICENSE (AGPL-3.0-or-later).
   - README, including what the update check and error reports send.
   - CONTRIBUTING (art licence rules and the model convention).
   - `.gitattributes` with LFS rules, `assets/MANIFEST.csv`, and the folder layout (§9).
3. **Skeleton**:
   - A Godot project.
   - The `native/warsim` Rust crate with its tests.
   - The `native/warsim-gdext` binding (godot-rust), with GDScript driving the sim.
   - Pinned Rust toolchain and godot-rust version.
4. **CI** (GitHub Actions):
   - Build warsim and run its tests.
   - Build the GDExtension for Linux, and for Windows (mingw cross-compile).
   - Export the Godot game for both platforms.
   - Smoke-test the Windows build headless on a Windows runner.
   - A tag publishes a GitHub Release.
5. **Spike A, globe**: 3D Tiles for Godot on Godot 4.7.x and Linux, loading Cesium terrain at the
   Suwałki Gap with a free ion token. Users reported problems on Godot 4.5, so check 4.7. Record FPS and
   VRAM. Outcome: keep it, fix it, or rely on our own far terrain only.
6. **Spike B, terrain**: an 8 × 8 km Copernicus DEM in Terrain3D, with splat textures and some
   vegetation. Measure FPS and memory.
7. **Spike C, scale**:
   - Headless warsim with 2,000 dummy units and 5,000 projectiles per second: measure tick time.
   - In Godot, 500 MultiMesh soldiers + 50 full units: measure FPS.
8. **Spike D, art path**:
   - One CC-BY tank: validator → import → turret traverses, gun fires a tracer.
   - One MPFB soldier with CMU/Quaternius animations retargeted and IK aiming.
9. **Add-ons**:
   - Update check: GitHub Releases API → "new version" dialog → opens the download page. In-place
     update with checksum + minisign verification comes in a later release.
   - Error reports, step 1: add a Windows crash path (an unhandled-exception filter plus stack walk) to
     `~/dev/app-reports/cpp`. Change it there and copy it in with `add-to-cpp-app.sh`.
   - Error reports, step 2: make it work alongside Godot's own crash handler.
   - Error reports, step 3: hook it in from Rust: a panic hook for Rust errors, plus the C++ reporter
     compiled in through the `cc` crate for native crashes. Decide whether reports are sent with
     libcurl (static for MinGW) or from Godot.
   - Error reports, step 4: CI passes `APPREPORTS_URL` from a secret. Add "Report a problem".
   - Tests and CI run with reports switched off.

**Done when:** a tagged v0.0.1 has Linux and Windows builds of a tank on real terrain, all four spikes
have answers written in `docs/decisions.md`, and the update check sees the next tag.

### Phase 1: First fight (M)
1. JSON Schemas, loader and CI validator for the catalogue; the first 10 entries; the stand-in generator.
2. warsim:
   - Entities and the fixed tick.
   - Heightfield movement for infantry, wheeled and tracked units.
   - Line-of-sight by ray-marching the heightfield.
   - Direct fire with hit probability, simple health damage, death.
3. Godot:
   - RTS camera.
   - Spawn palette with catalogue search.
   - Place, select and move orders.
   - Pause and speed controls.
4. Presentation:
   - Interpolated unit scenes.
   - Idle/walk/run/fire/die animations.
   - Muzzle flash, tracers, impacts, explosions, basic sound with distance delay.
5. Two or more teams; basic auto-engage AI.

**Done when:** you spawn a NATO and a Russian rifle platoon with 2 tanks each, they fight on their own,
and you can watch, pause and slow it down.

### Phase 2: Real combat model (L)
1. A ballistics system: drag, substeps, ammo types, dispersion. Tracers drawn from the same data.
2. Armour and penetration:
   - Zones, impact angles, penetration tables.
   - Components and crew.
   - HE blast and fragments.
   - Vehicle kill states.
3. Infantry: stances, suppression, morale, wounds, cover use.
4. Sensors and detection: optics and thermal, smoke and night, contact sharing; a fog-of-war view.
5. Group AI: formations, bounding overwatch, assault, defend, withdraw. Utility-based target choice;
   cover points.
6. ROE system with inheritance, plus its UI panel.
7. Headless battle runner: runs a scenario N times and outputs statistics. Five regression scenarios
   run in CI.

**Done when:** platoon battles look tactical, changing the ROE visibly changes behaviour, and the
regression suite is green.

### Phase 3: Scenario editor and scripting (M–L)
1. Order queues for units and groups: waypoints, formations, mount/dismount, completion conditions.
2. Triggers, actions and flags; a timeline UI.
3. Mixed-mode rules ("scripted, then automatic"; "strict").
4. Scenario JSON save/load. ORBAT templates (section, platoon, company) for both sides.
5. Editor UX: drag-place, rotate, copy/paste, undo/redo, area painting, route drawing, and a unit
   inspector (loadout, ammo, skill, morale).
6. Spectator v1: follow and orbit cameras, free camera, slow-mo, info overlays.

**Done when:** you build a "convoy ambush" and a "company attack on a village" in-game, save them, and
reload them.

### Phase 4: Real-world maps (L)
1. mapforge: fetch → process → package, with attribution files.
2. Godot map loader:
   - Terrain3D heights and splat textures.
   - MultiMesh vegetation.
   - Roads, water, procedural buildings, walls, fences, power lines, bridges.
3. Sim map data:
   - Line-of-sight including buildings and forest.
   - Road graph, plus hierarchical pathfinding over the nav grid and roads.
   - Cover points.
4. Far terrain from low-resolution DEM (no account needed). The optional 3D Tiles globe and location
   picker with the player's own token.
5. First real maps: an 8 × 8 km rural box in the Suwałki Gap, then a town map for urban fighting.
6. Damage and fortification tools: craters, ruins, wrecks, trenches, obstacles, minefields.

**Done when:** picking a box gives a playable map, and a NATO vs Russia battle runs on it.

### Phase 5: Artillery, air, missiles, drones (XL)
1. Indirect fire: mortars, tube artillery, rocket artillery (MLRS). Fire missions (grid, pattern,
   rounds); spotting by forward observers and drones; counter-battery fire later.
2. Helicopters: simplified flight model, low-level (nap-of-the-earth) flying, rockets, ATGMs and guns,
   troop insertion.
3. Fixed-wing aircraft: energy-based flight model, close air support runs, dumb, guided and glide bombs.
   Air-to-air comes later.
4. Guided weapons:
   - ATGMs: wire/beam-guided, fire-and-forget, top-attack.
   - Surface-to-air (SAMs) and air-to-air (AAMs), radar and infrared.
   - Cruise missiles.
   - Proportional-navigation guidance.
   - Countermeasures: flares, chaff, smoke, active protection systems.
5. Air defence: radar detection, engagement envelopes, linked air-defence networks.
6. Drones: recon (spotting for artillery), FPV with the operator and jamming, loitering munitions,
   one-way attack drones.

**Done when:** a combined-arms battle runs: artillery preparation, a helicopter attack, an air-defence
duel, and FPV drones against armour.

### Phase 6: Naval (L)
1. Ocean rendering (an open-licence FFT ocean addon or our own shader) and sim-side buoyancy.
2. Ships: movement, simplified compartments and flooding, radar, close-in weapon systems (CIWS), SAMs,
   guns.
3. Anti-ship missiles (sea-skimming), uncrewed sea drones (USVs), helicopters on ships.
4. Submarines and torpedoes, with simplified sonar.
5. Coastal maps from GEBCO depths and the coastline.

**Done when:** a Baltic coastal engagement plays out with ships, missiles, sea drones and air cover.

### Phase 7: Spectacle (L)
1. Effects: explosions by size, smoke, fires, burning wrecks, dust, surface-specific impacts, weather,
   time of day, night.
2. Destruction: building damage states and collapse (pre-fractured with Blender Cell Fracture), falling
   trees, craters.
3. Cameras: auto director, weapon and missile cams, kill cam, photo mode, thermal and night-vision views.
4. Replays: snapshot and event recording, scrubbing, free camera during replay.
5. After-action report: losses, kills, ammo used, a timeline, heatmaps.
6. Audio: supersonic crack vs muzzle thump, distance delay, echo by terrain.

**Done when:** you'd happily show someone a 2-minute recording of a battle.

### Phase 8: Scale (M–L)
1. Sim level of detail: far groups tick less often; abstract combat for groups out of view.
2. Render level of detail: MultiMesh crowds with vertex-animation textures; impostors for far vehicles.
3. Performance budgets checked headless in CI, plus manual GPU captures.

**Done when:** a battle with 2,000+ units stays playable on this PC.

### Phase 9: Direct control (L)
1. Take over any unit:
   - Infantry first-person: weapon handling, aiming down sights.
   - Vehicle driving and gunning, with Jolt vehicle physics for the unit you control.
   - Helicopter and jet flight with a more detailed flight model.
2. Hand control back to the AI seamlessly.

### Ongoing: catalogue growth
Add factions in batches: Ukraine, UK, France, China, Israel, and so on, then era packs. Each batch puts
data and stand-ins in first, then models as they become available.

---

## 9. Repo layout

```
war-sandbox/
  LICENSE  README.md  CONTRIBUTING.md
  game/                 Godot project: scenes (.tscn text), GDScript, UI, addons/ (terrain_3d, 3d tiles)
  native/warsim/        Rust simulation crate + tests (no Godot dependency)
  native/warsim-gdext/  GDExtension binding (godot-rust)
  data/catalogue/       weapons/ ammo/ units/ factions/ orbat/  (JSON)
  data/schemas/         JSON Schemas
  scenarios/            JSON scenarios (also used as regression tests)
  assets/               source art (LFS) + MANIFEST.csv
  tools/mapforge/       map pipeline (Python)
  tools/blender/        validate / prepare / generate scripts
  tools/catalogue/      validation, stand-in generator
  .github/workflows/    ci.yml, release.yml
  docs/                 BUILD_PLAN.md, decisions.md, data-format.md, asset-guide.md
```

- Generated maps are **not** committed. mapforge rebuilds them, and releases ship them as map packs.
- GitHub release files must each be under 2 GiB, so large content ships as separate `.pck` packs.
- GitHub's free LFS quota is small (check the current figure in Phase 0), so keep raw source art
  (`.blend` working files, recordings) out of LFS where the exported `.glb` is enough.

---

## 10. How we work

- **Claude**:
  - Rust and GDScript code, `.tscn` scenes (text), catalogue data from public sources (cited in each
    entry), Python and Blender scripts, CI, tests and docs.
  - Checks visuals by screenshot.
  - Marks a feature done only after seeing it work in game or in headless output.
- **You**: playtesting, judging look and feel, picking between candidate models where taste matters,
  OKs for installs and heavy jobs.
- **This PC's stability rules apply**:
  - Rust builds (`cargo`, ~4 GB peak for the first godot-rust build), Blender simulations and AI model generation are heavy. They run through
    `heavy` with measured memory caps, and Claude asks before anything long.
  - Check the GPU (`nvidia-smi`) before AI generation.
  - Test runs switch the error reporter off.
- **Windows**: CI smoke tests on a Windows runner, plus Wine/Proton here. A test on real Windows hardware
  needs a Windows PC: Claude will ask before touching the family PC.

---

## 11. Risks

| Risk | Mitigation |
|---|---|
| $0 open-only art: slow catalogue, uneven quality | Data-first catalogue with stand-ins; families and variants share models; consistent materials and lighting; contributors (it's an open project) |
| 3D Tiles for Godot is young and lags Godot versions | Optional layer only; open-data far terrain is the default; we can build it from source (Apache-2.0) |
| Performance with many units and projectiles | Rust sim with flat data arrays; MultiMesh; level of detail; measured in Spike C before committing |
| Large-world float precision | Battle box ≤ ~16 km centred on the origin; far terrain as a separate mesh; a floating origin for aircraft if needed |
| Trademarks and likenesses | Designations, not brands; no logos; original camouflage |
| Windows untested on real hardware | CI smoke test plus Wine; ask for a real-PC test before releases |
| Scope creep | Phase exits; catalogue batches; stretch ideas parked in `docs/ideas.md` |
| Error reports from strangers' PCs | README disclosure, first-start notice, off switch; the server's rate and size caps already apply |

---

## 12. Sources checked (2026-12-02)

- Unreal EULA vs GPL-family licences: <https://www.unrealengine.com/en-US/eula>,
  <https://forums.unrealengine.com/t/general-public-license-gpl-or-free-software/328172/14>
- Godot 4.6 / 4.7: <https://godotengine.org/releases/4.6/>, <https://godotengine.org/releases/4.7/>,
  <https://phoronix.com/news/godot-4.7-released>
- 3D Tiles for Godot: <https://cesium.com/blog/2025/05/01/introducing-3d-tiles-for-godot-by-battle-road/>,
  <https://community.cesium.com/t/issues-seeing-navigating-cesium-in-godot/43817>
- Google 3D Tiles pricing: <https://developers.google.com/maps/documentation/tile/usage-and-billing?hl=en>
- Terrain3D world size and precision: <https://terrain3d.readthedocs.io/en/latest/docs/double_precision.html>
- TRELLIS.2 licence: <https://huggingface.co/microsoft/trellis.2-4b>
