#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""mapforge, step 4: far terrain round a map, so the world doesn't stop at the playable edge.

Reprojects the Copernicus DEM GLO-30 tile already in build/cache/dem (dem_to_heightmap.py fetched it)
onto the map's own local grid, coarser and wider than the map, and writes:

  far.f32         float32 little-endian, row-major like heights.f32 (row 0 north, column 0 west); sample
                  (i, j) at x = origin_x + j*cell, z = origin_z + i*cell, in the map's coordinates. A surface
                  model: forest and towns are part of it, which at a distance reads as their bulk. The grid
                  is aligned so the map's edges lie on its lines.
  far_cover.u8    one byte per far sample: 0 open land, 1 woods, 2 water. From the DEM alone (no land-cover
                  download): water where the DEM is dead flat (Copernicus levels lakes), woods where the
                  surface is rough and stands over its surroundings. Checked against the map's own ESA
                  WorldCover window; the scores are printed and kept in meta.json.
  far_collar.f32  a finer grid over the map's square, for the band just inside its edge: the lowest ground
                  within one collar cell, minus a drop. Drawn under the map, where it's hidden, it fills the
                  strip that Terrain3D leaves out along the edge of its data at a distance.
  meta.json       gains "far": the grids' sizes, cells and origins.

It only reads DEM tiles already in the cache (no download) and refuses a box that needs another; --fit
shrinks the box until it doesn't (around Suwałki the cached tiles end 11 km south of the town).

  tools/mapforge/.venv/bin/python -I tools/mapforge/far_terrain.py --map game/assets/maps/suwalki_4km
"""

import argparse
import json
import math
from pathlib import Path

import numpy as np
import rasterio
from numpy.lib.stride_tricks import sliding_window_view
from rasterio.crs import CRS
from rasterio.transform import Affine
from rasterio.warp import Resampling, reproject

ROOT = Path(__file__).resolve().parents[2]
CACHE = ROOT / "build" / "cache" / "dem"
OPEN, WOODS, WATER = 0, 1, 2
# Woods: rougher than this (mean |DEM - its 3x3 mean| in metres, over a far cell and its neighbours) and
# this much over the surface's morphological opening (what's left when blocks narrower than ~1 km are
# taken off). Picked on the Suwalki map against WorldCover: 0.71 precision, 0.62 recall at 64 m cells.
ROUGH_M = 1.0
PROUD_M = 3.0
OPEN_RADIUS = 8  # far cells
WATER_SHARE = 0.6  # of the 30 m DEM samples in a far cell that are dead flat


def tile_path(lat: int, lon: int) -> Path:
    ns = "N" if lat >= 0 else "S"
    ew = "E" if lon >= 0 else "W"
    name = f"Copernicus_DSM_COG_10_{ns}{abs(lat):02d}_00_{ew}{abs(lon):03d}_00_DEM"
    return CACHE / f"{name}.tif"


def needed_tiles(lat: float, lon: float, reach_m: float) -> tuple[list[Path], list[str]]:
    """The DEM tiles a box reaching reach_m from (lat, lon) needs: the cached ones, and the names of the rest."""
    dlat = reach_m / 111_000
    dlon = reach_m / (111_000 * math.cos(math.radians(lat)))
    tiles, missing = [], []
    for la in range(math.floor(lat - dlat), math.floor(lat + dlat) + 1):
        for lo in range(math.floor(lon - dlon), math.floor(lon + dlon) + 1):
            p = tile_path(la, lo)
            (tiles if p.exists() else missing).append(p if p.exists() else p.name)
    return tiles, missing


def window(a: np.ndarray, r: int, op) -> np.ndarray:
    """op (np.min, np.max, np.mean) over the (2r+1)^2 square round each sample, edges clamped."""
    p = np.pad(a, ((r, r), (0, 0)), mode="edge")
    a = op(sliding_window_view(p, 2 * r + 1, axis=0), axis=-1)
    p = np.pad(a, ((0, 0), (r, r)), mode="edge")
    return op(sliding_window_view(p, 2 * r + 1, axis=1), axis=-1)


def cover(src_paths: list[Path], dst_transform: Affine, crs: CRS, n: int) -> tuple[np.ndarray, np.ndarray]:
    """The far grid's surface heights (averaged) and its cover classes."""
    height = np.full((n, n), np.nan, dtype=np.float32)
    flat = np.full((n, n), np.nan, dtype=np.float32)
    rough = np.full((n, n), np.nan, dtype=np.float32)
    for k, path in enumerate(src_paths):
        with rasterio.open(path) as src:
            dem = src.read(1).astype(np.float32)
            spread = window(dem, 1, np.max) - window(dem, 1, np.min)
            layers = [(dem, height), ((spread == 0).astype(np.float32), flat),
                      (np.abs(dem - window(dem, 1, np.mean)), rough)]
            for source, dest in layers:
                reproject(source=source, destination=dest, src_transform=src.transform, src_crs=src.crs,
                          dst_transform=dst_transform, dst_crs=crs, dst_nodata=np.nan,
                          init_dest_nodata=(k == 0), resampling=Resampling.average, num_threads=4)
    missing = int(np.isnan(height).sum())
    if missing:
        raise SystemExit(f"{missing} far samples have no DEM data")
    opened = window(window(height, OPEN_RADIUS, np.min), OPEN_RADIUS, np.max)
    proud = window(height - opened, 1, np.mean)
    classes = np.full((n, n), OPEN, dtype=np.uint8)
    classes[(window(rough, 1, np.mean) > ROUGH_M) & (proud > PROUD_M)] = WOODS
    classes[flat > WATER_SHARE] = WATER
    return height, classes


