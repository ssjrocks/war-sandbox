#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Draws a map's land cover with its OSM roads, buildings and water on top, to check they line up, and
prints how many buildings stand on WorldCover's built-up class (a match check between the two sources).

  tools/mapforge/.venv/bin/python -I tools/mapforge/preview_features.py --map game/assets/maps/suwalki_4km \
      --out build/maps/suwalki_4km_features.png
"""

import argparse
import json
from pathlib import Path

import numpy as np
import rasterio
from rasterio.features import rasterize
from rasterio.transform import Affine

COLOURS = {10: (34, 95, 34), 20: (120, 140, 60), 30: (150, 190, 100), 40: (215, 200, 120),
           50: (170, 150, 150), 60: (190, 180, 160), 70: (240, 240, 240), 80: (60, 110, 200),
           90: (90, 150, 140), 95: (40, 120, 90), 100: (200, 210, 150)}


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--map", required=True, type=Path)
    ap.add_argument("--out", required=True, type=Path)
    a = ap.parse_args()
    meta = json.loads((a.map / "meta.json").read_text())
    lc = meta["landcover"]
    n, cell, half = lc["width"], lc["cell_m"], meta["size_m"] / 2
    cover = np.fromfile(a.map / lc["file"], dtype=np.uint8).reshape(n, n)
    feats = json.loads((a.map / "features.json").read_text())
    rgb = np.zeros((3, n, n), dtype=np.uint8)
    for code, c in COLOURS.items():
        for k in range(3):
            rgb[k][cover == code] = c[k]
    # Map metres (x east, z south) -> pixels: column = (x + half) / cell, row = (z + half) / cell.
    tf = Affine(cell, 0, -half, 0, cell, -half)

    def burn(items, colour, polygon, width_px=1):
        shapes = []
        for it in items:
            pts = it["points"]
            if polygon and len(pts) >= 4:
                shapes.append({"type": "Polygon", "coordinates": [pts]})
            else:
                shapes.append({"type": "LineString", "coordinates": pts})
        if not shapes:
            return
        mask = rasterize(shapes, out_shape=(n, n), transform=tf, all_touched=width_px > 0, dtype=np.uint8)
        for k in range(3):
            rgb[k][mask == 1] = colour[k]

    burn(feats["water"], (40, 80, 220), True)
    burn(feats["waterways"], (40, 80, 220), False)
    burn([r for r in feats["roads"] if r["width"] >= 4], (40, 40, 40), False)
    burn([r for r in feats["roads"] if r["width"] < 4], (110, 90, 70), False)
    burn(feats["buildings"], (200, 30, 30), True)
    a.out.parent.mkdir(parents=True, exist_ok=True)
    with rasterio.open(a.out, "w", driver="PNG", width=n, height=n, count=3, dtype="uint8") as dst:
        dst.write(rgb)
    # How many buildings stand on built-up land cover (within one cell)?
    on = 0
    for b in feats["buildings"]:
        pts = np.array(b["points"])
        x, z = pts[:, 0].mean(), pts[:, 1].mean()
        i, j = int((z + half) / cell), int((x + half) / cell)
        win = cover[max(i - 1, 0):i + 2, max(j - 1, 0):j + 2]
        on += int((win == 50).any())
    print(f"preview -> {a.out}; buildings on built-up cover: {on} of {len(feats['buildings'])} "
          f"({100 * on / max(len(feats['buildings']), 1):.0f} %)")


if __name__ == "__main__":
    main()
