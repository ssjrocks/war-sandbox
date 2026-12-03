# SPDX-License-Identifier: AGPL-3.0-or-later
extends SceneTree
## Prints where a model's skeleton and key bones sit after import:  -- --glb=res://x.glb

func _initialize() -> void:
	var path := ""
	for a in OS.get_cmdline_user_args():
		if a.begins_with("--glb="):
			path = a.substr(6)
	var scene: Node3D = load(path).instantiate()
	root.add_child(scene)
	var sk: Skeleton3D = scene.find_children("*", "Skeleton3D", true, false)[0]
	var chain := []
	var n: Node = sk
	while n != null and n != root:
		chain.append("%s%s" % [n.name, (n as Node3D).position.snapped(Vector3.ONE * 0.001) if n is Node3D else ""])
		n = n.get_parent()
	print("PROBE chain: ", " <- ".join(chain))
	for b in ["Root", "Hips", "LeftFoot", "Head"]:
		var i := sk.find_bone(b)
		print("PROBE %s rest local %s global %s world %s" % [b, sk.get_bone_rest(i).origin.snapped(Vector3.ONE * 0.001),
			sk.get_bone_global_rest(i).origin.snapped(Vector3.ONE * 0.001),
			(sk.global_transform * sk.get_bone_global_rest(i)).origin.snapped(Vector3.ONE * 0.001)])
	var mi: MeshInstance3D = scene.find_children("*", "MeshInstance3D", true, false)[0]
	var aabb := mi.global_transform * mi.get_aabb()
	print("PROBE mesh world y %.3f..%.3f" % [aabb.position.y, aabb.end.y])
	quit(0)
