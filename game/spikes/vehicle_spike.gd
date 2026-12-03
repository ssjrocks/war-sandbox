# SPDX-License-Identifier: AGPL-3.0-or-later
extends Node3D
## Spike D (vehicle half): a model built to the convention is wired up automatically. The tank
## tracks a target circling it and fires a tracer whenever it is on aim.
##
##   godot --path game --quit-after 100000 res://spikes/vehicle_spike.tscn -- --seconds=10 --shot=PATH

const MODEL := "res://spikes/data/models/mbt_generic.glb"
const TRACER_SPEED := 900.0

var opts := {}
var rig: TurretRig
var target: MeshInstance3D
var camera: Camera3D
var t := 0.0
var since_shot := 0.0
var shots := 0
var errors_at_shot: PackedFloat32Array = []
var errors_all: PackedFloat32Array = []
var tracers: Array[Dictionary] = []
var flash: OmniLight3D


func _ready() -> void:
	for a in OS.get_cmdline_user_args():
		var kv := a.trim_prefix("--").split("=", true, 1)
		opts[kv[0]] = kv[1] if kv.size() > 1 else ""
	_build_environment()
	var model: Node3D = load(MODEL).instantiate()
	add_child(model)
	rig = TurretRig.new()
	add_child(rig)
	if not rig.setup(model):
		print("VEHICLE FAIL convention nodes missing")
		get_tree().quit(1)
		return
	target = MeshInstance3D.new()
	var s := SphereMesh.new()
	s.radius = 1.5
	s.height = 3.0
	var m := StandardMaterial3D.new()
	m.albedo_color = Color(0.9, 0.1, 0.1)
	m.emission_enabled = true
	m.emission = Color(0.6, 0.0, 0.0)
	s.material = m
	target.mesh = s
	add_child(target)
	flash = OmniLight3D.new()
	flash.light_color = Color(1.0, 0.75, 0.4)
	flash.omni_range = 12.0
	flash.light_energy = 0.0
	add_child(flash)
	camera = Camera3D.new()
	camera.far = 3000.0
	add_child(camera)
	camera.position = Vector3(9.0, 4.5, 11.0)
	camera.look_at(Vector3(0.0, 2.0, -4.0))


func _process(delta: float) -> void:
	if rig == null:
		return
	t += delta
	since_shot += delta
	# Target circles at 300 m, 0.25 rad/s (14°/s, slower than the 40°/s traverse), bobbing in height.
	var a := t * 0.25 + 2.5
	target.position = Vector3(sin(a) * 300.0, 8.0 + 12.0 * sin(t * 0.7), -cos(a) * 300.0)
	rig.aim_at(target.position)
	var err := rig.aim_error_deg()
	if shots > 0:  # tracking quality after first acquisition (the opening slew can take ~4.5 s)
		errors_all.append(err)
	if err < 1.0 and since_shot > 1.2:
		_fire(err)
	flash.light_energy = maxf(0.0, flash.light_energy - delta * 120.0)
	_move_tracers(delta)
	if t > float(opts.get("seconds", "10")):
		await _finish()


func _fire(err: float) -> void:
	since_shot = 0.0
	shots += 1
	errors_at_shot.append(err)
	var mt := rig.muzzle_transform()
	flash.global_position = mt.origin
	flash.light_energy = 6.0
	var tracer := MeshInstance3D.new()
	var b := BoxMesh.new()
	b.size = Vector3(0.12, 0.12, 8.0)
	var mat := StandardMaterial3D.new()
	mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	mat.albedo_color = Color(1.0, 0.8, 0.35)
	b.material = mat
	tracer.mesh = b
	add_child(tracer)
	tracer.global_transform = mt
	tracers.append({"node": tracer, "vel": -mt.basis.z.normalized() * TRACER_SPEED, "life": 0.6})


func _move_tracers(delta: float) -> void:
	for i in range(tracers.size() - 1, -1, -1):
		var tr: Dictionary = tracers[i]
		tr["life"] -= delta
		var n: Node3D = tr["node"]
		n.global_position += tr["vel"] * delta
		if tr["life"] <= 0.0:
			n.queue_free()
			tracers.remove_at(i)


func _finish() -> void:
	set_process(false)
	var mean_all := 0.0
	for e in errors_all:
		mean_all += e
	mean_all /= maxf(1.0, errors_all.size())
	var max_shot := 0.0
	for e in errors_at_shot:
		max_shot = maxf(max_shot, e)
	var sorted := errors_all.duplicate()
	sorted.sort()
	var n := sorted.size()
	print("VEHICLE tracking error deg: p10=%.2f p50=%.2f p90=%.2f max=%.2f samples=%d" % [
		sorted[n / 10], sorted[n / 2], sorted[n * 9 / 10], sorted[n - 1], n])
	print("VEHICLE %s shots=%d max_error_at_shot_deg=%.2f mean_tracking_error_deg=%.2f turret_yaw_deg=%.1f gun_pitch_deg=%.1f" % [
		"OK" if shots >= 3 and mean_all < 3.0 else "FAIL", shots, max_shot, mean_all,
		rad_to_deg(rig.turret.rotation.y), rad_to_deg(rig.gun.rotation.x)])
	if opts.has("shot"):
		# Show the next shot in the picture: fire now and capture a few frames later.
		_fire(rig.aim_error_deg())
		for i in 3:
			await get_tree().process_frame
			_move_tracers(1.0 / 240.0)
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
	env.glow_enabled = true
	var we := WorldEnvironment.new()
	we.environment = env
	add_child(we)
	var sun := DirectionalLight3D.new()
	sun.rotation_degrees = Vector3(-35.0, -30.0, 0.0)
	sun.shadow_enabled = true
	add_child(sun)
	var ground := MeshInstance3D.new()
	var p := PlaneMesh.new()
	p.size = Vector2(2000, 2000)
	var gm := StandardMaterial3D.new()
	gm.albedo_color = Color(0.33, 0.4, 0.24)
	p.material = gm
	ground.mesh = p
	add_child(ground)
