# SPDX-License-Identifier: AGPL-3.0-or-later
extends Node3D
## Spike A: stream 3D Tiles with 3D Tiles for Godot (Cesium Native) and check them.
##
##   godot --path spikes/tiles3d --quit-after N res://tiles_spike.tscn -- [options]
##     --url=<tileset.json>          public tileset (default: Cesium's sample) ...or
##     --ion-asset=N[,M]             Cesium ion assets (1 = World Terrain, 96188 = OSM Buildings,
##                                   2275207 = Google Photorealistic 3D Tiles); needs --token-file
##     --token-file=PATH             Cesium ion access token (kept outside the repo)
##     --lat=.. --lon=.. --alt=..    georeference origin (default: the sample's location)
##     --heights=META_JSON           compare terrain heights with a mapforge map (needs physics meshes)
##     --views=name:x:y:z:lx:ly:lz;...   camera views; y values are heights above the ground
##     --bench=S --shots=DIR --tag=T     seconds per view, screenshot folder, screenshot name prefix
##
## Plugin 1.0.1 segfaults if an ion tileset is requested without a valid token, so the token is
## checked against the ion API first.

const SAMPLE_URL := "https://raw.githubusercontent.com/CesiumGS/3d-tiles-samples/main/1.0/TilesetWithDiscreteLOD/tileset.json"
const WATCHDOG_S := 180.0
const SETTLE_S := 4.0  # primitives unchanged this long = loading has settled

var opts := {}
var globe: CesiumGeoreference
var tilesets: Array[Cesium3DTileset] = []
var camera: Camera3D
var t := 0.0
var phase := "starting"
var settle_since := 0.0
var last_prims := -1
var views: Array[Dictionary] = []
var view_index := -1
var view_time := 0.0
var frame_ms: PackedFloat32Array = []


func _ready() -> void:
	for a in OS.get_cmdline_user_args():
		var kv := a.trim_prefix("--").split("=", true, 1)
		opts[kv[0]] = kv[1] if kv.size() > 1 else ""
	_build_environment()
	camera = Camera3D.new()
	camera.near = 0.5
	camera.far = 400000.0
	add_child(camera)
	camera.position = Vector3(0, float(opts.get("load-alt", "1500")), 0.01)
	camera.look_at(Vector3.ZERO)
	_parse_views()
	Engine.max_fps = 200  # while loading, so --quit-after N frames means a known time

	var sources: PackedStringArray = String(opts.get("ion-asset", "")).split(",", false)
	if not sources.is_empty():
		if not await _token_ok():
			get_tree().quit(1)
			return
	globe = CesiumGeoreference.new()
	globe.origin_type = CesiumGeoreference.CartographicOrigin
	globe.latitude = float(opts.get("lat", "40.042531"))
	globe.longitude = float(opts.get("lon", "-75.612094"))
	globe.altitude = float(opts.get("alt", "0"))
	add_child(globe)
	if opts.has("globe-rot"):
		# The plugin's editor helper rotates the globe -90 and each tileset +90 about X; with
		# CartographicOrigin that leaves content tilted by the colatitude (kept for comparison).
		globe.global_rotation_degrees.x = float(opts["globe-rot"])
	else:
		globe.transform.basis = _level_basis(globe.latitude, globe.longitude)
	if sources.is_empty():
		sources = [""]
	for s in sources:
		var ts := Cesium3DTileset.new()
		if s.is_empty():
			ts.data_source = Cesium3DTileset.FromUrl
			ts.url = opts.get("url", SAMPLE_URL)
		else:
			ts.data_source = Cesium3DTileset.FromCesiumIon
			ts.ion_asset_id = int(s)
		ts.create_physics_meshes = true  # needed for ground heights (views and --heights)
		ts.rotation_degrees.x = float(opts.get("tileset-rot", "90" if opts.has("globe-rot") else "0"))
		globe.add_child(ts)
		tilesets.append(ts)
	phase = "load"


