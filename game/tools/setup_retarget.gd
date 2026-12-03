# SPDX-License-Identifier: AGPL-3.0-or-later
extends SceneTree
## Maps a skinned glTF's skeleton to Godot's SkeletonProfileHumanoid and writes the retarget settings
## into its .import file, so every mapped model shares bone names ("%GeneralSkeleton:Hips") and any
## mapped animation set plays on any mapped body. Re-import afterwards (tools/godot_import.sh).
##
##   godot --headless --path game --script res://tools/setup_retarget.gd -- --glb=res://x.glb --rig=ue|ual

const MAPS := {
	# Unreal-mannequin names: MPFB "game_engine" rig.
	"ue": {
		"Root": "Root", "Hips": "pelvis", "Spine": "spine_01", "Chest": "spine_02", "UpperChest": "spine_03",
		"Neck": "neck_01", "Head": "head",
		"LeftShoulder": "clavicle_l", "LeftUpperArm": "upperarm_l", "LeftLowerArm": "lowerarm_l", "LeftHand": "hand_l",
		"RightShoulder": "clavicle_r", "RightUpperArm": "upperarm_r", "RightLowerArm": "lowerarm_r", "RightHand": "hand_r",
		"LeftUpperLeg": "thigh_l", "LeftLowerLeg": "calf_l", "LeftFoot": "foot_l", "LeftToes": "ball_l",
		"RightUpperLeg": "thigh_r", "RightLowerLeg": "calf_r", "RightFoot": "foot_r", "RightToes": "ball_r",
		"_fingers": {"Thumb": ["thumb_01_%s", "thumb_02_%s", "thumb_03_%s"], "Index": ["index_01_%s", "index_02_%s", "index_03_%s"],
			"Middle": ["middle_01_%s", "middle_02_%s", "middle_03_%s"], "Ring": ["ring_01_%s", "ring_02_%s", "ring_03_%s"],
			"Little": ["pinky_01_%s", "pinky_02_%s", "pinky_03_%s"]},
		"_sides": {"Left": "l", "Right": "r"},
	},
	# Quaternius Universal Animation Library (Rigify-style DEF bones).
	"ual": {
		"Root": "root", "Hips": "DEF-hips", "Spine": "DEF-spine.001", "Chest": "DEF-spine.002", "UpperChest": "DEF-spine.003",
		"Neck": "DEF-neck", "Head": "DEF-head",
		"LeftShoulder": "DEF-shoulder.L", "LeftUpperArm": "DEF-upper_arm.L", "LeftLowerArm": "DEF-forearm.L", "LeftHand": "DEF-hand.L",
		"RightShoulder": "DEF-shoulder.R", "RightUpperArm": "DEF-upper_arm.R", "RightLowerArm": "DEF-forearm.R", "RightHand": "DEF-hand.R",
		"LeftUpperLeg": "DEF-thigh.L", "LeftLowerLeg": "DEF-shin.L", "LeftFoot": "DEF-foot.L", "LeftToes": "DEF-toe.L",
		"RightUpperLeg": "DEF-thigh.R", "RightLowerLeg": "DEF-shin.R", "RightFoot": "DEF-foot.R", "RightToes": "DEF-toe.R",
		"_fingers": {"Thumb": ["DEF-thumb.01.%s", "DEF-thumb.02.%s", "DEF-thumb.03.%s"],
			"Index": ["DEF-f_index.01.%s", "DEF-f_index.02.%s", "DEF-f_index.03.%s"],
			"Middle": ["DEF-f_middle.01.%s", "DEF-f_middle.02.%s", "DEF-f_middle.03.%s"],
			"Ring": ["DEF-f_ring.01.%s", "DEF-f_ring.02.%s", "DEF-f_ring.03.%s"],
			"Little": ["DEF-f_pinky.01.%s", "DEF-f_pinky.02.%s", "DEF-f_pinky.03.%s"]},
		"_sides": {"Left": "L", "Right": "R"},
	},
}
# Profile finger joints, base to tip; the thumb uses Metacarpal/Proximal/Distal.
const FINGER_JOINTS := ["Proximal", "Intermediate", "Distal"]
const THUMB_JOINTS := ["Metacarpal", "Proximal", "Distal"]


