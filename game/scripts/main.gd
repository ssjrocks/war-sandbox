# SPDX-License-Identifier: AGPL-3.0-or-later
extends Node3D
## Phase 0 test scene: riflemen fighting on procedural hills, drawn with MultiMesh.
##
## User arguments (after `--` on the command line):
##   --smoke-test         step the sim without rendering, print SMOKE OK/FAIL, quit (CI)
##   --units=N            total units (default 1000)
##   --size=M             map size in metres (default 4000)
##   --bench=S            run S seconds with vsync off, print a BENCH line, quit
##   --screenshot=PATH    with --bench: save a PNG of the last frame

const SOLDIER_HEIGHT := 1.8
const TRACER_LENGTH := 12.0
const MAX_TICKS_PER_FRAME := 5

var sim: RefCounted
var opts := {}
var units_mm: MultiMesh
var tracers_mm: MultiMesh
var camera: Camera3D
var hud: Label
var tick_s := 0.05
var accumulator := 0.0
var orbit_angle := 0.0
# Bench bookkeeping
var bench_time := 0.0
var frame_ms: PackedFloat32Array = []
var sim_us: PackedFloat32Array = []
var max_projectiles := 0


func _ready() -> void:
	opts = _parse_args()
	if opts.has("smoke-test"):
		_smoke_test()
		return
	if not ClassDB.class_exists("WarSim"):
		push_error("WarSim native extension is not loaded; run tools/build_native.sh")
		return
	var size := float(opts.get("size", "4000"))
	var units := int(opts.get("units", "1000"))
	sim = ClassDB.instantiate("WarSim")
	sim.create_test_world(size, 4.0, 1)
	sim.spawn_lines(units / 2, 600.0, minf(size * 0.6, 3000.0))
	tick_s = sim.tick_seconds()
	_build_environment()
	_build_ground(size)
	units_mm = _add_multimesh(_soldier_mesh(), true)
	tracers_mm = _add_multimesh(_tracer_mesh(), false)
	_build_camera()
	_build_hud()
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
	_update_camera(delta)
	_update_hud()
	if opts.has("bench"):
		_bench_frame(delta)


func _update_visuals() -> void:
	units_mm.instance_count = sim.unit_count()
	units_mm.buffer = sim.unit_multimesh_buffer(SOLDIER_HEIGHT * 0.5)
	var n: int = sim.projectile_count()
	max_projectiles = maxi(max_projectiles, n)
	tracers_mm.instance_count = n
	if n > 0:
		tracers_mm.buffer = sim.projectile_multimesh_buffer(TRACER_LENGTH)


# --- scene building -------------------------------------------------------------------------

func _build_environment() -> void:
	var sky_mat := ProceduralSkyMaterial.new()
	var sky := Sky.new()
	sky.sky_material = sky_mat
	var env := Environment.new()
	env.background_mode = Environment.BG_SKY
	env.sky = sky
	env.tonemap_mode = Environment.TONE_MAPPER_AGX
	env.ssao_enabled = true
	env.glow_enabled = true
	env.fog_enabled = true
	env.fog_density = 0.00015
	var we := WorldEnvironment.new()
	we.environment = env
	add_child(we)
	var sun := DirectionalLight3D.new()
	sun.rotation_degrees = Vector3(-35.0, 40.0, 0.0)
	sun.shadow_enabled = true
	sun.directional_shadow_max_distance = 1500.0
	add_child(sun)


func _build_ground(size: float) -> void:
	var res := 256
	var step := size / res
	var half := size * 0.5
	var st := SurfaceTool.new()
	st.begin(Mesh.PRIMITIVE_TRIANGLES)
	for iz in res + 1:
		for ix in res + 1:
			var x := -half + ix * step
			var z := -half + iz * step
			st.set_uv(Vector2(float(ix) / res, float(iz) / res) * 64.0)
			st.add_vertex(Vector3(x, sim.height_at(x, z), z))
	for iz in res:
		for ix in res:
			var i := iz * (res + 1) + ix
			st.add_index(i)
			st.add_index(i + 1)
			st.add_index(i + res + 1)
			st.add_index(i + 1)
			st.add_index(i + res + 2)
			st.add_index(i + res + 1)
	st.generate_normals()
	var mat := StandardMaterial3D.new()
	mat.albedo_color = Color(0.32, 0.40, 0.22)
	mat.roughness = 0.95
	var mi := MeshInstance3D.new()
	mi.mesh = st.commit()
	mi.material_override = mat
	add_child(mi)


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


func _build_camera() -> void:
	camera = Camera3D.new()
	camera.fov = 50.0
	camera.far = 20000.0
	add_child(camera)
	_update_camera(0.0)


func _update_camera(delta: float) -> void:
	orbit_angle += delta * 0.05
	var centre := Vector3(0.0, sim.height_at(0.0, 0.0), 0.0)
	camera.position = centre + Vector3(cos(orbit_angle) * 700.0, 260.0, sin(orbit_angle) * 700.0)
	camera.look_at(centre)


func _build_hud() -> void:
	hud = Label.new()
	hud.position = Vector2(12, 8)
	hud.add_theme_color_override("font_outline_color", Color.BLACK)
	hud.add_theme_constant_override("outline_size", 4)
	var layer := CanvasLayer.new()
	layer.add_child(hud)
	add_child(layer)


func _update_hud() -> void:
	var s: Dictionary = sim.stats()
	hud.text = "War Sandbox %s  |  warsim %s\nFPS %d   blue %d   red %d   bullets %d   sim %.2f ms" % [
		ProjectSettings.get_setting("application/config/version"), sim.version(),
		Engine.get_frames_per_second(), sim.alive_count(0), sim.alive_count(1),
		sim.projectile_count(), float(s["last_step_usec"]) / 1000.0]


# --- bench and smoke test -------------------------------------------------------------------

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
	if opts.has("screenshot"):
		await RenderingServer.frame_post_draw
		get_viewport().get_texture().get_image().save_png(opts["screenshot"])
	get_tree().quit(0)


func _smoke_test() -> void:
	if not ClassDB.class_exists("WarSim"):
		printerr("SMOKE FAIL: WarSim class missing (native extension not loaded)")
		get_tree().quit(1)
		return
	var s: Object = ClassDB.instantiate("WarSim")
	s.create_test_world(2000.0, 4.0, 1)
	s.spawn_lines(50, 400.0, 300.0)
	s.step(400)
	var st: Dictionary = s.stats()
	var ok: bool = st["shots"] > 0 and st["hits"] > 0
	print("SMOKE %s warsim=%s game=%s os=%s ticks=%d shots=%d hits=%d kills=%d" % [
		"OK" if ok else "FAIL", s.version(), ProjectSettings.get_setting("application/config/version"),
		OS.get_name(), st["ticks"], st["shots"], st["hits"], st["kills"]])
	get_tree().quit(0 if ok else 1)


func _parse_args() -> Dictionary:
	var d := {}
	for a in OS.get_cmdline_user_args():
		if a.begins_with("--"):
			var kv := a.substr(2).split("=", true, 1)
			d[kv[0]] = kv[1] if kv.size() > 1 else ""
	return d
