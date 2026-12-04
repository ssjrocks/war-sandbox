# SPDX-License-Identifier: AGPL-3.0-or-later
extends SceneTree
## Builds the soldier animation library (res://assets/anim/soldier_anims.res) from the CC0
## Quaternius Universal Animation Library: the clips the game uses, plus hand-made poses the
## library lacks ("Prone": lying on the belly, aiming forward; "Prone_Dead"). Poses are set as bone
## directions in model space (model faces +Z, its left is +X) and turned into local rotations
## on the retargeted humanoid skeleton. Also stores, as library metadata, where a rifle sits in
## the right hand when prone ("rifle_in_right_hand", a Transform3D in the hand bone's space).
##
##   godot --headless --path game --script res://tools/build_soldier_anims.gd
## Needs res://spikes/data/anim/ual_standard.glb and the soldier body set up with setup_retarget.gd
## (docs/STATUS.md has the commands).

const UAL := "res://spikes/data/anim/ual_standard.glb"
const SOLDIER := "res://assets/models/soldiers/soldier_base.glb"
const OUT := "res://assets/anim/soldier_anims.res"
const CLIPS := ["Idle", "Walk", "Jog_Fwd", "Crouch_Idle", "Crouch_Fwd", "Death01", "Hit_Chest"]
const SKEL := "%GeneralSkeleton:"

var skel: Skeleton3D


func _initialize() -> void:
	create_timer(120.0).timeout.connect(func() -> void: _fail("watchdog"))
	var ual: Node = load(UAL).instantiate()
	var src: AnimationLibrary = (ual.find_children("*", "AnimationPlayer", true, false)[0] as AnimationPlayer).get_animation_library("")
	var soldier: Node3D = load(SOLDIER).instantiate()
	skel = soldier.find_children("*", "Skeleton3D", true, false)[0]
	var lib := AnimationLibrary.new()
	for c in CLIPS:
		if not src.has_animation(c):
			_fail("UAL has no clip " + c)
			return
		var a: Animation = src.get_animation(c).duplicate(true)
		a.loop_mode = Animation.LOOP_NONE if c in ["Death01", "Hit_Chest"] else Animation.LOOP_LINEAR
		lib.add_animation(c, a)
	var idle: Animation = src.get_animation("Idle")

	var prone := {
		"Hips": Vector3(0, 0, 1), "Spine": Vector3(0, 0.05, 1), "Chest": Vector3(0, 0.2, 1),
		"UpperChest": Vector3(0, 0.45, 1), "Neck": Vector3(0, 1.2, 1), "Head": Vector3(0, 4.0, 1),
		"LeftUpperArm": Vector3(0.35, -0.75, 0.55), "LeftLowerArm": Vector3(-0.35, 0.15, 1),
		"RightUpperArm": Vector3(-0.45, -0.75, 0.35), "RightLowerArm": Vector3(0.75, 0.25, 0.6),
		"LeftUpperLeg": Vector3(0.15, 0, -1), "RightUpperLeg": Vector3(-0.15, 0, -1),
		"LeftLowerLeg": Vector3(0.1, 0, -1), "RightLowerLeg": Vector3(-0.1, 0, -1),
		"LeftFoot": Vector3(0.2, -0.5, -1), "RightFoot": Vector3(-0.2, -0.5, -1),
	}
	var dead := prone.duplicate()
	dead.merge({
		"Chest": Vector3(0, 0, 1), "UpperChest": Vector3(0, -0.05, 1), "Neck": Vector3(0.1, -0.1, 1),
		"Head": Vector3(0.6, -0.1, 1),
		"LeftUpperArm": Vector3(1, -0.15, 0.3), "LeftLowerArm": Vector3(0.6, -0.1, 1),
		"RightUpperArm": Vector3(-1, -0.15, -0.6), "RightLowerArm": Vector3(-0.3, -0.1, -1),
	}, true)
	var pose := _pose(prone)
	lib.add_animation("Prone", _pose_clip(pose, Vector3(0, 0.14, -0.62), idle))
	lib.add_animation("Prone_Dead", _pose_clip(_pose(dead), Vector3(0, 0.11, -0.62), idle))

	# Rifle: grip in the right hand, pointing from the right hand past the left (support) hand.
	var rh := skel.find_bone("RightHand")
	var lh := skel.find_bone("LeftHand")
	var hips_at := Vector3(0, 0.14, -0.62)
	var g := _globals(pose, hips_at)
	var right: Transform3D = g[rh]
	var left: Transform3D = g[lh]
	var fwd := (left.origin - right.origin)
	fwd.y = maxf(fwd.y, 0.0)
	fwd = (fwd.normalized() + Vector3(0, 0, 1.5)).normalized()  # mostly straight ahead
	var rifle := Transform3D(Basis.looking_at(-fwd, Vector3.UP), right.origin + fwd * 0.12)
	lib.set_meta("rifle_in_right_hand", right.affine_inverse() * rifle)
	lib.set_meta("prone_head", (g[skel.find_bone("Head")] as Transform3D).origin)
	print("PRONE hands L %s R %s head %s" % [left.origin.snapped(Vector3.ONE * 0.01),
		right.origin.snapped(Vector3.ONE * 0.01), (lib.get_meta("prone_head") as Vector3).snapped(Vector3.ONE * 0.01)])

	var err := ResourceSaver.save(lib, OUT, ResourceSaver.FLAG_COMPRESS)
	if err != OK:
		_fail("save failed: %d" % err)
		return
	print("SOLDIER ANIMS OK %s clips=%s" % [OUT, ", ".join(lib.get_animation_list())])
	quit(0)


