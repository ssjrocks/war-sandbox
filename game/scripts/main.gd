# SPDX-License-Identifier: AGPL-3.0-or-later
extends Node3D
## Phase 0 demo: a real 4 x 4 km piece of the Suwałki Gap (Copernicus elevation in Terrain3D), two
## lines of riflemen fighting in the Rust simulation, and a stand-in tank tracking and firing.
##
## User arguments (after `--` on the command line):
##   --smoke-test         load the map and step the sim without rendering, print SMOKE OK/FAIL, quit
##   --units=N            total riflemen (default 1000)
##   --map=NAME           map under res://assets/maps/ (default suwalki_4km)
##   --bench=S            run S seconds with vsync off, print a BENCH line, quit
##   --screenshot=PATH    with --bench: save a PNG of the last frame

const MAPS := "res://assets/maps/"
const DEFAULT_MAP := "suwalki_4km"
const TEXTURES := "res://assets/textures/terrain/"
const TANK := "res://assets/models/standins/mbt_generic.glb"
const SOLDIER_HEIGHT := 1.8
const TRACER_LENGTH := 12.0
const MAX_TICKS_PER_FRAME := 5
const LINE_SEPARATION := 700.0
const CREDITS := "Map: around Sejny, Poland. Elevation: Copernicus DEM GLO-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018, provided under COPERNICUS by the EU and ESA. Textures: ambientCG (CC0)."

var sim: RefCounted
var opts := {}
var units_mm: MultiMesh
var tracers_mm: MultiMesh
var camera: Camera3D
var hud: Label
var tick_s := 0.05
var accumulator := 0.0
var orbit_angle := 2.4
# Tank
var tank: Node3D
var rig: TurretRig
var tank_cooldown := 2.0
var retarget_in := 0.0
var tank_tracers: Array[Dictionary] = []
var flash: OmniLight3D
# Bench bookkeeping
var bench_time := 0.0
var frame_ms: PackedFloat32Array = []
var sim_us: PackedFloat32Array = []
var max_projectiles := 0


func _ready() -> void:
	for a in OS.get_cmdline_user_args():
		if a.begins_with("--"):
			var kv := a.substr(2).split("=", true, 1)
			opts[kv[0]] = kv[1] if kv.size() > 1 else ""
	if opts.has("smoke-test"):
		_smoke_test()
		return
	for cls in ["WarSim", "Terrain3D"]:
		if not ClassDB.class_exists(cls):
			push_error("%s native extension is not loaded" % cls)
			return
	var map_name: String = opts.get("map", DEFAULT_MAP)
	var map := _load_map(map_name)
	if map.is_empty():
		push_error("can't load map " + map_name)
		return
	var meta: Dictionary = map["meta"]
	sim = ClassDB.instantiate("WarSim")
	sim.create_world(map["heights"], int(meta["width"]), int(meta["depth"]), float(meta["cell_m"]),
		float(meta["origin_x"]), float(meta["origin_z"]), 1)
	var units := int(opts.get("units", "1000"))
	sim.spawn_lines(units / 2, LINE_SEPARATION, minf(float(meta["size_m"]) * 0.45, 1800.0))
	tick_s = sim.tick_seconds()

	_build_environment()
	_build_terrain(MAPS + map_name, meta)
	units_mm = _add_multimesh(_soldier_mesh(), true)
	tracers_mm = _add_multimesh(_tracer_mesh(), false)
	_build_tank()
	camera = Camera3D.new()
	camera.fov = 55.0
	camera.far = 12000.0
	add_child(camera)
	_build_hud()
	_update_camera(0.0)
	if opts.has("bench"):
		DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_DISABLED)


func _process(delta: float) -> void:
	if sim == null:
		return
	accumulator += delta
	var ticks := 0
	while accumulator >= tick_s and ticks < MAX_TICKS_PER_FRAME:
		accumulator -= tick_s
		ticks += 1
	if ticks > 0:
		sim.step(ticks)
		sim_us.append(float(sim.stats()["last_step_usec"]) / ticks)
	if accumulator > tick_s:
		accumulator = 0.0  # fell behind; drop time rather than spiral
	_update_visuals()
	_update_tank(delta)
	_update_camera(delta)
	_update_hud()
	if opts.has("bench"):
		_bench_frame(delta)


# --- map ------------------------------------------------------------------------------------------