def score(classes: np.ndarray, map_dir: Path, meta: dict, j0: int, cells: int, cell: float) -> dict:
    """How the cover classes match the map's own WorldCover window, far sample by far sample."""
    lc_meta = meta.get("landcover")
    if not lc_meta or not (map_dir / lc_meta["file"]).exists():
        return {}
    w = int(lc_meta["width"])
    lc = np.fromfile(map_dir / lc_meta["file"], dtype=np.uint8).reshape(int(lc_meta["depth"]), w)
    k = int(round(cell / float(lc_meta["cell_m"])))
    half = k // 2
    pad = np.pad(lc, half, mode="edge")
    truth = np.zeros((cells, cells), dtype=np.uint8)
    for i in range(cells):
        for j in range(cells):
            block = pad[i * k:i * k + k, j * k:j * k + k]
            truth[i, j] = np.bincount(block.ravel(), minlength=256).argmax()
    ours = classes[j0:j0 + cells, j0:j0 + cells]
    out = {}
    for name, ours_k, truth_k in (("woods", WOODS, 10), ("water", WATER, 80)):
        hit = int(((ours == ours_k) & (truth == truth_k)).sum())
        out[name] = {"precision": round(hit / max(int((ours == ours_k).sum()), 1), 2),
                     "recall": round(hit / max(int((truth == truth_k).sum()), 1), 2)}
    return out


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--map", required=True, type=Path)
    ap.add_argument("--size", type=float, default=23040.0, help="side of the square in metres")
    ap.add_argument("--cell", type=float, default=64.0, help="metres between samples (divides the map's size)")
    ap.add_argument("--collar-cell", type=float, default=16.0, help="the collar's spacing (divides --cell)")
    ap.add_argument("--band", type=float, default=256.0, help="how far the collar reaches in from the edge")
    ap.add_argument("--drop", type=float, default=0.3, help="metres under the map's lowest nearby ground")
    ap.add_argument("--fit", action="store_true", help="shrink the box to the cached DEM tiles instead of failing")
    a = ap.parse_args()
    map_dir = a.map.resolve()
    meta = json.loads((map_dir / "meta.json").read_text())
    size_m = float(meta["size_m"])
    mx0, mz0 = float(meta["origin_x"]), float(meta["origin_z"])
    if size_m % a.cell or a.cell % a.collar_cell or a.band % a.collar_cell:
        raise SystemExit("--cell must divide the map's size, and --collar-cell divide --cell and --band")
    lat, lon = meta["centre_lat"], meta["centre_lon"]
    n = int(round(a.size / a.cell))
    # The cached tiles the box needs; refuse rather than download (or, with --fit, shrink the box).
    while True:
        tiles, missing = needed_tiles(lat, lon, n * a.cell / 2 + abs(mx0 + size_m / 2))
        if not missing:
            break
        if not a.fit or (n - 2) * a.cell < size_m + 2 * a.cell:
            raise SystemExit(f"{missing[0]} isn't cached: make the box smaller (--size, --fit) or fetch it first")
        n -= 2
    if n * a.cell < a.size:
        print(f"far: box shrunk to {n * a.cell:.0f} m to stay on the cached DEM tiles")
    # The far grid's lines through the map's edges: its origin the map's, less a whole number of cells.
    k = int(round((n * a.cell / 2 + mx0) / a.cell))
    ox, oz = mx0 - k * a.cell, mz0 - k * a.cell
    crs = CRS.from_proj4(meta["crs"].replace("=True", ""))
    # Sample (i, j) averages the cell centred on its grid point; row 0 is the north edge (smallest z),
    # and the local grid's z runs south, so the raster's y is -z.
    transform = Affine(a.cell, 0, ox - a.cell / 2, 0, -a.cell, -oz + a.cell / 2)
    far, classes = cover(tiles, transform, crs, n)
    far.astype("<f4").tofile(map_dir / "far.f32")
    classes.tofile(map_dir / "far_cover.u8")
    cells = int(size_m / a.cell)
    scores = score(classes, map_dir, meta, k, cells, a.cell)

    # The collar: the map's lowest ground within one collar cell of each collar point, less the drop.
    w, d = int(meta["width"]), int(meta["depth"])
    heights = np.fromfile(map_dir / "heights.f32", dtype="<f4").reshape(d, w)
    step = int(round(a.collar_cell / float(meta["cell_m"])))
    lowest = window(heights, step, np.min)
    cw = int(size_m / a.collar_cell) + 1
    idx = np.minimum(np.arange(cw) * step, np.array([d - 1, w - 1])[:, None])
    collar = lowest[np.ix_(idx[0], idx[1])] - a.drop
    collar.astype("<f4").tofile(map_dir / "far_collar.f32")

    meta["far"] = {
        "file": "far.f32", "size_m": n * a.cell, "cell_m": a.cell, "width": n, "depth": n,
        "origin_x": ox, "origin_z": oz,
        "height_min": round(float(far.min()), 1), "height_max": round(float(far.max()), 1),
        "note": "surface model (forest and buildings included), averaged; for the view beyond the map only",
        "cover": {"file": "far_cover.u8", "classes": {"0": "open", "1": "woods", "2": "water"},
                  "note": "from the DEM alone: roughness and height over the surroundings; water dead flat",
                  "score_on_map": scores},
        "collar": {"file": "far_collar.f32", "cell_m": a.collar_cell, "width": cw, "depth": cw,
                   "origin_x": mx0, "origin_z": mz0, "band_m": a.band, "drop_m": a.drop,
                   "note": "the map's lowest ground within one cell, less drop_m: drawn under the map's edge"},
    }
    (map_dir / "meta.json").write_text(json.dumps(meta, indent=2) + "\n")
    shares = {name: round(float((classes == v).mean()), 3) for name, v in (("woods", WOODS), ("water", WATER))}
    print(f"far: {n}x{n} @ {a.cell} m from ({ox}, {oz}), heights {far.min():.1f}..{far.max():.1f} m, "
          f"cover {shares}, against WorldCover on the map {scores}; collar {cw}x{cw} @ {a.collar_cell} m")


if __name__ == "__main__":
    main()
