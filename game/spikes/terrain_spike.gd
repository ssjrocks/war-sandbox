# SPDX-License-Identifier: AGPL-3.0-or-later
extends Node3D
## Spike B: a real-world map in Terrain3D.
##
## Loads res://maps/<map>/ (made by tools/mapforge + tools/import_heightmap.gd), textures it by
## slope, checks that Terrain3D, the sim and mapforge agree on ground height, and with --bench
## measures FPS from three camera heights, saving a screenshot of each.
##
##   godot --path game res://spikes/terrain_spike.tscn -- --map=suwalki_spike --bench=8 --shots=DIR

const TEXTURES := "res://spikes/data/textures/"
const WARMUP_S := 2.0

var opts := {}
var meta: Dictionary
var terrain: Terrain3D
var camera: Camera3D
var views: Array[Dictionary] = []
var view_index := -1
var view_time := 0.0
var frame_ms: PackedFloat32Array = []
var results: Array[String] = []


func _ready() -> void:
	for a in OS.get_cmdline_user_args():
		var kv := a.trim_prefix("--").split("=", true, 1)
		opts[kv[0]] = kv[1] if kv.size() > 1 else ""
	var dir := "res://maps/%s" % opts.get("map", "suwalki_spike")
	var parsed: Variant = JSON.parse_string(FileAccess.get_file_as_string(dir + "/meta.json"))
	if not parsed is Dictionary:
		push_error("no map at %s; run mapforge and tools/import_heightmap.gd first" % dir)
		get_tree().quit(1)
		return
	meta = parsed

	_build_environment()
	terrain = Terrain3D.new()
	terrain.vertex_spacing = float(meta["cell_m"])
	terrain.assets = _make_assets()
	var mat := Terrain3DMaterial.new()
	mat.auto_shader_enabled = true
	terrain.material = mat
	terrain.data_directory = dir + "/terrain"
	add_child(terrain)
	# Terrain3D's auto-shader: the base texture shows on slopes, the overlay on flat ground.
	mat.set_shader_param("auto_slope", 0.45)
	mat.set_shader_param("auto_height_reduction", 0.05)
	mat.set_shader_param("auto_base_texture", 1)  # rock
	mat.set_shader_param("auto_overlay_texture", 0)  # grass

	camera = Camera3D.new()
	camera.fov = 55.0
	camera.near = 0.1
	camera.far = 20000.0
	add_child(camera)
	terrain.set_camera(camera)

	_check_heights(dir)
	_make_views()
	_next_view()
	if opts.has("bench"):
		DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_DISABLED)


func _process(delta: float) -> void:
	if view_index < 0 or view_index >= views.size():
		return
	view_time += delta
	if view_time > WARMUP_S:
		frame_ms.append(delta * 1000.0)
	if opts.has("bench") and view_time > WARMUP_S + float(opts["bench"]):
		await _finish_view()
		_next_view()


func _make_views() -> void:
	var c := _h(0, 0)
	views = [
		{"name": "overview_2km", "pos": Vector3(0, c + 2500, 3800), "look": Vector3(0, c, 0)},
		{"name": "oblique_250m", "pos": Vector3(-1500, _h(-1500, 1500) + 250, 1500), "look": Vector3(400, c, -600)},
		{"name": "ground_2m", "pos": Vector3(150, _h(150, 300) + 2.0, 300), "look": Vector3(150, _h(150, 300) + 2.0, -1700)},
	]


func _next_view() -> void:
	view_index += 1
	if view_index >= views.size():
		for r in results:
			print(r)
		print("BENCH vram_mb=%.0f regions=%d" % [
			Performance.get_monitor(Performance.RENDER_VIDEO_MEM_USED) / 1048576.0, terrain.data.get_region_count()])
		get_tree().quit(0)
		return
	var v := views[view_index]
	camera.position = v["pos"]
	camera.look_at(v["look"])
	view_time = 0.0
	frame_ms = []


func _finish_view() -> void:
	var sorted := frame_ms.duplicate()
	sorted.sort()
	var avg := 0.0
	for f in frame_ms:
		avg += f
	avg /= maxf(1.0, frame_ms.size())
	var v := views[view_index]
	results.append("BENCH view=%s fps_avg=%.0f frame_ms_avg=%.2f frame_ms_p99=%.2f draw_calls=%d primitives=%d" % [
		v["name"], 1000.0 / avg, avg, sorted[int((sorted.size() - 1) * 0.99)],
		Performance.get_monitor(Performance.RENDER_TOTAL_DRAW_CALLS_IN_FRAME),
		Performance.get_monitor(Performance.RENDER_TOTAL_PRIMITIVES_IN_FRAME)])
	if opts.has("shots"):
		await RenderingServer.frame_post_draw
		get_viewport().get_texture().get_image().save_png(String(opts["shots"]).path_join("spikeB_%s.png" % v["name"]))


func _h(x: float, z: float) -> float:
	return terrain.data.get_height(Vector3(x, 0, z))


## Terrain3D, the sim and mapforge must agree on the ground, or units float or sink.
func _check_heights(dir: String) -> void:
	if not ClassDB.class_exists("WarSim"):
		push_error("WarSim extension missing")
		return
	var t0 := Time.get_ticks_msec()
	var heights := FileAccess.get_file_as_bytes(dir + "/heights.f32").to_float32_array()
	var sim: Object = ClassDB.instantiate("WarSim")
	var ok: bool = sim.create_world(heights, int(meta["width"]), int(meta["depth"]), float(meta["cell_m"]),
		float(meta["origin_x"]), float(meta["origin_z"]), 1)
	var load_ms := Time.get_ticks_msec() - t0
	var worst_t := 0.0
	var worst_s := 0.0
	for c in meta["checks"]:
		var x := float(c["x"]) + 0.37  # off-grid too, so interpolation is compared
		var z := float(c["z"]) + 0.61
		var ht := _h(x, z)
		var hs: float = sim.height_at(x, z)
		worst_t = maxf(worst_t, absf(_h(c["x"], c["z"]) - float(c["h"])))
		worst_s = maxf(worst_s, absf(hs - ht))
	print("CHECK sim_created=%s sim_load_ms=%d terrain_vs_mapforge=%.4f m sim_vs_terrain_offgrid=%.4f m" % [
		ok, load_ms, worst_t, worst_s])


func _make_assets() -> Terrain3DAssets:
	var assets := Terrain3DAssets.new()
	# CC0 textures from ambientCG (Ground037, Rock023), as shipped in Terrain3D's demo.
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
	return assets


func _build_environment() -> void:
	var sky := Sky.new()
	sky.sky_material = ProceduralSkyMaterial.new()
	var env := Environment.new()
	env.background_mode = Environment.BG_SKY
	env.sky = sky
	env.tonemap_mode = Environment.TONE_MAPPER_AGX
	env.ambient_light_source = Environment.AMBIENT_SOURCE_SKY
	env.ssao_enabled = true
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
	sun.directional_shadow_max_distance = 2000.0
	add_child(sun)
