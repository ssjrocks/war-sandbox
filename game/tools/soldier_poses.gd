# SPDX-License-Identifier: AGPL-3.0-or-later
extends SceneTree
## Renders the soldier body in a row of poses (clip@seconds) and saves a screenshot, for checking
## clips and hand-made poses. Needs a window (not --headless).
##   godot --path game --script res://tools/soldier_poses.gd -- --shot=PATH \
##       [--library=res://assets/anim/soldier_anims.res] [--poses=Idle@0,Walk@0.3,...] [--side]
##       [--eye=x,y,z] [--at=x,y,z]

const SOLDIER := "res://assets/models/soldiers/soldier_base.glb"
const UAL := "res://spikes/data/anim/ual_standard.glb"

var opts := {}
var frames := 0


func _initialize() -> void:
	create_timer(60.0).timeout.connect(func() -> void:
		printerr("watchdog")
		quit(1))
	for a in OS.get_cmdline_user_args():
		var kv := a.trim_prefix("--").split("=", true, 1)
		opts[kv[0]] = kv[1] if kv.size() > 1 else ""
	var library: AnimationLibrary
	if opts.has("library"):
		library = load(opts["library"])
	else:
		var ual: Node = load(UAL).instantiate()
		library = (ual.find_children("*", "AnimationPlayer", true, false)[0] as AnimationPlayer).get_animation_library("")
	var poses: PackedStringArray = String(opts.get("poses", "Idle@0,Walk@0.3,Swim_Fwd@0,Swim_Fwd@0.4,Swim_Fwd@0.8,Death01@2.4")).split(",")
	var world := Node3D.new()
	root.add_child(world)
	_environment(world)
	var spacing := 1.6
	for k in poses.size():
		var parts := poses[k].split("@")
		var soldier: Node3D = load(SOLDIER).instantiate()
		soldier.position = Vector3((k - (poses.size() - 1) * 0.5) * spacing, 0, 0)
		world.add_child(soldier)
		var player := AnimationPlayer.new()
		soldier.add_child(player)
		player.root_node = player.get_path_to(soldier)
		player.add_animation_library("", library)
		if library.has_animation(parts[0]):
			player.play(parts[0])
			player.seek(float(parts[1]) if parts.size() > 1 else 0.0, true)
			player.pause()
		else:
			printerr("no clip ", parts[0])
		var label := Label3D.new()
		label.text = poses[k]
		label.font_size = 24
		label.pixel_size = 0.004
		label.position = Vector3(0, 2.1, 0)
		label.billboard = BaseMaterial3D.BILLBOARD_ENABLED
		soldier.add_child(label)
	var cam := Camera3D.new()
	world.add_child(cam)
	var w := poses.size() * spacing
	var eye := Vector3(0, 1.2, w * 0.75 + 2.0) if opts.has("side") else Vector3(w * 0.25, 2.2, w * 0.6 + 2.5)
	var at := Vector3(0, 0.6, 0)
	if opts.has("eye"):
		var e: PackedStringArray = String(opts["eye"]).split(",")
		eye = Vector3(float(e[0]), float(e[1]), float(e[2]))
	if opts.has("at"):
		var e: PackedStringArray = String(opts["at"]).split(",")
		at = Vector3(float(e[0]), float(e[1]), float(e[2]))
	cam.look_at_from_position(eye, at)
	process_frame.connect(_on_frame)


func _on_frame() -> void:
	frames += 1
	if frames == 20:
		await RenderingServer.frame_post_draw
		root.get_texture().get_image().save_png(opts.get("shot", "user://poses.png"))
		quit(0)


func _environment(world: Node3D) -> void:
	var env := Environment.new()
	env.background_mode = Environment.BG_COLOR
	env.background_color = Color(0.55, 0.62, 0.7)
	env.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	env.ambient_light_color = Color(0.5, 0.5, 0.5)
	var we := WorldEnvironment.new()
	we.environment = env
	world.add_child(we)
	var sun := DirectionalLight3D.new()
	sun.rotation_degrees = Vector3(-50.0, 30.0, 0.0)
	sun.shadow_enabled = true
	world.add_child(sun)
	var ground := MeshInstance3D.new()
	var p := PlaneMesh.new()
	p.size = Vector2(40, 40)
	var gm := StandardMaterial3D.new()
	gm.albedo_color = Color(0.35, 0.4, 0.28)
	p.material = gm
	ground.mesh = p
	world.add_child(ground)
