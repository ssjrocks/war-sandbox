#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""mapforge, step 3: bare ground, canopy and a ground colour map for a map with land cover and features
(dem_to_heightmap.py, then map_features.py).

The Copernicus DEM is a surface model: forest canopy and roofs are part of its "ground". This step:

  ground   marks cells that aren't bare ground (WorldCover trees, OSM woods and building footprints,
           widened by 4 m to catch the edges), fills them from the open ground around them
           (coarse-to-fine, then smoothed), and writes that as heights.f32. The surface model it
           started from is kept in build/cache/dsm/<name>.f32, so the step can run again.
  canopy   canopy.u8: what was taken off (surface - ground), in quarter metres (0-63.75 m), for line
           of sight through woods and buildings.
  obstacles obstacles.u8: what stands on each height cell, for the simulation's line of sight and
           rounds: kind in the top two bits (0 open, 1 woods, 2 building) and height in whole metres
           in the low six (0-63). Woods are tree cells with 3 m or more of canopy, at the canopy's
           height; buildings come from their OSM footprints at their OSM heights (single houses are
           too small for the 30 m surface model to show).
  going    going.u8: the ground for movement, one byte per height cell: 0 open, 1 road (paved roads,
           about 6 m wide), 2 track (tracks and unpaved roads), 3 water (OSM water, rivers 3 m or
           wider, WorldCover water), 4 wetland (OSM wetland, WorldCover wetland). Roads and tracks
           win over water (bridges) and wetland (causeways); footpaths count as open ground. Woods
           and trees are cleared off roads and tracks, so a forest road is an open lane.
  water    a "level" (metres) on each OSM water area in features.json, for the game's water surfaces:
           the bare ground's 80th percentile inside it plus 0.15 m, but no higher than the lowest point of
           its shore plus 0.25 m, so no water floats above dry land.
  trees    trees.f32: one tree about every --tree-spacing metres (jittered) on WorldCover tree cells
           where the canopy is over 3 m, as float32 (x, z, height) triples; height from the canopy.
  colour   colour.png: an RGBA tint per height sample for the terrain (Terrain3D's colour map: RGB
           multiplies the ground texture, alpha 0.5 leaves its roughness as it is) from land cover,
           with roads and water drawn on top. Grass, the texture's own look, is white.

  tools/mapforge/.venv/bin/python -I tools/mapforge/ground.py --map game/assets/maps/suwalki_4km

