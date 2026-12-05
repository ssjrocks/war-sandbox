# Status

Where the build is, so any session can pick up. Update this file whenever a step finishes.
Plan: [BUILD_PLAN.md](BUILD_PLAN.md). Results and reasons: [decisions.md](decisions.md).

## Current phase: 5 (artillery, air, missiles, drones), not started

Plan in [BUILD_PLAN.md](BUILD_PLAN.md) (Phase 5). Done when: a combined-arms battle runs: artillery preparation, a
helicopter attack, an air-defence duel, and FPV drones against armour.

| Phase 5 step | State |
|---|---|
| 1. Indirect fire: mortars, tube and rocket artillery; fire missions; spotting by observers and drones | |
| 2. Helicopters: simple flight model, low flying, rockets, ATGMs and guns, troop insertion | |
| 3. Fixed-wing aircraft: energy-based flight model, close air support, dumb, guided and glide bombs | |
| 4. Guided weapons: SAMs, AAMs, cruise missiles, proportional navigation, countermeasures, active protection | |
| 5. Air defence: radar detection, engagement envelopes, linked networks | |
| 6. Drones: recon and spotting, FPV with operators and jamming, loitering munitions, one-way attack | |
| 7. Release v0.5.0 | |

## Phase 4: done (v0.4.0, real-world maps)

Plan in [BUILD_PLAN.md](BUILD_PLAN.md) (Phase 4). Done when: picking a box gives a playable map, and a NATO vs
Russia battle runs on it.

| Phase 4 step | State |
|---|---|
| 1. mapforge: fetch, process, package, with attribution | Done for land cover and OSM features (`tools/mapforge/map_features.py`); suwalki_4km has them |
| 2. Godot map loader: land-cover splat textures, vegetation, roads, water, buildings, walls, fences, power lines, bridges | Done: bare ground, colour map, trees, buildings, roads, bridges, lakes and rivers, walls, fences, hedges, power lines (`map_dressing.gd`) |
| 3. Sim map data: line of sight through buildings and forest, road graph and pathfinding, cover points | Done: line of sight and rounds through woods and buildings (`obstacles.u8`); going (`going.u8`), A* paths round buildings, woods and water, road marches (`"roads": true`), cover that counts woods |
| 4. Far terrain from a low-resolution DEM; optional 3D Tiles globe | Done: 23 km of DEM round the map, coloured by woods and water, joined to the map's edge by a collar (`far_terrain.gd`); no 3D Tiles (it needs a token in every copy) |
| 5. First real maps: an 8 × 8 km rural box in the Suwałki Gap, then a town map | Done: `budzisko_8km` (Szypliszki to the Budzisko border crossing on the Via Baltica) and `suwalki_town_4km` (central Suwałki), each made by one command (`tools/mapforge/make_map.py`); battles `szypliszki_via_baltica` and `suwalki_west_end` |
| 6. Damage and fortification tools: craters, ruins, wrecks, trenches, obstacles, minefields | Done: craters, shell holes, trenches, dragon's teeth, ruins, wrecks and minefields in a scenario's `works` (`sim/works.rs`), drawn on the map (`works_view.gd`) and placed with the Works editor; mines set off, sides learn fields and plan round them |
| 7. Release v0.4.0 | Done: v0.4.0 |

**Open from Phase 4** (none block Phase 5):
- ~~No map picker in the game~~: done after v0.4.0, the Battles window (top bar) lists the bundled battles and
  opens any map empty.
- The far view colours towns as woods. (~~One 7 km wheeled search on the 8 km map gave up~~: done after
  v0.4.0, long routes go block by block.)
- Buildings have no interiors; shelling doesn't make craters. (After v0.4.0: trees in a trench dug
  through woods now go, men fight from a trench's fire step, and barbed wire and anti-tank ditches can
  be placed.)
- ~~The release is about 264 MB (three maps)~~: after v0.4.0 each map's heights ship once (read from its
  terrain regions), about 70 MB less. Map packs would shrink it further.

## Phase 3: done (v0.3.0, scenario editor and scripting)

Plan in [BUILD_PLAN.md](BUILD_PLAN.md) (Phase 3). Done when: a "convoy ambush" and a "company attack on a village" are
built in-game, saved and reloaded.

