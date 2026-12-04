#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Offline checks of map_features.py's conversion (no network):
  tools/mapforge/.venv/bin/python -I tools/mapforge/test_map_features.py"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import map_features as mf  # noqa: E402

META = {
    "name": "t", "size_m": 4096.0, "centre_lat": 54.1067, "centre_lon": 23.3456,
    "crs": "+proj=tmerc +lat_0=54.1067 +lon_0=23.3456 +k=1 +x_0=0 +y_0=0 +ellps=WGS84 +units=m +no_defs=True",
}


def main() -> None:
    to_map, to_ll = mf.transformers(META)
    c = {"lat": 54.1067, "lon": 23.3456}
    north = {"lat": 54.1067 + 0.001, "lon": 23.3456}  # about 111 m north
    east = {"lat": 54.1067, "lon": 23.3456 + 0.001}  # about 65 m east at this latitude
    pts = mf.to_game(to_map, [c, north, east])
    assert pts[0] == [0.0, 0.0], pts
    assert abs(pts[1][0]) < 0.5 and -112 < pts[1][1] < -110, f"north is -z: {pts[1]}"
    assert 64 < pts[2][0] < 66 and abs(pts[2][1]) < 0.5, f"east is +x: {pts[2]}"
    s, w, n, e = mf.bbox_ll(META, to_ll)
    assert s < 54.1067 < n and w < 23.3456 < e
    square = [c, north, {"lat": 54.1077, "lon": 23.3466}, east, c]
    osm = {"elements": [
        {"type": "way", "tags": {"highway": "tertiary"}, "geometry": [c, north]},
        {"type": "way", "tags": {"building": "house", "building:levels": "2"}, "geometry": square},
        {"type": "way", "tags": {"building": "church"}, "geometry": square},
        {"type": "relation", "tags": {"natural": "water"},
         "members": [{"role": "outer", "geometry": square}, {"role": "inner", "geometry": square}]},
        {"type": "way", "tags": {"highway": "tertiary"},
         "geometry": [{"lat": 55.0, "lon": 24.0}, {"lat": 55.001, "lon": 24.0}]},  # far outside
    ]}
    f = mf.process(osm, META, to_map)
    assert len(f["roads"]) == 1 and f["roads"][0]["width"] == 7.0, f["roads"]
    assert [b["height"] for b in f["buildings"]] == [8.0, 18.0], f["buildings"]
    assert len(f["water"]) == 1, "only a relation's outer ring"
    assert mf.worldcover_tile(54.1, 23.3) == "N54E021"
    print("map_features tests OK")


if __name__ == "__main__":
    main()