## Rotation that turns the plugin's engine frame (ECEF axes, shifted to the origin) into a level
## local frame: east -> +X, up -> +Y, north -> -Z (Godot's conventions).
func _level_basis(lat_deg: float, lon_deg: float) -> Basis:
	var lat := deg_to_rad(lat_deg)
	var lon := deg_to_rad(lon_deg)
	var east := Vector3(-sin(lon), cos(lon), 0.0)
	var up := Vector3(cos(lat) * cos(lon), cos(lat) * sin(lon), sin(lat))
	var north := Vector3(-sin(lat) * cos(lon), -sin(lat) * sin(lon), cos(lat))
	var to_engine := globe.get_tx_ecef_to_engine().basis
	var e := (to_engine * east).normalized()
	var u := (to_engine * up).normalized()
	var n := (to_engine * north).normalized()
	_report("FRAME engine-space east=%s up=%s north=%s" % [e.snapped(Vector3.ONE * 0.001),
		u.snapped(Vector3.ONE * 0.001), n.snapped(Vector3.ONE * 0.001)])
	# World = R * engine, with R*e = X, R*u = Y, R*n = -Z.
	var from_enu := Basis(e, u, -n)  # columns: engine-space images of world X, Y, Z
	return from_enu.inverse()


## Sets the token and checks it with the ion API (the plugin crashes on a bad one).
func _token_ok() -> bool:
	if not opts.has("token-file"):
		_report("FAIL ion assets need --token-file")
		return false
	var token := FileAccess.get_file_as_string(opts["token-file"]).strip_edges()
	var http := HTTPRequest.new()
	add_child(http)
	http.request("https://api.cesium.com/v1/assets/1/endpoint", ["Authorization: Bearer " + token])
	var res: Array = await http.request_completed
	http.queue_free()
	if res[0] != HTTPRequest.RESULT_SUCCESS or res[1] != 200:
		_report("FAIL ion token check: result %d HTTP %d" % [res[0], res[1]])
		return false
	CesiumGDConfig.get_singleton(self).accessToken = token
	return true


func _process(delta: float) -> void:
	if phase == "starting":
		return
	t += delta
	# The plugin's ECEF<->engine transform ignores the globe node's own rotation, so express the
	# camera in the globe's frame before converting it.
	var cam_ecef := globe.get_tx_engine_to_ecef() * (globe.global_transform.affine_inverse() * camera.global_transform)
	for ts in tilesets:
		ts.update_tileset(cam_ecef)
	var prims := int(Performance.get_monitor(Performance.RENDER_TOTAL_PRIMITIVES_IN_FRAME))
	if prims != last_prims:
		last_prims = prims
		settle_since = t
	if int(t / 5.0) != int((t - delta) / 5.0):
		_report("t=%.0f phase=%s primitives=%d vram_mb=%.0f" % [t, phase, prims,
			Performance.get_monitor(Performance.RENDER_VIDEO_MEM_USED) / 1048576.0])
	if t > WATCHDOG_S and phase == "load":
		_report("FAIL nothing settled after %.0f s" % t)
		get_tree().quit(1)
		return
	match phase:
		"load":
			if prims > 1000 and t - settle_since > SETTLE_S:
				_report("loaded in %.1f s (%d primitives)" % [t, prims])
				_report_placement()
				if opts.has("heights"):
					_check_heights()
				_start_views()
		"views":
			_run_views(delta)


## Raycasts the streamed terrain along east-west and north-south lines and compares the result
## with our own DEM under four axis mappings; the right one gives a near-constant offset (the geoid).
func _check_heights() -> void:
	var meta: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(opts["heights"]))
	var f32 := FileAccess.open(String(opts["heights"]).get_base_dir().path_join("heights.f32"), FileAccess.READ)
	var w := int(meta["width"])
	var d := int(meta["depth"])
	var cell := float(meta["cell_m"])
	var ox := float(meta["origin_x"])
	var oz := float(meta["origin_z"])
	var dem := func(x: float, z: float) -> float:
		var ix := clampi(int(round((x - ox) / cell)), 0, w - 1)
		var iz := clampi(int(round((z - oz) / cell)), 0, d - 1)
		f32.seek((iz * w + ix) * 4)
		return f32.get_float()
	var space := get_world_3d().direct_space_state
	var hits: Array[Vector3] = []
	var tried := 0
	for i in range(-8, 9):
		for p in [Vector2(i * 150.0, 0.0), Vector2(0.0, i * 150.0)]:
			tried += 1
			var r := space.intersect_ray(PhysicsRayQueryParameters3D.create(
				Vector3(p.x, 5000, p.y), Vector3(p.x, -2000, p.y)))
			if not r.is_empty():
				hits.append(r["position"])
	if hits.size() < tried / 2:
		_report("HEIGHTS FAIL only %d of %d rays hit terrain" % [hits.size(), tried])
		return
	var mappings := {"x=east,z=south": Vector4(1, 0, 0, 1), "x=west": Vector4(-1, 0, 0, 1),
		"z=north": Vector4(1, 0, 0, -1), "x,z swapped": Vector4(0, 1, 1, 0)}
	var best := ""
	var best_sd := INF
	for name in mappings:
		var m: Vector4 = mappings[name]
		var diffs: PackedFloat32Array = []
		for h in hits:
			diffs.append(h.y - dem.call(h.x * m.x + h.z * m.y, h.x * m.z + h.z * m.w))
		var mean := 0.0
		for v in diffs:
			mean += v
		mean /= diffs.size()
		var sd := 0.0
		for v in diffs:
			sd += (v - mean) * (v - mean)
		sd = sqrt(sd / diffs.size())
		var sorted := diffs.duplicate()
		sorted.sort()
		_report("HEIGHTS mapping=%s hits=%d/%d offset_mean=%.1f m median=%.1f sd=%.1f m" % [
			name, hits.size(), tried, mean, sorted[sorted.size() / 2], sd])
		if sd < best_sd:
			best_sd = sd
			best = name
	_report("HEIGHTS best mapping: %s (sd %.1f m)" % [best, best_sd])


