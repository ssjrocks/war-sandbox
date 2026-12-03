# SPDX-License-Identifier: AGPL-3.0-or-later
"""Generates a soldier base body with MPFB (MakeHuman for Blender; bodies are CC0), rigs it with
MPFB's "game_engine" skeleton and exports a skinned glTF. No clothes or skin textures yet: one
uniform-coloured material as a stand-in until uniforms are modelled.

Needs the MPFB extension installed (Blender's official extension site). Run *without*
--factory-startup so the extension loads:

  blender -b --python tools/blender/mpfb_soldier.py -- --out build/standins/soldier_base.glb \
      [--gender 1.0] [--muscle 0.6] [--weight 0.5] [--height 0.55] [--rig game_engine]
"""

import argparse
import sys

import bpy
from mathutils import Matrix

try:
    from bl_ext.user_default.mpfb.services.exportservice import ExportService
    from bl_ext.user_default.mpfb.services.humanservice import HumanService
    from bl_ext.user_default.mpfb.services.targetservice import TargetService
except ImportError as e:  # pragma: no cover - depends on the local Blender setup
    sys.exit(f"MPFB extension not available: {e}")


def args():
    argv = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else []
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--gender", type=float, default=1.0, help="0 female .. 1 male")
    ap.add_argument("--muscle", type=float, default=0.6)
    ap.add_argument("--weight", type=float, default=0.5)
    ap.add_argument("--height", type=float, default=0.55)
    ap.add_argument("--rig", default="game_engine")
    ap.add_argument("--colour", nargs=3, type=float, default=[0.27, 0.3, 0.2])
    return ap.parse_args(argv)


def main():
    a = args()
    for o in list(bpy.data.objects):
        bpy.data.objects.remove(o, do_unlink=True)

    macro = {"gender": a.gender, "age": 0.5, "muscle": a.muscle, "weight": a.weight, "height": a.height,
             "proportions": 0.5, "cupsize": 0.5, "firmness": 0.5,
             "race": {"african": 1 / 3, "asian": 1 / 3, "caucasian": 1 / 3}}
    # feet_on_ground=True would bake a lift into the mesh, but the rig is then fitted from MakeHuman's
    # original coordinates and ends up ~0.75 m below the body. Build in native coordinates instead and
    # lift the rig (the body is parented to it) after baking.
    basemesh = HumanService.create_human(mask_helpers=True, detailed_helpers=False, extra_vertex_groups=True,
                                         feet_on_ground=False, scale=0.1, macro_detail_dict=macro)
    rig = HumanService.add_builtin_rig(basemesh, a.rig, import_weights=True)

    mat = bpy.data.materials.new("uniform_standin")
    mat.use_nodes = True
    bsdf = mat.node_tree.nodes["Principled BSDF"]
    bsdf.inputs["Base Color"].default_value = (*a.colour, 1.0)
    bsdf.inputs["Roughness"].default_value = 0.85
    basemesh.data.materials.clear()
    basemesh.data.materials.append(mat)

    # The body shape lives in shape keys and the rig is fitted to the shaped body, and glTF export
    # can't apply modifiers to meshes with shape keys: bake shapes and masks, drop helper geometry.
    ExportService.bake_modifiers_remove_helpers(basemesh, bake_masks=True, bake_subdiv=False, remove_helpers=True)
    if TargetService.has_any_shapekey(basemesh):
        TargetService.bake_targets(basemesh)
    # Lift vertices and bones themselves, not an object transform: Godot's humanoid retargeting
    # drops the armature node's offset without moving the bones (see docs/decisions.md).
    lowest = min((basemesh.matrix_world @ v.co).z for v in basemesh.data.vertices)
    basemesh.data.transform(Matrix.Translation((0.0, 0.0, -lowest)))
    bpy.ops.object.select_all(action="DESELECT")
    rig.select_set(True)
    bpy.context.view_layer.objects.active = rig
    bpy.ops.object.mode_set(mode="EDIT")
    for eb in rig.data.edit_bones:
        eb.head.z -= lowest
        eb.tail.z -= lowest
    bpy.ops.object.mode_set(mode="OBJECT")
    bpy.context.view_layer.update()

    bpy.ops.object.select_all(action="DESELECT")
    basemesh.select_set(True)
    rig.select_set(True)
    bpy.context.view_layer.objects.active = rig
    bpy.ops.export_scene.gltf(filepath=a.out, export_format="GLB", use_selection=True, export_apply=True,
                              export_skins=True, export_animations=False, export_yup=True)
    bones = [b.name for b in rig.data.bones]
    dims = basemesh.dimensions
    keys = basemesh.data.shape_keys.key_blocks.keys() if basemesh.data.shape_keys else []
    foot = (rig.matrix_world @ rig.data.bones["foot_l"].head_local).z if "foot_l" in rig.data.bones else float("nan")
    zs = [(basemesh.matrix_world @ v.co).z for v in basemesh.data.vertices]
    print(f"SOLDIER alignment: mesh z {min(zs):.3f}..{max(zs):.3f}, left ankle bone z {foot:.3f}")
    print(f"SOLDIER OK rig={a.rig} bones={len(bones)} verts={len(basemesh.data.vertices)} shape_keys={len(keys)} "
          f"modifiers={[m.type for m in basemesh.modifiers]} size_m=({dims.x:.2f}, {dims.y:.2f}, {dims.z:.2f}) -> {a.out}")
    print("BONES " + ", ".join(bones))


main()
