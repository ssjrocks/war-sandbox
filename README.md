# **the user wanted to make a military battlesim sandbox but claude has fuck head safety classifiers that are retarded**

<del>

# War Sandbox

An open-source military sandbox: spawn real-world soldiers, vehicles, aircraft and ships on
real-world maps, then let battles play out. Script every unit's moves, give teams rules of
engagement and let them fight on their own, or mix the two. Watch from any camera, tweak, replay.

**Status: Phase 4 (real-world maps) is done in v0.4.0: fight on real places, with woods, buildings, roads and water
that block sight, stop rounds and shape every route, and dig in, mine and wreck them. Phase 5 (artillery, air,
missiles and drones) is next.** A playable sandbox on three maps of the Suwałki Gap: add units, give orders and
scripts, pause and slow time. Stand-in art. See the [build plan](docs/BUILD_PLAN.md) for the
roadmap, [status](docs/STATUS.md) for where things are, and [decisions](docs/decisions.md) for what's settled.

![A Russian tank company comes up the fields at Szypliszki on the Via Baltica, the village and its farms ahead](docs/images/v0.4.0_via_baltica.png)

- Engine: [Godot 4.7](https://godotengine.org) (MIT)
- Simulation and native code: Rust, via [godot-rust](https://godot-rust.github.io) (MPL-2.0)
- Platforms: Linux and Windows (x86_64). Downloads: [Releases](https://github.com/ssjrocks/war-sandbox/releases)

## Licence

- **Code**: [GNU AGPL-3.0-or-later](LICENSE). Every source file carries
  `SPDX-License-Identifier: AGPL-3.0-or-later`.
- **Art** (models, textures, animation, sound): open licences only (CC0, CC-BY, CC-BY-SA, public
  domain). Each file's author, source and licence is listed in [assets/MANIFEST.csv](assets/MANIFEST.csv).
- **Map data**: Copernicus DEM now; OpenStreetMap (ODbL), ESA WorldCover (CC-BY 4.0) and others later.
  Credited on screen, in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) and in the manifest.

Real equipment is named by its military designation. Manufacturer names and logos are not used.

## Building

Needs: Linux x86_64, [rustup](https://rustup.rs), MinGW-w64 (for Windows builds), and Godot 4.7.2.

```bash
sudo apt install g++-mingw-w64-x86-64-posix     # only for Windows builds
tools/build_native.sh all all                    # Rust extension: debug+release, Linux+Windows
godot --path game                                # run the demo
godot --headless --path game -- --smoke-test     # quick check without a window
```

The map, textures and stand-in models are in Git LFS (`git lfs pull`). Terrain3D comes from
`python3 tools/fetch_addons.py`. Every art and data file needs a row in `assets/MANIFEST.csv`
(`python3 tools/check_manifest.py`).

Tests for the simulation core: `cd native && cargo test`. Benchmark:
`cargo run --release -p warsim --example bench_scale -- 2000 60`.

## Privacy

The game will contact the internet only for:

- **Update check and updates**: at startup a release build asks the GitHub API for this repository's
  latest release (`api.github.com/repos/ssjrocks/war-sandbox/releases/latest`). If it's newer, the game
  offers **Update now**: it downloads your platform's archive from that GitHub release, checks it
  against the release's checksum list and that list's signature (the release key is built into the
  game, so altered or unsigned downloads are refused), swaps the files in its folder and restarts. If the
  folder isn't writable or anything fails, your version stays as it was and the download page is offered.
  Nothing about you or your PC is sent beyond what any web request carries (your IP address, reaching
  GitHub). To turn the check off, set `check=false` under `[updates]` in the game's `settings.cfg`.
- **Error reports**: after a crash (sent on the next start), on an engine or script error (at most 10
  per run), or when you press "Report a problem", the game sends a report to the developer's server
  (`ssjrocks.com/api/reports/`). A report contains: the game version; OS name, version and kernel;
  the PC's make/model (from DMI on Linux); CPU, GPU and graphics driver; the crash trace or error
  message; the game's own log (which can include file paths on your PC); a random install ID (to tell
  repeats from one PC apart); and any note you type. No other files, no personal data. A notice on
  the first start explains this and has a "Turn off reports" button; afterwards set `enabled=false`
  under `[reports]` in `settings.cfg`. Builds made from source send nothing (the report address comes
  from the official build).

`settings.cfg` lives in the game's user folder: `~/.local/share/godot/app_userdata/War Sandbox/` on
Linux, `%APPDATA%\Godot\app_userdata\War Sandbox\` on Windows.
- **Optional map layers**: if you enter your own Cesium ion or Google Maps key, map tiles are fetched
  from those services under their terms.

## Release notes

Every release adds its section here, with screenshots; CI won't publish a release without one.

### v0.4.0 (2026-12-05): real places

![A Russian tank company comes up the fields at Szypliszki on the Via Baltica, the village and its farms ahead](docs/images/v0.4.0_via_baltica.png)

This release finishes Phase 4, real-world maps.

- **Three maps of the Suwałki Gap**, the strip of Poland between Belarus and Russia's Kaliningrad:
  - **Sejny** (4 × 4 km), the map from before, now with everything below.
  - **The Via Baltica** (8 × 8 km), the one expressway through the gap, from the junction at Szypliszki to the
    Budzisko border crossing into Lithuania.
  - **Suwałki** (4 × 4 km), the town centre and its suburbs: over 8,000 buildings.
  - Start one with `--map=budzisko_8km` or `--map=suwalki_town_4km`, or with a battle on it (below).
- **What's on them**, from OpenStreetMap and ESA's land-cover map:
  - Bare ground: forest canopy and roofs are taken off the elevation data, and the ground is tinted by what
    grows there.
  - Trees in the woods, every building, roads and tracks, bridges, lakes and rivers, walls, fences and hedges,
    and power lines.
  - The country round the map, 22 to 23 km across, so the world doesn't end at its edge.
- **The ground matters in a fight.**
  - Buildings block sight and stop rounds. Woods hide soldiers and slowly stop rounds and sight.
  - Units find their way round buildings, woods and water. Wheeled vehicles can't go into woods, and tracked
    ones can't get through old forest. Roads are faster and lead through woods; long moves can keep to them.
- **Damage and field works.** The top bar's Works button opens a list and a form to put the war on the map:
  craters and shell holes, trenches, dragon's teeth, ruined buildings, burnt-out wrecks and minefields.
  - Craters and trenches are dug into the ground, and the earth turns brown. Ruins become broken walls round a
    heap of rubble.
  - Mines go off under vehicles and soldiers. A side goes round the fields it knows of: ones it laid, marked
    ones (red signs), and ones that have gone off under it.
  - Try `--scenario=res://data/scenarios/sejny_outskirts.json`: a US platoon dug in at the edge of Sejny behind
    teeth and a minefield.

  ![A trench along the edge of Sejny, two rows of dragon's teeth and red minefield signs in front, the fields cratered](docs/images/v0.4.0_works.png)
- **New battles:**
  - `--scenario=res://data/scenarios/szypliszki_via_baltica.json`: a US mechanised platoon and two Abrams hold
    Szypliszki against a Russian tank company and two motor rifle platoons coming out of the forest. Taking the
    village cuts the road.
  - `--scenario=res://data/scenarios/suwalki_west_end.json`: a Russian motor rifle company and three T-90s fight
    east through Suwałki's western suburbs towards the river. A US platoon and one Abrams hold the streets.

  ![Russian infantry spread through the gardens and fields of Suwałki's western suburbs, the town and Lake Arkadia behind](docs/images/v0.4.0_suwalki.png)
- **Changes:**
  - A group's morale can't recover above what its remaining strength allows. What's left of a shattered platoon
    holds or runs instead of fighting on alone.
  - The credits at the bottom name the map you're on.
- **For map makers:** `tools/mapforge/make_map.py` makes a playable map from any box on Earth in one command (see
  [status](docs/STATUS.md)).
- Known limits:
  - The game has no map menu yet: choose a map with `--map=` or a scenario.
  - Soldiers can't go into buildings, and a trench gives no cover of its own.
  - Trees stay standing in a trench dug through woods. Shelling during a battle doesn't leave craters.
  - In the view beyond the map's edge, towns are coloured as woods.
  - The download is about four times bigger (260 MB for Linux, was 64 MB), mostly for the 8 km map.
  - The art is still stand-ins (box tanks, unclothed soldiers).

### v0.3.0 (2026-12-04): script, trap, save, watch

![A BTR-82A convoy stopped in an ambush near Sejny: the squads are out on foot beside their carriers, and the lead BTR burns](docs/images/v0.3.0_convoy_ambush.png)

This release finishes Phase 3, the scenario editor and scripting.

- **Orders and scripts.**
  - Select units and Shift + right click to queue waypoints, or right-drag to draw a whole route. Selected units
    show the route they still have to go.
  - In scenario files, forces follow scripts: move along a route in line, column or wedge, hold, advance, mount,
    dismount, change rules of engagement. Any step can end early after some time, on contact, or at a share of
    losses. When the script runs out, a force holds or hands over to the group tactics.
  - "Strict" forces keep to their script whatever comes in.
- **Troop carriers.** M2A4 Bradleys and BTR-82As carry their squads.
  - Press M to send soldiers to the nearest carrier with a seat, and U to let them out at the back.
  - Riders are out of sight and out of reach until then. A knocked-out carrier spills them out, and one that blows
    up takes them with it.
- **Guided missiles.**
  - The Bradley's TOW-2B flies over a tank and fires down through its roof.
  - Russian Kornet teams guide their missiles all the way. Kill the gunner and the missile flies on blind.
  - Tank guns now miss sometimes at long range (about three in four first rounds hit at 3 km).
- **Triggers.**
  - The Triggers button opens a panel to make them in the game: when a side enters an area you paint on the map,
    at a time, on a flag, or when a named force loses some of its strength.
  - Then: show a message, set a flag, tell a force to open fire or hold it, or end the battle.
  - Fired triggers go on a timeline at the top right.
  - Scenario files can do more: bring in reserves, give new orders, combine conditions.

  ![The trigger editor beside the map: a red-side area painted as a circle, and the list of triggers in words](docs/images/v0.3.0_trigger_editor.png)
- **Save and load.** Save writes the battle as it stands to a file: positions, orders still to carry out, riders,
  reserves and triggers that can still fire. Load starts a battle from one. `--scenario=PATH` does the same at
  startup; try `--scenario=res://data/scenarios/convoy_sejny.json`, the ambush in the picture above.
- **Editing.**
  - Drag while placing to set the facing, and `[` and `]` to turn the selection.
  - Ctrl+C and Ctrl+V copy and paste it, and Delete removes it.
  - Ctrl+Z and Ctrl+Y undo and redo all of these.
  - A unit inspector shows the selected unit's state, rules, rounds left and damage.
  - New formations: squads, tank platoons, and rifle and tank companies for both sides.

  ![Two tanks selected, each with its drawn route, and the inspector on the right listing rounds left](docs/images/v0.3.0_routes_and_inspector.png)
- **Watching.**
  - T follows the selected unit, O orbits slowly, and C switches to a free camera (WASD flies, the wheel climbs).
  - 0 is slow motion at a tenth of real speed.
  - L labels nearby units with what they're doing, and I shows each side's state.

  ![Unit labels over two tanks ("advancing in line") and the two sides' status at the top](docs/images/v0.3.0_spectator.png)
- Known limits:
  - There are no buildings or forest yet, so "a company attack on a village" waits for Phase 4's real maps.
  - The in-game trigger editor makes one condition and one action per trigger.
  - Riders can't fire from their carriers.
  - The art is still stand-ins (box tanks, unclothed soldiers).

### v0.2.0 (2026-12-04): squads that manoeuvre

![Bounding overwatch, seen from above: the front half of the US platoon lies 40 m ahead covering while the rear half gets ready to rush past it; the two Abrams follow, and the panel says what the selected platoon is doing](docs/images/v0.2.0_bounding_overwatch.png)

This release finishes Phase 2, the real combat model.

- **Platoons fight as teams.** An advancing group moves as a line abreast. Once shot at, it switches to bounding
  overwatch: half the platoon runs to a line 40 m past the lead while the other half lies prone and covers it, then
  they swap. Close to the enemy, the group charges if the enemy is shaken or pinned down, and stops to fight it out
  if not. It keeps closing on an enemy nobody can see yet, behind a crest for instance.
- **Smarter targets.** Units go for what matters first: tanks (with a weapon that can hurt them), whoever is
  shooting at them, machine gunners and anti-tank teams. Soldiers lying flat or pinned down come last.
- **Rules of engagement.** Select units and set them in the panel at the bottom left:
  - Fire: at will, tight (only enemies made out as hostile), return fire, or hold.
  - A range limit (500 m, 300 m or 150 m).
  - When to pull back (at 50 % or 25 % losses): the group falls back in good order, still shooting.

  Rules set for a side apply to its groups and units unless overridden. A range limit never stops a unit shooting
  back at someone already shooting at it. An ambush told to hold fire to 200 m stays hidden until the enemy walks
  into it.
- **The panel says what the selection is doing**: advancing in line, bounding forward, covering the bound,
  assaulting, firing, pinned down, pulling back or running.
- What this means in battle: one platoon attacking another across a kilometre of open ground now fails, as it
  should at even odds, because the movers are seen at once and the defenders lying in the grass aren't. Add two tanks
  and the same attack wins.
- Known limits:
  - Bounds go straight at the enemy; they don't yet use dips and crests for cover.
  - Machine guns aren't kept back as the base of fire.
  - Tanks and infantry advance side by side but don't coordinate.
  - There are still no buildings or forest to fight through.
  - The demo battle now leans to Red (about two in three).

### v0.1.2 (2026-12-04): eyes and armour

![A T-90M beside the smoke screen it fired after a round bounced off it; beyond, the last Russian infantry run](docs/images/v0.1.2_smoke_screen.png)

- **Units shoot only at what they've spotted.** Spotting depends on range and each unit's sights (bare eyes,
  magnified optics, thermal), how big and how exposed the target is, whether it moves, and above all whether it
  fires: a soldier lying still at 600 m can stay unseen for a minute; his muzzle flash gives him away in seconds.
  Contacts are passed around the side, so others find a target faster once someone points it out.
- **Smoke.** A tank hit by something that could kill it fires a smoke screen toward the shooter. Smoke blinds eyes
  and day sights; thermal sights see through it, less well.
- **Night battles** (in scenarios): bare eyes and day optics see a fraction as far and aim worse; thermal sights
  don't care. Night firefights drag on far longer.
- **Fog of war**: press V to see the battle as Blue sees it, as Red sees it, or everything.

  ![Blue's view at 44 s: its own units and the Russian infantry it has spotted; the T-90Ms it hasn't seen are hidden](docs/images/v0.1.2_fog_of_war.png)
- **Real armour.** Tanks have armour by zone (hull and turret, front, side, rear, roof), with separate values
  against darts and against shaped charges. A hit's zone and angle decide whether it gets through.
- **What a penetration does** depends on what it hits inside: the engine (the tank can't move), the gun (it can't
  fight), the crew (slower spotting, slower reloads, or no one left), the ammunition (a T-90M's carousel can blow
  the tank apart; an Abrams' bustle vents through blow-out panels and the crew lives). Crews bail out of burning or
  helpless tanks. Low hits can break a track.
- **Tanks pick their ammunition**: darts against tanks, high explosive against infantry. High-explosive shells
  wound and suppress around the burst, far less so against soldiers lying flat.
- **Infantry can fight tanks** up close: AT4s in the US platoon, RPG-7s in the Russian one. Every weapon now leads a
  moving target.
- Known limits: armour values are rough open-source estimates; explosions and tank kills still look plain (better
  effects come with the spectacle phase); squads don't yet manoeuvre as teams (group tactics are next).

### v0.1.1 (2026-12-04): fire and nerve

![From behind the US line: a tracer streaks toward the Russian line 500 m away](docs/images/v0.1.1_tracers.png)

- **Real ballistics.** Rifle and machine-gun bullets fly with the standard G7 drag model and their published
  ballistic coefficients, so they slow, drop and arrive as the real rounds do (an M855A1 leaves at 910 m/s and
  reaches 500 m at about 450 m/s). Fire control aims with each round's own flight table.
- **Tracers like the real thing.** Only tracer rounds glow in flight: one in five on machine-gun belts, every
  tank round. NATO tracers burn red, Russian ones green.
- **Suppression.** Rounds cracking past make soldiers drop, stop advancing and shoot worse; under heavy fire
  they're pinned and keep their heads down. Fire superiority now wins fights.
- **Wounds.** A hit can be a light wound (the soldier keeps fighting, slower), or take him out of the fight.
- **Morale.** Casualties and sustained fire shake a platoon; a broken one runs for the rear (its markers turn
  pale and the top bar counts who's running) and comes back once it recovers. Battles no longer always end
  the same way.

  ![The Russian platoon has broken: its last eight men, pale markers, run east past a burning T-90M](docs/images/v0.1.1_rout.png)
- **Cover.** Soldiers in a fight look for a fold in the ground nearby that hides them but lets them shoot,
  and crawl to it; moving under fire, they crouch.
- **Battle runner** (for contributors): scenarios are JSON files (`game/data/scenarios/`), and
  `cargo run -p warsim --bin battle` plays one hundreds of times and reports who wins and why. CI replays five
  of them on every change, so a model change that alters outcomes shows up.

### v0.1.0 (2026-12-03): first fight

![A US rifle platoon and a Russian motor rifle platoon exchanging fire near Sejny; blue and red markers show every unit](docs/images/v0.1.0_battle.png)

- **A battle that runs itself.** The game starts with a US rifle platoon and two M1A2 SEPv3 Abrams against a
  Russian motor rifle platoon (dismounted) and two T-90M on an open slope west of Sejny. Machine guns open at
  once, the rifles join within seconds, soldiers drop prone and the firefight lasts a few minutes; the tanks
  fight it out on armour, range and angle.
- **Real units from a catalogue.** Units, weapons, ammunition and formations are JSON files with sources
  (`game/data/catalogue/`): muzzle velocity, drag, rate of fire, magazines, armour by facing, penetration
  falling off with range. Bullets and shells fly with gravity and drag; hits on tanks compare penetration
  with the armour of the face that was hit.
- **Controls.** Pick a unit or formation in the palette (Blue or Red side) and click the map to place it.
  Left click or drag to select, right click to move (the group keeps its shape), H to hold, G to advance.
  Space pauses; 1–4 run time at 0.25×, 1×, 2× and 4×. Camera: WASD, Q/E, R/F, mouse wheel, middle drag.

  ![US riflemen lying prone, rifles toward the enemy](docs/images/v0.1.0_soldiers_prone.png)
- **Soldiers** are animated: they walk, lie down to fight, and fall when hit. Russian casualties and a
  burning T-90M after the first minute:

  ![Russian riflemen prone in olive, one lying dead, a T-90M wreck burning on the skyline](docs/images/v0.1.0_casualty_and_wreck.png)
- **Map markers** keep every unit visible from afar (dots for soldiers, diamonds for vehicles; selected units
  get a ring):

  ![The whole battle from above: a blue line and a red line 500 m apart, tanks behind each](docs/images/v0.1.0_overview.png)
- **Sound** (synthesised stand-ins): gunshots, tank guns, hits on armour and explosions, heard after the time sound takes to travel
  (343 m/s) and muffled with distance.
- Known limits: stand-in art (box tanks, soldiers without uniforms or gear), synthesised sounds, simple
  orders and AI (no cover seeking, suppression or morale yet), no trees drawn (forests are bumps in the
  elevation data). Phase 2 brings the real combat model.

### v0.0.3 (2026-12-03): click to update

![The update dialog: "War Sandbox 999.0.0 is available (you have 0.0.3)" with What's new, Later and Update now](docs/images/v0.0.3_update_dialog.png)

- **Update now** downloads, verifies and installs a new version and restarts the game; no more
  downloading and unpacking by hand. From this version on, updates are one click.
- Releases are **signed**: the game checks the release's checksum list against a key built into it
  and refuses anything altered or unsigned, leaving your version untouched.
- Works on Linux and Windows (Windows renames running files aside and tidies them up on the next start).
  CI tests a real update on both for every build.
- After an update, the game says so once:

  ![After the automatic restart: "Updated from 0.0.3 to 999.0.0" (a test release)](docs/images/v0.0.3_updated_restarted.png)

  (Screenshots are from a local test with a fake version 999.0.0.)
- Note: v0.0.2 and older can only open the download page, so updating *to* 0.0.3 is the last manual one.

### v0.0.2 (2026-12-03): real terrain

![A stand-in tank on a real 4 x 4 km piece of the Suwałki Gap](docs/images/v0.0.2_tank_on_suwalki.png)

- The demo now runs on **real terrain**: a 4 × 4 km piece of the Suwałki Gap around Sejny, Poland, at
  2 m detail, made from Copernicus elevation data by the map pipeline and drawn with Terrain3D.
  The simulation uses the same heights, so units stand on the ground you see.
- A **stand-in tank** (built by a script to the model convention) picks the nearest enemy, turns its
  turret and gun onto it and fires tracers. It's visual only for now; it joins the simulation in Phase 1.
- Map credits on screen; Terrain3D, Copernicus and ambientCG credited in THIRD_PARTY_NOTICES.md.
- Crash reports now read Godot 4.7's real crash-dump format.
- The update check works end to end: the released v0.0.1 offers this version:

  ![v0.0.1 showing "War Sandbox 0.0.2 is available (you have 0.0.1)"](docs/images/v0.0.2_update_offer_in_v0.0.1.png)
- Known limits: no controls (the camera orbits the tank), soldiers are capsules, flat colours
  instead of land cover, and Copernicus elevation includes treetops.

Behind the scenes (see [decisions](docs/decisions.md)): the Google-Earth-style 3D Tiles layer was
tested with Cesium ion and Google tiles and parked, because the Godot plugin misplaces them; the art
pipeline spike put a CC0 MakeHuman soldier and CC0 animations into Godot:

![Spike: CC0 soldier body walking with CC0 animation next to the reference mannequin](docs/images/spikeD_soldier_walk.png)

### v0.0.1 (2026-12-03): foundation

![Test battle: 4,000 riflemen with 5,000 tracers at about 900 FPS](docs/images/spikeC_4000.png)

- Godot 4.7 project with a Rust simulation core: riflemen find targets with line of sight and fire
  bullets with gravity and drag. 4,000 units simulate in under 5 ms per tick.
- Linux and Windows builds from GitHub Actions, smoke-tested on both.
- Update check (GitHub Releases), crash and problem reports, a first-start notice about them.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md), especially the art licence rules.

</del>