## {"meta": Dictionary, "heights": PackedFloat32Array}, or {} if the map is missing.
func _load_map(map_name: String) -> Dictionary:
	var dir := MAPS + map_name
	var parsed: Variant = JSON.parse_string(FileAccess.get_file_as_string(dir + "/meta.json"))
	if not parsed is Dictionary:
		return {}
	var heights := FileAccess.get_file_as_bytes(dir + "/heights.f32").to_float32_array()
	if heights.size() != int(parsed["width"]) * int(parsed["depth"]):
		return {}
	return {"meta": parsed, "heights": heights}


func _build_terrain(dir: String, meta: Dictionary) -> void:
	var terrain := Terrain3D.new()
	terrain.vertex_spacing = float(meta["cell_m"])
	var assets := Terrain3DAssets.new()
	var defs := [
		{"name": "ground037", "tint": Color(0.62, 0.74, 0.5), "uv": 0.05},
		{"name": "rock023", "tint": Color(1, 1, 1), "uv": 0.04},
	]
	for i in defs.size():
		var t := Terrain3DTextureAsset.new()
		t.name = defs[i]["name"]
		t.albedo_color = defs[i]["tint"]
		t.albedo_texture = load(TEXTURES + t.name + "_alb_ht.png")
		t.normal_texture = load(TEXTURES + t.name + "_nrm_rgh.png")
		t.uv_scale = defs[i]["uv"]
		t.detiling_rotation = 0.16
		assets.set_texture_asset(i, t)
	terrain.assets = assets
	var mat := Terrain3DMaterial.new()
	mat.auto_shader_enabled = true
	terrain.material = mat
	terrain.data_directory = dir + "/terrain"
	add_child(terrain)
	# Terrain3D's auto-shader: base texture on slopes, overlay on flat ground.
	mat.set_shader_param("auto_slope", 0.45)
	mat.set_shader_param("auto_height_reduction", 0.05)
	mat.set_shader_param("auto_base_texture", 1)
	mat.set_shader_param("auto_overlay_texture", 0)
	terrain.set_camera(get_viewport().get_camera_3d() if get_viewport().get_camera_3d() else null)


# --- units and tracers ----------------------------------------------------------------------------

func _update_visuals() -> void:
	units_mm.instance_count = sim.unit_count()
	units_mm.buffer = sim.unit_multimesh_buffer(SOLDIER_HEIGHT * 0.5)
	var n: int = sim.projectile_count()
	max_projectiles = maxi(max_projectiles, n)
	tracers_mm.instance_count = n
	if n > 0:
		tracers_mm.buffer = sim.projectile_multimesh_buffer(TRACER_LENGTH)


func _soldier_mesh() -> Mesh:
	var m := CapsuleMesh.new()
	m.radius = 0.3
	m.height = SOLDIER_HEIGHT
	m.radial_segments = 8
	m.rings = 2
	var mat := StandardMaterial3D.new()
	mat.vertex_color_use_as_albedo = true
	m.material = mat
	return m


func _tracer_mesh() -> Mesh:
	var m := BoxMesh.new()
	m.size = Vector3(0.15, 0.15, 1.0)
	var mat := StandardMaterial3D.new()
	mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	mat.albedo_color = Color(1.0, 0.85, 0.4)
	m.material = mat
	return m


func _add_multimesh(mesh: Mesh, colours: bool) -> MultiMesh:
	var mm := MultiMesh.new()
	mm.transform_format = MultiMesh.TRANSFORM_3D
	mm.use_colors = colours
	mm.mesh = mesh
	var mmi := MultiMeshInstance3D.new()
	mmi.multimesh = mm
	mmi.custom_aabb = AABB(Vector3(-1e5, -1e4, -1e5), Vector3(2e5, 2e4, 2e5))
	add_child(mmi)
	return mm


# --- tank (stand-in model, wired up by node names; visual only, not yet part of the sim) ----------

