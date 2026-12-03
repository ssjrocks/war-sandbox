# SPDX-License-Identifier: AGPL-3.0-or-later
extends Node3D
## Spike A: stream a 3D Tiles tileset with 3D Tiles for Godot (Cesium Native) and measure it.
##
##   godot --path spikes/tiles3d res://tiles_spike.tscn -- --bench=8 --shot=PATH
##     [--url=<tileset.json>] [--lat=.. --lon=.. --alt=..]       public tileset by URL (default: Cesium sample)
##     [--ion-asset=N]                                           Cesium ion asset (token support: TODO)

const SAMPLE_URL := "https://raw.githubusercontent.com/CesiumGS/3d-tiles-samples/main/1.0/TilesetWithDiscreteLOD/tileset.json"
const WATCHDOG_S := 120.0

var opts := {}
var globe: CesiumGeoreference
var tileset: Cesium3DTileset
var camera: Camera3D
var t := 0.0
var loaded_at := -1.0
var bench_start := -1.0
var frame_ms: PackedFloat32Array = []


func _ready() -> void:
	for a in OS.get_cmdline_user_args():
		var kv := a.trim_prefix("--").split("=", true, 1)
		opts[kv[0]] = kv[1] if kv.size() > 1 else ""
	_build_environment()

	# TODO(Spike A, with a token): find how the plugin takes the ion access token (CesiumGDConfig).
	globe = CesiumGeoreference.new()
	globe.origin_type = CesiumGeoreference.CartographicOrigin
	globe.latitude = float(opts.get("lat", "40.042531"))
	globe.longitude = float(opts.get("lon", "-75.612094"))
	globe.altitude = float(opts.get("alt", "0"))
	add_child(globe)
	globe.global_rotation_degrees.x = -90  # as the plugin's own asset builder does

	tileset = Cesium3DTileset.new()
	if opts.has("ion-asset"):
		tileset.data_source = Cesium3DTileset.FromCesiumIon
		tileset.ion_asset_id = int(opts["ion-asset"])
	else:
		tileset.data_source = Cesium3DTileset.FromUrl
		tileset.url = opts.get("url", SAMPLE_URL)
	tileset.rotation_degrees.x = 90
	globe.add_child(tileset)

	camera = Camera3D.new()
	camera.near = 1.0
	camera.far = 200000.0
	add_child(camera)
	camera.position = Vector3(0, 3000, 3000)
	camera.look_at(Vector3.ZERO)
	if opts.has("bench"):
		DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_DISABLED)
	Engine.max_fps = 200  # while loading, so --quit-after N frames means a known time


func _process(delta: float) -> void:
	t += delta
	tileset.update_tileset(globe.get_tx_engine_to_ecef() * camera.global_transform)
	if int(t / 5.0) != int((t - delta) / 5.0):
		_report("t=%.0f loaded=%s primitives=%d children=%d" % [t, tileset.is_initial_loading_finished(),
			Performance.get_monitor(Performance.RENDER_TOTAL_PRIMITIVES_IN_FRAME), tileset.get_child_count()])
	if loaded_at < 0.0:
		# is_initial_loading_finished() never turns true in plugin 1.0.1, so use rendered triangles.
		if Performance.get_monitor(Performance.RENDER_TOTAL_PRIMITIVES_IN_FRAME) > 1000:
			loaded_at = t
			var kinds := []
			for ch in tileset.get_children():
				kinds.append(ch.get_class())
			_report("tileset children: %s" % ", ".join(kinds))
			_frame_camera()
			Engine.max_fps = 0
		elif t > WATCHDOG_S:
			_report("FAIL no tiles after %.0f s" % t)
			get_tree().quit(1)
		return
	if bench_start < 0.0 and t > loaded_at + 3.0:  # let finer LODs stream in after framing
		bench_start = t
	if bench_start >= 0.0:
		frame_ms.append(delta * 1000.0)
		if opts.has("bench") and t > bench_start + float(opts["bench"]):
			await _finish()


## Frames the camera on the loaded tiles' bounds (Cesium3DTile nodes are geometry instances).
func _frame_camera() -> void:
	var box := AABB()
	var n := 0
	for ch in tileset.find_children("*", "", true, false):
		if ch is VisualInstance3D:
			var b: AABB = ch.global_transform * ch.get_aabb()
			box = b if n == 0 else box.merge(b)
			n += 1
	var c := box.get_center()
	var r := maxf(box.size.length() * 0.5, 5.0)
	camera.position = c + Vector3(0.6, 0.5, 1.0).normalized() * r * 2.0
	camera.look_at(c)
	camera.near = maxf(0.05, r * 0.01)
	_report("loaded in %.1f s; %d tile nodes, bounds centre %s size %s" % [loaded_at, n, c.round(), box.size.round()])


func _finish() -> void:
	var sorted := frame_ms.duplicate()
	sorted.sort()
	var avg := 0.0
	for f in frame_ms:
		avg += f
	avg /= maxf(1.0, frame_ms.size())
	_report("OK fps_avg=%.0f frame_ms_p99=%.2f primitives=%d vram_mb=%.0f" % [
		1000.0 / avg, sorted[int((sorted.size() - 1) * 0.99)],
		Performance.get_monitor(Performance.RENDER_TOTAL_PRIMITIVES_IN_FRAME),
		Performance.get_monitor(Performance.RENDER_VIDEO_MEM_USED) / 1048576.0])
	if opts.has("shot"):
		await RenderingServer.frame_post_draw
		get_viewport().get_texture().get_image().save_png(opts["shot"])
	get_tree().quit(0)


func _report(msg: String) -> void:
	print("SPIKE-A ", msg)


func _build_environment() -> void:
	var sky := Sky.new()
	sky.sky_material = ProceduralSkyMaterial.new()
	var env := Environment.new()
	env.background_mode = Environment.BG_SKY
	env.sky = sky
	env.tonemap_mode = Environment.TONE_MAPPER_AGX
	var we := WorldEnvironment.new()
	we.environment = env
	add_child(we)
	var sun := DirectionalLight3D.new()
	sun.rotation_degrees = Vector3(-40.0, -30.0, 0.0)
	add_child(sun)
