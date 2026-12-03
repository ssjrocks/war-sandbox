#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Ranks places on a map for an east-west battle: how much of each side's line can see the other's.

Reads a map's heights.f32 + meta.json (as made by dem_to_heightmap.py) and, for a grid of centre
points, measures line of sight between two infantry lines (standing and prone) and two tank pairs
using the same ray march as the simulation. Prints the best sites.

    tools/mapforge/.venv/bin/python -I tools/mapforge/find_battle_site.py game/assets/maps/suwalki_4km \
        --infantry-x 275 --tank-x 700
"""
import argparse
import json
from pathlib import Path

import numpy as np


def load(map_dir: Path):
    meta = json.loads((map_dir / "meta.json").read_text())
    h = np.fromfile(map_dir / "heights.f32", dtype="<f4").reshape(meta["depth"], meta["width"])
    return meta, h


def sampler(meta, h):
    cell, ox, oz = meta["cell_m"], meta["origin_x"], meta["origin_z"]
    w, d = meta["width"], meta["depth"]

    def at(x, z):
        fx = np.clip((np.asarray(x) - ox) / cell, 0, w - 1.001)
        fz = np.clip((np.asarray(z) - oz) / cell, 0, d - 1.001)
        ix, iz = fx.astype(int), fz.astype(int)
        tx, tz = fx - ix, fz - iz
        a = h[iz, ix] * (1 - tx) + h[iz, ix + 1] * tx
        b = h[iz + 1, ix] * (1 - tx) + h[iz + 1, ix + 1] * tx
        return a * (1 - tz) + b * tz

    return at


def los(at, cell, a, b):
    """a, b: (N, 3) arrays of eye and target points. Returns a bool array."""
    d = b - a
    dist = np.hypot(d[:, 0], d[:, 2])
    steps = int(np.ceil(dist.max() / (cell * 0.5)))
    t = (np.arange(1, steps) / steps)[None, :]
    x = a[:, 0:1] + d[:, 0:1] * t
    y = a[:, 1:2] + d[:, 1:2] * t
    z = a[:, 2:3] + d[:, 2:3] * t
    return ~(at(x, z) > y).any(axis=1)


def line_vs_line(at, cell, cx, cz, half_gap, frontage, eye, centre, n=9):
    zs = np.linspace(-frontage / 2, frontage / 2, n)
    blue = np.stack([np.full(n, cx - half_gap), np.zeros(n), cz + zs], axis=1)
    red = np.stack([np.full(n, cx + half_gap), np.zeros(n), cz + zs], axis=1)
    blue[:, 1] = at(blue[:, 0], blue[:, 2])
    red[:, 1] = at(red[:, 0], red[:, 2])
    a = np.repeat(blue, n, axis=0) + [0, eye, 0]
    b = np.tile(red, (n, 1)) + [0, centre, 0]
    return los(at, cell, a, b).mean(), blue[:, 1], red[:, 1]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("map_dir", type=Path)
    ap.add_argument("--infantry-x", type=float, default=275.0)
    ap.add_argument("--tank-x", type=float, default=700.0)
    ap.add_argument("--step", type=float, default=100.0)
    ap.add_argument("--top", type=int, default=12)
    args = ap.parse_args()
    meta, h = load(args.map_dir)
    at = sampler(meta, h)
    cell = meta["cell_m"]
    lim = meta["size_m"] / 2 - args.tank_x - 200
    rows = []
    for cx in np.arange(-lim, lim + 1, args.step):
        for cz in np.arange(-lim, lim + 1, args.step):
            stand, bh, rh = line_vs_line(at, cell, cx, cz, args.infantry_x, 260, 1.6, 1.0)
            prone, _, _ = line_vs_line(at, cell, cx, cz, args.infantry_x, 260, 0.5, 0.3)
            tank, _, _ = line_vs_line(at, cell, cx, cz, args.tank_x, 120, 2.0, 1.3, n=3)
            # Bumpiness of the ground the infantry stand on (forest canopy in a DSM shows up as this).
            rough = float(np.std(np.diff(np.concatenate([bh, rh]))))
            rows.append((stand + prone + tank - 0.1 * rough, cx, cz, stand, prone, tank, rough))
    rows.sort(reverse=True)
    print(" score     cx     cz  stand  prone  tanks  rough")
    for r in rows[: args.top]:
        print("%6.2f %6.0f %6.0f  %5.2f  %5.2f  %5.2f  %5.2f" % r)


if __name__ == "__main__":
    main()
