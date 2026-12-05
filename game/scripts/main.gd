# SPDX-License-Identifier: AGPL-3.0-or-later
extends Node3D
## The sandbox: a real-world map, units from the catalogue, the Rust simulation, and the controls
## to add units, give orders and run time faster or slower. Starts with a demo battle (a NATO and a
## Russian platoon with two tanks each, advancing) unless --empty is given or the map is another.
##
## User arguments (after `--` on the command line):
##   --smoke-test         load everything and fight briefly without rendering, print SMOKE OK/FAIL
##   --empty              start with no units
##   --map=NAME           map under res://assets/maps/ (default suwalki_4km; others start empty)
##   --bench=S            run S seconds with vsync off, print a BENCH line, quit
##   --screenshot=PATH    with --bench: save a PNG of the last frame
##   --view=NAME          with --bench: camera preset (overview, tanks, infantry)
##   --speed=X            start at this time scale
##   --warmup=S           run the battle S seconds before the first frame (for screenshots)
##   --select=A-B         select units A to B (spawn order) at the start (for screenshots)
##   --fog=0|1            start in the fog-of-war view of Blue (0) or Red (1)
##   --look=X,Z,YAW,PITCH,DIST  with --bench: camera at a free spot (map metres, degrees, metres)
##   --ui-test            drive the controls with input events and check the results (tests/ui_test.gd)
##   --scenario=PATH      start from a scenario file (a real map) instead of the demo
##   --no-dressing        leave the map's trees and buildings out (to compare frame times)
##   --no-far             leave out the land beyond the map (to compare)

const DEFAULT_MAP := "suwalki_4km"
const SPEEDS := [0.1, 0.25, 1.0, 2.0, 4.0]  ## 0 = slow motion; keys 1-4 are the rest
const MAX_TICKS_PER_FRAME := 10
const TRACER_LENGTH := 12.0

var sim: RefCounted
var map: BattleMap
var views: UnitViews
var fx: Effects
var audio: BattleAudio
var cam: RtsCamera
var cmd: Commander
var ui: SandboxUi
var triggers: TriggerEditor
var works_view: WorksView
var works_editor: WorksEditor
var tracers: MultiMesh
var opts := {}
var catalogue_errors := PackedStringArray()
## A scenario to start from after a reload (Load): its JSON text.
static var pending_scenario := ""
## A map to open with no units after a reload (the Battles window's empty maps).
static var pending_map := ""
var map_name := DEFAULT_MAP
var scenario := {}  ## the scenario this battle started from (its name, centre and length)

