# SPDX-License-Identifier: AGPL-3.0-or-later
extends Node3D
## Spike D (soldier half): a CC0 MPFB body plays CC0 Quaternius animations through Godot's humanoid
## retargeting, next to Quaternius's own mannequin for comparison, with a stand-in rifle in the
## right hand and the head aimed at a moving target by a LookAtModifier3D.
##
##   godot --path game --quit-after 100000 res://spikes/soldier_spike.tscn -- --anim=Walk --seconds=6 --shot=PATH

const SOLDIER := "res://spikes/data/models/soldier_base.glb"
const UAL := "res://spikes/data/anim/ual_standard.glb"

var opts := {}
var t := 0.0
var target: Node3D
var soldier_skel: Skeleton3D
var mannequin_skel: Skeleton3D
var aim_errors: PackedFloat32Array = []
var foot_min := {"soldier": 99.0, "mannequin": 99.0}
var foot_max := {"soldier": -99.0, "mannequin": -99.0}


func _ready() -> void:
	for a in OS.get_cmdline_user_args():
		var kv := a.trim_prefix("--").split("=", true, 1)
		opts[kv[0]] = kv[1] if kv.size() > 1 else ""
	_build_environment()
	var anim: String = opts.get("anim", "Walk")

	var ual: Node3D = load(UAL).instantiate()
	var ual_player: AnimationPlayer = ual.find_children("*", "AnimationPlayer", true, false)[0]
	var library: AnimationLibrary = ual_player.get_animation_library("")
	var first: Animation = library.get_animation(anim)
	print("SOLDIER first track of %s: %s" % [anim, first.track_get_path(0)])

	# Quaternius mannequin, playing its own animation (reference), on the right.
	ual.position = Vector3(1.0, 0, 0)
	add_child(ual)
	mannequin_skel = ual.find_children("*", "Skeleton3D", true, false)[0]
	ual_player.play(anim)

	# MPFB soldier with the same animation library, on the left.
	var soldier: Node3D = load(SOLDIER).instantiate()
	soldier.position = Vector3(-1.0, 0, 0)
	add_child(soldier)
	soldier_skel = soldier.find_children("*", "Skeleton3D", true, false)[0]
	var player := AnimationPlayer.new()
	soldier.add_child(player)
	player.root_node = player.get_path_to(soldier)
	player.add_animation_library("", library.duplicate(true))
	if not opts.has("rest"):
		player.play(anim)
	for who in [["soldier", soldier_skel], ["mannequin", mannequin_skel]]:
		var sk: Skeleton3D = who[1]
		var hips := sk.find_bone("Hips")
		print("SOLDIER %s skeleton scale=%s rest hips y=%.2f bones_with_position_tracks=%d" % [who[0],
			sk.global_transform.basis.get_scale().snapped(Vector3.ONE * 0.001),
			(sk.global_transform * sk.get_bone_global_rest(hips)).origin.y, _position_tracks(first)])

	# Stand-in rifle in the right hand.
	var hand := BoneAttachment3D.new()
	hand.bone_name = "RightHand"
	soldier_skel.add_child(hand)
	var rifle := MeshInstance3D.new()
	var box := BoxMesh.new()
	box.size = Vector3(0.06, 0.09, 0.9)
	var rm := StandardMaterial3D.new()
	rm.albedo_color = Color(0.08, 0.08, 0.08)
	box.material = rm
	rifle.mesh = box
	rifle.position = Vector3(0, 0.08, 0.2)
	hand.add_child(rifle)

	# Head follows a target that sweeps across in front of the soldier.
	target = MeshInstance3D.new()
	var s := SphereMesh.new()
	s.radius = 0.12
	s.height = 0.24
	var tm := StandardMaterial3D.new()
	tm.albedo_color = Color(1, 0.15, 0.1)
	tm.emission_enabled = true
	tm.emission = Color(0.8, 0.1, 0.05)
	s.material = tm
	(target as MeshInstance3D).mesh = s
	add_child(target)
	var look := LookAtModifier3D.new()
	look.bone_name = "Head"
	look.forward_axis = SkeletonModifier3D.BONE_AXIS_PLUS_Z
	look.use_angle_limitation = false
	soldier_skel.add_child(look)
	look.target_node = look.get_path_to(target)
	soldier_skel.skeleton_updated.connect(_on_soldier_updated)

	var cam := Camera3D.new()
	add_child(cam)
	cam.position = Vector3(0.0, 1.5, 4.2)
	cam.look_at(Vector3(0.0, 1.0, 0.0))


func _position_tracks(a: Animation) -> int:
	var n := 0
	for i in a.get_track_count():
		if a.track_get_type(i) == Animation.TYPE_POSITION_3D:
			n += 1
	return n


func _process(delta: float) -> void:
	t += delta
	target.position = Vector3(-1.0 + sin(t * 1.2) * 2.0, 1.6 + 0.3 * sin(t * 0.7), 3.0)
	if t > float(opts.get("seconds", "6")):
		_finish()


func _on_soldier_updated() -> void:
	if t > 1.5:
		var head := soldier_skel.global_transform * soldier_skel.get_bone_global_pose(soldier_skel.find_bone("Head"))
		var to_target := (target.global_position - head.origin).normalized()
		aim_errors.append(rad_to_deg(head.basis.z.normalized().angle_to(to_target)))
		for who in ["soldier", "mannequin"]:
			var sk: Skeleton3D = soldier_skel if who == "soldier" else mannequin_skel
			for foot in ["LeftFoot", "RightFoot"]:
				var y := (sk.global_transform * sk.get_bone_global_pose(sk.find_bone(foot))).origin.y
				foot_min[who] = minf(foot_min[who], y)
				foot_max[who] = maxf(foot_max[who], y)


func _finish() -> void:
	set_process(false)
	if aim_errors.is_empty():
		print("SOLDIER FAIL no head-aim samples (skeleton_updated never fired after 1.5 s)")
		get_tree().quit(1)
		return
	var sorted := aim_errors.duplicate()
	sorted.sort()
	print("SOLDIER %s anim=%s head_aim_error_deg p50=%.1f p90=%.1f feet_y soldier=%.2f..%.2f mannequin=%.2f..%.2f" % [
		"OK" if sorted[sorted.size() / 2] < 5.0 else "CHECK", opts.get("anim", "Walk"),
		sorted[sorted.size() / 2], sorted[sorted.size() * 9 / 10],
		foot_min["soldier"], foot_max["soldier"], foot_min["mannequin"], foot_max["mannequin"]])
	if opts.has("shot"):
		await RenderingServer.frame_post_draw
		get_viewport().get_texture().get_image().save_png(opts["shot"])
	get_tree().quit(0)


func _build_environment() -> void:
	var sky := Sky.new()
	sky.sky_material = ProceduralSkyMaterial.new()
	var env := Environment.new()
	env.background_mode = Environment.BG_SKY
	env.sky = sky
	env.tonemap_mode = Environment.TONE_MAPPER_AGX
	env.ssao_enabled = true
	var we := WorldEnvironment.new()
	we.environment = env
	add_child(we)
	var sun := DirectionalLight3D.new()
	sun.rotation_degrees = Vector3(-40.0, 25.0, 0.0)
	sun.shadow_enabled = true
	add_child(sun)
	var ground := MeshInstance3D.new()
	var p := PlaneMesh.new()
	p.size = Vector2(40, 40)
	var gm := StandardMaterial3D.new()
	gm.albedo_color = Color(0.35, 0.4, 0.28)
	p.material = gm
	ground.mesh = p
	add_child(ground)
