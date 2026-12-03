# Status

Where the build is, so any session can pick up. Update this file whenever a step finishes.
Plan: [BUILD_PLAN.md](BUILD_PLAN.md). Results and reasons: [decisions.md](decisions.md).

## Current phase: 0 (foundation and spikes)

| Step | State |
|---|---|
| 1. Install tools | Done (see "Dev machine" below) |
| 2. Public repo | Done: https://github.com/ssjrocks/war-sandbox |
| 3. Skeleton (Godot project, Rust sim, binding) | Done |
| 4. CI: Linux + Windows builds, smoke tests, releases on `v*` tags | Done; first run green on both platforms |
| 5. Spike A: 3D Tiles for Godot (globe layer) | Part 1 done (plugin loads, streams, renders on Linux); part 2 needs a Cesium ion token from the user |
| 6. Spike B: real elevation in Terrain3D | Done for elevation; vegetation/land cover deferred to Phase 4 |
| 7. Spike C: scale | Done |
| 8. Spike D: model + soldier import path | Not started |
| 9. Add-ons: update check, error reports | Not started |
| 10. Tag v0.0.1 | Not started |

## Dev machine (not in the repo)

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

Spike B's textures (CC0, ambientCG, from Terrain3D's demo):

```bash
mkdir -p game/spikes/data/textures
unzip -q -j -o build/cache/Terrain3D_v1.1.0-stable.zip 'demo/assets/textures/*' -d game/spikes/data/textures
sed -i '/^uid=/d; s|res://demo/assets/textures/|res://spikes/data/textures/|g' game/spikes/data/textures/*.import
```