var tick_s := 0.05
var accumulator := 0.0
var time_scale := 1.0
var paused := false
var _outcome_shown := false
var _inspect_in := 0.0  ## the inspector refreshes a few times a second
var speed_index := 2
var overlay: SpectatorOverlay
# Bench bookkeeping
var bench_time := 0.0
var frame_ms: PackedFloat32Array = []
var sim_us: PackedFloat32Array = []
var gpu_ms: PackedFloat32Array = []  ## the GPU's own time per frame (not the window system's)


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
	map_name = opts.get("map", DEFAULT_MAP)
	var text := pending_scenario
	pending_scenario = ""
	var picked_map := pending_map
	pending_map = ""
	if picked_map != "":
		map_name = picked_map
	elif opts.has("scenario") and text == "":
		text = FileAccess.get_file_as_string(String(opts["scenario"]))
	if text != "":
		var problem := _check_scenario(text)
		if problem != "":
			push_error("scenario: " + problem)
			text = ""
		else:
			scenario = JSON.parse_string(text)
			map_name = String(scenario["map"]["name"])
	var data := BattleMap.load_data(map_name)
	if data.is_empty():
		push_error("can't load map " + map_name)
		return
	sim = _new_sim(data)
	if text != "":
		var errs: PackedStringArray = sim.spawn_scenario(text)
		for e in errs:
			push_error("scenario: " + e)
		print("SCENARIO %s: %d units on %s%s" % [scenario.get("name", "?"), sim.unit_count(), map_name,
			"" if errs.is_empty() else " (with errors)"])
	elif not opts.has("empty") and picked_map == "" and map_name == DEFAULT_MAP:  # the demo is laid out for its map
		DemoBattle.spawn(sim)
		scenario = DemoBattle.data()
	if opts.has("warmup"):
		sim.step(int(float(opts["warmup"]) / tick_s))
		sim.take_events()

	_build_environment()
	map = BattleMap.new()
	add_child(map)
	map.build(map_name, data)
	var h := func(x: float, z: float) -> float: return sim.height_at(x, z)
	views = UnitViews.new()
	add_child(views)
	views.setup(sim, h)
	works_view = WorksView.new()
	add_child(works_view)
	works_view.setup(sim, map.terrain, map.dressing, views)
	tracers = _tracer_multimesh()
	fx = Effects.new()
	add_child(fx)
	fx.setup(sim.ammo_kinds(), func(unit: int) -> bool:
		var types: PackedInt32Array = sim.unit_types()
		return unit < types.size() and views.is_vehicle_type(types[unit]))
	audio = BattleAudio.new()
	add_child(audio)
	var kinds: PackedStringArray = sim.ammo_kinds()
	audio.setup(func(unit: int, ammo: int) -> String:
		if ammo >= 0 and ammo < kinds.size() and kinds[ammo] != "ball":
			return "tank"
		var t: int = sim.unit_types()[unit]
		return "mg" if views.is_vehicle_type(t) or views.type_infos[t]["class"] == "machine_gunner" else "rifle",
		func(unit: int) -> bool: return views.is_vehicle_type(sim.unit_types()[unit]))
	if opts.has("bench") or opts.has("screenshot") or opts.has("ui-test"):
		AudioServer.set_bus_mute(0, true)  # test runs stay silent
	# Vehicles set on fire before the first frame (--warmup) still burn.
	var flags: PackedByteArray = sim.unit_vehicle_flags()
	var where: PackedVector3Array = sim.unit_positions()
	for i in flags.size():
		if flags[i] & 4:
			fx.add_fire(where[i])
	cam = RtsCamera.new()
	cam.height_at = h
	cam.bounds = map.bounds()
	add_child(cam)
	views.camera = cam
	_camera_view("start")
	ui = SandboxUi.new()
	add_child(ui)
	ui.setup(sim.catalogue_units(), sim.catalogue_orbats(), BattleMap.credits(data["meta"]))
	cmd = Commander.new()
	add_child(cmd)
	cmd.setup(sim, cam, views, h, ui)
	ui.place_requested.connect(cmd.start_placing)
	ui.speed_requested.connect(_set_speed)
	cmd.placing_changed.connect(ui.set_hint)
	cmd.selection_changed.connect(func(_n: int) -> void: _refresh_roe())
	triggers = TriggerEditor.new()
	ui.add_child(triggers)
	triggers.setup(sim, cmd)
	works_editor = WorksEditor.new()
	ui.add_child(works_editor)
	var vehicles := []
	for t in views.type_infos:
		if t["vehicle"]:
			vehicles.append({"id": t["id"], "name": t["name"]})
	works_editor.setup(sim, cmd, vehicles)
	works_editor.changed.connect(works_view.refresh)
	cmd.works_changed.connect(func() -> void:
		works_view.refresh()
		works_editor.refresh())
	# One editor on the right at a time.
	ui.triggers_requested.connect(func() -> void:
		triggers.visible = not triggers.visible
		cmd.show_areas = triggers.visible
		if triggers.visible:
			_close_works()
			triggers.refresh())
	ui.works_requested.connect(func() -> void:
		if works_editor.visible:
			_close_works()
			return
		triggers.visible = false
		cmd.show_areas = false
		works_editor.visible = true
		works_view.show_mines = true
		works_editor.refresh())
	ui.save_requested.connect(func(path: String) -> void:
		var problem := save_scenario(path)
		ui.show_message(("Saved " + path.get_file()) if problem == "" else ("Couldn't save: " + problem)))
	ui.load_requested.connect(func(path: String) -> void:
		var problem := load_scenario(path)
		if problem != "":
			ui.show_message("Couldn't load: " + problem))
	ui.scenario_chosen.connect(func(path: String) -> void:
		var problem := load_scenario(path)
		if problem != "":
			ui.show_message("Couldn't start: " + problem))
	ui.map_chosen.connect(open_map)
	ui.roe_requested.connect(func(fire: int, max_range: float, retreat: float) -> void:
		sim.set_roe(cmd._alive_selected(), fire, max_range, retreat)
		_refresh_roe())
	if not catalogue_errors.is_empty():
		ui.set_hint("Catalogue problems: " + "; ".join(catalogue_errors))
	_set_speed(SPEEDS.find(float(opts.get("speed", "1"))) if opts.has("speed") else 2)
	overlay = SpectatorOverlay.new()
	ui.add_child(overlay)
	overlay.setup(sim, cam, views)
	cam.follow = func() -> Vector3:
		var sel: PackedInt32Array = cmd._alive_selected()
		return sim.unit_positions()[sel[0]] if not sel.is_empty() else Vector3.INF
	if opts.has("bench"):
		DisplayServer.window_set_vsync_mode(DisplayServer.VSYNC_DISABLED)
		RenderingServer.viewport_set_measure_render_time(get_viewport().get_viewport_rid(), true)
		if opts.has("look"):
			var l: PackedStringArray = String(opts["look"]).split(",")
			cam.look_from(Vector3(float(l[0]), 0, float(l[1])), deg_to_rad(float(l[2])),
				deg_to_rad(float(l[3])), float(l[4]))
		else:
			_camera_view(String(opts.get("view", "tanks")))
	if opts.has("select"):
		var r: PackedStringArray = String(opts["select"]).split("-")
		var ids := PackedInt32Array()
		for i in range(int(r[0]), int(r[r.size() - 1]) + 1):
			ids.append(i)
		cmd._set_selection(ids)
	if opts.has("fog"):
		views.fog_team = clampi(int(opts["fog"]), -1, 1)
	if opts.has("ui-test"):
		# Loaded by path, so a test that doesn't compile fails the run instead of leaving main.gd
		# unable to load (and the game idle until killed).
		var test: GDScript = load("res://tests/ui_test.gd")
		if test == null or not test.can_instantiate():
			push_error("ui test: res://tests/ui_test.gd doesn't compile")
			get_tree().quit(1)
			return
		test.run(self)