## Where the loaded tiles ended up: merged bounds, and the ground straight below the origin.
func _report_placement() -> void:
	var box := AABB()
	var n := 0
	for ts in tilesets:
		for ch in ts.find_children("*", "", true, false):
			if ch is VisualInstance3D and (ch as VisualInstance3D).is_visible_in_tree():
				var b: AABB = ch.global_transform * ch.get_aabb()
				box = b if n == 0 else box.merge(b)
				n += 1
	var r := get_world_3d().direct_space_state.intersect_ray(
		PhysicsRayQueryParameters3D.create(Vector3(0, 9000, 0), Vector3(0, -9000, 0)))
	_report("PLACEMENT tiles=%d bounds_centre=%s size=%s ground_below_origin=%s" % [
		n, box.get_center().round(), box.size.round(), r["position"].round() if not r.is_empty() else "none"])


func _parse_views() -> void:
	for v in String(opts.get("views", "")).split(";", false):
		var p := v.split(":")
		if p.size() == 7:
			views.append({"name": p[0], "pos": Vector3(float(p[1]), float(p[2]), float(p[3])),
				"look": Vector3(float(p[4]), float(p[5]), float(p[6]))})


func _start_views() -> void:
	phase = "views"
	Engine.max_fps = 0
	if opts.has("bench"):
		DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_DISABLED)
	_next_view()


func _ground(x: float, z: float) -> float:
	var r := get_world_3d().direct_space_state.intersect_ray(
		PhysicsRayQueryParameters3D.create(Vector3(x, 9000, z), Vector3(x, -3000, z)))
	return r["position"].y if not r.is_empty() else 0.0


func _next_view() -> void:
	view_index += 1
	if view_index >= views.size():
		if phase != "done":
			phase = "done"
			_report("DONE")
			get_tree().quit(0)
		return
	var v := views[view_index]
	var p: Vector3 = v["pos"]
	var l: Vector3 = v["look"]
	camera.position = Vector3(p.x, _ground(p.x, p.z) + p.y, p.z)
	camera.look_at(Vector3(l.x, _ground(l.x, l.z) + l.y, l.z))
	view_time = 0.0
	frame_ms = []


func _run_views(delta: float) -> void:
	view_time += delta
	if view_time > 8.0:  # time to stream the new view's detail
		frame_ms.append(delta * 1000.0)
	if view_time > 8.0 + float(opts.get("bench", "3")):
		phase = "saving"
		await _finish_view()
		phase = "views"
		_next_view()


func _finish_view() -> void:
	var sorted := frame_ms.duplicate()
	sorted.sort()
	var avg := 0.0
	for f in frame_ms:
		avg += f
	avg /= maxf(1.0, frame_ms.size())
	var v := views[view_index]
	_report("VIEW %s fps_avg=%.0f frame_ms_p99=%.2f primitives=%d vram_mb=%.0f cam_y=%.0f" % [
		v["name"], 1000.0 / avg, sorted[int((sorted.size() - 1) * 0.99)] if not sorted.is_empty() else 0.0,
		Performance.get_monitor(Performance.RENDER_TOTAL_PRIMITIVES_IN_FRAME),
		Performance.get_monitor(Performance.RENDER_VIDEO_MEM_USED) / 1048576.0, camera.position.y])
	if opts.has("shots"):
		await RenderingServer.frame_post_draw
		get_viewport().get_texture().get_image().save_png(
			String(opts["shots"]).path_join("spikeA_%s_%s.png" % [opts.get("tag", "tiles"), v["name"]]))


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
