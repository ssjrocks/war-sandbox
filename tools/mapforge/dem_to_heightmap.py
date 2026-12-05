#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""mapforge, step 1: real-world elevation -> game heightmap.

Fetches the Copernicus DEM GLO-30 tiles covering a square around a lat/lon (public AWS bucket, no
account), reprojects them onto a local metric grid centred on that point, and writes:

  <out>/heights.f32   float32 little-endian, row-major; row 0 is the north edge (Godot -Z),
                      column 0 the west edge (-X); sample (i, j) sits at
                      x = origin_x + j*cell, z = origin_z + i*cell
  <out>/meta.json     grid description, source tiles, attribution, check points
  <out>/preview.png   hillshade preview (1024 px)

Coordinates follow Godot: X east, Y up, Z south, metres. The grid is centred on the world origin.

  tools/mapforge/.venv/bin/python tools/mapforge/dem_to_heightmap.py \
      --name suwalki_spike --lat 54.1067 --lon 23.3456 --size 8192 --cell 1
"""

import argparse
import datetime
import json
import math
import shutil
import urllib.error
import urllib.request
from pathlib import Path

import numpy as np
import rasterio
from rasterio.crs import CRS
from rasterio.transform import Affine
from rasterio.warp import Resampling, reproject

ROOT = Path(__file__).resolve().parents[2]
CACHE = ROOT / "build" / "cache" / "dem"
COP_URL = "https://copernicus-dem-30m.s3.amazonaws.com/{0}/{0}.tif"
ATTRIBUTION = (
    "Elevation: Copernicus DEM GLO-30, produced using Copernicus WorldDEM-30 © DLR e.V. 2010-2014 "
    "and © Airbus Defence and Space GmbH 2014-2018 provided under COPERNICUS by the European Union "
    "and ESA; all rights reserved."
)


def tile_name(lat: int, lon: int) -> str:
    ns = "N" if lat >= 0 else "S"
    ew = "E" if lon >= 0 else "W"
    return f"Copernicus_DSM_COG_10_{ns}{abs(lat):02d}_00_{ew}{abs(lon):03d}_00_DEM"


def fetch_tile(lat: int, lon: int) -> Path | None:
    """Returns the cached tile, downloading it first; None for ocean tiles (not published)."""
    name = tile_name(lat, lon)
    path = CACHE / f"{name}.tif"
    if path.exists():
        return path
    CACHE.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(".part")
    try:
        with urllib.request.urlopen(COP_URL.format(name), timeout=120) as r, tmp.open("wb") as f:
            shutil.copyfileobj(r, f)
    except urllib.error.HTTPError as e:
        if e.code in (403, 404):
            return None
        raise
    tmp.replace(path)
    return path


def local_crs(lat: float, lon: float) -> CRS:
    """Transverse Mercator centred on the map: metres, negligible distortion over tens of km."""
    return CRS.from_proj4(
        f"+proj=tmerc +lat_0={lat} +lon_0={lon} +k=1 +x_0=0 +y_0=0 +ellps=WGS84 +units=m +no_defs"
    )


def hillshade(h: np.ndarray, cell: float) -> np.ndarray:
    dy, dx = np.gradient(h, cell)
    slope = np.arctan(np.hypot(dx, dy))
    aspect = np.arctan2(-dx, dy)
    az, alt = math.radians(315), math.radians(45)
    shade = np.sin(alt) * np.cos(slope) + np.cos(alt) * np.sin(slope) * np.cos(az - aspect)
    return (np.clip(shade, 0, 1) * 255).astype(np.uint8)


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--name", required=True)
    ap.add_argument("--lat", type=float, required=True)
    ap.add_argument("--lon", type=float, required=True)
    ap.add_argument("--size", type=float, default=8192, help="square side in metres")
    ap.add_argument("--cell", type=float, default=1.0, help="metres between samples")
    ap.add_argument("--out", type=Path, help="default: build/maps/<name>")
    ap.add_argument("--place", default="", help='where it is, for the credits ("around Sejny, Poland")')
    args = ap.parse_args()

    n = int(round(args.size / args.cell))
    half = n * args.cell / 2
    out = args.out or ROOT / "build" / "maps" / args.name
    out.mkdir(parents=True, exist_ok=True)

    # Tiles covering the box (generous margin in degrees).
    dlat = (half + 1000) / 111_000
    dlon = (half + 1000) / (111_000 * math.cos(math.radians(args.lat)))
    tiles = []
    for la in range(math.floor(args.lat - dlat), math.floor(args.lat + dlat) + 1):
        for lo in range(math.floor(args.lon - dlon), math.floor(args.lon + dlon) + 1):
            p = fetch_tile(la, lo)
            if p:
                tiles.append(p)
    if not tiles:
        raise SystemExit("no DEM tiles cover this area (all ocean?)")

    # Pixel centres at -half + k*cell, so the pixel-corner transform starts half a cell earlier.
    dst_transform = Affine(args.cell, 0, -half - args.cell / 2, 0, -args.cell, half + args.cell / 2)
    dst = np.full((n, n), np.nan, dtype=np.float32)
    crs = local_crs(args.lat, args.lon)
    for i, path in enumerate(tiles):
        with rasterio.open(path) as src:
            reproject(
                source=rasterio.band(src, 1),
                destination=dst,
                dst_transform=dst_transform,
                dst_crs=crs,
                dst_nodata=np.nan,
                init_dest_nodata=(i == 0),
                resampling=Resampling.cubic,
                num_threads=4,
            )
    missing = int(np.isnan(dst).sum())
    dst = np.nan_to_num(dst, nan=0.0)  # sea / no data

    dst.astype("<f4").tofile(out / "heights.f32")

    step = max(1, n // 1024)
    preview = hillshade(dst[::step, ::step], args.cell * step)
    with rasterio.open(
        out / "preview.png", "w", driver="PNG", width=preview.shape[1], height=preview.shape[0], count=1, dtype="uint8"
    ) as png:
        png.write(preview, 1)

    # A few points (centre, quarter points, corners) to check the engine reproduces the same heights.
    checks = []
    for fi, fj in [(0.5, 0.5), (0.25, 0.25), (0.25, 0.75), (0.75, 0.25), (0.75, 0.75), (0.1, 0.9)]:
        i, j = int(fi * (n - 1)), int(fj * (n - 1))
        checks.append({"x": -half + j * args.cell, "z": -half + i * args.cell, "h": float(dst[i, j])})

    meta = {
        "name": args.name,
        "place": args.place or f"{args.lat:.4f} N, {args.lon:.4f} E",
        "centre_lat": args.lat,
        "centre_lon": args.lon,
        "size_m": n * args.cell,
        "cell_m": args.cell,
        "width": n,
        "depth": n,
        "origin_x": -half,
        "origin_z": -half,
        "height_min": float(dst.min()),
        "height_max": float(dst.max()),
        "height_mean": float(dst.mean()),
        "missing_samples": missing,
        "crs": crs.to_proj4(),
        "vertical_datum": "EGM2008 (Copernicus DEM)",
        "surface": "DSM: includes forest canopy and buildings",
        "sources": [p.name for p in tiles],
        "attribution": ATTRIBUTION,
        "created": datetime.datetime.now(datetime.UTC).isoformat(timespec="seconds"),
        "checks": checks,
    }
    (out / "meta.json").write_text(json.dumps(meta, indent=2) + "\n")
    print(
        f"{args.name}: {n}x{n} @ {args.cell} m, heights {meta['height_min']:.1f}..{meta['height_max']:.1f} m, "
        f"{missing} missing, {len(tiles)} tile(s) -> {out}"
    )


if __name__ == "__main__":
    main()
