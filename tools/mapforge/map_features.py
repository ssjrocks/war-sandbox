#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""mapforge, step 2: land cover and OpenStreetMap features for a map made by dem_to_heightmap.py.

Reads <map>/meta.json (its local grid and projection), then:

  fetch    OpenStreetMap: roads, rail, waterways and water, buildings, walls and fences, power lines,
           woods and land use inside the map (Overpass API; cached in build/cache/osm/).
           ESA WorldCover 2021 (10 m land cover): only the map's window, read from the public
           cloud-optimised GeoTIFF with HTTP range requests (cached in build/cache/worldcover/).
  process  land cover onto the map's grid at --cover-cell metres (nearest class), and the OSM
           features into map metres (X east, Z south, from the map's centre): roads with a width
           from their type, buildings with a height from their levels or type, water as areas and
           lines, barriers and power lines as lines.
  package  <map>/landcover.u8   uint8, row-major, row 0 the north edge; WorldCover class codes
                                (10 trees, 20 shrubs, 30 grass, 40 crops, 50 built-up, 60 bare,
                                70 snow, 80 water, 90 wetland, 95 mangroves, 100 moss)
           <map>/features.json  roads, rails, buildings, water, waterways, barriers, power, woods
           <map>/ATTRIBUTION.txt
           and meta.json gains a "landcover" grid entry, "features" counts and the new credits.

  tools/mapforge/.venv/bin/python -I tools/mapforge/map_features.py --map game/assets/maps/suwalki_4km
"""

import argparse
import datetime
import json
import math
import time
import urllib.parse
import urllib.request
from pathlib import Path

import numpy as np
import rasterio
from pyproj import Transformer
from rasterio.crs import CRS
from rasterio.transform import Affine
from rasterio.warp import Resampling, reproject

ROOT = Path(__file__).resolve().parents[2]
CACHE = ROOT / "build" / "cache"
OVERPASS = "https://overpass-api.de/api/interpreter"
# A generic client name: requests carry nothing about who runs this.
USER_AGENT = "mapforge/0.2 (open map data for a game sandbox)"
WORLDCOVER = (
    "https://esa-worldcover.s3.eu-central-1.amazonaws.com/v200/2021/map/"
    "ESA_WorldCover_10m_2021_v200_{tile}_Map.tif"
)
ATTRIBUTION = {
    "osm": "Map features: © OpenStreetMap contributors, available under the Open Database Licence "
    "(ODbL 1.0), https://www.openstreetmap.org/copyright",
    "worldcover": "Land cover: © ESA WorldCover project 2021 / Contains modified Copernicus Sentinel data "
    "(2021) processed by ESA WorldCover consortium, licensed CC BY 4.0",
}

# Road width (m) by OSM highway type; anything else listed here is a road, the rest is skipped.
ROAD_WIDTH = {
    "motorway": 14.0, "trunk": 12.0, "primary": 9.0, "secondary": 8.0, "tertiary": 7.0,
    "unclassified": 5.5, "residential": 5.5, "living_street": 4.5, "service": 4.0,
    "track": 3.0, "path": 1.5, "footway": 1.5, "cycleway": 2.0, "bridleway": 2.0,
    "motorway_link": 7.0, "trunk_link": 7.0, "primary_link": 6.0, "secondary_link": 6.0,
    "tertiary_link": 5.5,
}
# Building height (m) when OSM gives neither height nor levels.
BUILDING_HEIGHT = {
    "house": 7.0, "detached": 7.0, "residential": 9.0, "apartments": 15.0, "farm": 7.0,
    "barn": 8.0, "farm_auxiliary": 5.0, "shed": 3.0, "garage": 3.0, "garages": 3.0,
    "church": 18.0, "industrial": 10.0, "warehouse": 9.0, "commercial": 10.0, "retail": 6.0,
    "school": 10.0, "greenhouse": 4.0, "roof": 4.0,
}
LEVEL_M = 3.0


def load_meta(map_dir: Path) -> dict:
    return json.loads((map_dir / "meta.json").read_text())


def transformers(meta: dict) -> tuple[Transformer, Transformer]:
    """WGS84 lon/lat -> map metres (x east, northing), and back."""
    to_map = Transformer.from_crs("EPSG:4326", meta["crs"], always_xy=True)
    to_ll = Transformer.from_crs(meta["crs"], "EPSG:4326", always_xy=True)
    return to_map, to_ll


def bbox_ll(meta: dict, to_ll: Transformer, margin: float = 100.0) -> tuple[float, float, float, float]:
    """(south, west, north, east) in degrees covering the map plus a margin."""
    half = meta["size_m"] / 2 + margin
    lons, lats = to_ll.transform([-half, half, half, -half], [-half, -half, half, half])
    return min(lats), min(lons), max(lats), max(lons)


# --- fetch -------------------------------------------------------------------------------------------

def fetch_osm(name: str, bbox: tuple[float, float, float, float], refresh: bool) -> dict:
    path = CACHE / "osm" / f"{name}.json"
    if path.exists() and not refresh:
        return json.loads(path.read_text())
    s, w, n, e = bbox
    b = f"{s:.6f},{w:.6f},{n:.6f},{e:.6f}"
    query = f"""[out:json][timeout:180];
(
  way["highway"]({b});
  way["railway"~"^(rail|light_rail|narrow_gauge|tram)$"]({b});
  way["waterway"]({b});
  way["natural"="water"]({b});
  relation["natural"="water"]({b});
  way["building"]({b});
  way["barrier"~"^(wall|fence|retaining_wall|city_wall|hedge)$"]({b});
  way["power"="line"]({b});
  way["landuse"]({b});
  way["natural"~"^(wood|scrub|wetland)$"]({b});
  relation["landuse"]({b});
  relation["natural"~"^(wood|wetland)$"]({b});
);
out geom;"""
    data = urllib.parse.urlencode({"data": query}).encode()
    req = urllib.request.Request(OVERPASS, data=data, headers={"User-Agent": USER_AGENT})
    for attempt in range(4):
        try:
            with urllib.request.urlopen(req, timeout=240) as r:
                raw = r.read()
            break
        except urllib.error.HTTPError as err:
            if err.code in (429, 502, 503, 504) and attempt < 3:
                time.sleep(30 * (attempt + 1))  # the public server asks us to wait
                continue
            raise
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(raw)
    print(f"osm: {len(raw) / 1e6:.1f} MB from Overpass -> {path.relative_to(ROOT)}")
    return json.loads(raw)


def worldcover_tile(lat: float, lon: float) -> str:
    """WorldCover tiles are 3 x 3 degrees, named by their south-west corner."""
    la = math.floor(lat / 3) * 3
    lo = math.floor(lon / 3) * 3
    return f"{'N' if la >= 0 else 'S'}{abs(la):02d}{'E' if lo >= 0 else 'W'}{abs(lo):03d}"


def land_cover(meta: dict, name: str, cell: float, refresh: bool) -> tuple[np.ndarray, dict]:
    """Land cover on the map's grid (nearest class), and its grid description."""
    size = meta["size_m"]
    n = int(round(size / cell))
    path = CACHE / "worldcover" / f"{name}_{cell:g}m.u8"
    if path.exists() and not refresh:
        grid = np.fromfile(path, dtype=np.uint8).reshape(n, n)
    else:
        dst = np.zeros((n, n), dtype=np.uint8)
        # Map metres: x east, y north; row 0 is the north edge.
        dst_transform = Affine(cell, 0, -size / 2, 0, -cell, size / 2)
        tiles = {worldcover_tile(meta["centre_lat"] + dy, meta["centre_lon"] + dx)
                 for dy in (-0.1, 0.1) for dx in (-0.1, 0.1)}
        with rasterio.Env(GDAL_DISABLE_READDIR_ON_OPEN="EMPTY_DIR", GDAL_HTTP_USERAGENT=USER_AGENT):
            for tile in sorted(tiles):
                url = "/vsicurl/" + WORLDCOVER.format(tile=tile)
                with rasterio.open(url) as src:
                    part = np.zeros_like(dst)
                    reproject(
                        source=rasterio.band(src, 1),
                        destination=part,
                        dst_transform=dst_transform,
                        dst_crs=CRS.from_string(meta["crs"]),
                        resampling=Resampling.nearest,
                        src_nodata=0,
                        dst_nodata=0,
                    )
                    dst = np.where(dst == 0, part, dst)
        grid = dst
        path.parent.mkdir(parents=True, exist_ok=True)
        grid.tofile(path)
        print(f"worldcover: tiles {', '.join(sorted(tiles))} -> {n} x {n} at {cell:g} m")
    info = {
        "file": "landcover.u8",
        "cell_m": cell,
        "width": n,
        "depth": n,
        "origin_x": -size / 2,
        "origin_z": -size / 2,
        "classes": {"10": "trees", "20": "shrubs", "30": "grass", "40": "crops", "50": "built-up",
                    "60": "bare", "70": "snow", "80": "water", "90": "wetland", "95": "mangroves",
                    "100": "moss"},
        "source": "ESA WorldCover 10 m 2021 v200",
    }
    return grid, info


# --- process -----------------------------------------------------------------------------------------

def to_game(to_map: Transformer, geom: list[dict]) -> list[list[float]]:
    """OSM geometry (lat/lon) -> [[x, z], ...] in map metres (z south), rounded to 0.1 m."""
    xs, ys = to_map.transform([g["lon"] for g in geom], [g["lat"] for g in geom])
    return [[round(x, 1), round(-y, 1)] for x, y in zip(xs, ys)]


def inside(points: list[list[float]], half: float) -> bool:
    return any(abs(x) <= half and abs(z) <= half for x, z in points)


def number(v: str | None) -> float | None:
    if not v:
        return None
    try:
        return float(v.split(";")[0].replace("m", "").strip())
    except ValueError:
        return None


def rings(el: dict) -> list[list[dict]]:
    """Outer rings of a way (closed) or a multipolygon relation."""
    if el["type"] == "way":
        return [el["geometry"]] if "geometry" in el else []
    return [m["geometry"] for m in el.get("members", []) if m.get("role") == "outer" and "geometry" in m]


def process(osm: dict, meta: dict, to_map: Transformer) -> dict:
    half = meta["size_m"] / 2
    out = {k: [] for k in ("roads", "rails", "buildings", "water", "waterways", "barriers", "power", "woods", "landuse")}
    for el in osm.get("elements", []):
        tags = el.get("tags", {})
        for geom in rings(el) if el["type"] == "relation" else ([el["geometry"]] if "geometry" in el else []):
            pts = to_game(to_map, geom)
            if len(pts) < 2 or not inside(pts, half):
                continue
            hw = tags.get("highway")
            if hw in ROAD_WIDTH:
                out["roads"].append({
                    "kind": hw, "width": number(tags.get("width")) or ROAD_WIDTH[hw],
                    "surface": tags.get("surface", ""), "bridge": tags.get("bridge", "no") != "no",
                    "points": pts,
                })
            elif "railway" in tags:
                out["rails"].append({"kind": tags["railway"], "bridge": tags.get("bridge", "no") != "no", "points": pts})
            elif "building" in tags:
                kind = tags["building"]
                height = number(tags.get("height"))
                levels = number(tags.get("building:levels"))
                if height is None:
                    height = levels * LEVEL_M + 2.0 if levels else BUILDING_HEIGHT.get(kind, 6.0)
                out["buildings"].append({
                    "kind": kind, "height": round(height, 1), "levels": levels,
                    "roof": tags.get("roof:shape", ""), "points": pts,
                })
            elif tags.get("natural") == "water" or tags.get("waterway") == "riverbank":
                out["water"].append({"kind": tags.get("water", "water"), "points": pts})
            elif "waterway" in tags:
                width = number(tags.get("width")) or {"river": 12.0, "canal": 8.0, "stream": 2.0, "ditch": 1.0, "drain": 1.0}.get(tags["waterway"], 2.0)
                out["waterways"].append({"kind": tags["waterway"], "width": width, "points": pts})
            elif "barrier" in tags:
                out["barriers"].append({"kind": tags["barrier"], "height": number(tags.get("height")) or (1.2 if tags["barrier"] == "fence" else 2.0), "points": pts})
            elif tags.get("power") == "line":
                out["power"].append({"voltage": tags.get("voltage", ""), "points": pts})
            elif tags.get("natural") in ("wood", "scrub", "wetland") or tags.get("landuse") == "forest":
                out["woods"].append({"kind": tags.get("natural") or "forest", "points": pts})
            elif "landuse" in tags:
                out["landuse"].append({"kind": tags["landuse"], "points": pts})
    return out


# --- package -----------------------------------------------------------------------------------------

def write_attribution(map_dir: Path, meta: dict) -> None:
    lines = [
        f"{meta['name']}: map data credits",
        "",
        meta.get("attribution", ""),
        ATTRIBUTION["worldcover"],
        ATTRIBUTION["osm"],
        "",
        "features.json is a derived database of OpenStreetMap data and is available under the ODbL 1.0;",
        "landcover.u8 is derived from ESA WorldCover and is available under CC BY 4.0.",
    ]
    (map_dir / "ATTRIBUTION.txt").write_text("\n".join(lines) + "\n")


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--map", required=True, type=Path, help="map folder with meta.json (from dem_to_heightmap.py)")
    ap.add_argument("--cover-cell", type=float, default=4.0, help="land cover grid cell, metres")
    ap.add_argument("--refresh", action="store_true", help="fetch again instead of using the cache")
    a = ap.parse_args()
    map_dir = a.map.resolve()
    meta = load_meta(map_dir)
    to_map, to_ll = transformers(meta)
    bbox = bbox_ll(meta, to_ll)
    print(f"{meta['name']}: box {bbox[0]:.4f},{bbox[1]:.4f} to {bbox[2]:.4f},{bbox[3]:.4f}")
    osm = fetch_osm(meta["name"], bbox, a.refresh)
    grid, cover_info = land_cover(meta, meta["name"], a.cover_cell, a.refresh)
    grid.tofile(map_dir / "landcover.u8")
    feats = process(osm, meta, to_map)
    feats_doc = {"map": meta["name"], "units": "metres, x east, z south, from the map centre", **feats}
    (map_dir / "features.json").write_text(json.dumps(feats_doc, separators=(",", ":")) + "\n")
    counts = {k: len(v) for k, v in feats.items()}
    classes, n = np.unique(grid, return_counts=True)
    shares = {int(c): round(float(k) / grid.size, 3) for c, k in zip(classes, n)}
    meta["landcover"] = {**cover_info, "shares": shares}
    meta["features"] = {"file": "features.json", "counts": counts, "osm_fetched": datetime.date.today().isoformat()}
    meta["attribution_more"] = [ATTRIBUTION["worldcover"], ATTRIBUTION["osm"]]
    (map_dir / "meta.json").write_text(json.dumps(meta, indent=2) + "\n")
    write_attribution(map_dir, meta)
    print(f"features: {counts}")
    print(f"land cover shares: {shares}")


if __name__ == "__main__":
    main()
