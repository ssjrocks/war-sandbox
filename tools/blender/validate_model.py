# SPDX-License-Identifier: AGPL-3.0-or-later
"""Checks a glTF model against the war sandbox model convention (CONTRIBUTING.md) and prints a
JSON report. Exit code 1 if it fails.

  blender -b --factory-startup --python tools/blender/validate_model.py -- model.glb --class tracked

Checks: required node names for the class, metres scale (overall size in a plausible range),
front along Blender +Y (= Godot -Z, longest axis), resting on the ground, triangle count.
"""

import argparse
import json
import sys

import bpy
from mathutils import Vector

REQUIRED = {
    "tracked": ["hull", "turret", "gun", "muzzle_0"],
    "wheeled": ["hull", "wheel_L_01", "wheel_R_01"],
    "infantry_weapon": ["muzzle_0"],
    "static": [],
}
# Plausible overall length in metres per class.
SIZE = {"tracked": (3.0, 15.0), "wheeled": (2.0, 15.0), "infantry_weapon": (0.2, 2.5), "static": (0.05, 500.0)}


def main():
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    ap = argparse.ArgumentParser()
    ap.add_argument("model")
    ap.add_argument("--class", dest="cls", choices=sorted(REQUIRED), required=True)
    a = ap.parse_args(argv)

    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=a.model)
    objs = list(bpy.context.scene.objects)
    names = {o.name.split(".")[0] for o in objs}  # Blender may add .001 suffixes
    errors, warnings = [], []

    for req in REQUIRED[a.cls]:
        if req not in names:
            errors.append(f"missing node '{req}'")

    lo, hi = Vector((1e9,) * 3), Vector((-1e9,) * 3)
    tris = 0
    for o in objs:
        if o.type != "MESH" or o.name.startswith("hit_"):
            continue
        for c in o.bound_box:
            w = o.matrix_world @ Vector(c)
            lo = Vector(map(min, lo, w))
            hi = Vector(map(max, hi, w))
        tris += sum(len(p.vertices) - 2 for p in o.data.polygons)
    size = hi - lo
    length = max(size.x, size.y)
    mn, mx = SIZE[a.cls]
    if not mn <= length <= mx:
        errors.append(f"overall length {length:.2f} m outside {mn}-{mx} m (wrong units?)")
    if size.x > size.y * 1.05 and a.cls in ("tracked", "wheeled"):
        errors.append("longest axis is X: front should face Blender +Y / Godot -Z")
    if abs(lo.z) > 0.1 and a.cls in ("tracked", "wheeled", "static"):
        warnings.append(f"lowest point at z={lo.z:.2f} m, expected on the ground (0)")
    hit = [n for n in names if n.startswith("hit_")]
    if a.cls in ("tracked", "wheeled") and not hit:
        warnings.append("no hit_<zone> boxes: damage zones will be guessed")

    report = {
        "model": a.model, "class": a.cls, "ok": not errors, "errors": errors, "warnings": warnings,
        "size_m": [round(size.x, 2), round(size.y, 2), round(size.z, 2)], "triangles": tris,
        "hit_zones": sorted(hit), "nodes": sorted(names),
    }
    print("VALIDATE " + json.dumps(report))
    sys.exit(0 if not errors else 1)


main()
