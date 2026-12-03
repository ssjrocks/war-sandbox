# War Sandbox

An open-source military sandbox: spawn real-world soldiers, vehicles, aircraft and ships on
real-world maps, then let battles play out. Script every unit's moves, give teams rules of
engagement and let them fight on their own, or mix the two. Watch from any camera, tweak, replay.

**Status: Phase 0 (foundation) done; Phase 1 (first fight) next.** Not a game yet: the current build
is a demo you watch, with no controls. See the [build plan](docs/BUILD_PLAN.md) for the roadmap,
[status](docs/STATUS.md) for where things are, and [decisions](docs/decisions.md) for what's settled.

![A stand-in tank on a real 4 x 4 km piece of the Suwałki Gap, with two lines of riflemen fighting beyond it](docs/images/v0.0.2_tank_on_suwalki.png)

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
