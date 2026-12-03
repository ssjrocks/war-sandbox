# SPDX-License-Identifier: AGPL-3.0-or-later
extends SceneTree
## Lists skeletons, bones and animations in an imported glTF:  -- --glb=res://path.glb

func _initialize() -> void:
	var path := ""
	for a in OS.get_cmdline_user_args():
		if a.begins_with("--glb="):
			path = a.substr(6)
	var scene: Node = load(path).instantiate()
	for sk in scene.find_children("*", "Skeleton3D", true, false):
		var names := []
		for i in sk.get_bone_count():
			names.append(sk.get_bone_name(i))
		print("SKELETON %s bones=%d: %s" % [sk.name, sk.get_bone_count(), ", ".join(names)])
	for mi in scene.find_children("*", "MeshInstance3D", true, false):
		print("MESH %s surfaces=%d" % [mi.name, mi.mesh.get_surface_count() if mi.mesh else 0])
	for ap in scene.find_children("*", "AnimationPlayer", true, false):
		var anims: PackedStringArray = ap.get_animation_list()
		print("ANIMATIONS %d: %s" % [anims.size(), ", ".join(anims)])
	quit(0)