| Phase 3 step | State |
|---|---|
| 1a. Order queues: routes, formations (line, column, wedge), completion conditions; scenario `orders`; Shift + right click | Done (`sim/orders.rs`) |
| 1b. Troop carriers (M2A4 Bradley, BTR-82A) with mount and dismount | Done (`sim/carriers.rs`); M / U keys; `convoy_ambush` |
| 1c. Guided missiles (TOW-2B, Kornet) and the Bradley's TOW | Done (command guidance, top attack); `tanks_vs_kornets`, `bradleys_vs_tanks` |
| 1d. Fire-control errors for vehicle guns (first-round hits at range) | Done: 0.35 mrad, 77 % first-round hits at 3 km |
| 2. Triggers, actions and flags; a timeline UI | Done (`sim/triggers.rs`); messages, timeline strip, result banner; `triggered_ambush` |
| 3. Mixed mode ("scripted, then automatic"; "strict") | Done: force `after_orders` (hold / advance) and `strict` |
| 4. Scenario save/load in the game; ORBAT templates (section, platoon, company) for both sides | Done: Save / Load, `--scenario=PATH`; ORBAT `subunits`, squads to companies |
| 5. Editor UX: drag-place, rotate, copy/paste, undo/redo, area painting, route drawing, unit inspector | Done: drag-to-face placing, turn, copy/paste, Delete, undo/redo, drawn routes, inspector, trigger editor with painted areas |
| 6. Spectator v1: follow and orbit cameras, free camera, slow motion, info overlays | Done: T follow, O orbit, C free camera, 0.1× slow motion, L labels, I side status |
| 7. Release v0.3.0 (v0.2.x releases along the way) | Done: v0.3.0 |

