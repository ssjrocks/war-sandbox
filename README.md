# War Sandbox

An open-source military sandbox: spawn real-world soldiers, vehicles, aircraft and ships on
real-world maps, then let battles play out. Script every unit's moves, give teams rules of
engagement and let them fight on their own, or mix the two. Watch from any camera, tweak, replay.

**Status: Phase 0 (foundation).** Nothing playable yet beyond a test scene. See the
[build plan](docs/BUILD_PLAN.md) for the roadmap and [decisions](docs/decisions.md) for what's settled.

- Engine: [Godot 4.7](https://godotengine.org) (MIT)
- Simulation and native code: Rust, via [godot-rust](https://godot-rust.github.io) (MPL-2.0)
- Platforms: Linux and Windows (x86_64)

## Licence

- **Code**: [GNU AGPL-3.0-or-later](LICENSE). Every source file carries
  `SPDX-License-Identifier: AGPL-3.0-or-later`.
- **Art** (models, textures, animation, sound): open licences only (CC0, CC-BY, CC-BY-SA, public
  domain). Each file's author, source and licence is listed in [assets/MANIFEST.csv](assets/MANIFEST.csv).
- **Map data**: OpenStreetMap (ODbL), Copernicus DEM, ESA WorldCover (CC-BY 4.0) and others, credited in
  each map's `ATTRIBUTION.txt` and in the game's Credits screen.

Real equipment is named by its military designation. Manufacturer names and logos are not used.

## Building

Needs: Linux x86_64, [rustup](https://rustup.rs), MinGW-w64 (for Windows builds), and Godot 4.7.2.

```bash
sudo apt install g++-mingw-w64-x86-64-posix     # only for Windows builds
tools/build_native.sh all all                    # Rust extension: debug+release, Linux+Windows
godot --path game                                # run the test scene
godot --headless --path game -- --smoke-test     # quick check without a window
```

Tests for the simulation core: `cd native && cargo test`. Benchmark:
`cargo run --release -p warsim --example bench_scale -- 2000 60`.

## Privacy

The game will contact the internet only for:

- **Update check**: at startup a release build asks the GitHub API for this repository's latest
  release (`api.github.com/repos/ssjrocks/war-sandbox/releases/latest`) and offers a link to the
  download page if it's newer. Nothing about you or your PC is sent beyond what any web request
  carries (your IP address, reaching GitHub). To turn it off, set `check=false` under `[updates]` in
  the game's `settings.cfg` (a settings screen comes later).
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

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md), especially the art licence rules.
