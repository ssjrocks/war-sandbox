#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""mapforge: a playable map from a box on the globe, in one command.

Runs every mapforge step for a square centred on a lat/lon, then imports it into the game:

  1. dem_to_heightmap.py  Copernicus DEM GLO-30 -> heights.f32 on a local grid (downloads its tiles)
  2. map_features.py      ESA WorldCover land cover and OpenStreetMap features (downloads both)
  3. ground.py            bare ground, canopy, obstacles, going, trees, colour map
  4. far_terrain.py       the country round the map, from the cached DEM tiles (--fit)
  5. preview_features.py  build/maps/<name>_features.png, to check the layers line up
  6. import_heightmap.gd  Terrain3D regions in <map>/terrain, then Godot's asset import

The map lands in game/assets/maps/<name>; start the game on it with --map=<name>. Before committing a
map, add a row per file to assets/MANIFEST.csv (python3 tools/check_manifest.py lists what's missing).

  tools/mapforge/.venv/bin/python -I tools/mapforge/make_map.py \\
      --name budzisko_8km --lat 54.272 --lon 23.09 --size 8192 \\
      --place "Szypliszki and the Budzisko border crossing, Poland"

Heavy at 8 km (several GB of memory): run it under `heavy` on a shared machine.
"""

import argparse
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
HERE = Path(__file__).resolve().parent
STEPS = ["dem", "features", "ground", "far", "preview", "import"]


def run(cmd: list[str], cwd: Path = ROOT) -> None:
    print("+ " + " ".join(cmd), flush=True)
    t0 = time.monotonic()
    done = subprocess.run(cmd, cwd=cwd)
    if done.returncode != 0:
        raise SystemExit(f"step failed (exit {done.returncode}): {' '.join(cmd)}")
    print(f"  ({time.monotonic() - t0:.0f} s)", flush=True)


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--name", required=True, help="folder name under game/assets/maps (letters, digits, _)")
    ap.add_argument("--lat", type=float, required=True, help="centre latitude, degrees north")
    ap.add_argument("--lon", type=float, required=True, help="centre longitude, degrees east")
    ap.add_argument("--place", default="", help='where it is, for the in-game credits ("around Sejny, Poland")')
    ap.add_argument("--size", type=float, default=4096, help="side of the square, metres (a multiple of 2048)")
    ap.add_argument("--cell", type=float, default=2.0, help="metres between height samples")
    ap.add_argument("--far-size", type=float, default=23040, help="side of the far terrain's square, metres")
    ap.add_argument("--from", dest="start", choices=STEPS, default=STEPS[0], help="skip the steps before this one")
    a = ap.parse_args()
    if not a.name.replace("_", "").isalnum() or a.name != a.name.lower():
        raise SystemExit("--name: lower-case letters, digits and _ only")
    if a.size % (1024 * a.cell):
        raise SystemExit(f"--size must be a multiple of {1024 * a.cell:g} m (Terrain3D regions of 1024 samples)")
    py = [sys.executable, "-I"]
    rel = f"game/assets/maps/{a.name}"
    out = ROOT / rel
    godot = shutil.which("godot") or "godot"
    todo = STEPS[STEPS.index(a.start):]
    if "dem" in todo:
        run(py + [str(HERE / "dem_to_heightmap.py"), "--name", a.name, "--lat", str(a.lat), "--lon", str(a.lon),
                  "--size", f"{a.size:g}", "--cell", f"{a.cell:g}", "--out", rel, "--place", a.place])
        # Its hillshade isn't game data: keep it with the other previews.
        (ROOT / "build" / "maps").mkdir(parents=True, exist_ok=True)
        (out / "preview.png").replace(ROOT / "build" / "maps" / f"{a.name}_hillshade.png")
    if not (out / "meta.json").exists():
        raise SystemExit(f"{rel}/meta.json is missing: start from the dem step")
    if "features" in todo:
        run(py + [str(HERE / "map_features.py"), "--map", rel])
    if "ground" in todo:
        run(py + [str(HERE / "ground.py"), "--map", rel])
    if "far" in todo:
        run(py + [str(HERE / "far_terrain.py"), "--map", rel, "--size", f"{a.far_size:g}", "--fit"])
    if "preview" in todo:
        (ROOT / "build" / "maps").mkdir(parents=True, exist_ok=True)
        run(py + [str(HERE / "preview_features.py"), "--map", rel, "--out", f"build/maps/{a.name}_features.png"])
    if "import" in todo:
        run([godot, "--headless", "--path", "game", "--script", "res://tools/import_heightmap.gd", "--",
             f"--in=assets/maps/{a.name}", f"--out=res://assets/maps/{a.name}"])
        run([str(ROOT / "tools" / "godot_import.sh")])
    print(f"MAP OK {a.name}: start the game with --map={a.name}")


if __name__ == "__main__":
    main()
