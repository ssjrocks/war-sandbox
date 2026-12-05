# Decisions

Settled choices and spike results, newest first. The plan is in [BUILD_PLAN.md](BUILD_PLAN.md).

## 2026-12-05: barbed wire and anti-tank ditches (Phase 4 leftover)

Code: `Work::Wire`, `Work::Ditch` (`native/warsim/src/sim/works.rs`), `nav.rs`; `works_view.gd` (`_draw_wire`),
`works_editor.gd`.
- **Room for them**: the nav cell's class byte was full (3 bits of going, building, woods, tall woods and the
  two sides' known minefields), so the class is now 16 bits with 4 bits of going. The 8 km map's grid
  grows by 4 MB. Nothing else changes: the smoke test and the battle check give the same numbers as before.
- **Wire** (going 8): soldiers cross at a tenth of their speed (cutting or climbing a way through), wheels at
  0.3 (tangled), tracks at 0.8 (rolling it flat; the wire stays). Drawn as concertina coils 0.9 m high on
  pickets every 3 m, the wire drawn 6 cm thick so a coil still shows from 50 m.
- **Anti-tank ditch** (going 9): dug like a trench but 5 m wide and 3 m deep by default (up to 5 m), with
  spoil both sides; no vehicle crosses it, soldiers climb through at 0.4. It isn't a fire trench: men in
  it get no fire step, and soldiers looking for cover don't go to it. Trees in it go, as in a trench.
- **Editor**: both are drawn as lines in the Works window (the ditch with its depth).
- **Sejny outskirts** has a belt of wire 35 to 45 m in front of the trench. Its numbers don't change (100 runs):
  the Russian infantry never get that close in this battle, so for now it's scenery there.
- **Not done**: tracks don't flatten the wire for those coming after; no gaps or gates are cut in it.

## 2026-12-05: a trench's fire step (Phase 4 leftover)

Code: `Sim::parapet`, `Sim::standing_to`, `Sim::trench_spot` (`native/warsim/src/sim/works.rs`), `FIRE_STEP`
(`infantry.rs`), `Sim::eye` / `target_sphere` (`mod.rs`); `fire_step_lift` for drawing.
- **Problem**: a trench was only cut ground. On a map's 4 m grid a 1.5 m trench with its spoil put a soldier's
  eyes below the parapet, so men in one could neither see nor be seen: 8 riflemen in a trench against 8 at
  300 m lost nobody and hit nobody in a minute. And a platoon placed beside a trench (Sejny) mostly wasn't in it.
