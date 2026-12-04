# SPDX-License-Identifier: AGPL-3.0-or-later
"""Builds a stand-in tracked vehicle (tank / IFV shape) from catalogue dimensions and exports it as
glTF, following the model convention in CONTRIBUTING.md:

  <id>            root, origin on the ground at the hull centre
    hull
      turret      origin at the turret ring centre (traverses about +Y in Godot)
        gun       origin at the trunnion (elevates about its local X)
          muzzle_0
      track_L, track_R, wheel_L_01.., wheel_R_01..
    hit_hull, hit_turret   damage-zone boxes (hidden in game)

Front faces Blender +Y, which the glTF exporter turns into Godot's forward (-Z).

  blender -b --factory-startup --python tools/blender/standin_vehicle.py -- \
      --id mbt_generic --out build/standins/mbt_generic.glb \
      --hull 6.9 3.6 1.5 --turret 3.0 2.9 0.8 --gun 5.6 0.13 --turret-y -0.3 --wheels 6

The carriers (catalogue m2a4_bradley, btr_82a):

  ... --id ifv_generic --out game/assets/models/standins/ifv_generic.glb \
      --hull 6.4 3.6 1.75 --turret 2.4 2.2 0.85 --gun 2.4 0.04 --turret-y 0.3 --wheels 6
  ... --id apc_generic --out game/assets/models/standins/apc_generic.glb \
      --hull 7.5 2.9 1.6 --turret 1.6 1.5 0.65 --gun 2.2 0.045 --turret-y 1.2 --wheels 4 \
      --wheeled --clearance 0.55
"""

import argparse
import sys

import bpy

OLIVE = (0.24, 0.27, 0.16, 1.0)
DARK = (0.05, 0.05, 0.05, 1.0)


def args():
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    ap = argparse.ArgumentParser()
    ap.add_argument("--id", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--hull", nargs=3, type=float, default=[6.9, 3.6, 1.5], metavar=("LEN", "WIDTH", "HEIGHT"))
    ap.add_argument("--turret", nargs=3, type=float, default=[3.0, 2.9, 0.8], metavar=("LEN", "WIDTH", "HEIGHT"))
    ap.add_argument("--gun", nargs=2, type=float, default=[5.6, 0.13], metavar=("LEN", "CALIBRE_M"))
    ap.add_argument("--turret-y", type=float, default=-0.3, help="turret ring offset along the hull (+ = forward)")
    ap.add_argument("--clearance", type=float, default=0.45, help="ground to hull bottom")
    ap.add_argument("--wheels", type=int, default=6, help="road wheels per side")
    ap.add_argument("--wheeled", action="store_true", help="big road wheels and no tracks (an 8x8 carrier)")
    return ap.parse_args(argv)


def material(name, colour):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    bsdf = m.node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value = colour
    bsdf.inputs["Roughness"].default_value = 0.8
    return m


def box(name, size, location, parent=None, mat=None):
    bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0, 0, 0))
    o = bpy.context.active_object
    o.name = name
    o.data.name = name
    o.scale = size
    bpy.ops.object.transform_apply(scale=True)
    if parent:
        o.parent = parent
    o.location = location
    if mat:
        o.data.materials.append(mat)
    return o


def cylinder(name, radius, depth, location, rotation, parent, mat):
    bpy.ops.mesh.primitive_cylinder_add(vertices=16, radius=radius, depth=depth, location=(0, 0, 0), rotation=rotation)
    o = bpy.context.active_object
    o.name = name
    o.data.name = name
    bpy.ops.object.transform_apply(rotation=True)
    o.parent = parent
    o.location = location
    o.data.materials.append(mat)
    return o


def empty(name, location, parent):
    o = bpy.data.objects.new(name, None)
    bpy.context.collection.objects.link(o)
    o.parent = parent
    o.location = location
    o.empty_display_size = 0.2
    return o


def main():
    a = args()
    bpy.ops.wm.read_factory_settings(use_empty=True)
    olive, dark = material("olive_drab", OLIVE), material("running_gear", DARK)
    hl, hw, hh = a.hull
    tl, tw, th = a.turret
    gl, gcal = a.gun
    hull_mid_z = a.clearance + hh / 2

    root = empty(a.id, (0, 0, 0), None)
    hull = box("hull", (hw, hl, hh), (0, 0, hull_mid_z), root, olive)
    # Turret ring sits on the hull roof; children positions are relative to their parent's origin.
    turret = box("turret", (tw, tl, th), (0, a.turret_y, hh / 2 + th / 2), hull, olive)
    gun_z = 0.0
    gun = empty("gun", (0, tl / 2, gun_z), turret)
    barrel = cylinder("gun_barrel", gcal, gl, (0, gl / 2, 0), (1.5708, 0, 0), gun, dark)
    barrel.parent = gun
    empty("muzzle_0", (0, gl, 0), gun)

    if a.wheeled:
        r = 0.55
        for side, x in (("L", -(hw / 2 + 0.15)), ("R", hw / 2 + 0.15)):
            for i in range(a.wheels):
                y = -hl * 0.38 + i * (hl * 0.76) / max(1, a.wheels - 1)
                cylinder(f"wheel_{side}_{i + 1:02d}", r, 0.4, (x, y, r - hull_mid_z), (0, 1.5708, 0), hull, dark)
    track_w = min(0.65, hw * 0.18)
    for side, x in (() if a.wheeled else (("L", -(hw / 2 - track_w / 2)), ("R", hw / 2 - track_w / 2))):
        track_h = a.clearance + 0.35  # from the ground up to just above the hull floor
        box(f"track_{side}", (track_w + 0.02, hl * 0.98, track_h), (x, 0, track_h / 2 - hull_mid_z), hull, dark)
        for i in range(a.wheels):
            y = -hl * 0.4 + i * (hl * 0.8) / max(1, a.wheels - 1)
            r = (a.clearance + 0.3) / 2
            cylinder(f"wheel_{side}_{i + 1:02d}", r, track_w * 0.6, (x * 1.04, y, -hh / 2 - a.clearance / 2 + r),
                     (0, 1.5708, 0), hull, dark)

    box("hit_hull", (hw, hl, hh), (0, 0, hull_mid_z), root)
    box("hit_turret", (tw, tl, th), (0, a.turret_y, a.clearance + hh + th / 2), root)

    bpy.ops.export_scene.gltf(filepath=a.out, export_format="GLB", export_apply=True, export_yup=True)
    print(f"STANDIN OK {a.id} -> {a.out}")


main()