Then re-import the terrain (tools/godot_import.sh, then import_heightmap.gd: see docs/STATUS.md).
"""

import argparse
import json
from pathlib import Path

import numpy as np
import rasterio
from rasterio.features import rasterize
from rasterio.transform import Affine

ROOT = Path(__file__).resolve().parents[2]
CACHE = ROOT / "build" / "cache" / "dsm"

# Ground tint by WorldCover class (multiplies the terrain textures, so all at most 1; grass is neutral).
TINT = {
    10: (0.55, 0.68, 0.48), 20: (0.80, 0.88, 0.68), 30: (1.00, 1.00, 1.00), 40: (1.00, 0.92, 0.60),
    50: (0.88, 0.84, 0.82), 60: (1.00, 0.95, 0.85), 70: (1.00, 1.00, 1.00), 80: (0.35, 0.50, 0.80),
    90: (0.72, 0.86, 0.74), 95: (0.55, 0.70, 0.55), 100: (0.95, 0.98, 0.80),
}
PAVED = (0.42, 0.42, 0.44)
DIRT = (0.95, 0.80, 0.60)
WATER = (0.30, 0.45, 0.75)

# OSM highway kinds for vehicles (anything else, footways and paths, is open ground) and surfaces that
# make a road a track.
ROADS = {"motorway", "trunk", "primary", "secondary", "tertiary", "unclassified", "residential",
         "living_street", "service", "motorway_link", "trunk_link", "primary_link", "secondary_link",
         "tertiary_link", "road"}
UNPAVED = {"unpaved", "dirt", "ground", "gravel", "fine_gravel", "compacted", "sand", "grass", "earth", "mud"}


def fill(h: np.ndarray, valid: np.ndarray) -> np.ndarray:
    """Fills the invalid cells of `h` from the valid ones, coarse to fine (a pull-push pyramid)."""
    if valid.all():
        return h
    n, m = h.shape
    if n <= 4 or m <= 4:
        out = h.copy()
        out[~valid] = h[valid].mean() if valid.any() else 0.0
        return out
    # Pull: 2 x 2 averages of the valid cells.
    n2, m2 = (n + 1) // 2, (m + 1) // 2
    hp = np.zeros((n2 * 2, m2 * 2), dtype=np.float64)
    vp = np.zeros_like(hp)
    hp[:n, :m] = np.where(valid, h, 0.0)
    vp[:n, :m] = valid
    s = hp.reshape(n2, 2, m2, 2).sum(axis=(1, 3))
    c = vp.reshape(n2, 2, m2, 2).sum(axis=(1, 3))
    coarse = np.where(c > 0, s / np.maximum(c, 1), 0.0)
    filled = fill(coarse, c > 0)
    # Push: back up (each coarse cell to its 2 x 2), keeping what was valid, then relax the filled
    # cells at this level so the coarse cells' edges don't show (a multigrid-style fill).
    up = np.repeat(np.repeat(filled, 2, axis=0), 2, axis=1)[:n, :m]
    return smooth(np.where(valid, h, up), valid, 12)


def smooth(h: np.ndarray, fixed: np.ndarray, rounds: int) -> np.ndarray:
    """Relaxes the filled cells towards the average of their neighbours (valid cells stay put)."""
    h = h.copy()
    free = ~fixed
    for _ in range(rounds):
        p = np.pad(h, 1, mode="edge")
        avg = (p[:-2, 1:-1] + p[2:, 1:-1] + p[1:-1, :-2] + p[1:-1, 2:]) / 4.0
        h[free] = avg[free]
    return h


def dilate(mask: np.ndarray, cells: int) -> np.ndarray:
    out = mask.copy()
    for _ in range(cells):
        p = np.pad(out, 1)
        out = p[1:-1, 1:-1] | p[:-2, 1:-1] | p[2:, 1:-1] | p[1:-1, :-2] | p[1:-1, 2:]
    return out


def burn(shapes: list, n: int, tf: Affine) -> np.ndarray:
    if not shapes:
        return np.zeros((n, n), dtype=bool)
    return rasterize(shapes, out_shape=(n, n), transform=tf, all_touched=True, dtype=np.uint8).astype(bool)


def lines(items: list, width_px: float) -> list:
    return [{"type": "LineString", "coordinates": it["points"]} for it in items if len(it["points"]) >= 2]


def polys(items: list) -> list:
    return [{"type": "Polygon", "coordinates": [it["points"]]} for it in items if len(it["points"]) >= 4]


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--map", required=True, type=Path)
    ap.add_argument("--edge-m", type=float, default=4.0, help="how far around trees and buildings to treat as not ground")
    ap.add_argument("--tree-spacing", type=float, default=7.0, help="metres between trees in woods")
    a = ap.parse_args()
    map_dir = a.map.resolve()
    meta = json.loads((map_dir / "meta.json").read_text())
    n, cell, half = meta["width"], meta["cell_m"], meta["size_m"] / 2
    assert meta["depth"] == n, "square maps only"
    CACHE.mkdir(parents=True, exist_ok=True)
    dsm_path = CACHE / f"{meta['name']}.f32"
    if not dsm_path.exists():
        if meta.get("surface", "").startswith("DTM"):
            raise SystemExit(f"{dsm_path} is missing and heights.f32 is already bare ground: "
                             "run dem_to_heightmap.py again first")
        dsm_path.write_bytes((map_dir / "heights.f32").read_bytes())
    dsm = np.fromfile(dsm_path, dtype="<f4").reshape(n, n).astype(np.float64)
    # Map metres (x east, z south) -> pixels of the height grid: row = (z - origin_z) / cell.
    tf = Affine(cell, 0, meta["origin_x"], 0, cell, meta["origin_z"])
    feats = json.loads((map_dir / "features.json").read_text())
    lc = meta["landcover"]
    cover = np.fromfile(map_dir / lc["file"], dtype=np.uint8).reshape(lc["depth"], lc["width"])
    # Land cover cell -> height cells (nearest).
    k = lc["cell_m"] / cell
    rows = np.minimum((np.arange(n) / k).astype(int), lc["depth"] - 1)
    cover_h = cover[np.ix_(rows, rows)]

    buildings = burn(polys(feats["buildings"]), n, tf)
    woods = burn(polys(feats["woods"]), n, tf)
    not_ground = dilate((cover_h == 10) | woods | buildings, int(round(a.edge_m / cell)))
    ground = fill(dsm, ~not_ground)
    ground = smooth(ground, ~not_ground, 60)
    ground = np.minimum(ground, dsm)  # never above the surface it came from
    canopy = np.clip(dsm - ground, 0.0, 63.75)

    ground.astype("<f4").tofile(map_dir / "heights.f32")

    # Going: roads (widened to about 6 m) and tracks, water, wetland.
    vehicle_ways = [r for r in feats["roads"] if r["kind"] in ROADS or r["kind"] == "track"]
    is_track = lambda r: r["kind"] == "track" or r.get("surface", "") in UNPAVED
    road = dilate(burn(lines([r for r in vehicle_ways if not is_track(r)], 1), n, tf), 1)
    track = burn(lines([r for r in vehicle_ways if is_track(r)], 1), n, tf) & ~road
    water_polys = [{"type": "Polygon", "coordinates": [w["points"]]} for w in feats["water"] if len(w["points"]) >= 4]
    open_water = (rasterize(water_polys, out_shape=(n, n), transform=tf, all_touched=False, dtype=np.uint8).astype(bool)
                  if water_polys else np.zeros((n, n), dtype=bool))
    rivers = burn(lines([w for w in feats["waterways"] if w.get("width", 0) >= 3], 1), n, tf)
    water_cells = open_water | rivers | (cover_h == 80)
    wet_cells = burn(polys([w for w in feats["woods"] if w["kind"] == "wetland"]), n, tf) | (cover_h == 90)
    going = np.zeros((n, n), dtype=np.uint8)
    going[wet_cells] = 4
    going[water_cells] = 3
    going[track] = 2
    going[road] = 1
    going.tofile(map_dir / "going.u8")

    # Water levels for the game's water surfaces.
    gi = lambda x, z: ground[min(max(int(round((z - meta["origin_z"]) / cell)), 0), n - 1),
                             min(max(int(round((x - meta["origin_x"]) / cell)), 0), n - 1)]
    for w in feats["water"]:
        if len(w["points"]) < 4:
            continue
        inside = rasterize([({"type": "Polygon", "coordinates": [w["points"]]}, 1)], out_shape=(n, n),
                           transform=tf, all_touched=False, dtype=np.uint8).astype(bool)
        shore = np.array([gi(p[0], p[1]) for p in w["points"]])
        cap = float(shore.min()) + 0.25
        level = float(np.percentile(ground[inside], 80)) + 0.15 if inside.any() else cap
        w["level"] = round(min(level, cap), 2)
    (map_dir / "features.json").write_text(json.dumps(feats, separators=(",", ":")) + "\n")
    lane = road | track

    # Trees: a jittered grid over tree cells with a real canopy; height from the canopy (the DEM's 30 m
    # cells smooth it, so a little spread is added).
    rng_t = np.random.default_rng(11)
    sp = a.tree_spacing
    g = np.arange(-half + sp / 2, half, sp)
    tx, tz = np.meshgrid(g, g)
    tx = tx.ravel() + rng_t.uniform(-0.4, 0.4, tx.size) * sp
    tz = tz.ravel() + rng_t.uniform(-0.4, 0.4, tz.size) * sp
    ti = np.clip(((tz - meta["origin_z"]) / cell).astype(int), 0, n - 1)
    tj = np.clip(((tx - meta["origin_x"]) / cell).astype(int), 0, n - 1)
    keep = (cover_h[ti, tj] == 10) & (canopy[ti, tj] > 3.0) & ~buildings[ti, tj] & ~lane[ti, tj] & ~water_cells[ti, tj]
    th = np.clip(canopy[ti, tj] * rng_t.uniform(0.85, 1.25, ti.size), 4.0, 32.0)
    trees = np.stack([tx[keep], tz[keep], th[keep]], axis=1).astype("<f4")
    trees.tofile(map_dir / "trees.f32")
    np.round(canopy * 4.0).astype(np.uint8).tofile(map_dir / "canopy.u8")

    # Obstacles: woods from the canopy, then buildings (their own heights) over them.
    woods_cells = ((cover_h == 10) | woods) & (canopy >= 3.0) & ~lane & ~water_cells
    kind = np.where(woods_cells, 1, 0).astype(np.uint8)
    height = np.where(woods_cells, np.round(canopy), 0).astype(np.int32)
    shapes = [({"type": "Polygon", "coordinates": [b["points"]]}, int(min(round(b["height"]), 63)))
              for b in feats["buildings"] if len(b["points"]) >= 4]
    if shapes:
        bh = rasterize(shapes, out_shape=(n, n), transform=tf, all_touched=False, dtype=np.int32)
        kind = np.where(bh > 0, 2, kind).astype(np.uint8)
        height = np.where(bh > 0, bh, height)
    obstacles = (kind << 6) | np.clip(height, 0, 63).astype(np.uint8)
    obstacles.astype(np.uint8).tofile(map_dir / "obstacles.u8")

    # Colour map: land cover tint, then water and roads on top.
    rgb = np.ones((n, n, 3), dtype=np.float64)
    for code, tint in TINT.items():
        rgb[cover_h == code] = tint
    rng = np.random.default_rng(7)
    rgb *= 1.0 + rng.normal(0.0, 0.03, size=(n, n, 1))  # a little grain
    water = burn(polys(feats["water"]), n, tf) | burn(lines(feats["waterways"], 1), n, tf)
    rgb[water] = WATER
    paved = burn(lines([r for r in feats["roads"] if r["width"] >= 4 and r["kind"] != "track"], 1), n, tf)
    dirt = burn(lines([r for r in feats["roads"] if r["width"] < 4 or r["kind"] == "track"], 1), n, tf)
    rgb[dirt] = DIRT
    rgb[paved] = PAVED
    rgba = np.concatenate([np.clip(rgb, 0.0, 1.0), np.full((n, n, 1), 0.5)], axis=2)
    img = np.round(rgba * 255).astype(np.uint8).transpose(2, 0, 1)
    with rasterio.open(map_dir / "colour.png", "w", driver="PNG", width=n, height=n, count=4, dtype="uint8") as dst:
        dst.write(img)

    tree_cells = cover_h == 10
    meta["surface"] = "DTM: forest canopy and buildings taken off by mapforge's ground.py (canopy.u8 holds what was)"
    meta["canopy"] = {"file": "canopy.u8", "scale_m": 0.25, "note": "surface minus ground, quarter metres"}
    meta["colour"] = {"file": "colour.png", "note": "Terrain3D colour map: RGB tint (grass white), alpha 0.5"}
    meta["obstacles"] = {
        "file": "obstacles.u8", "encoding": "kind << 6 | height_m; kind 0 open, 1 woods, 2 building",
        "woods_share": round(float((kind == 1).mean()), 3), "building_share": round(float((kind == 2).mean()), 4),
    }
    meta["going"] = {
        "file": "going.u8", "encoding": "0 open, 1 road, 2 track, 3 water, 4 wetland",
        "shares": {k: round(float((going == v).mean()), 4) for k, v in
                   (("road", 1), ("track", 2), ("water", 3), ("wetland", 4))},
    }
    meta["trees"] = {"file": "trees.f32", "count": int(len(trees)), "spacing_m": sp,
                     "note": "float32 x, z, height (metres) per tree"}
    meta["ground_stats"] = {
        "not_ground_share": round(float(not_ground.mean()), 3),
        "canopy_mean_trees_m": round(float(canopy[tree_cells].mean()), 1) if tree_cells.any() else 0.0,
        "canopy_mean_buildings_m": round(float(canopy[buildings].mean()), 1) if buildings.any() else 0.0,
        "canopy_mean_open_m": round(float(canopy[~not_ground].mean()), 2),
    }
    gh = ground.astype(np.float32)
    # Check points (what Terrain3D's import compares against) now give the ground's height.
    for c in meta.get("checks", []):
        i = int(round((c["z"] - meta["origin_z"]) / cell))
        j = int(round((c["x"] - meta["origin_x"]) / cell))
        c["h"] = float(gh[min(max(i, 0), n - 1), min(max(j, 0), n - 1)])
    meta["height_min"], meta["height_max"], meta["height_mean"] = float(gh.min()), float(gh.max()), float(gh.mean())
    (map_dir / "meta.json").write_text(json.dumps(meta, indent=2) + "\n")
    print(f"ground: {meta['ground_stats']}")


if __name__ == "__main__":
    main()