## Global rotations for every bone: the body pitched face-down (head toward +Z), then each listed
## bone turned so its axis points along the given direction; unlisted bones turn with their parent.
func _pose(dirs: Dictionary) -> Array[Quaternion]:
	var body := Quaternion(Vector3.RIGHT, PI / 2.0)
	var turn: Array[Quaternion] = []
	var out: Array[Quaternion] = []
	for i in skel.get_bone_count():
		var rest := skel.get_bone_global_rest(i).basis.get_rotation_quaternion()
		var p := skel.get_bone_parent(i)
		var name := skel.get_bone_name(i)
		if name == "Root":
			turn.append(Quaternion.IDENTITY)
			out.append(rest)
			continue
		var t: Quaternion = turn[p] if p >= 0 else Quaternion.IDENTITY
		if dirs.has(name):
			var now: Vector3 = (body * rest) * Vector3.UP
			t = Quaternion(now.normalized(), (dirs[name] as Vector3).normalized())
		turn.append(t)
		out.append(t * body * rest)
	return out


## Bone global transforms in model space for a pose (Root at the origin, Hips at `hips_at`).
func _globals(rot: Array[Quaternion], hips_at: Vector3) -> Array:
	var g := []
	for i in skel.get_bone_count():
		var p := skel.get_bone_parent(i)
		var name := skel.get_bone_name(i)
		var origin: Vector3
		if name == "Root":
			origin = Vector3.ZERO
		elif name == "Hips":
			origin = hips_at
		else:
			var parent: Transform3D = g[p]
			origin = parent * skel.get_bone_rest(i).origin
		g.append(Transform3D(Basis(rot[i]), origin))
	return g


## A one-key looping clip holding a pose; bones the pose doesn't move (fingers) keep Idle's first frame.
func _pose_clip(rot: Array[Quaternion], hips_at: Vector3, idle: Animation) -> Animation:
	var a := Animation.new()
	a.length = 0.5
	a.loop_mode = Animation.LOOP_LINEAR
	var done := {}
	for i in skel.get_bone_count():
		var name := skel.get_bone_name(i)
		var p := skel.get_bone_parent(i)
		var local: Quaternion = rot[i] if p < 0 else rot[p].inverse() * rot[i]
		var t := a.add_track(Animation.TYPE_ROTATION_3D)
		a.track_set_path(t, SKEL + name)
		a.rotation_track_insert_key(t, 0.0, local.normalized())
		done[SKEL + name] = true
	for bone_pos in [["Root", Vector3.ZERO], ["Hips", hips_at]]:
		var t := a.add_track(Animation.TYPE_POSITION_3D)
		a.track_set_path(t, SKEL + bone_pos[0])
		a.position_track_insert_key(t, 0.0, bone_pos[1])
	# Anything else Idle animates and the skeleton lacks a bone for is left out.
	for t in idle.get_track_count():
		var path := String(idle.track_get_path(t))
		if idle.track_get_type(t) == Animation.TYPE_ROTATION_3D and not done.has(path):
			print("note: idle track not in skeleton: ", path)
	return a


func _fail(msg: String) -> void:
	printerr("SOLDIER ANIMS FAIL " + msg)
	quit(1)