func _new_sim(data: Dictionary) -> RefCounted:
	var s: RefCounted = ClassDB.instantiate("WarSim")
	catalogue_errors = s.load_catalogue(CatalogueFiles.read_all())
	for e in catalogue_errors:
		push_error("catalogue: " + e)
	var meta: Dictionary = data["meta"]
	s.create_world(data["heights"], int(meta["width"]), int(meta["depth"]), float(meta["cell_m"]),
		float(meta["origin_x"]), float(meta["origin_z"]), 1)
	if data.has("obstacles"):
		var problem: String = s.set_obstacles(data["obstacles"])
		if problem != "":
			push_error("obstacles: " + problem)
	if data.has("going"):
		var problem: String = s.set_going(data["going"])
		if problem != "":
			push_error("going: " + problem)
	tick_s = s.tick_seconds()
	return s


func _process(delta: float) -> void:
	if sim == null:
		return
	if not paused:
		accumulator += delta * time_scale
	var ticks := 0
	while accumulator >= tick_s and ticks < MAX_TICKS_PER_FRAME:
		accumulator -= tick_s
		ticks += 1
	if accumulator > tick_s:
		accumulator = 0.0  # fell behind; drop time rather than spiral
	if ticks > 0:
		sim.step(ticks)
		sim_us.append(float(sim.stats()["last_step_usec"]) / ticks)
	var alpha := accumulator / tick_s
	views.sync(alpha)
	var tracer_buf: PackedFloat32Array = sim.projectile_multimesh_buffer(TRACER_LENGTH)
	tracers.instance_count = tracer_buf.size() / 16
	if tracers.instance_count > 0:
		tracers.buffer = tracer_buf
	var events: PackedFloat32Array = sim.take_events()
	_scenario_events(events)
	var s: Dictionary = sim.stats()
	fx.handle(events)
	fx.update(0.0 if paused else delta * time_scale)
	fx.update_clouds(sim.smoke_clouds(), float(s["time"]))
	views.handle_events(events)
	if works_view.handle_events(events) and works_editor.visible:
		works_editor.refresh()
	audio.handle(events, float(s["time"]), cam.global_position)
	audio.update(float(s["time"]), cam.global_position)
	cmd.update_view(alpha)
	ui.set_clock(float(s["time"]))
	_inspect_in -= delta
	if _inspect_in <= 0.0:
		_inspect_in = 0.25
		var sel: PackedInt32Array = cmd._alive_selected()
		# Hidden while the trigger editor takes the right side.
		var show := not sel.is_empty() and not triggers.visible and not works_editor.visible
		ui.show_inspector(sim.unit_info(sel[0]) if show else {})
	if ui._roe_panel.visible:
		var ids: PackedInt32Array = cmd._alive_selected()
		var doing := ""
		if not ids.is_empty():
			doing = sim.unit_activity(ids[0])
			var load: Dictionary = sim.unit_load(ids[0])
			if int(load.get("seats", 0)) > 0:
				doing += " · %d of %d seats taken" % [int(load["riders"]), int(load["seats"])]
		ui.set_activity(doing)
	ui.set_status("%s · %s · rounds in the air %d · sim %.2f ms · %d FPS%s" % [
		_side_status("Blue", 0), _side_status("Red", 1), sim.projectile_count(),
		float(s["last_step_usec"]) / 1000.0, Engine.get_frames_per_second(),
		["", " · view: what Blue sees", " · view: what Red sees"][views.fog_team + 1]])
	if opts.has("bench"):
		_bench_frame(delta)


