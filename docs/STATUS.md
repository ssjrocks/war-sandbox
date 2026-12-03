# Status

Where the build is, so any session can pick up. Update this file whenever a step finishes.
Plan: [BUILD_PLAN.md](BUILD_PLAN.md). Results and reasons: [decisions.md](decisions.md).

## Current phase: 0 done (v0.0.2); click-to-update in v0.0.3; next: 1 (first fight)

| Step | State |
|---|---|
| 1. Install tools | Done (see "Dev machine" below) |
| 2. Public repo | Done: https://github.com/ssjrocks/war-sandbox |
| 3. Skeleton (Godot project, Rust sim, binding) | Done |
| 4. CI: Linux + Windows builds, smoke tests, releases on `v*` tags | Done; first run green on both platforms |
| 5. Spike A: 3D Tiles for Godot (globe layer) | Done: plugin streams Cesium/Google data but misplaces it in Godot 4.7; layer parked, maps come from mapforge (see decisions.md) |
| 6. Spike B: real elevation in Terrain3D | Done for elevation; vegetation/land cover deferred to Phase 4 |
| 7. Spike C: scale | Done |
| 8. Spike D: model + soldier import path | Done (stand-in vehicle + validator + turret rig; MPFB soldier with retargeted CC0 animation and head IK) |
| 9. Add-ons: update check, error reports | Done (crash dump format checked on a real crash); Windows not tried; app-reports PR #1 (Godot client) merged |
| 10. Tag v0.0.1 | Done 2026-12-03: https://github.com/ssjrocks/war-sandbox/releases/tag/v0.0.1 |
| 11. v0.0.2: the plan's "done when" (tank on real terrain in the release; v0.0.1 sees a newer release) | Done 2026-12-03: https://github.com/ssjrocks/war-sandbox/releases/tag/v0.0.2; downloaded v0.0.1 showed the update dialog for 0.0.2 |

**Open from Phase 0** (none block Phase 1):
- A real crash (the 3D Tiles plugin's segfault) proved Godot writes its crash dump into `godot.log`; the client's
  frame parser was fixed for that format. Not tried: a crash report on Windows.

**Next: Phase 1, first fight** (see BUILD_PLAN.md §8). Releases follow [RELEASING.md](RELEASING.md).

## Dev machine (not in the repo)

- Cesium ion token (user's, Community plan): `build/secrets/cesium_ion_token` (gitignored, mode 600).
- Release signing key for the in-game updater: `~/.config/war-sandbox/update-signing-key.pem` (mode 600) and the
  repo secret `UPDATE_SIGNING_KEY`. Not in the repo. Backed up 2026-12-03 to the maintainer's private key
  backup (see the homelab notes).

- Godot 4.7.2: `~/.local/opt/godot/4.7.2/`, on PATH as `godot`; export templates in
  `~/.local/share/godot/export_templates/4.7.2.stable/`.
- Blender 5.2.5 LTS: `~/.local/opt/blender/`, on PATH as `blender`.
- Rust: rustup toolchain 1.98.1 (+ `x86_64-pc-windows-gnu`). Ubuntu's `/usr/bin/cargo` is too old;
  scripts put `~/.cargo/bin` first on PATH.
- MinGW-w64, git-lfs: apt.
- mapforge Python venv: `tools/mapforge/.venv` (rasterio, numpy, pyproj); recreate with
  `python3 -m venv tools/mapforge/.venv && tools/mapforge/.venv/bin/pip install rasterio numpy pyproj`.

## Regenerating local data (all gitignored)

```bash
python3 tools/fetch_addons.py                       # Terrain3D into game/addons/
tools/build_native.sh all all                       # Rust extension into game/bin/
tools/godot_import.sh                               # Godot asset import (runs twice, see decisions.md)
tools/mapforge/.venv/bin/python -I tools/mapforge/dem_to_heightmap.py \
    --name suwalki_spike --lat 54.1067 --lon 23.3456 --size 8192 --cell 1
godot --headless --path game --script res://tools/import_heightmap.gd -- \
    --in=../build/maps/suwalki_spike --out=res://maps/suwalki_spike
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

Spike B's textures (CC0, ambientCG, from Terrain3D's demo):

```bash
mkdir -p game/spikes/data/textures
unzip -q -j -o build/cache/Terrain3D_v1.1.0-stable.zip 'demo/assets/textures/*' -d game/spikes/data/textures
sed -i '/^uid=/d; s|res://demo/assets/textures/|res://spikes/data/textures/|g' game/spikes/data/textures/*.import
```