- **Fire step**: a soldier in a trench (the height sample nearest him is a trench's) who isn't lying down
  stands to: eyes 0.25 m over the parapet (the ground as it was there plus the spoil), only head and
  shoulders to hit (a 0.25 m sphere 0.1 m over the parapet), spotted as hard as a man lying down, and as
  exposed to a burst as one. Lying down in a trench is ducking on its floor: out of sight, unable to fire,
  and safe from bursts outside the trench.
- **Behaviour**: in a trench, a pinned soldier ducks and stands to again when it eases; a soldier holding
  within 30 m of a trench goes into it, to the point of it nearest him that no one of his side holds or is
  heading for (3 m apart: a squad in line across a trench would otherwise all make for one spot). He walks
  upright before contact and crouches once the enemy is about. In a trench he doesn't look for other cover,
  and a trench nearby is the best cover the cover search can find.
- **Measured** (8 riflemen manning a trench, then 8 riflemen at 300 m, 60 s; 40 seeds): the trench side lost
  69 men against 127 in the open, and hit a few more (162 against 140). A 125 mm HE burst 6 m in front of
  the trench hits nobody ducked. Sejny outskirts (100 runs): Blue wins 74 % (72 % before), loses 5.2 men
  (7.3); Red still wins 2 %. Before the men spread out it was 81 % and 4.6 (a platoon bunched in one spot
  is a better target for a burst, which this battle hardly has).
- **Drawing**: a man standing to is drawn raised by `fire_step_lift`, so his head shows over the parapet.

## 2026-12-05: heights from the terrain regions, one copy per map (Phase 4 leftover)

Code: `BattleMap.load_data`, `BattleMap.heights_from_regions`, `BattleMap.build`; `game/export_presets.cfg`.
- **Problem**: the release carried every map's heights twice: mapforge's `heights.f32` for the simulation
  (100 MB for the three maps, 64 MB of it the 8 km map), and again inside the Terrain3D region files.
- **Change**: the game puts the heights together from the region files (each 1024 × 1024 samples; region
  (rx, rz) starts at sample rx, rz × 1024 counted from the world origin) and hands the same loaded regions to
  Terrain3D with `add_region`, instead of letting Terrain3D load the folder again. The export leaves
  `heights.f32` out; it stays in the repo for mapforge, the Rust battle runner and `import_heightmap.gd`.
- **Checked**: the rebuilt heights equal `heights.f32` byte for byte on every map (a test now checks this);
  Terrain3D reports the same heights both ways at 2000 points per map. Rebuilding the 8 km map's heights
  takes about 0.4 s, which handing over the regions wins back (Terrain3D's part of the build went from 355 ms
  to 16 ms): a headless start of the Szypliszki battle takes 2.6 s and 912 MB as before.
- **Result**: the Linux pck went from 302 MB to 202 MB; a local export packs to 185 MB (v0.4.0's Linux
  download was 256 MB).

## 2026-12-05: long routes block by block (Phase 4 leftover)

Code: `native/warsim/src/nav.rs` (`Pathfinder::block_route`, `Blocks`).
- **Problem**: one long wheeled route on the 8 km map (a BTR keeping to roads, 7.3 km straight across, round
  kilometres of woods) used up the search's 250,000 cells twice (at weights 1.2 and 2.5), so the unit drove
  straight at its goal and tried again every 3 s.
- **Block route**: when the cell-by-cell search runs out, the route is planned over blocks of 8 × 8 cells
  (32 m) first. A block leads to a neighbour where an open cell on its edge meets an open cell across it, and
  costs the harmonic mean of its open cells' speeds. Then the cell-by-cell search runs leg by leg, six blocks
  a leg, each leg ending on the crossing into the next block of the route.
- **Heuristic**: the block search counts on cross-country speed at best. With the road speed (2.5×) it had
  almost no pull, because a block's mean speed stays near cross-country speed even with a road through it,
  and it searched nearly the whole map (about 800,000 cells' worth). With cross-country speed it needs
  59,000, and the route got shorter (8.1 km instead of 8.6 km).
- **No second try**: the retry at weight 2.5 is gone. The block route finds those ways for less. The hard
  route went from failing after 500,000 cells to found in 412,000 cells and 36 ms: 250,000 of those are the
  first try running out, then 59,000 for the blocks and about 100,000 for the legs.
- **Result**: the long-path sweep finds 40 of 40 on all three maps (39 of 40 before on the 8 km map), at
  60,608 cells a search there (58,606 before). The Sejny and town sweeps are unchanged.
- **Not done**: a route still costs a full failed search before it goes block by block. Starting long routes
  block by block straight away would save that, at some cost in path quality.

## 2026-12-05: the Battles window (Phase 4 leftover)

Code: `game/scripts/ui/sandbox_ui.gd` (`_build_battles`, `bundled_battles`), `BattleMap.bundled_maps`, `main.gd`
(`open_map`, `pending_map`).
- **What**: a Battles button in the top bar opens a window listing the battles that ship (`data/scenarios/*.json`,
  not the regression set), each with its place and description, and the maps that ship by place and size. Start
  (or a double click) loads the battle the way Load does, or reloads the scene on the chosen map with no units
  (no demo battle, even on its own map). Until now a map other than the default needed `--map=` or a scenario file.
- **Lists from the files**: both lists are read from the folders at start, so a new map or scenario shows up
  without code changes; `run_tests.gd` checks every bundled battle parses and is on a map that ships.

## 2026-12-05: Phase 4 step 5, first real maps

Code: `tools/mapforge/make_map.py`; maps `game/assets/maps/budzisko_8km` and `suwalki_town_4km`; scenarios
`szypliszki_via_baltica.json` and `suwalki_west_end.json`.
- **One command per map**: `make_map.py --name N --lat --lon --size --place` runs every mapforge step for a box
  (heights, land cover and OSM, bare ground and layers, far terrain, preview), then the Terrain3D and Godot imports.
  `--place` names the map for the on-screen credits (`meta.json` `"place"`, which used to say "around Sejny" for
  every map). Then `--map=N` plays it. Peak memory 3.1 GB for 8 km, under `heavy`; about 2 minutes, most of it
  Overpass.
- **budzisko_8km** (54.272 N, 23.09 E; 8 × 8 km at 2 m): the Via Baltica (S61), the one expressway through the
  Suwałki Gap, from the junction at Szypliszki to the Budzisko border crossing into Lithuania. 1,741 buildings,
  1,015 roads, 806 woods, 228,057 trees; 43 % grass, 31 % trees, 22 % crops; 164 to 255 m.
- **suwalki_town_4km** (54.0991 N, 22.9279 E; 4 × 4 km at 2 m): central Suwałki (69,000 people). 8,227 buildings
  (91 % on WorldCover built-up cells), 4,325 roads, 77 rail lines, the Czarna Hańcza and Lake Arkadia. Its DEM tile
  (N54 E022, 31 MB) was the only download besides the OSM and WorldCover windows.
- **2 m cells for both**, like the Sejny map. The DEM is 30 m, so 4 m would lose no relief, but craters (2.5 m),
  trenches (3 m) and the simulation's houses and roads need the 2 m grid.
  - Size on disk: 230 MB for the 8 km map (heights 64 MB, Terrain3D regions 86 MB, colour map 26 MB, the 2 m layers
    16 MB each), 58 MB for the town.
  - BUILD_PLAN §9 planned maps outside the repo, shipped as map packs. They have been in Git LFS since v0.0.2 and stay
    there while they fit: GitHub Free gives 10 GiB of LFS storage and 10 GiB of bandwidth a month, the three maps are
    about 350 MB, and CI caches its LFS objects.
- **Load and draw** (offscreen, capped at 30 FPS): the 8 km map dresses in 0.5 s and draws in 1.0 to 1.9 ms of GPU
  time a frame (626 MB of VRAM); the town in 0.6 s and 1.4 ms (451 MB).
- **Far terrain**: `far_terrain.py --fit` shrinks the box to the DEM tiles in the cache instead of failing. Tile
  N54's south edge is 11 km from Suwałki, so its far terrain is 21.9 km across instead of 23 (no N53 download).
  The town's far cover scores badly (woods precision 0.13): roofs are as rough as woods, so the rest of the town
  past the map's edge is coloured as woods.
- **Paths on an 8 km map**: 40 random searches within 3.8 km of the centre found 36 ways. The four failures were all
  wheeled moves of 6 to 8 km across country, round the big forests, that ran out of cells (250,000). A search that
  runs out now goes again once with its heuristic inflated 2.5× instead of 1.2× (a rougher way, in far fewer cells):
  39 of 40, 59,000 cells and 8 ms a search on average; the Sejny and Suwałki maps 40 of 40. The last one, a 7 km
  wheeled move, still gives up. The unit then heads straight on and searches again every 3 s, so it gets there in
  stages. Hierarchical search over the roads (BUILD_PLAN) would settle it.
- **Morale has a ceiling**: in the first town runs, the last man of a 27-man platoon stood 40 m from the US platoon,
  a house between them, for 25 minutes, Steady. Quiet let a group's morale recover fully however few were left.
  Now a group under half its strength can't hold its morale above twice the share still in action: a fifth left is
  0.4 at most, shaken (it holds); under an eighth it breaks and can't rally.
  - The regression set still passes. Shattered attackers in the defence scenarios stop instead of walking on to the
    last man (red losses 25.5 → 22.5 in `defence_free_fire`, 24.9 → 22.0 in `defence_hold_fire`), so a few more
    runs end in a draw.
- **Battles** (20 runs each, both in CI's battle check):
  - `szypliszki_via_baltica`: a US mechanised platoon (4 Bradleys and their dismounts) and 2 Abrams on the rise at
    Szypliszki's western edge. A Russian tank company (10 T-90M), a BTR platoon carrying its squads and a motor rifle
    platoon attack 1.1 km up the fields from the forest. Red wins with 4 men in the village, Blue by holding
    20 minutes: Blue 55 %, Red 45 %, losses Blue 22 and Red 37. With a T-90 platoon (3) instead of the company,
    Red lost 53 of its 54 every time.
  - `suwalki_west_end`, Phase 3's open "company attack on a village": a Russian motor rifle company (81 men) and
    3 T-90M against a US rifle platoon and one Abrams in the western suburbs. Red wins with 3 men at the river; Blue
    wins when the company has lost 70 %, or by holding 25 minutes. Blue 60 %, Red 40 %. With two Abrams Blue won
    every time, with none it lost nearly every time: in the town the tanks decide it.
- **Starting a map**: the demo battle only starts on its own map; other maps start empty, looking at the middle.
- **Not done**: no map picker in the game (`--map=` or a scenario chooses); the far view colours towns as woods; one
  long wheeled search on the 8 km map still gives up.

## 2026-12-05: Phase 4 step 6, damage and field works

Code: `native/warsim/src/sim/works.rs`, `game/scripts/world/works_view.gd`, `game/scripts/ui/works_editor.gd`.
- **What**: OpenStreetMap shows places as they were before any war. A scenario's `"works"` put the war on them:
  - **Crater**: a bowl `radius_m` across (default 2.5 m, a 152/155 mm shell's), half as deep, with a raised lip.
    From 3 m, the broken ground round it stops wheels.
  - **Shell holes**: `count` craters scattered over a circle, 1.5 m up to `size_m`.
  - **Trench**: a cut about 3 m wide and `depth_m` deep (default 1.5), spoil heaped 0.5 m along both sides. Crossing
    it is slow on foot (0.5) and in a tank (0.35); wheels can't. It clears the woods it is dug through.
  - **Dragon's teeth** along a line: vehicles can't pass; soldiers climb through at 0.7.
  - **Ruins**: a share of the buildings whose middle is in a circle, which ones drawn from the work itself. They
    become rubble a third of their height: a new obstacle kind (3) that blocks sight and rounds like a building but
    isn't one for paths. Going: foot 0.45, tracked 0.3, wheels can't.
  - **Wreck**: a catalogue vehicle's hull (plus 0.5 m) as a 2 m obstacle, facing like a force.
  - **Minefield**: anti-tank (one per 40 m^2) or anti-personnel (one per 10 m^2) over a circle; `marked`, `laid_by`.
- **Order doesn't matter**: works go onto a copy of the terrain as it was before any of them, so the editor can add
  and take away any of them. The random parts are seeded from the work's own JSON, so a work gives the same craters,
  ruins and mines every time. A minefield keeps its state (which mines are gone, who knows of it) while it's
  unchanged.
- **Mines**:
  - They are checked after movement, for units moving faster than 0.2 m/s, through 4 m buckets.
  - Anti-tank: a mine inside a vehicle's hull rectangle always breaks its running gear and gets through the belly
    of a tracked vehicle 3 times in 10, a wheeled one 6 in 10.
  - Anti-personnel: a mine within 0.45 m of a soldier wounds that soldier. Others within 3 m may be wounded, and
    everyone within 12 m is suppressed. Vehicles crush them harmlessly.
- **Who knows**: the side that laid a field, both if it's marked, and a side that sets one off. Each side's known
  fields are marked on the route grid with a bit of their own. Route planning (`nav::plan`) treats them as
  impassable for that side; speed on the ground ignores them.
  - The marked-field regression found that flat maps had no route grid at all, so nothing could plan round a field.
    A map with minefields now always gets one.
  - `minefield_unknown`: a BTR column on a march through an unmarked field sets off 1.45 mines a run on average.
    The leading vehicles learn of it, and the rest of the column plans round. `minefield_marked`: the same field
    with signs costs 0 mines. The battle runner has a new metric, `mines`.
- **Drawing**:
  - Terrain3D's heights are copied from the simulation's over the ground a work changed. Its colour map turns brown,
    the more the deeper it's dug or the higher it's heaped. The old height and colour go back exactly when the work
    goes.
  - Dragon's teeth are two staggered rows of concrete pyramids, 1.7 m apart.
  - Wrecks are the vehicle's model in the burnt material.
  - Ruined buildings: MapDressing now keeps its buildings per 512 m tile and rebuilds a tile when its ruins change.
    A ruin's walls are broken off at a fifth to a half of the building's height, blackened, round a heap of rubble.
  - Minefields: red warning triangles every 15 m round the marked ones. While the works editor is open, every
    field gets a ring and its live mines are shown. Otherwise only the fields the viewing side knows get a ring
    (both sides' in the all-seeing view).
  - Mines going off flash and throw up earth (event code 5), big for anti-tank and small for anti-personnel.
- **Editor**: the top bar's Works button opens a list (Delete selected, Delete all) and a form.
  - The Commander gained tools beside the trigger editor's area painting:
    - A click places a crater, or a wreck, which faces the way it's dragged.
    - Press at a centre and drag out for shell holes, ruins and minefields.
    - Drag along a line for trenches and teeth.
  - Shift keeps placing. Ctrl+Z / Ctrl+Y undo and redo works (as the JSON before and after), and Save writes them
    into the scenario.
  - Godot reads every JSON number as a float and would write counts back as `30.0`, which serde refuses for an
    integer. The editor sends whole numbers as integers.
- **Showcase**: `data/scenarios/sejny_outskirts.json`, a platoon in a trench along the western edge of Sejny
  behind teeth and a marked anti-tank field, the fields cratered, the nearest streets ruined, two wrecks in front.
- **Cost**: its 11 works draw in 18 ms at load (1,463 ground samples, 226 teeth, 15 ruins). An edit redraws only
  the ground of the works that came or went, then re-uploads Terrain3D's height and colour maps.
- **Not done**:
  - ~~Trees stay standing in a trench dug through woods~~ (fixed after v0.4.0: `MapDressing.set_cleared` takes out
    the trees within 2 m of a trench's line, and puts them back when the trench goes).
  - No barbed wire, and no anti-tank ditch beyond a deep trench.
  - Shelling during a battle doesn't make craters.
  - ~~A trench gives no cover of its own~~ (fixed after v0.4.0: men stand to on its fire step and duck in it,
    see "a trench's fire step").

## 2026-12-04: Phase 4 step 4, far terrain round the map

Code: `tools/mapforge/far_terrain.py`, `game/scripts/world/far_terrain.gd`.
- **What**: the country round the map, 23 × 23 km, so the world doesn't stop at the playable edge. It comes from
  the Copernicus DEM tile already cached for the map (no new download), reprojected to the map's grid and
  averaged to 64 m cells. The DEM is a surface model, so woods and villages are part of it; at a distance that
  reads as their bulk. Past its rim a skirt falls 120 m over 8 km into the haze.
- **Colours** (`far_cover.u8`) come from the DEM alone:
  - Water is where the DEM is dead flat (Copernicus levels its lakes).
  - Woods are where the surface is rough and stands over its morphological opening (what's left when blocks
    narrower than about 1 km are taken off).
  - Against the map's own WorldCover window, woods score 0.71 precision and 0.62 recall. Water's 0.41
    precision is lake-edge wetland, which looks right from afar.
  - Colours fade into one haze colour over the last 2.5 km. The sky below the horizon is tinted to match, so the
    land has no hard rim.
- **The seam**: Terrain3D, with nothing drawn outside its regions (`world_background` NONE), leaves out a strip
  along the edge of its data. Far from the camera that strip is one LOD cell wide (up to about 128 m), as holes
  and as cliffs dropping to height 0 where its interpolation reads past the data. The first far mesh showed those
  cliffs as a grey wall round the map.
  - The far grid is now lined up with the map's edges, with a hole one cell wider than the map.
  - A **collar** (`far_collar.f32`, 16 m grid) fills the band from the map's edge 256 m inwards. Each point is the
    lowest map ground within 16 m, less 0.3 m, so no part of it can stand over the map's ground (checked in the
    tests at every corner and triangle centre). It is coloured from the map's land cover.
  - Fans join the collar's edge points to the far grid's ring, so the mesh has no cracks. The test checks that
    every edge is shared by two triangles, except on the outer rim and the collar's inner rim.
  - The skirt is a surface of its own. Godot smooths normals across every point at one place within a surface,
    so it picked up the far grid's bumps as streaks.
- **Cost**: about 200,000 points and 280,000 triangles in two draws, built in GDScript in about 300 ms at load. GPU time per
  frame (RTX 5080, Xvfb) is the same within noise (high view 0.93 ms against 0.94 ms with `--no-far`; overview
  1.03 ms against 1.08 ms), as it replaces Terrain3D's flat background. `--no-far` leaves it out.
- **Not done**: the optional 3D Tiles globe. Streaming photogrammetry needs an access token in every copy of the
  game, and the far terrain already fills the view. Land cover from WorldCover for the far ring would beat the
  DEM-only colours, but needs a wider download than the map's window.

## 2026-12-04: Phase 4 step 2c, roads, water, bridges, barriers and power lines on the map

Code: `game/scripts/world/map_dressing.gd`; water levels in `tools/mapforge/ground.py`.
- **Roads**: OSM roads for vehicles and tracks (467 on suwalki_4km) as strips 2 to 14 m wide (OSM width), every
  4 m along. Each edge sits 0.16 m (paved) or 0.12 m (dirt) over the ground under it, so a road over a dirt track
  wins where they meet. Asphalt grey, or dirt brown for tracks and unpaved surfaces. Footpaths are left to the
  colour map's tint. One mesh per 512 m tile, drawn to 2.5 km, casting no shadows.
- **Bridges** (9, three of them road bridges): a concrete deck in a straight run between the ground at the way's
  two ends (never below 0.3 m over the ground between), with a 1 m parapet on each side and piers every 15 m where
  the ground falls more than 1.5 m below.
- **Water**: lakes, ponds and reservoirs are flat surfaces at a level that ground.py stores on each area in
  features.json.
  - The DEM under water isn't flat (small ponds vary about 1 m; lake shores ramp up a few metres), so the level is
    the bare ground's 80th percentile inside the area plus 0.15 m.
  - It is capped at the lowest point of the shore plus 0.25 m, so no slab floats over dry land (checked in the
    Godot tests).
  - Rivers 3 m or wider are strips 0.2 m over the ground; ditches are left to the colour map.
  - The material is dark, glossy and opaque, lit by the sky's reflections. No transparency, so there's no sorting
    to get wrong.
- **Barriers**: walls (0.35 m thick, stone), hedges (0.9 m, green) and fences (a sheet with posts every 3 m) along
  their OSM lines, at their OSM height or 1.8, 1.6 and 1.2 m, drawn to 1.2 km.
- **Power lines**: a lattice-pylon stand-in at each OSM tower node on the map, with three wires sagging 3 % of the
  span. One line runs 17 km past the map's edge, so every line is clipped to the map first. Roads, rivers and
  barriers are clipped too, as OSM ways run on past the edge.
- **Cost**: building it all takes about 200 ms at load (100 ms before). GPU time per frame (RTX 5080, Xvfb):

  | View | With dressing | Without |
  |---|---|---|
  | overview | 1.39 ms | 1.32 ms |
  | over the Sejny basilica | 1.77 ms | 1.23 ms |
  | lakes south-west of town | 1.60 ms | 1.42 ms |

- **Tests**: the Godot tests count every road, bridge, lake, river and barrier, and check that no water sits above
  its shore. A script that failed to compile used to skip its tests and still print `TESTS OK`, so CI now also
  fails on any `SCRIPT ERROR`.
- **Not yet**: no road junctions or kerbs (strips just overlap), no water animation or shore foam, and power lines
  and walls don't block anything in the simulation.

## 2026-12-04: Phase 4 step 3b, moving round buildings, woods and water

Code: `native/warsim/src/nav.rs` (nav grid, A*), `sim/paths.rs` (units), `move_formation` / `plan_way` in
`sim/orders.rs` (groups); the going layer in `tools/mapforge/ground.py`.
- **Data**: `going.u8`, one byte per height sample: 0 open, 1 road, 2 track, 3 water, 4 wetland.
  - Roads are OSM roads for vehicles widened to about 6 m; tracks are OSM tracks and unpaved roads. Footpaths count
    as open ground. Roads win over water (bridges) and wetland (causeways).
  - Water is OSM water areas, rivers 3 m or wider and WorldCover water. Wetland is OSM wetland and WorldCover
    wetland.
  - Woods and trees are cleared off roads and tracks, so a forest road is an open lane for sight and fire too
    (suwalki_4km: 404 fewer trees; heights and the colour map unchanged).
  - suwalki_4km: road 2.1 %, track 0.3 %, water 3.6 %, wetland 1.4 %.
- **Nav grid**: the obstacles and going joined into one class byte per 4 m cell (2 x 2 height samples).
  - Buildings, water and wetland need more than half the cell, so 4 to 6 m gaps between houses stay open.
  - Any road or track sample makes the cell road or track.
  - Woods count from half the cell.
- **Speed** as a share of a unit's cross-country speed (0 stops it):

  | | open | road | track | woods | tall woods (8 m+) | wetland | building, water |
  |---|---|---|---|---|---|---|---|
  | foot | 1 | road/off-road (1.2) | same | 0.75 | 0.75 | 0.6 | 0 |
  | tracked | 1 | road/off-road | halfway | 0.35 | 0 | 0.4 | 0 |
  | wheeled | 1 | road/off-road (2.5 for a BTR) | halfway | 0 | 0 | 0.2 | 0 |

  Units also go at that speed: a BTR on a road does its road speed. Nothing steps into a cell that stops it; it slides
  along the edge instead (a unit placed inside a building may walk out).
- **Paths**: 8-way A* over the nav grid, with no cutting of blocked corners. The heuristic is inflated by 1.2:
  much faster, and rarely a longer path.
  - The cell path is straightened: from each point it goes on to the furthest later point that the straight line
    reaches over ground no slower than the path's own, so road paths stay on the road.
  - A goal inside a building ends at the nearest open cell on the side the unit comes from.
- **When units search**: only when the straight way is blocked, or crosses slow ground for more than 40 m, or the
  move keeps to roads. They check again every second, and search again when the goal moves more than a fifth of the
  distance. Searches draw on a budget of 40,000 cells a tick (bursts of up to 300,000) and at most 250,000 cells
  each.
  - On suwalki_4km, 40 random long searches (foot and BTR, some keeping to roads) all found a way, at 18,700 cells
    and 2.1 ms a search on average. The smoke battle searched 13 paths.
- **Groups**: the formation anchor plans its way to each route point for the group's most restricted member
  (wheeled over tracked over foot).
  - A member whose slot is in ground it can't enter, or cut off from the anchor, falls in behind the anchor on its
    trail: a tank line closes into a file round a wood and opens out beyond.
  - A column follows the anchor's trail round bends instead of lining up straight behind it.
  - The anchor goes at the slowest member's pace over the ground under it, up to 43 km/h on roads.
- **Roads are opt-in**: a move task's `"roads": true` keeps to roads where they're quicker; otherwise routes head
  straight for each point and only go round what's in the way. Making road columns the default sent the Sejny convoy
  along a road east of its route, past the ambush, and the ambushers (holding fire until the trigger) died without
  firing. Scenario authors place route points; the march follows them.
- **Cover**: the cover search skips buildings and water and counts partial concealment in woods.
- **Not yet**: units don't go into buildings, there's no road graph for long marches beyond what A* gives, and the
  in-game editor can't set `roads` on a drawn route.

## 2026-12-04: Phase 4 step 3a, woods and buildings in the simulation

Code: `Heightfield::set_obstacles` / `obstacle_at` / `see_through` in `native/warsim/src/heightfield.rs`; obstacles in
`tools/mapforge/ground.py`; spotting in `sim/sensors.rs`; rounds in `update_projectiles`.
- **Data**: `obstacles.u8`, one byte per height sample: the kind in the top two bits (open, woods, building) and the
  height in whole metres.
  - Woods are tree cells with at least 3 m of canopy, at the canopy's height: 13 % of suwalki_4km.
  - Buildings are burned in from OSM footprints at OSM heights (1.8 %), since single houses don't show in the 30 m
    surface model.
  - The battle runner and the game load it when a map has one.
- **Line of sight** becomes a visibility from 0 to 1:
  - 0 when the ground or a building is in the way;
  - 1 less the share of 30 m of woods crossed below the canopy, so 30 m of trees blocks it;
  - views over the canopy or a roof are clear.
  - `line_of_sight` (blasts, cover, the sensors' first check) asks "does anything get through".
- **Spotting**: detection is multiplied by the woods visibility squared. A rifleman 10 m inside a wood took more
  than 1.5 times as long to be spotted from 200 m over 20 seeds, and 50 m in he wasn't seen at all. Smoke keeps its
  own rule (only thermal sights see through).
- **Rounds** stop on buildings. Below a wood's canopy each metre has a 1 % chance of hitting a trunk, so about 100 m
  of woods on average. High explosive bursts where it strikes. In one run of the Sejny convoy, 172 rounds ended on
  buildings or trees, against 729 in the ground.
- **Cost**: 20 runs of the demo take 1.8 s instead of about 1 s; each line-of-sight step now reads the obstacle
  grid too.
- **Not yet**: units still walk and drive through buildings and woods at full speed (pathfinding and going through
  woods are next), and nobody takes cover behind a building on purpose.

## 2026-12-04: Phase 4 step 2b, trees and buildings

Code: `game/scripts/world/map_dressing.gd`; the tree list in `tools/mapforge/ground.py`.
- **Trees**: mapforge places one about every 7 m, jittered, on WorldCover tree cells where the canopy is over 3 m.
  Each is 85-125 % of the local canopy height, 4-32 m. They go in `trees.f32` (x, z, height), and the map's
  `meta.json` counts them: 44,236 on suwalki_4km.
  - Making the list in numpy keeps a million-cell loop out of the game's load.
  - In the game, about two in three are cone conifers and the rest round broadleaves, all low-poly stand-ins.
    They're shaded by instance colour, in one MultiMesh per kind per 512 m tile, and fade out beyond 1.8 km.
- **Buildings**: every OSM footprint (2,198) is extruded from 0.3 m below the lowest ground under its corners to
  its height. Walls get outward normals from the outline's winding, and the roof is flat (triangulated outline),
  in plaster and roof colours. One mesh per 512 m tile, drawn to 4 km.
- **Cost**: building everything takes about 100 ms at load. GPU time per frame on this RTX 5080, from the
  viewport's own measurement:
  - looking into the forest: 2.53 ms (1.23 ms without dressing);
  - over the town: 1.65 ms (1.46 ms without).
  - Weaker cards may need fewer trees; `--no-dressing` leaves them out for comparison.
- **Benchmarks** now report `gpu_ms_avg` / `gpu_ms_p99`. Under Xvfb the frame rate is held near 33 FPS by copying
  each frame to the virtual screen, so only the GPU time says anything there.
- **Found in screenshots**:
  - Vertex colours are read as linear unless the material says sRGB; the trees came out mint green.
  - Packed arrays are values in GDScript; appending through a dictionary of them placed no trees at all.
- **Not yet**: road and water meshes (both are only painted on the ground), walls and fences, power lines,
  bridges, pitched roofs, and units walking through buildings (the sim doesn't know them yet: step 3).

## 2026-12-04: Phase 4 step 2a, bare ground and a ground colour map

Code: `tools/mapforge/ground.py`; colour maps in `game/tools/import_heightmap.gd`.
- **Why**: the Copernicus DEM is a surface model, so forest canopy and roofs were part of the "ground". Woods stood
  as flat-topped mesas, and trees and buildings placed on top would float.
- **Bare ground**:
  - Cells that aren't ground are WorldCover trees, OSM woods and OSM building footprints, widened by 4 m to catch
    canopy edges: 31 % of suwalki_4km.
  - They're filled from the open ground around them with a pull-push pyramid, relaxed at every level so the coarse
    cells don't show as steps, then smoothed. The result is never above the surface it came from.
  - The first version relaxed only at the end; it left flat square blocks under the big forest.
  - The original surface stays in `build/cache/dsm/`, so the step can run again. `meta.json`'s check points now
    give the ground's height (the terrain import compares against them).
- **Canopy**: `canopy.u8` keeps what was taken off, in quarter metres: 9.2 m on average under trees, up to 37 m. It's
  for line of sight through woods (step 3).
  - Single houses barely show in a 30 m model (0.3 m on average), so buildings will need their own footprints and
    heights.
- **Colour map**: `colour.png`, one RGBA tint per height sample, becomes Terrain3D's colour map at import.
  - Grass is white (the texture's own look). Fields are yellower, forest floor darker, built-up greyer and water
    blue.
  - Paved and dirt roads and water are drawn on top, with a little grain.
  - The in-game credits now name WorldCover and OpenStreetMap, and the manifest lists the new files with their
    sources.
- **Effect on battles**: the demo is fought on open ground and stays within its ranges. Until the sim knows woods
  (step 3), canopy no longer blocks line of sight.

## 2026-12-04: Phase 4 step 1, mapforge land cover and OpenStreetMap features

Code: `tools/mapforge/map_features.py`, preview and check `preview_features.py`, offline tests `test_map_features.py`.
- **Sources**, free and without accounts, cached in `build/cache/`:
  - OpenStreetMap through the Overpass API: one query for the map's box plus 100 m. 3.5 MB for the 4 km Sejny
    map. Busy-server answers (429, 502, 503, 504) are retried with growing waits. Requests carry a generic client
    name.
  - ESA WorldCover 2021 (10 m): only the map's window, read from the public cloud-optimised GeoTIFF with HTTP
    range requests instead of downloading the 3° tile.
- **Package** next to the heightmap:
  - `landcover.u8`: WorldCover classes on the map's grid at 4 m, nearest class.
  - `features.json`: OSM in map metres (x east, z south): roads with widths by type, rails, buildings with
    heights (from `height`, or levels × 3 m + 2 m, or a default by type), water areas, waterways with widths,
    walls, fences and hedges, power lines, woods and land use.
  - `ATTRIBUTION.txt`.
  - `meta.json` gains the land-cover grid, class shares and feature counts.
  - Licences: the features are a derived ODbL database and the land cover is CC BY 4.0. The manifest now lists
    each file of the map with its own source.
- **suwalki_4km**:
  - 786 road segments, 2,198 buildings (most of Sejny is in the box), 145 waterways, 30 water areas, 121 woods.
  - Land cover: 45 % grass, 22 % trees, 22 % crops, 8 % built-up.
- **Checks**:
  - In the preview, buildings sit on built-up cover, and roads, streams and lakes line up with the land cover.
  - 73 % of buildings stand on built-up cells. The rest are mostly lone farm buildings too small for WorldCover's
    10 m classes.
  - The offline tests check the projection's directions (north is -z, east is +x), heights and multipolygon
    outer rings.
- These files aren't in game builds yet; the game will load them in step 2.

## 2026-12-04: Phase 3 step 6, spectator v1

Code: `game/scripts/ui/rts_camera.gd` (follow, orbit, free flight), `game/scripts/ui/spectator_overlay.gd`, the
binding's `side_summary`.
- **Keys**:
  - T follows the first selected unit; the focus eases onto it, and panning hands control back.
  - O turns a slow orbit on or off; it works with follow.
  - C switches to a free camera: WASD flies along the view (faster the higher it is), Q/E turns, R/F looks up and
    down, the wheel climbs and descends, and middle-drag looks around. C again returns to orbiting what's straight
    ahead.
- **Slow motion**: 0.1× (key 0, and a button). Keys 1 to 4 still mean 0.25×, 1×, 2×, 4×.
- **Overlays**:
  - L labels the 60 units in action nearest the camera (within 900 m, hidden by fog of war as their markers are)
    with name and activity, above their map marker.
  - I shows each side's units in action out of those placed, fighting, vehicles left and rounds fired.
- Ctrl shortcuts no longer reach the game's single-key commands (Ctrl+C was also switching to the free camera).
- Found by looking at the screenshots, not by the tests: a Control sized by `set_anchors_preset` alone keeps zero
  offsets and draws from the corner. The status panel sat cut off at the top left until it used
  `set_anchors_and_offsets_preset`.

## 2026-12-04: Phase 3 step 5, editor tools (second part): triggers in the game

Code: `game/scripts/ui/trigger_editor.gd`; area painting in `commander.gd`; `Sim::add_trigger` / `remove_trigger` and
the `describe` / `areas` helpers in `sim/triggers.rs`.
- **The Triggers button** opens a panel on the right. It lists the battle's triggers in words ("Red at the bridge:
  1 red in a 40 m area → "Red is at the bridge""), greyed once fired, and has Delete.
- **The form** builds one trigger:
  - When: at a time, Blue or Red entering a painted area, a flag set, or a named force's losses ("convoy 50").
  - Then: a message, a flag, a named force told to fire at will or hold fire, or the end of the battle (Blue,
    Red, draw).
  - Unknown force names are refused when added, as when a scenario loads.
- **Area painting**: after "Paint the area", press at the centre and drag out the radius. While the panel is open,
  areas are drawn as circles on the ground in their side's colour, faded once fired.
- **Naming**: the panel names the selected unit's group, so triggers (and scripts' `mount`) can refer to it.
- Saved scenarios keep the triggers added this way (a snapshot keeps triggers that can still fire).
- The unit inspector hides while the panel is open; both live on the right.
- **Not in the game yet**: combined conditions (all / any / not), several actions per trigger, and orders or reserves
  given by triggers. Those still need the scenario file.

## 2026-12-04: Phase 3 step 5, editor tools (first part)

Code: `native/warsim/src/sim/editing.rs`; editing in `game/scripts/ui/commander.gd`; inspector in `sandbox_ui.gd`.
- **Removing units**: `Sim::remove_units` takes units (and their riders) out. They leave their group and its counts,
  aren't casualties, and are parked far under the map, so no wreck or body shows. Unit indices stay valid.
- **Undo and redo** (Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z) cover placing from the palette, Delete, paste and turning.
  - Undoing a removal puts the units back in their own groups. They come back as new units, so the history keeps
    their new ids.
  - Redoing a paste makes new groups again.
- **Copy and paste** (Ctrl+C, Ctrl+V): unit records (type, side, place, facing, group) copied and pasted centred on
  the mouse. Each group copied becomes a new group.
- **Turning** (`[` and `]`): the selection turns 15° about its centre, facings included.
- **Placing with a facing**: press where the unit or formation goes and drag toward where it should face. A plain
  click still uses the side's default facing.
- **Drawn routes**: right-drag lays waypoints every 15 m. Every selected unit follows them at its place in the
  group. A plain right click still moves, and Shift adds to the queue.
- **Unit inspector** (right side, for the first selected unit, refreshed four times a second): type and side, what
  it's doing, wound, stance, morale and suppression, rules and group, rounds left per weapon and load, vehicle
  damage, seats.
- **Not done yet** in this step: painting areas (for triggers or placement) and editing triggers in the game.
- The UI test (72 checks, headless) waits real time where the game refreshes on a real-time clock: headless frames
  are so quick that 20 frames could be over before a 0.2 s refresh. The test also reports the frames it used
  (430 of CI's 9000).

## 2026-12-04: Phase 3 step 4, saving and loading scenarios; ORBATs from squad to company

Code: `Scenario::snapshot` / `to_json` and `spawn_force` in `native/warsim/src/scenario.rs`; ORBAT `subunits` in
`catalogue.rs`; Save / Load in the game's top bar; `--scenario=PATH`.
- **ORBATs nest**: an ORBAT can have `subunits`, placed side by side across its frontage, each its own group. Its own
  `units` then form a headquarters 120 m behind. New templates:
  - US: rifle squad (9), tank platoon (4), rifle company (3 platoons), tank company (3 platoons and 2 HQ tanks).
  - Russia: motor rifle section (7), tank platoon (3), dismounted motor rifle company (3 platoons), tank company
    (3 platoons and 1 HQ tank).
  - The palette shows each ORBAT's full count.
- **A force can be several groups** (a company): its name, rules, mode and orders go to each. Each group's moves are
  shifted by where it stands in the force, so the platoons keep their places instead of converging on one line.
  Triggers act on every group of a named force (losses count them together).
- **Forces given unit by unit**: `units: [{unit, at, facing_deg}]` makes one group of exactly those units. That's
  how saves record whatever was placed in the game.
- **Snapshot**:
  - Each group becomes a force of its units where they are now, with its order, the rest of its script (the current
    move cut to the points not yet reached), rules, name and mode.
  - Riders become forces `mounted_in` their carriers' group, which gets a name if it had none.
  - Reserves stay reserves. Triggers that can still fire are kept; flags already set come back as triggers that set
    them at time 0.
  - Wounds, suppression and ammunition used aren't kept.
  - A round trip restores every unit to the metre, riders in their carriers.
- **Game**:
  - Save writes the battle as it stands to a JSON file (dialogs open in `user://scenarios`).
  - Load starts a battle from a file by reloading the scene with it, as `--scenario=PATH` does at startup.
  - Only scenarios on a real map can be played in the game; flat ones are for the battle runner, and the game says
    so.

## 2026-12-04: Phase 3 step 3, mixed mode

Code: `AfterOrders` and `Sim::set_group_mode` in `native/warsim/src/sim/orders.rs`; force `strict` and `after_orders`.
- **Scripted, then automatic**: `after_orders` says what a force does when its script runs out. `hold` (the
  default) stays and fights where the script left it. `advance` hands over to the group tactics: line abreast,
  bounding overwatch, assault.
- **Defends itself as its ROE allows**: scripted units fire on what they see while following the script.
  Non-strict groups also react: they go to ground when pinned, crawl to cover, break and rally, and pull back at
  their ROE casualty limit; their script resumes afterwards.
- **Strict**: a `strict` force keeps to its script whatever comes in. Its soldiers aren't slowed by suppression
  or stopped when pinned, don't look for cover, and its group never breaks or pulls back. Its fire still follows
  its ROE. Meant for staged set pieces. In the test, a strict column under fire from 350 m pressed on 40 m and more
  further than a normal one, which went to ground.

## 2026-12-04: Phase 3 step 2, triggers, flags and actions

Code: `native/warsim/src/sim/triggers.rs`; scenario `triggers` and force `reserve`; messages, timeline and result
in the game.
- **Conditions**: `time_s`; `area` (at least `count` units of a side inside a circle); `losses` of a named force;
  `detected` (the other side saw a unit of the named force in the last 10 s); `fired` (the named force has fired);
  `flag`; and `all` / `any` / `not`.
- **Actions**:
  - `set_flag`.
  - `roe` (a named force's rules, field by field).
  - `orders` (replace a named force's script).
  - `activate` (bring in a `reserve` force, which isn't spawned until then).
  - `message`.
  - `end` (a winner, or a draw).
- **Firing**: a trigger fires once, or with `repeat` every time its condition goes from false to true. Scripts can
  wait for a flag (`until: {"flag": ...}`), which is how separate forces act together.
- **Checks at load**: triggers may only name forces that exist, `activate` only reserves, and reserves need a
  name. An action that still fails at run time (e.g. orders a script refuses) goes to `Sim::trigger_errors` and
  the battle carries on.
- **Spawning**: forces are spawned by `scenario::spawn_force`, shared by scenario loading and `activate`. Carriers
  are spawned before their riders whatever the file order.
- **Battle runner**: a battle ended by a trigger stops there, and its verdict is the result.
- **Game**: a fired trigger's message shows across the top for 8 s, and the timeline at the top right lists the
  last eight triggers with their game time. An `end` shows the result and stops the clock.
- **Regression**: `triggered_ambush`. The ambush holds fire until the column's head enters the kill zone, then a
  trigger frees it: first shot at about 346 s, and Blue wins every run.
- **Testing while a game runs**: `tools/offscreen.sh` now refuses to start a GPU run while another program holds
  over 4 GB of video memory. I had been running offscreen tests during a game (14 GB of VRAM in use), and one
  aborted out of video memory inside Terrain3D. The UI test runs with `godot --headless` instead, without the GPU.

## 2026-12-04: Phase 3 step 1d, fire-control error for vehicle guns

Code: `SimConfig::vehicle_aim_error` (0.35 mrad) in `native/warsim/src/sim/mod.rs`; test
`tank_guns_hit_most_but_not_all_first_rounds_at_3_km`.
- **Model**: every vehicle shot gets a one-sigma error of 0.35 mrad on top of its gun's dispersion. It stands for
  ranging, cant, crosswind, boresight and ammunition temperature, and is 1.5x on the move. Before, dispersion alone
  (0.15 mrad for the 120/125 mm guns) gave nearly every first round a hit at 3 km.
- **Calibration**: an Abrams' first round at a T-90M head-on at 3 km now hits 77 % of the time over 40 seeds
  (95 % before). Published figures for modern fire control against a tank-sized target at that range are roughly
  50-90 %. A side-on tank is a bigger target and is hit more often.
- **Effect**:
  - Bradleys against T-90Ms: 40 % Bradley wins (was 5 %), 1.2 tanks lost per run.
  - Abrams against Kornet teams: 40/50 with 10 % draws (was 100/0).
  - The tank duel stays near even (40/60).
  - Two T-90Ms against a platoon beyond anti-tank range now time out a quarter of the time, because their guns
    take longer to find soldiers at range (expected ≥ 60 % instead of ≥ 90 %).
  - The demo leans 20/80 to Red.

## 2026-12-04: Phase 3 step 1c, guided missiles

Code: `steer_missile` / `over_target` in `native/warsim/src/sim/mod.rs`, tests in `sim/missile_tests.rs`; catalogue
`tow_2b`, `9m133`, `tow_launcher`, `kornet`, `ru_kornet_team`, ORBAT `ru_atgm_section`.
- **Command guidance**: ammunition with `guided` flies at `speed_mps` (TOW-2B 200, Kornet 250) and turns toward
  its target's current position at up to `turn_g` each tick, with no drag or drop.
  - It needs its gunner in action, not pinned, and still able to see the target. Lose any of that and guidance is
    gone for good: the missile flies on ballistically and misses anything moving.
  - The gunner's launcher is busy until the missile arrives.
- **Top attack** (TOW-2B): it aims 2 m above the target's roof and fires down into the roof when it passes over
  it, so a hit is on the roof whatever the angle. 400 mm can't get through a T-90M's turret front but does through
  its roof.
- **New**: weapon class `atgm` (4 s lay), mount kind `missile`. The Bradley carries a twin TOW launcher (2 ready,
  5 stowed, a minute to reload). Russia gets a Kornet team, two men drawn as one soldier, slow on foot.
  Missiles show a white flare.
- **Alert stance**: soldiers holding a position now lie down once their side has seen an enemy in the last 20 s.
  Before, they stood in the open until engaged, so an Abrams' thermal sight found a Kornet team at 3 km in seconds.
  The defence scenarios moved a little toward the defenders.
- **Regression**:
  - `tanks_vs_kornets`: two Abrams advance on two Kornet teams. The teams fire at about 2.9 km in self-defence, but
    the tanks' high explosive kills the gunners during the 11 s flights, so Blue wins every run. That's the real
    weakness of command guidance.
  - `bradleys_vs_tanks`: four Bradleys hold against two T-90Ms. A TOW at 3 km takes 15 s; the tanks' darts take
    2 s, so Red wins 95 %, with TOWs killing 0.6 tanks per run.
- **Known issue** (fixed in step 1d): tank guns hit nearly every time at 2-3 km.

## 2026-12-04: Phase 3 step 1b, troop carriers

Code: `native/warsim/src/sim/carriers.rs`, `mount` / `dismount` in `sim/orders.rs`; catalogue `m2a4_bradley`,
`btr_82a`, `m242`, `2a72` and their ammunition; ORBATs `us_mech_platoon_*`, `ru_btr_platoon_*`.
- **Carriers**: unit classes `ifv` and `apc` with `passengers` seats (Bradley 6, BTR-82A 7), autocannons (new weapon
  class, 1.5 s lay) firing darts at vehicles and high explosive at infantry. The Bradley's TOW waits for guided
  missiles. Armour is rough open-source estimates: the Bradley with its reactive tiles shrugs off RPGs from the
  front, the BTR stops rifle fire and little else.
- **Riding**: a rider is hidden, can't fire, be seen, be hit or be caught in a blast (riders are left out of the
  spatial grid), and moves with its carrier. Getting in: within half a length plus 3 m of a carrier going under
  1 m/s. Getting out: one soldier every 0.5 s once stopped, behind the vehicle in rows of three. An immobilised
  carrier unloads.
- **Damage**:
  - Carriers have a troop compartment at the back, engine at the front.
  - Spall into the compartment wounds each rider with a 40 % chance, and sets fuel alight 25 % of the time.
  - A knocked-out carrier lets its riders bail out (each 25 % hurt, all heavily suppressed); a catastrophic kill
    kills them all.
- **Overmatch**: spall now scales with how far a penetration exceeds the armour: reach 4.5 to 7.5 m, cone 30° to
  45°. Before, an 84 mm shaped charge through a BTR's 10 mm side did no more than a dart barely through a tank's
  front, so AT4 hits almost never stopped a BTR (0.2 kills per run). Now it's 1.1 per run. Tank side and rear hits
  got deadlier too; the tank duel is unchanged (frontal hits), and the demo now leans further to Red (85 %).
- **Scripts**: forces get a `name` and `mounted_in` (start inside the named force's carriers, filled in turn; an
  error if they don't fit).
  - `mount` sends each soldier to the nearest named carrier with a seat left.
  - `dismount` on a carrier group stops it and empties it; on a rider group, it gets them out.
  - A group with members still riding waits with its script. The first version started the riders' move as soon as
    the first man was out, so only he and the next two out moved.
- **Regression**: `convoy_ambush`. Three BTRs with their squads drive into a US platoon holding fire to 250 m, 150 m
  from the track.
  - The platoon opens up at about 80 s and knocks out about one BTR per run.
  - The convoy stops, unloads and wins: on open ground the 30 mm high explosive breaks the platoon within half a
    minute. Cover comes with real maps (Phase 4).
- **Game**: stand-in models `ifv_generic` and `apc_generic` (`standin_vehicle.py --wheeled` for 8x8s). M sends
  selected soldiers into the nearest carrier with a seat, U unloads selected carriers. Riders can't be selected and
  aren't drawn. The panel shows a carrier's seats taken.

## 2026-12-04: Phase 3 step 1a, order queues

Code: `native/warsim/src/sim/orders.rs`; scenario `orders`; Shift + right click in the game.
- **Tasks**: `move` (a route of points, in a formation), `hold`, `advance` (hands over to the group tactics) and
  `roe` (changes the rules, then goes straight on). Any task can end early with `until`: `{"after_s": N}`,
  `"contact"` (someone in the group engaging, or shot at in the last 10 s) or `{"losses": share}`. A move ends on
  arrival; when it's the last task, the group holds where it ends.
- **Group scripts and unit scripts.** A scenario force's `orders` script its group. A unit given an order of its own
  (in the game, or `Sim::order`) leaves the group's script, and Shift + right click builds that unit's own route. A
  broken or withdrawn group drops out of its script; once it rallies, it starts its current task again.
- **Formations on the move**: line, column (6 m apart on foot, 50 m for vehicles) or wedge, around an anchor that
  walks the route at 85 % of the slowest member's pace and waits while anyone is more than 15 m (vehicles 60 m) out
  of place.
  - The first version put the anchor at the group's centre with every slot behind it, so a platoon in line took
    140 s to form a column.
  - Now the formation is centred on the group, each member gets the slot nearest it (sorted across the direction
    of travel, or along it for a column), and soldiers more than 10 m out of place run. Forming up takes about
    40 s.
- **Regression**: `column_ambush`. A Russian platoon marches south in column, returning fire only, past a US platoon
  holding fire to 250 m. The column marches for about 140 s until the US platoon opens up, then attacks and breaks:
  Blue wins every run, with Red losing 14 and Blue 2.
- **Game**: selected units show the route they still have to go (one line per shared route). The UI test can save
  what it saw with `--ui-shots=DIR`. Its sound check now spawns its own enemy rifleman instead of relying on one
  left from earlier checks.
- Also: Rust had been removed from the dev PC by a cleanup in another session; reinstalled rustup with the pinned
  1.98.1 toolchain (`rustup toolchain install` in `native/`).

## 2026-12-04: Phase 2 step 7, group AI

Code: `native/warsim/src/sim/group_ai.rs`; target value in `update_targets` (`sim/mod.rs`).
- **Tactics** for a group of two or more on `advance`, chosen every tick from the nearest enemy:
  - Travelling (no contact): a line abreast, 8 m apart on foot and 40 m for vehicles.
  - Bounding overwatch (shot at in the last 10 s, or anyone engaging): alternate bounds. One half runs to a line 40 m
    past the group's most forward member while the other half lies prone and covers; they swap when 70 % have
    arrived, or after 45 s.
  - Within 150 m: assault if the enemy group is shaken, broken or mostly pinned. Stop and fight it out if anyone is
    engaging or being shot at. Otherwise keep closing, because nobody can see anybody yet.
- **Bound lines are fixed points** set when each bound starts. The first version measured them from the group's
  centre every tick, so the goal moved away as the movers advanced; together with crouch-walking, 400 m took 15 min.
  Rushes are at a run (1.8×), crouched only if rounds are close.
- **Target value** (multiplies the squared distance, lower is first): vehicles 0.25 (for weapons that can hurt them),
  a group shooting at us 0.5, machine gunners and anti-tank teams 0.6, prone targets 1.5, pinned targets 1.3.
- **Defend and withdraw** were already there: holding soldiers go prone and look for cover (step 3), and groups pull
  back at their ROE casualty limit or run when broken (steps 3 and 6).
- **Effect**: `advance_to_contact` (one US platoon, unsupported, 1.2 km of open ground against a Russian platoon
  lying in the open) now fails as doctrine says it should at even odds. Movers are seen at once and prone defenders
  aren't, so Red wins 90 % with losses of 27 to 12. The old range (blue losses 2–20, red ≥ 8) described a slow
  shuffle that never closed. The new `supported_attack` adds two M1A2s, and Blue wins every run without loss. The
  defence pair still shows the ROE's effect. The demo went from 50/50 to about 30/65 for Red.
- **Interface**: the ROE panel says what the first selected unit is doing ("bounding forward", "covering the bound",
  "pinned down"...), from `Sim::activity`. The battle runner's `--trace S` prints every group's tactic, position,
  morale and suppression every S seconds.
- The UI test loads `tests/ui_test.gd` by path: a test that didn't compile used to stop `main.gd` loading and leave
  the game idle until killed.

## 2026-12-04: Phase 2 step 6, rules of engagement

Code: `native/warsim/src/sim/roe.rs`; game panel in `sandbox_ui.gd`.
- **Modes**: free (any spotted enemy), tight (only enemies made out as hostile: within half the observer's sensor
  reach, three times that for vehicles, or caught shooting at us), return fire (only groups that shot at this group in
  the last minute), hold (never). Plus `max_range_m` and `retreat_at` (casualty share at which the group pulls back
  350 m in good order, still returning fire, unlike a rout).
- **Inheritance field by field**: side → group → unit; a unit can tighten its range and keep its group's mode.
- **Self-defence**: a range limit never stops shooting back at a group that's shooting at us (except under hold). The
  first version without it turned an ambush into a massacre of the ambushers: spotted at 600 m, they held fire while
  being shot to pieces.
- **Who fired**: projectiles carry their shooter; near misses and hits record the shooter's group in the target
  group's `fired_on_by`.
- **Scenarios**: `"roe": {"blue": {...}, "red": {...}}` and per-force `"roe"`. The runner reports each side's first
  shot (`blue_first_shot`, `red_first_shot`).
- **Effect** (`defence_free_fire` vs `defence_hold_fire`, same forces): firing at will the US platoon opens up at
  ~72 s (machine guns at ~1 km); holding fire to 200 m it stays unseen until the Russians stumble on it (~161 s) and
  loses fewer men (4.7 vs 6.8), winning outright in 20 % of runs instead of none.
- **Game**: the panel shows the rules of the selected units and changes them (unit level).

## 2026-12-04: Phase 2 step 5c, infantry anti-tank weapons and target lead

- **Weapons**: AT4 (84 mm HEAT, 420 mm, 285 m/s, one per fire team: 6 per US platoon, one round each) and RPG-7V2 with
  PG-7VL (93 mm HEAT, 500 mm, flat 250 m/s standing in for the boosted rocket; one grenadier per Russian squad,
  3 rockets). New weapon class `launcher` (lay 2 s), mount kind `secondary`; launchers only engage vehicles.
- **Lead**: every shot aims where the target will be after the round's time of flight (fire control fully, soldiers
  70 %), from each unit's velocity over the last tick. Without it, a 250 m/s rocket misses a tank crossing at
  12 m/s by ~10 m at 200 m.
- **Effect**: against a T-90M side-on at 150 m an AT4 nearly always hits but gets through only on the hull side
  (400 CE): its middle-of-target aim puts about half the hits on the turret side (500 CE). In the 250 m ambush
  scenario the platoon knocks out a tank in ~20 % of runs before high explosive breaks it; at 800 m it can't reach.
  The demo is now even (50/50).

## 2026-12-04: Phase 2 step 5b, crew, components and kill states

Code: `native/warsim/src/sim/damage.rs`. Vehicle hit points are gone: what a penetration does depends on what it hits.
- **Internals** laid out from the vehicle's size: driver (front), engine (rear), commander, gunner (and loader with a
  crew of four) in the turret, gun, gunner's sight, and ammunition by catalogue `ammo_stowage`: turret bustle with
  blow-out panels (M1A2), autoloader carousel under the turret (T-90M), or hull racks.
- **A penetration** hits parts on the penetrator's line (cos > 0.99: 90 %) or in a ~30° spall cone within 4.5 m
  (60 % fading with distance).
- **Results**: engine or driver → mobility kill (20 % engine fire); gun, or gunner and commander → firepower kill;
  commander, gunner or sight lost → spotting × 0.5; loader lost → reloads × 2. Ammunition: carousel or hull 70 %
  detonation, catastrophic (crew killed); bustle 50 % → vented, crew lives, vehicle out and burning. Low hits (under
  0.7 m) on the hull front or side by anti-armour or HE rounds break a track 30-40 % of the time, penetrating or not.
- **Bail-out** when burning, with two or more crew hit, when it can neither move nor fight, or 30 % after any crew
  casualty. `Event::Killed` says how: 1 abandoned, 2 burning, 3 catastrophic (the game shows fire and the
  detonation accordingly).
- **Effect**: the 2 km tank duel is now 45/55 (not every penetration ends it); after an engine hit from behind most
  crews bail out (fire risk, spall into the turret); the T-90M's carousel detonates on side hits at the turret ring,
  the Abrams' bustle never kills its crew.

## 2026-12-04: Phase 2 step 5a, armour zones, ammunition choice, high explosive

Code: `native/warsim/src/sim/armour.rs`.
- **Armour by zone and threat**: hull and turret × front/side/rear, plus roof; each zone has `ke` (darts, HE) and `ce`
  (HEAT) protection, mm RHA. The turret is anything above `hull_height_m`. Values for the M1A2 SEPv3 and T-90M are
  rough open-source estimates (they vary widely) with the hull front well below the turret front.
- **Penetration**: APFSDS against `ke` with its range fall-off; HEAT against `ce` without; HE against `ke` with a
  token 40 mm; all ÷ cos(impact angle), capped at 3×.
- **Ammunition choice**: mounts carry several loads (`ammo_load` with several entries); each shot picks: against a
  vehicle the dart if any, else the deepest penetrator; against soldiers HE (or HEAT-MP), else ball. New rounds:
  M830A1 HEAT-MP (Abrams), 3BK31 tandem HEAT and 3OF26 HE-FRAG (T-90M). Mounts able to kill armour prefer it
  (vehicles count as half the distance when choosing).
- **High explosive**: bursts where it hits (ground or target). Soldiers within the fragment radius in sight of the
  burst are hit with p = (lethal radius / distance)² × exposure (standing 1, crouching 0.5, prone 0.15, at most
  0.95); everyone within three fragment radii is suppressed (up to +0.8). A first try with prone exposure 0.35 let two
  T-90Ms cut a prone US platoon from 38 to 14 in 30 s.
- **Lay time**: weapons start loaded; laying on a new target takes 0.6 s (rifle), 1 s (machine gun), 3 s (tank gun).
  Before, the first shot waited a random part of a full reload cycle, which handed tank duels to the faster autoloader.
- **Effect**: at 2 km both darts beat the other's hull front, so the duel goes to the first hit (T-90M ~70 %, its
  round arrives ~0.1 s sooner from a simultaneous shot); two T-90Ms with HE break a rifle platoon without anti-tank
  weapons in under a minute; the demo is a two-to-three-minute fight in which both sides lose heavily.

## 2026-12-04: Phase 2 step 4, sensors and detection

Code: `native/warsim/src/sim/sensors.rs`; tuning in `SensorConfig`; daylight in `SimConfig::light` (scenario
`"light": "day" | "night"`).
- **Units fire only at what they've spotted.** Every 0.5 s a unit refreshes its contacts (up to 8, forgotten after
  15 s out of sight) and rolls detection on the 6 nearest unknown enemies in sight:
  rate = 1/s · size · stance · moving · firing · shared / (1 + (range/reach)²). Reach: eyes 300 m, magnified optics
  750 m, thermal 900 m; eyes and optics × daylight (0.3 at night). Size ×25 for vehicles; crouch ×0.5, prone ×0.2;
  moving ×3; fired in the last 3 s ×8; side already has it spotted (last 5 s) ×4. A quiet prone man at 600 m takes
  about a minute to find with bare eyes; once he fires, seconds.
- **Catalogue sensors**: tanks eyes + optics + thermal (GPS/CITV, Sosna-U) and 2 smoke salvos; US riflemen and
  machine gunners their issued magnified optics (RCO, M145); Russian infantry bare eyes.
- **Smoke** blocks eyes and optics; thermal sees through at 30 % of its reach. A vehicle hit by an anti-armour round
  that it survives fires a salvo: three clouds (14 m, 75 s) 35 m toward the shooter; 20 s between salvos.
- **Night**: shooters without thermal aim with 1 + 1.5 × (1 - light) times the error (about ×2 on a moonlit night).
  The night firefight scenario lasts ~8 minutes and burns 5× the ammunition of the day one, often unresolved.
- **Fog of war** (V in the game): shows only enemies the chosen side has had in sight in the last 3 s.
- Cost: scans made the regression runs ~4× slower (still ~4 s for the slowest 20 runs); 4,000 units average
  0.6-1.0 ms per tick, worst 28 ms.

## 2026-12-04: Phase 2 step 3, infantry (wounds, suppression, morale, stances, cover)

Code: `native/warsim/src/sim/infantry.rs` (the sim is now a module folder); tuning in `InfantryConfig`.
- **Wounds** replace hit points for soldiers: severity = damage × U(0.5, 2); under 60 a light wound (still
  fighting at half speed and 1.5× aiming error), from 130 killed, between incapacitated; a second hit of 30+
  on a wounded man incapacitates. Out of action = `alive = false`, as before.
- **Suppression** from near misses at the round's closest approach: 0.04/mm of calibre (5.56 mm 0.22, 7.62 mm
  0.3, capped 0.8) within 0.5 m/mm (3-12 m), fading to the edge; decays 0.1/s. From 0.25 soldiers stay down and
  won't advance; from 0.75 they're pinned and don't fire; aiming error × (1 + 2s), fire rate ÷ (1 + s). The first
  tune (0.02/mm, decay 0.2/s) never pinned anyone even under a machine gun at 400 m.
- **Morale** per group (an ORBAT or single unit): each casualty costs 0.03 + 0.6/strength; sustained suppression
  drains 0.005/s at full; 20 quiet seconds start recovery at 0.01/s. Below 0.5 shaken (holds, won't advance),
  below 0.25 broken: runs 350 m away from the nearest enemy, doesn't fight, and rallies at 0.45. A first drain of
  0.02/s broke pinned groups within a minute without casualties.
- **Stances**: stand (eye 1.6 m), crouch (1.05 m; aim point 0.6 m; moving under fire at 60 % speed), prone
  (0.45 m; 0.25 m; radius 0.3 m).
- **Cover**: every 8 s a fighting, stationary soldier scores 24 spots within 12 m: hidden from his threat's eye
  (+2), able to see it (+1.5), distance (-1 per 15 m); moves if a spot beats his own by 0.5.
- **Battle end** (runner): a side is beaten when it has no one fighting (all out of action or broken).
- **Effect** (runner, 20 runs): flat firefight at 450 m: the Russian dismounts break at ~14 casualties (about
  half) after 36-148 s; the demo now goes to Russia 25 % of the time. At 4,000 units the average tick fell to
  0.4-0.6 ms (mass suppression keeps heads down), the worst rose to 39 ms on open ground in the opening volley
  (~9,700 rounds in the air, each checked for near misses).

## 2026-12-04: Phase 2 step 2, scenarios and the headless battle runner

- **Scenario files** (`game/data/scenarios/*.json`, schema `game/data/schemas/scenario.schema.json`): map (a
  mapforge map by name, or flat ground for tests), centre, duration, forces (an ORBAT or one unit, team,
  position in map metres, compass facing, order hold/advance/move_to) and optional `expect` ranges. The game's
  opening battle is `demo_sejny.json`; the binding spawns it with `spawn_scenario`. Lat/lon positions, weather
  and triggers come with the scenario editor (Phase 3).
- **Runner** (`native/warsim/src/bin/battle.rs`): plays a scenario N times with seeds S..S+N-1 on parallel
  threads, stopping when a side has no one left or at `duration_s`; reports win shares, losses (and vehicle
  losses) per side, duration, shots and hits; `--check` fails on any statistic outside its range. Pure Rust,
  so CI runs it without Godot: 5 scenarios × 20 runs take about a second.
- **Baselines** (2026-12-04, after the ballistics change): flat firefight at 450 m: US wins every run, losing
  5-13, in 156-283 s; tank duel at 2 km: the Abrams wins every run; two T-90M vs a rifle platoon: no tank
  losses (no anti-tank weapons yet), 13-23 US losses in 10 minutes; advance to contact over 1.2 km: both sides
  lose 9-27; demo: US wins every run in 210-282 s, losing 4-13. Ranges in the files leave margin around these.

## 2026-12-03: Phase 2 step 1, ballistics

- **Drag model.** Small-arms rounds use the standard G7 drag function with their published ballistic
  coefficient (`"drag": {"model": "g7", "bc": 0.149}`; G1 also supported). Deceleration is
  (π/8)·ρ·Cd(M)·v²/BC with BC in kg/m², ρ from the map's mean altitude. The G1/G7 tables (US Army BRL data)
  are transcribed from py-ballisticcalc's `drag_tables.py`. APFSDS darts have no published G-model BC and
  keep a constant (`{"model": "constant", "k": 4e-5}`): about 4% speed lost per km.
- **BCs used** (sources in each ammo file): M855A1 0.149, 7N10 0.168 (BRL figure for the ballistically
  identical 7N6), M80 0.200, 7N13 0.187 (the LPS steel-core figure; no 7N13-specific value found).
  Resulting speeds look right against published data within ~5%: M855A1 804 m/s at 100 m and 451 m/s
  at 500 m, M80 510 m/s at 500 m and 301 m/s at 1000 m (`cargo run -p warsim --example trajectories`).
- **Fire control** reads an aim table per round (time of flight, drop and speed every 10 m), flown with
  the same integrator and step as the projectiles, so a perfect shooter hits at any range and up slopes
  (test `perfect_shooters_hit_at_range`). The old ½gt² drop was wrong with drag: drag also slows the fall,
  so a point-mass bullet drops ~18% less than ½gt² at 500 m.
- **Tracers.** Only tracer rounds are drawn in flight, as a real observer sees them. Mounts set the mix
  (`tracer_every`: 5 for machine-gun belts, 1 for APFSDS-T) and colour (`tracer_colour`: NATO red,
  Russian green). The streak shader keeps them at least 2 px wide; brighter values washed out to white
  under the AgX tonemapper, so they are drawn at plain brightness.

## 2026-12-03: Phase 1, first fight (v0.1.0)

**Combat model choices** (all in `SimConfig` or the catalogue, so they can be tuned):
- Soldiers who engage go **prone**: eye 0.45 m, hit sphere 0.3 m at 0.25 m. They stand to move and stay
  down 6 s after losing sight of their target before advancing again.
- **Aiming error in combat** of 4 mrad on top of the weapon's dispersion (range figures from the catalogue
  are too good for soldiers under fire); x2.5 on the move. Vehicle guns are stabilised and use dispersion only.
- A small-arms hit does damage x0.5-2.0, with 5.56/5.45 mm at 55-60 and 7.62 mm at 80 against 100 hp: one hit
  often puts a soldier out of the fight, two almost always. At 32-35 it took about three, so a platoon could
  take dozens of hits and lose nobody.
- Result on flat ground at 450 m: the US platoon (36, slightly more accurate rifles) beats the Russian dismounts
  (27) in about 3 minutes, losing 5. Without prone, aiming error and the damage change, it was over in under a
  minute.
- **Advance** heads for the nearest enemy (looked up every second through the spatial grid) and stops when any
  weapon has a target; units that see nothing keep closing (to 30 m for vehicles, 25 m for soldiers). An earlier
  version stopped 300 m from the enemy's centre and left two tank sections in a permanent standoff behind a crest.

**Demo site.** Much of the Sejny map is crests and forest canopy (the elevation is a surface model), so most
places give poor lines of sight. `tools/mapforge/find_battle_site.py` scores candidate centres by line of sight
between the two lines (standing and prone) and between the tank pairs; the demo uses (-950, -100): 94% of the
standing pairs and 59% of the prone pairs see each other.

**Soldiers.** The MPFB body plays six Quaternius clips (CC0) through Godot's humanoid retargeting. The library
has no prone or rifle clips, so `tools/build_soldier_anims.gd` builds "Prone" and "Prone_Dead" poses from bone
directions in model space. The 250 soldiers nearest the camera (within 600 m) get animated bodies; the rest are
capsules; fixed-size map markers keep every unit visible from afar.

**Sound.** No recorded sounds yet: `tools/make_sounds.py` synthesises gunshots, tank gun, armour hits and
explosions (CC0, our own). They play where they happen, delayed by distance at 343 m/s in game time, with air
absorption; 40 voices, nearest first.

**Testing without disturbing the PC.** Visible test windows popped up over a game the PC's owner was playing
and caught a click. Visual checks now run on an invisible X display (`tools/offscreen.sh`): NVIDIA's Vulkan works
on Xvfb, so screenshots still come from the real GPU, frame-rate capped and silent. Mesa's software Vulkan
(lavapipe) also works for simple scenes but crashed in the Terrain3D scene.

## 2026-12-03: Click-to-update (v0.0.3)

The user asked for updates to install with one click instead of opening the download page.

- `game/scripts/app/updater.gd`: download the platform archive from the release → check
  `SHA256SUMS.txt.sig` (ECDSA P-256 over SHA-256, verified with Godot's `Crypto.verify`) against the
  public key compiled into the game → check the archive's SHA-256 → unpack (`tar` on Linux,
  `ZIPReader` on Windows) into `<install>/.update-staging` → move each file in, renaming the file it
  replaces to `*.old-update` (Windows can rename running files but not overwrite them), rolling back on
  any error → restart. The next start deletes `*.old-update` and shows "Updated from X to Y".
- Signing key: generated 2026-12-03, private key in `~/.config/war-sandbox/update-signing-key.pem` (600)
  and the repo secret `UPDATE_SIGNING_KEY`; never in the repo. Backed up off-machine 2026-12-03 (maintainer's
  private key backup). Lose it and older builds can't verify new releases (they fall back to the download page). A test pins the embedded public key to the real key.
- Falls back to the download page in editor runs, read-only folders, and on any failure.
- Tested locally on Linux with a signed fake 999.0.0 feed (`tools/make_update_feed.py`): good update,
  restart into the new version, and refusals for an altered archive, a re-hashed archive with the old
  signature, and an unsigned release. CI repeats the good path on Linux and Windows for every build.
- Bugs found by those tests: an immediate failure emitted `finished` before the caller awaited it
  (hang); the restart re-launched the renamed old binary, because `OS.get_executable_path()` follows
  the rename (it couldn't find its .pck, and Godot showed a "project data" popup on the desktop).

## 2026-12-03: Spike A part 2: decision, park the 3D Tiles layer

**Decision: real-world maps come from our own open-data pipeline (mapforge + Terrain3D), which works.
The Cesium/Google 3D Tiles layer stays optional and is parked.** 3D Tiles for Godot 1.0.1 streams the
data, but in Godot 4.7 it doesn't place or select it correctly, so it can't be used as is.

Tested with the user's Cesium ion token (Community plan; kept in gitignored `build/secrets/`) at Sejny:
- The token works; the account's default assets include Cesium World Terrain (1), OSM Buildings
  (96188) and **Google Photorealistic 3D Tiles (2275207) through ion**, so no separate Google key is needed.
- **Crash:** requesting an ion asset without a valid token segfaults inside `update_tileset()`. The
  spike now checks the token against the ion API first.
- **Frame:** with `CartographicOrigin`, the plugin's engine space is the ECEF axes reordered for Y-up
  (engine = ECEF x, z, -y) and shifted to the origin, *not* a level local frame. Up at Sejny came out as
  (0.538, 0.81, -0.232). The −90°/+90° node rotations the plugin's editor helper uses don't fix this.
  `get_tx_engine_to_ecef()` ignores the globe node's own transform. The spike levels the globe with
  an east/up/north basis and converts the camera into the globe frame for tile selection.
- **Still broken after that:** level-of-detail stays coarse (2,600–5,400 triangles, with tiles
  spanning ~2,000 km still loaded and visible). Cesium World Terrain renders as tilted fragments.
  Google tiles stream real imagery (forest, lake, village) but as a tilted patchwork with gaps.
  Physics meshes are built for ancestor tiles too, so raycast heights scatter by hundreds of metres.
  The height-comparison check couldn't produce a trustworthy result.
- At Sejny, Google's data looks like aerial imagery on terrain rather than true 3D buildings, so
  its value for small towns is limited anyway.

Ways back to it later, cheapest first: a newer plugin release; fork the plugin (Apache-2.0) and
fix its georeference/selection in C++; or a small 3D Tiles loader of our own in Rust (tilesets are
JSON + glTF). Screenshots are in `build/spike-shots/` (gitignored: Google imagery can't go in this repo).

## 2026-12-03: Update check and error reports

- **Update check** (`game/scripts/app/update_check.gd`): GitHub "latest release" API; release builds
  only; dialog with a link to the download page. In-place updating is left for later.
  Verified against the live API: "none" (no releases yet).
- **Error reports**: a new **Godot client in `~/dev/app-reports/godot/`** (copied unchanged into
  `game/scripts/app/appreports.gd` with `tools/add-to-godot-app.sh`), not the C++ client the plan named.
  Reason: Godot already has a crash handler on both platforms that writes signal + backtrace to its log;
  a second native signal/SEH handler would fight it, and the C++ client is POSIX-only. The Godot client
  sends the same schema-1 reports. Crash reports come from the previous log after an unclean exit;
  engine errors (incl. Rust panics printed by godot-rust) come through a `Logger`; "Report a problem"
  sends the current log. The URL comes from CI (`build_info.cfg`, repo secret `APPREPORTS_URL`), so
  builds from source send nothing.
- Verified: a labelled problem report reached ssjrocks.com with note, device info and log (deleted
  afterwards with `app-reports delete`); crash detection with a simulated crash dump delivered a
  `NativeCrash (signal 11)` report with grouped frames to a local test receiver; the first-start
  notice and "Report a problem" button render. Found and fixed on the way: sysfs files can't be read
  with `get_as_text()`; `OS.get_version()` is the distro version, not the kernel; `init()` must take the
  player's choice before looking for a crash; nothing is queued when there's no URL.
- Not yet verified: that Godot's real crash handler writes its dump into `godot.log`
  (`--crash-test`, blocked by auto mode, needs the user's OK), and anything on Windows.

## 2026-12-03: Spike D, model and soldier import path

**Result: passes. Both halves work end to end with $0, open-licence inputs.**

Vehicle (`tools/blender/standin_vehicle.py`, `tools/blender/validate_model.py`,
`game/scripts/units/turret_rig.gd`, `game/spikes/vehicle_spike.tscn`):
- A Blender script builds stand-in tracked vehicles from catalogue dimensions, following the node
  convention (`hull`, `turret`, `gun`, `muzzle_0`, `track_*`, `wheel_*`, `hit_*`).
- The validator checks any glTF against the convention (names, metres, forward axis, on the ground,
  triangles) and caught a real fault (tracks floating 10 cm).
- `TurretRig` wires a model up by node names alone. The stand-in MBT tracked a target circling at
  300 m to 0.25° (median, worst 0.38°) after acquisition and fired tracers from the muzzle.
  Screenshot: `docs/images/spikeD_vehicle.png`.

Soldier (`tools/blender/mpfb_soldier.py`, `game/tools/setup_retarget.gd`, `game/spikes/soldier_spike.tscn`):
- Body: MPFB 2.0.18 (MakeHuman for Blender, CC0 output), "game_engine" rig (53 bones, Unreal
  mannequin names), uniform-colour stand-in material. No clothes or gear yet.
- Animation: Quaternius Universal Animation Library, Standard (CC0, OpenGameArt): 46 clips:
  idle/walk/jog/sprint, crouch, death, hits, roll, driving, pistol aim/shoot/reload. **No rifle
  clips** in the free tier: rifle handling needs IK on the arms or our own clips.
- Retargeting: both skeletons mapped to Godot's `SkeletonProfileHumanoid` (all 53 bones), renamed
  to `%GeneralSkeleton`, so any mapped clip plays on any mapped body. Walk on the MPFB soldier
  matches the mannequin (feet 0.07–0.32 m vs 0.10–0.35 m). `LookAtModifier3D` turns the head onto a
  moving target on top of the animation. Screenshot: `docs/images/spikeD_soldier_walk.png`.

Gotchas found (all fixed in the scripts):
- MPFB `create_human(feet_on_ground=True)` lifts the mesh but the rig is fitted from the original
  coordinates, 0.75 m too low. Build at native height, then shift vertices *and* edit bones.
- Godot's humanoid retarget import drops the armature node's translation without moving the bones,
  so any lift must be in the bone and vertex data, not an object transform.
- Rest poses differ (MPFB A-pose, Quaternius T-pose): enable
  `retarget/rest_fixer/fix_silhouette/enable`, or arms and legs come out bent.
- MPFB keeps the body shape in shape keys; glTF export can't apply modifiers then, so bake with
  `ExportService.bake_modifiers_remove_helpers()` first (it also drops helper geometry).
- `setup_retarget.gd` reads joint names from the .glb itself, so it can be re-run after an import
  has renamed the bones.
- Skeleton modifiers apply after `_process`; read modified poses from `skeleton_updated`.

## 2026-12-03: Spike A, 3D Tiles for Godot (part 1, no access token)

**Result: the plugin works on Godot 4.7.2 / Linux; the real test (Cesium ion or Google tiles at the
Suwałki Gap) waits for a free access token.**

Separate project `spikes/tiles3d/` (plugin pinned in `spikes/tiles3d/addons.lock.json`, v1.0.1
Linux + Windows builds), so the plugin doesn't load into the game.

- Loads on 4.7.2 (two harmless "constant already registered" errors). Classes: `CesiumGeoreference`
  (lat/lon/alt origin, `CartographicOrigin`/`TrueOrigin`), `Cesium3DTileset` (`FromCesiumIon` asset ID
  or `FromUrl`, screen-space error, `create_physics_meshes`), `CesiumGDConfig` (`accessToken`).
- Streams Cesium's public sample tileset over HTTPS and renders it correctly (Stanford dragon,
  102,880 triangles, ~5,000 FPS, 78 MB VRAM). The Linux "grey screen" issue (#138) did not show up.
  Screenshot: `docs/images/spikeA_sample.png`.
- Tile selection is driven by us: each frame call
  `tileset.update_tileset(globe.get_tx_engine_to_ecef() * camera.global_transform)`.
- **Quirks:** `is_initial_loading_finished()` never turns true (use rendered triangles instead).
  The sample appeared 14 m across at (96, 324, 374) m instead of ~1.4 km at (0, 504, 0) as its root
  transform says, so check georeferencing against our own DEM before relying on it.
- Not yet tested: ion terrain/imagery, Google Photorealistic tiles, the Windows build, taking the
  access token (`CesiumGDConfig` API unclear).

Needed from the user: a free Cesium ion account token (ion.cesium.com, Community plan), optionally a
Google Maps Platform key with the Map Tiles API enabled (1,000 free sessions/month, needs billing set up).

## 2026-12-03: Spike B, real elevation in Terrain3D

**Result: passes for elevation; vegetation and land cover not yet tried (Phase 4).**

Pipeline: `tools/mapforge/dem_to_heightmap.py` (Copernicus GLO-30 → local transverse Mercator grid
centred on the map) → `game/tools/import_heightmap.gd` (Terrain3D regions) → `game/spikes/terrain_spike.tscn`.

Test map: 8 × 8 km at 1 m spacing (8192² samples) centred on Sejny, Poland (54.1067 N, 23.3456 E).

| Measure | Result |
|---|---|
| mapforge (download cached) | 1.7 s, 0.9 GB RAM; heights 116–173 m |
| Terrain3D import | 2.0 s; 64 regions of 1024 m; 207 MB on disk |
| Terrain3D vs mapforge heights at check points | 0.0000 m |
| Sim (`WarSim.create_world`) vs Terrain3D, off-grid points | ≤ 0.023 m (bilinear vs triangles) |
| Sim loading the same heights | 0.3 s |
| FPS, 2 km overview / 250 m oblique / 2 m ground | 788 / 763 / 832 (p99 1.4–1.7 ms) |
| VRAM | 1.15 GB |

FPS measured while another program held ~6.5 GB of GPU memory, so treat it as a lower bound.
Screenshots: `docs/images/spikeB_*.png`.

Findings:
- **Copernicus DEM is a surface model (DSM):** forest canopy and buildings are part of the "ground".
  The preview shows forest blocks ~20 m proud with cliff-like edges. For real maps we need bare ground:
  Poland publishes a 1 m terrain model (NMT, Geoportal, free), or subtract canopy height using an
  open canopy-height map (e.g. the CC-BY 4.0 Meta/WRI 1 m or ETH 10 m products) with the land-cover
  forest mask. FABDEM is CC-BY-NC, so it's not allowed. Decide in Phase 4.
- Terrain3D: setting `Terrain3D.region_size` is ignored; use `data.change_region_size()` after the
  node has been in the tree for a frame (`terrain.data` is null until then).
- Terrain3D auto-shader: the *base* texture shows on slopes and the *overlay* on flat ground.

## Known issues

- **Godot 4.7.2 crashes on exit after a fresh `--import`** on this PC (Ubuntu 26.04): SIGSEGV in
  Godot's own cleanup, then abort, exit 134. It happens with or without our extension and Terrain3D,
  and with a clean config dir; CI (Ubuntu 24.04) didn't hit it. The import has finished by then, and a
  second run exits 0, so `tools/godot_import.sh` runs it twice and uses the second result.
  If a GDExtension in the project fails to load (e.g. the debug library wasn't built), *every*
  import crashes on exit, so CI builds the Linux debug library for the editor import too.
- **SceneTree scripts idle forever on a script error** (the error stops `_initialize` before
  `quit()`). Tool scripts start a watchdog timer that quits with an error.

## 2026-12-02: Spike C, scale (sim and rendering)

**Result: passes with large headroom.** Measured on the dev PC (Intel Core Ultra 9 285K, RTX 5080).

Sim alone (`cargo run --release -p warsim --example bench_scale`, single thread, 20 Hz ticks,
budget 50 ms/tick):

| Setup | Tick avg | Tick p99 | Tick max | Peak bullets in flight | Memory |
|---|---|---|---|---|---|
| 2,000 units, 8 km hills | 0.52 ms | 0.96 ms | 1.07 ms | 2,984 | 19 MB |
| 4,000 units, 8 km hills | 1.08 ms | 2.22 ms | 2.51 ms | 5,295 | 19 MB |
| 2,000 units, flat (everyone in sight) | 0.74 ms | 1.59 ms | 1.72 ms | 6,474 | 19 MB |
| 4,000 units, flat | 1.32 ms | 3.90 ms | 4.33 ms | 12,829 | 19 MB |

Rendering in Godot (debug extension build, capsule stand-ins + box tracers via MultiMesh, vsync off,
1600x900): 1,000 units at 1,340 FPS; 4,000 units with 5,200 tracers at 910 FPS (frame p99 1.4 ms),
273 MB VRAM, 19 draw calls.

Caveats: riflemen only; stand-in meshes (real models and animation will cost far more on the GPU);
LOS is heightfield-only (no buildings or forest yet).

## 2026-12-02: Language for native code is Rust

Simulation core (`native/warsim`) and Godot binding (`native/warsim-gdext`) are Rust, via
godot-rust 0.5.6 (MPL-2.0, targets the Godot 4.7 API). Chosen over C++ for memory safety,
especially when loading scenario and map files that players share. Cargo handles tests,
dependencies and Windows cross-builds.

- Toolchain pinned to Rust 1.98.1 (`native/rust-toolchain.toml`); godot-rust needs 1.94+.
  Ubuntu's own rustc (1.93) is too old, so builds use rustup's cargo.
- Windows builds cross-compile on Linux with `x86_64-pc-windows-gnu` + MinGW-w64. The DLL imports
  only Windows system DLLs (no MinGW runtime DLLs to ship).
- Release libraries keep line tables for crash reports; packaging moves debug info into a separate
  `debug-symbols.zip` (Linux .so 59 → 5.3 MB, Windows .dll 93 → 27 MB). The Windows DLL is still
  large after stripping; check what remains (symbol table, unused godot-rust code) before 1.0.

## 2026-12-02: Engine, licence, platforms, art

- Godot 4.7.2 (MIT), Forward+ renderer, Jolt physics.
- Code AGPL-3.0-or-later. Unreal was ruled out because its EULA forbids GPL-family licences.
- Art: open licences only (CC0 / CC-BY / CC-BY-SA / public domain), $0 budget for software and assets.
- Linux and Windows x86_64 releases from GitHub Actions; public repo `ssjrocks/war-sandbox`.
- Add-ons: update check from GitHub Releases; error reports via `~/dev/app-reports`.
- First content: fictional NATO vs Russia on a real map (proposed: the Suwałki Gap).