## Where cameras look first: the scenario's centre (with --empty, the demo's on its map, else the middle).
func _centre() -> Vector3:
	var fallback: Array = DemoBattle.data().get("centre", [0.0, 0.0]) if map_name == DEFAULT_MAP else [0.0, 0.0]
	var c: Array = scenario.get("centre", fallback)
	return Vector3(float(c[0]), 0.0, float(c[1]))


## Why scenario JSON can't be played here ("" if it can): it must parse and be on a real map.
func _check_scenario(text: String) -> String:
	var d: Variant = JSON.parse_string(text)
	if not d is Dictionary or not d.has("forces"):
		return "not a scenario file"
	var m: Variant = d.get("map", {})
	if not m is Dictionary or m.get("kind", "") != "real":
		return "only scenarios on a real map can be played in the game (flat ones are for the battle runner)"
	if BattleMap.load_data(String(m.get("name", ""))).is_empty():
		return "no map called '%s'" % m.get("name", "")
	return ""


## Saves the battle as it stands as a scenario file; returns a problem, or "".
func save_scenario(path: String) -> String:
	var c: Array = scenario.get("centre", [0.0, 0.0])
	var name := path.get_file().get_basename()
	var text: String = sim.snapshot_json(name, map_name, Vector2(float(c[0]), float(c[1])),
		float(scenario.get("duration_s", 3600.0)))
	if text == "":
		return "no battle to save"
	var f := FileAccess.open(path, FileAccess.WRITE)
	if f == null:
		return error_string(FileAccess.get_open_error())
	f.store_string(text)
	f.close()
	return ""


## Starts a battle from a scenario file (the scene reloads); returns a problem, or "" if it's on.
func load_scenario(path: String) -> String:
	var text := FileAccess.get_file_as_string(path)
	if text == "":
		return "can't read " + path
	var problem := _check_scenario(text)
	if problem != "":
		return problem
	pending_scenario = text
	get_tree().reload_current_scene.call_deferred()
	return ""


## Opens a bundled map with no units on it (the scene reloads).
func open_map(map_id: String) -> void:
	pending_map = map_id
	get_tree().reload_current_scene.call_deferred()


## Scenario triggers: their messages on screen, the timeline, and the end of the battle.
func _scenario_events(events: PackedFloat32Array) -> void:
	var i := 0
	while i + 8 < events.size():
		if int(events[i]) == 4:
			var info: Dictionary = sim.trigger_info(int(events[i + 8]))
			var msg: String = info.get("message", "")
			var name: String = info.get("name", "")
			ui.add_timeline(float(info.get("fired_at", 0.0)), name if name != "" else msg)
			if msg != "":
				ui.show_message(msg)
			if triggers != null and triggers.visible:
				triggers.refresh()
		i += 9
	if not _outcome_shown:
		var o: int = sim.outcome()
		if o >= 0:
			_outcome_shown = true
			ui.show_outcome(["Blue wins", "Red wins", "Draw"][o])
			if not paused:
				_set_speed(-1)  # stop the clock on the result