func _initialize() -> void:
	create_timer(300.0).timeout.connect(func() -> void: _fail("watchdog"))
	var args := {}
	for a in OS.get_cmdline_user_args():
		var kv := a.trim_prefix("--").split("=", true, 1)
		args[kv[0]] = kv[1] if kv.size() > 1 else ""
	var glb: String = args.get("glb", "")
	var rig: String = args.get("rig", "")
	if glb.is_empty() or not MAPS.has(rig):
		_fail("usage: --glb=res://model.glb --rig=%s" % "|".join(MAPS.keys()))
		return

	var scene: Node = load(glb).instantiate()
	var skeletons := scene.find_children("*", "Skeleton3D", true, false)
	if skeletons.size() != 1:
		_fail("expected one Skeleton3D, found %d" % skeletons.size())
		return
	var skel: Skeleton3D = skeletons[0]
	# If this model was already retargeted, the import renamed the skeleton and its bones, so take
	# the original path and joint names from the glTF itself. That makes re-running safe.
	var skel_path := String(scene.get_path_to(skel.get_parent())).path_join("Skeleton3D")
	var joints := _gltf_joint_names(glb)
	if joints.is_empty():
		_fail("no skin joints in " + glb)
		return

	var map: Dictionary = MAPS[rig]
	var bone_map := BoneMap.new()
	bone_map.profile = SkeletonProfileHumanoid.new()
	var missing := []
	var mapped := 0
	for profile_bone in map:
		if profile_bone.begins_with("_"):
			continue
		mapped += _map(bone_map, joints, profile_bone, map[profile_bone], missing)
	for side in map["_sides"]:
		for finger in map["_fingers"]:
			var finger_joints: Array = THUMB_JOINTS if finger == "Thumb" else FINGER_JOINTS
			for i in 3:
				var bone_name: String = map["_fingers"][finger][i] % map["_sides"][side]
				mapped += _map(bone_map, joints, "%s%s%s" % [side, finger, finger_joints[i]], bone_name, missing)

	var map_path := glb.get_basename() + ".bonemap.tres"
	ResourceSaver.save(bone_map, map_path)
	bone_map.take_over_path(map_path)

	var cfg := ConfigFile.new()
	var import_path := glb + ".import"
	if cfg.load(import_path) != OK:
		_fail("can't read " + import_path)
		return
	var subs: Dictionary = cfg.get_value("params", "_subresources", {})
	var nodes: Dictionary = subs.get("nodes", {})
	for key in nodes.keys():
		if String(key).ends_with("/GeneralSkeleton"):
			nodes.erase(key)  # stale entry written under the renamed path
	nodes["PATH:" + skel_path] = {
		"retarget/bone_map": bone_map,
		"retarget/bone_renamer/unique_node/make_unique": true,
		"retarget/bone_renamer/unique_node/skeleton_name": "GeneralSkeleton",
		# Rest poses differ between rigs (MPFB: A-pose, Quaternius: T-pose); conform both to the
		# profile's T-pose so animations carry over.
		"retarget/rest_fixer/fix_silhouette/enable": true,
	}
	subs["nodes"] = nodes
	cfg.set_value("params", "_subresources", subs)
	cfg.save(import_path)
	print("RETARGET OK %s: rig=%s skeleton=%s mapped=%d missing=%s map=%s" % [
		glb, rig, skel_path, mapped, missing, map_path])
	quit(0 if missing.is_empty() else 1)


func _map(bone_map: BoneMap, joints: PackedStringArray, profile_bone: String, bone: String, missing: Array) -> int:
	if not joints.has(bone):
		missing.append(bone)
		return 0
	bone_map.set_skeleton_bone_name(profile_bone, bone)
	return 1


## Joint names of the first skin, read straight from the .glb's JSON chunk.
func _gltf_joint_names(path: String) -> PackedStringArray:
	var bytes := FileAccess.get_file_as_bytes(path)
	if bytes.size() < 20 or bytes.decode_u32(0) != 0x46546C67:  # "glTF"
		return PackedStringArray()
	var json_len := bytes.decode_u32(12)
	var gltf: Variant = JSON.parse_string(bytes.slice(20, 20 + json_len).get_string_from_utf8())
	var names := PackedStringArray()
	if gltf is Dictionary and gltf.has("skins"):
		for j in gltf["skins"][0]["joints"]:
			names.append(gltf["nodes"][int(j)]["name"])
	return names


func _fail(msg: String) -> void:
	printerr("RETARGET FAIL: " + msg)
	quit(1)