**Open from Phase 3** (none block Phase 4):
- "A company attack on a village": `game/data/scenarios/suwalki_west_end.json` (Phase 4's town map). The convoy
  ambush can be built, saved and reloaded in the game (and `game/data/scenarios/convoy_sejny.json` is one).
- The in-game trigger editor makes one condition and one action per trigger; combined conditions, orders and
  reserves still need the scenario file.
- Riders can't fire from their carriers. (The bundled scenarios now have a menu: Battles, after v0.4.0.)

## Phase 2: done (v0.2.0, real combat model)

| Phase 2 step | State |
|---|---|
| 1. Ballistics: G1/G7 drag, aim tables, tracer belts | Done (`native/warsim/src/ballistics.rs`); in v0.1.1 |
| 2. Scenario format and headless battle runner, regression scenarios in CI | Done: `game/data/scenarios/`, `cargo run -p warsim --bin battle`; the game's demo is a scenario file |
| 3. Infantry: groups, suppression, morale, wounds, stances, cover | Done (`native/warsim/src/sim/infantry.rs`); released in v0.1.1 |
| 4. Sensors: detection, contact sharing, smoke, night/thermal, fog-of-war view | Done (`native/warsim/src/sim/sensors.rs`); fog of war on V |
| 5. Armour zones (KE/CE), components and crew, kill states, HE blast and fragments | Done (`sim/armour.rs`, `sim/damage.rs`), with AT4 / RPG-7 and target lead |
| 6. ROE with inheritance (team, group, unit) and its panel | Done (`sim/roe.rs`, panel bottom-left for a selection) |
| 7. Group AI: formations, bounding overwatch, assault, defend, withdraw | Done (`sim/group_ai.rs`, value-based targets); panel says what a unit is doing |
| 8. Release v0.2.0 (v0.1.x releases along the way) | Done: v0.1.1, v0.1.2, v0.2.0 |

**Open from Phase 2** (none block Phase 3):
- Bounds go straight at the enemy, not via dips and crests; machine guns aren't kept back as the base of fire;
  tanks and infantry don't coordinate.
- Armour values are rough open-source estimates; explosions and tank kills look plain.
- No buildings or forest yet (LOS and cover are terrain only); the demo leans to Red (about 30/65).

## Phase 1: done (v0.1.0, first fight)

Phase 0 (foundation, v0.0.1 to v0.0.3) is done: see the release notes in README.md and decisions.md.

| Phase 1 step | State |
|---|---|
| 1. Catalogue: JSON + schemas + validator | Done: 24 entries (6 ammo, 6 weapons, 2 factions, 6 units, 4 ORBATs) in `game/data/catalogue/` |
| 2. Sim: catalogue units, movement, LOS, fire, damage | Done (`native/warsim`); 21 tests; 4,000 units at ~1.9 ms per tick |
| 3. Binding | Done (`native/warsim-gdext`) |
| 4. Godot: RTS camera, palette, place/select/move, pause/speed | Done; `game/tests/ui_test.gd` drives it with input events (CI) |
| 5. Presentation: units, animation, effects, sound | Done: animated soldiers (nearest 250), stand-in tanks, flashes/smoke/fires, synthesised sounds with distance delay |
| 6. Teams and auto-engage AI | Done: advance/hold/move; prone when engaged |
| 7. Release v0.1.0 | See README |

**Open from Phase 1** (none block Phase 2):
- FPS with the animated soldiers was only measured capped at 30 FPS (the PC was in use); measure uncapped.
- Sounds are synthesised stand-ins and have not been checked by ear.
- No run animation or firing animation beyond a recoil shove; soldiers have no clothes or gear models yet.
- The map's elevation is a surface model: forest canopy is part of the ground (sim and render).

Releases follow [RELEASING.md](RELEASING.md).

## Battle statistics

`cargo run --release -p warsim --bin battle -- --runs 20 --check ../game/data/scenarios/regression/*.json
../game/data/scenarios/demo_sejny.json ../game/data/scenarios/szypliszki_via_baltica.json
../game/data/scenarios/suwalki_west_end.json` (from `native/`) plays each scenario 20 times and checks its `expect`
ranges; CI runs exactly this. Add `--json out.json` for per-run numbers, or `--trace 30` to watch one run's groups
(tactic, position, morale, suppression) every 30 s. When a model change moves a
statistic on purpose, update the scenario's range in the same commit and say why.

## Screenshots and visual checks

Never open a visible window for tests on the dev PC (someone may be using it). Use
`tools/offscreen.sh -- godot --max-fps 30 --path game ...`: an invisible X display, the real GPU, no sound.
It refuses while another program holds over 4 GB of video memory (a game): run tests with `godot --headless`
then (the UI test works headless), and take screenshots later.
The game's own options make screenshots reproducible: `-- --bench=3 --warmup=60 --view=soldiers
--no-reports --screenshot=$PWD/build/x.png` (views: start, overview, infantry, soldiers, enemy, enemy_close,
crossfire, tanks; or `--look=X,Z,YAW,PITCH,DIST`; `--fog=0|1` for a side's view). `game/tools/demo_trace.gd` prints the demo battle's timeline headlessly;
`native/warsim/examples/firefight.rs` pits two ORBATs against each other on flat ground.

## Dev machine (not in the repo)

- Cesium ion token (user's, Community plan): `build/secrets/cesium_ion_token` (gitignored, mode 600).
- Release signing key for the in-game updater: `~/.config/war-sandbox/update-signing-key.pem` (mode 600) and the
  repo secret `UPDATE_SIGNING_KEY`. Not in the repo. Backed up 2026-12-03 to the maintainer's private key
  backup (see the homelab notes).

- Godot 4.7.2: `~/.local/opt/godot/4.7.2/`, on PATH as `godot`; export templates in
  `~/.local/share/godot/export_templates/4.7.2.stable/`.
- Blender 5.2.5 LTS: `~/.local/opt/blender/`, on PATH as `blender`.
- Rust: rustup toolchain 1.98.1 (+ `x86_64-pc-windows-gnu`). Ubuntu's `/usr/bin/cargo` is too old;
  scripts put `~/.cargo/bin` first on PATH. If rustup is missing: install it with `--no-modify-path`, then
  `rustup toolchain install` in `native/` (reads `rust-toolchain.toml`).
- MinGW-w64, git-lfs: apt.
- mapforge Python venv: `tools/mapforge/.venv` (rasterio, numpy, pyproj); recreate with
  `python3 -m venv tools/mapforge/.venv && tools/mapforge/.venv/bin/pip install rasterio numpy pyproj`.

## Making a new map

One command makes a playable map from a box (downloads the DEM tiles, OSM and WorldCover it needs; several GB of
memory at 8 km, so run it under `heavy`), then add its files to `assets/MANIFEST.csv`:

```bash
tools/mapforge/.venv/bin/python -I tools/mapforge/make_map.py --name budzisko_8km --lat 54.272 --lon 23.09 \
    --size 8192 --place "Szypliszki and the Budzisko border crossing, Poland"
tools/mapforge/.venv/bin/python -I tools/mapforge/make_map.py --name suwalki_town_4km --lat 54.0991 \
    --lon 22.9279 --size 4096 --place "Suwałki, Poland"
godot --path game -- --map=budzisko_8km           # play it (or a scenario on it)
```

`--from STEP` reruns from a step (dem, features, ground, far, preview, import).

## Regenerating local data (all gitignored)

```bash
python3 tools/fetch_addons.py                       # Terrain3D into game/addons/
tools/build_native.sh all all                       # Rust extension into game/bin/
tools/godot_import.sh                               # Godot asset import (runs twice, see decisions.md)
tools/mapforge/.venv/bin/python -I tools/mapforge/dem_to_heightmap.py \
    --name suwalki_spike --lat 54.1067 --lon 23.3456 --size 8192 --cell 1
godot --headless --path game --script res://tools/import_heightmap.gd -- \
    --in=../build/maps/suwalki_spike --out=res://maps/suwalki_spike
tools/mapforge/.venv/bin/python -I tools/mapforge/map_features.py --map game/assets/maps/suwalki_4km   # land cover + OSM
tools/mapforge/.venv/bin/python -I tools/mapforge/preview_features.py --map game/assets/maps/suwalki_4km \
    --out build/maps/suwalki_4km_features.png                                  # check it lines up
tools/mapforge/.venv/bin/python -I tools/mapforge/ground.py --map game/assets/maps/suwalki_4km   # bare ground, canopy, colours
godot --headless --path game --script res://tools/import_heightmap.gd -- \
    --in=assets/maps/suwalki_4km --out=res://assets/maps/suwalki_4km          # re-import the terrain in place
```

Spike D's models and animation (Blender extension MPFB 2.0.18 must be installed for the soldier:
`blender -b --factory-startup --command extension install-file -r user_default --enable build/cache/add-on-mpfb-v2.0.18.zip`):

```bash
mkdir -p build/standins game/spikes/data/models game/spikes/data/anim
blender -b --factory-startup --python tools/blender/standin_vehicle.py -- --id mbt_generic --out build/standins/mbt_generic.glb
blender -b --python tools/blender/mpfb_soldier.py -- --out build/standins/soldier_base.glb
cp build/standins/*.glb game/spikes/data/models/
# Quaternius UAL Standard (CC0): https://opengameart.org/sites/default/files/universal_animation_librarystandard.zip
unzip -q -o build/cache/universal_animation_librarystandard.zip -d build/cache/ual
cp "build/cache/ual/Animation Library[Standard]/Godot/AnimationLibrary_Godot_Standard.glb" game/spikes/data/anim/ual_standard.glb
tools/godot_import.sh
godot --headless --path game --script res://tools/setup_retarget.gd -- --glb=res://spikes/data/models/soldier_base.glb --rig=ue
godot --headless --path game --script res://tools/setup_retarget.gd -- --glb=res://spikes/data/anim/ual_standard.glb --rig=ual
tools/godot_import.sh
```

Phase 1's soldier and animations (needs the UAL glb above in `game/spikes/data/anim/`, already retargeted):

```bash
mkdir -p game/assets/models/soldiers
cp build/standins/soldier_base.glb game/assets/models/soldiers/
tools/godot_import.sh
godot --headless --path game --script res://tools/setup_retarget.gd -- --glb=res://assets/models/soldiers/soldier_base.glb --rig=ue
tools/godot_import.sh
godot --headless --path game --script res://tools/build_soldier_anims.gd   # writes assets/anim/soldier_anims.res
tools/mapforge/.venv/bin/python -I tools/make_sounds.py                    # game/assets/sounds/*.wav
```

Spike B's textures (CC0, ambientCG, from Terrain3D's demo):

```bash
mkdir -p game/spikes/data/textures
unzip -q -j -o build/cache/Terrain3D_v1.1.0-stable.zip 'demo/assets/textures/*' -d game/spikes/data/textures
sed -i '/^uid=/d; s|res://demo/assets/textures/|res://spikes/data/textures/|g' game/spikes/data/textures/*.import
```