func _close_works() -> void:
	works_editor.visible = false
	works_view.show_mines = false
	if cmd.tool_armed():
		cmd.cancel_tools()


## Shows the selection's rules of engagement in the panel (hidden with no selection).
func _refresh_roe() -> void:
	var ids: PackedInt32Array = cmd._alive_selected()
	ui.show_roe(ids.size(), sim.unit_roe(ids[0]) if not ids.is_empty() else {})


## "Red 8" or "Red 8 (5 running)".
func _side_status(name: String, team: int) -> String:
	var alive: int = sim.alive_count(team)
	var running: int = alive - int(sim.fighting_count(team))
	return "%s %d" % [name, alive] + (" (%d running)" % running if running > 0 else "")


func _unhandled_input(e: InputEvent) -> void:
	if e is InputEventKey and e.pressed and not e.echo:
		if (e as InputEventKey).ctrl_pressed or (e as InputEventKey).meta_pressed:
			return  # Ctrl shortcuts belong to the editor (commander.gd)
		match (e as InputEventKey).keycode:
			KEY_SPACE:
				_set_speed(-1)
			KEY_0:
				_set_speed(0)  # slow motion
			KEY_1, KEY_2, KEY_3, KEY_4:
				_set_speed((e as InputEventKey).keycode - KEY_1 + 1)
			KEY_T:
				cam.following = not cam.following and not cmd._alive_selected().is_empty()
			KEY_O:
				cam.orbiting = not cam.orbiting
			KEY_C:
				cam.set_free(not cam.free)
			KEY_L:
				overlay.labels = not overlay.labels
			KEY_I:
				overlay.stats = not overlay.stats
			KEY_TAB:
				ui.toggle_panel()
			KEY_V:
				# Fog of war: everything, what Blue sees, what Red sees.
				views.fog_team = (views.fog_team + 2) % 3 - 1


## index into SPEEDS, -1 = toggle pause.
func _set_speed(index: int) -> void:
	if index < 0:
		paused = not paused
	else:
		paused = false
		speed_index = clampi(index, 0, SPEEDS.size() - 1)
		time_scale = SPEEDS[speed_index]
	ui.set_speed_state(-1 if paused else speed_index)


func _tracer_multimesh() -> MultiMesh:
	var m := BoxMesh.new()
	m.size = Vector3(0.15, 0.15, 1.0)
	var mat := ShaderMaterial.new()
	mat.shader = preload("res://scripts/fx/tracer.gdshader")
	m.material = mat
	var mm := MultiMesh.new()
	mm.transform_format = MultiMesh.TRANSFORM_3D
	mm.use_colors = true
	mm.mesh = m
	var mmi := MultiMeshInstance3D.new()
	mmi.multimesh = mm
	mmi.custom_aabb = AABB(Vector3(-1e5, -1e4, -1e5), Vector3(2e5, 2e4, 2e5))
	mmi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	add_child(mmi)
	return mm


func _build_environment() -> void:
	var sky := Sky.new()
	var sky_mat := ProceduralSkyMaterial.new()
	# Below the horizon: the far terrain's hazy farmland rather than grey, where the land runs out.
	sky_mat.ground_horizon_color = Color(0.4, 0.44, 0.37)
	sky_mat.ground_bottom_color = Color(0.25, 0.28, 0.2)
	sky.sky_material = sky_mat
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


# --- bench and smoke test -------------------------------------------------------------------------