func _build_tank() -> void:
	tank = load(TANK).instantiate()
	add_child(tank)
	var x := -LINE_SEPARATION * 0.5 - 70.0
	var z := 40.0
	tank.position = Vector3(x, sim.height_at(x, z), z)
	# Sit on the slope, facing east toward the red line (forward is -Z).
	var e := 2.5
	var n := Vector3(sim.height_at(x - e, z) - sim.height_at(x + e, z), 2.0 * e,
		sim.height_at(x, z - e) - sim.height_at(x, z + e)).normalized()
	tank.basis = Basis(Quaternion(Vector3.UP, n)) * Basis(Vector3.UP, -PI / 2.0)
	rig = TurretRig.new()
	add_child(rig)
	if not rig.setup(tank):
		push_error("tank model is missing turret/gun/muzzle_0")
		rig = null
	flash = OmniLight3D.new()
	flash.light_color = Color(1.0, 0.75, 0.4)
	flash.omni_range = 14.0
	flash.light_energy = 0.0
	add_child(flash)


func _update_tank(delta: float) -> void:
	if rig == null:
		return
	retarget_in -= delta
	if retarget_in <= 0.0:
		retarget_in = 0.5
		var target := _nearest_enemy(tank.global_position, 1)
		if target != Vector3.INF:
			rig.aim_at(target + Vector3(0, 1.0, 0))
	tank_cooldown -= delta
	if rig.has_target and rig.aim_error_deg() < 1.0 and tank_cooldown <= 0.0:
		tank_cooldown = 4.0
		var mt := rig.muzzle_transform()
		flash.global_position = mt.origin
		flash.light_energy = 8.0
		var tracer := MeshInstance3D.new()
		var b := BoxMesh.new()
		b.size = Vector3(0.18, 0.18, 10.0)
		var mat := StandardMaterial3D.new()
		mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
		mat.albedo_color = Color(1.0, 0.7, 0.3)
		b.material = mat
		tracer.mesh = b
		add_child(tracer)
		tracer.global_transform = mt
		tank_tracers.append({"node": tracer, "vel": -mt.basis.z.normalized() * 1600.0, "life": 0.6})
	flash.light_energy = maxf(0.0, flash.light_energy - delta * 120.0)
	for i in range(tank_tracers.size() - 1, -1, -1):
		var tr: Dictionary = tank_tracers[i]
		tr["life"] -= delta
		(tr["node"] as Node3D).global_position += tr["vel"] * delta
		if tr["life"] <= 0.0:
			(tr["node"] as Node3D).queue_free()
			tank_tracers.remove_at(i)


func _nearest_enemy(from: Vector3, team: int) -> Vector3:
	var pos: PackedVector3Array = sim.unit_positions()
	var teams: PackedByteArray = sim.unit_teams()
	var alive: PackedByteArray = sim.unit_alive()
	var best := Vector3.INF
	var best_d := 2500.0 * 2500.0
	for i in pos.size():
		if teams[i] == team and alive[i] == 1:
			var d := from.distance_squared_to(pos[i])
			if d < best_d:
				best_d = d
				best = pos[i]
	return best


# --- camera, environment, HUD ---------------------------------------------------------------------

func _update_camera(delta: float) -> void:
	# Slow orbit around the tank, looking past it toward the battle.
	orbit_angle += delta * 0.04
	var c := tank.position if tank else Vector3.ZERO
	var pos := c + Vector3(cos(orbit_angle) * 38.0, 0.0, sin(orbit_angle) * 38.0)
	pos.y = maxf(sim.height_at(pos.x, pos.z), c.y) + 12.0
	camera.position = pos
	var look := c + Vector3(140.0, 0.0, 0.0)
	look.y = sim.height_at(look.x, look.z) + 2.0
	camera.look_at(look)


func _build_environment() -> void:
	var sky := Sky.new()
	sky.sky_material = ProceduralSkyMaterial.new()
	var env := Environment.new()
	env.background_mode = Environment.BG_SKY
	env.sky = sky
	env.tonemap_mode = Environment.TONE_MAPPER_AGX
	env.ambient_light_source = Environment.AMBIENT_SOURCE_SKY
	env.ssao_enabled = true
	env.glow_enabled = true
	env.fog_enabled = true
	env.fog_density = 0.00002
	env.fog_aerial_perspective = 0.3
	env.fog_sky_affect = 0.2
	var we := WorldEnvironment.new()
	we.environment = env
	add_child(we)
	var sun := DirectionalLight3D.new()
	sun.rotation_degrees = Vector3(-32.0, -40.0, 0.0)
	sun.light_energy = 1.3
	sun.shadow_enabled = true
	sun.directional_shadow_max_distance = 1500.0
	add_child(sun)


func _build_hud() -> void:
	var layer := CanvasLayer.new()
	add_child(layer)
	hud = Label.new()
	hud.position = Vector2(12, 8)
	hud.add_theme_color_override("font_outline_color", Color.BLACK)
	hud.add_theme_constant_override("outline_size", 4)
	layer.add_child(hud)
	var credits := Label.new()
	credits.text = CREDITS
	credits.add_theme_font_size_override("font_size", 11)
	credits.add_theme_color_override("font_outline_color", Color.BLACK)
	credits.add_theme_constant_override("outline_size", 3)
	credits.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_WIDE)
	credits.offset_top = -20
	credits.offset_left = 12
	layer.add_child(credits)


func _update_hud() -> void:
	var s: Dictionary = sim.stats()
	hud.text = "War Sandbox %s  |  warsim %s  |  Suwałki Gap, 4 x 4 km\nFPS %d   blue %d   red %d   bullets %d   sim %.2f ms" % [
		App.version, sim.version(), Engine.get_frames_per_second(), sim.alive_count(0),
		sim.alive_count(1), sim.projectile_count(), float(s["last_step_usec"]) / 1000.0]


# --- bench and smoke test -------------------------------------------------------------------------

func _bench_frame(delta: float) -> void:
	bench_time += delta
	if bench_time > 3.0:  # warm-up: shader compiles, first fights
		frame_ms.append(delta * 1000.0)
	if bench_time < float(opts["bench"]) + 3.0:
		return
	var sorted := frame_ms.duplicate()
	sorted.sort()
	var avg := 0.0
	for f in frame_ms:
		avg += f
	avg /= maxf(1.0, frame_ms.size())
	var sim_avg := 0.0
	for u in sim_us:
		sim_avg += u
	sim_avg /= maxf(1.0, sim_us.size())
	print("BENCH units=%d fps_avg=%.1f frame_ms_avg=%.2f frame_ms_p99=%.2f sim_ms_avg=%.3f projectiles_max=%d vram_mb=%.0f draw_calls=%d gpu=%s" % [
		sim.unit_count(), 1000.0 / avg, avg, sorted[int((sorted.size() - 1) * 0.99)], sim_avg / 1000.0,
		max_projectiles, Performance.get_monitor(Performance.RENDER_VIDEO_MEM_USED) / 1048576.0,
		Performance.get_monitor(Performance.RENDER_TOTAL_DRAW_CALLS_IN_FRAME),
		RenderingServer.get_video_adapter_name()])
	set_process(false)
	if opts.has("screenshot"):
		await RenderingServer.frame_post_draw
		get_viewport().get_texture().get_image().save_png(opts["screenshot"])
	get_tree().quit(0)


## Headless check used by CI on both platforms: the map ships and loads, the native extensions load,
## and a battle on the real terrain produces fire.
func _smoke_test() -> void:
	var problems := []
	for cls in ["WarSim", "Terrain3D"]:
		if not ClassDB.class_exists(cls):
			problems.append(cls + " class missing")
	var map := _load_map(DEFAULT_MAP)
	if map.is_empty():
		problems.append("map %s missing or incomplete" % DEFAULT_MAP)
	if not DirAccess.dir_exists_absolute(MAPS + DEFAULT_MAP + "/terrain"):
		problems.append("terrain regions missing")
	if not ResourceLoader.exists(TANK):
		problems.append("tank model missing")
	if not problems.is_empty():
		printerr("SMOKE FAIL: " + ", ".join(problems))
		get_tree().quit(1)
		return
	var meta: Dictionary = map["meta"]
	var s: Object = ClassDB.instantiate("WarSim")
	s.create_world(map["heights"], int(meta["width"]), int(meta["depth"]), float(meta["cell_m"]),
		float(meta["origin_x"]), float(meta["origin_z"]), 1)
	s.spawn_lines(50, 400.0, 300.0)
	s.step(400)
	var st: Dictionary = s.stats()
	var ok: bool = st["shots"] > 0 and st["hits"] > 0
	print("SMOKE %s warsim=%s game=%s os=%s map=%s ground=%.1f ticks=%d shots=%d hits=%d kills=%d" % [
		"OK" if ok else "FAIL", s.version(), App.version, OS.get_name(), meta["name"], s.height_at(0, 0),
		st["ticks"], st["shots"], st["hits"], st["kills"]])
	get_tree().quit(0 if ok else 1)