## Camera presets around the demo battle (yaw 0 looks north; negative yaw looks from the west).
func _camera_view(name: String) -> void:
	var c := _centre()
	match name:
		"overview":
			cam.look_from(c, 0.0, deg_to_rad(38.0), 950.0)
		"infantry":
			cam.look_from(c + Vector3(-DemoBattle.INFANTRY_X + 15.0, 0, 30.0), deg_to_rad(-70.0), deg_to_rad(12.0), 45.0)
		"enemy":
			cam.look_from(c + Vector3(DemoBattle.INFANTRY_X, 0, 0), deg_to_rad(-90.0), deg_to_rad(20.0), 160.0)
		"soldiers":
			cam.look_from(c + Vector3(-DemoBattle.INFANTRY_X + 2.0, 0, 8.0), deg_to_rad(65.0), deg_to_rad(16.0), 14.0)
		"enemy_close":
			cam.look_from(c + Vector3(DemoBattle.INFANTRY_X - 2.0, 0, 8.0), deg_to_rad(-65.0), deg_to_rad(18.0), 16.0)
		"crossfire":
			cam.look_from(c + Vector3(0, 0, 0), deg_to_rad(0.0), deg_to_rad(10.0), 130.0)
		"tanks":
			cam.look_from(c + Vector3(-DemoBattle.TANK_X, 0, DemoBattle.TANK_Z - 40.0), deg_to_rad(-120.0), deg_to_rad(14.0), 38.0)
		_:
			cam.look_from(c + Vector3(-150.0, 0, 40.0), deg_to_rad(-60.0), deg_to_rad(30.0), 380.0)


func _bench_frame(delta: float) -> void:
	bench_time += delta
	if bench_time > 3.0:  # warm-up: shader compiles, first fights
		frame_ms.append(delta * 1000.0)
		gpu_ms.append(RenderingServer.viewport_get_measured_render_time_gpu(get_viewport().get_viewport_rid()))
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
	var s: Dictionary = sim.stats()
	var gpu_sorted := gpu_ms.duplicate()
	gpu_sorted.sort()
	var gpu_avg := 0.0
	for g in gpu_ms:
		gpu_avg += g
	gpu_avg /= maxf(1.0, gpu_ms.size())
	print("BENCH units=%d fps_avg=%.1f frame_ms_p99=%.2f gpu_ms_avg=%.2f gpu_ms_p99=%.2f sim_ms_avg=%.3f vram_mb=%.0f shots=%d kills=%d pens=%d ricochets=%d alive=%d/%d" % [
		sim.unit_count(), 1000.0 / avg, sorted[int((sorted.size() - 1) * 0.99)], gpu_avg,
		gpu_sorted[int((gpu_sorted.size() - 1) * 0.99)] if not gpu_sorted.is_empty() else 0.0, sim_avg / 1000.0,
		Performance.get_monitor(Performance.RENDER_VIDEO_MEM_USED) / 1048576.0,
		s["shots"], s["kills"], s["penetrations"], s["non_penetrations"], sim.alive_count(0), sim.alive_count(1)])
	set_process(false)
	if opts.has("screenshot"):
		await RenderingServer.frame_post_draw
		get_viewport().get_texture().get_image().save_png(opts["screenshot"])
	get_tree().quit(0)


## Headless check used by CI on both platforms: the map and catalogue ship and load, the native
## extensions load, and the demo battle on the real terrain produces fire and casualties.
func _smoke_test() -> void:
	var problems := []
	for cls in ["WarSim", "Terrain3D"]:
		if not ClassDB.class_exists(cls):
			problems.append(cls + " class missing")
	var data := BattleMap.load_data(DEFAULT_MAP)
	if data.is_empty():
		problems.append("map %s missing or incomplete" % DEFAULT_MAP)
	if not DirAccess.dir_exists_absolute(BattleMap.MAPS + DEFAULT_MAP + "/terrain"):
		problems.append("terrain regions missing")
	if not problems.is_empty():
		printerr("SMOKE FAIL: " + ", ".join(problems))
		get_tree().quit(1)
		return
	var s := _new_sim(data)
	if not catalogue_errors.is_empty():
		printerr("SMOKE FAIL: catalogue: " + "; ".join(catalogue_errors))
		get_tree().quit(1)
		return
	DemoBattle.spawn(s)
	s.step(1200)  # 60 s
	var st: Dictionary = s.stats()
	var ok: bool = st["shots"] > 0 and st["hits"] > 0
	print("SMOKE %s warsim=%s game=%s os=%s map=%s units=%d types=%d ticks=%d shots=%d hits=%d kills=%d pens=%d obstacle_hits=%d paths=%d" % [
		"OK" if ok else "FAIL", s.version(), App.version, OS.get_name(), DEFAULT_MAP, s.unit_count(),
		s.type_count(), st["ticks"], st["shots"], st["hits"], st["kills"], st["penetrations"], st["obstacle_hits"], st["paths"]])
	get_tree().quit(0 if ok else 1)
