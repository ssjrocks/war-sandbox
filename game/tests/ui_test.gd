# SPDX-License-Identifier: AGPL-3.0-or-later
class_name UiTest
extends RefCounted
## Drives the sandbox through real input events, as a player would: time controls, placing a
## formation from the palette, selecting by click and box, move / hold / advance orders.
## Starts from an empty map and places its own units, so nothing else interferes.
## Run: godot --headless --path game -- --ui-test --empty --no-reports
## (prints "UI TEST OK n" or "UI TEST FAILED ...")

var main: Node
var failures := 0
var count := 0


static func run(p_main: Node) -> void:
	var t := UiTest.new()
	t.main = p_main
	await t._run()


func _check(cond: bool, what: String) -> void:
	count += 1
	if not cond:
		failures += 1
		printerr("UI FAIL: " + what)


## With `--ui-shots=DIR`, saves the screen as DIR/<name>.png (to look at what a check saw).
func _shot(name: String) -> void:
	if not main.opts.has("ui-shots"):
		return
	await _frames(2)
	var img := main.get_viewport().get_texture().get_image()
	img.save_png(String(main.opts["ui-shots"]).path_join(name + ".png"))


func _frames(n: int) -> void:
	for k in n:
		await main.get_tree().process_frame


func _key(code: Key) -> void:
	for pressed in [true, false]:
		var e := InputEventKey.new()
		e.keycode = code
		e.physical_keycode = code
		e.pressed = pressed
		Input.parse_input_event(e)
		await _frames(2)


func _click(at: Vector2, button := MOUSE_BUTTON_LEFT, shift := false) -> void:
	await _drag(at, at, button, shift)


func _drag(from: Vector2, to: Vector2, button := MOUSE_BUTTON_LEFT, shift := false) -> void:
	var down := InputEventMouseButton.new()
	down.button_index = button
	down.pressed = true
	down.position = from
	down.global_position = from
	down.shift_pressed = shift
	Input.parse_input_event(down)
	await _frames(2)
	if from != to:
		var move := InputEventMouseMotion.new()
		move.position = to
		move.global_position = to
		move.relative = to - from
		Input.parse_input_event(move)
		await _frames(2)
	var up := down.duplicate() as InputEventMouseButton
	up.pressed = false
	up.position = to
	up.global_position = to
	Input.parse_input_event(up)
	await _frames(2)


## Screen position of a ground point at (x, z).
func _screen(x: float, z: float) -> Vector2:
	var p := Vector3(x, main.sim.height_at(x, z), z)
	return main.cam.unproject_position(p)


func _run() -> void:
	if DisplayServer.get_name() == "headless":
		main.get_tree().root.size = Vector2i(1600, 900)  # headless windows are tiny
	await _frames(10)
	var sim: RefCounted = main.sim
	var cmd: Commander = main.cmd
	var ui: SandboxUi = main.ui
	var cam: RtsCamera = main.cam
	var c := DemoBattle.centre()
	if sim.unit_count() != 0:
		_check(false, "start with --empty (found %d units)" % sim.unit_count())
		_finish()
		return

	# Time controls.
	await _key(KEY_SPACE)
	_check(main.paused, "Space pauses")
	await _key(KEY_SPACE)
	_check(not main.paused, "Space resumes")
	await _key(KEY_1)
	_check(is_equal_approx(main.time_scale, 0.25), "1 = 0.25x")
	await _key(KEY_4)
	_check(is_equal_approx(main.time_scale, 4.0), "4 = 4x")
	await _key(KEY_2)
	_check(is_equal_approx(main.time_scale, 1.0), "2 = 1x")
	await _key(KEY_SPACE)
	_check(main.paused, "paused for the rest of the test")

	# Look down on open ground, away from the palette.
	var spot := c + Vector3(-150, 0, 350)
	cam.look_from(spot, 0.0, deg_to_rad(60.0), 260.0)
	await _frames(3)
	var size: Vector2 = main.get_viewport().get_visible_rect().size

	# Red side: one enemy rifleman 130 m east of where the tanks will go (small arms can't hurt them).
	ui._team_buttons[1].pressed.emit()
	_check(ui.team == 1, "Red side button selects red")
	ui._list.item_clicked.emit(_palette_index(ui, "ru_rifleman"), Vector2.ZERO, MOUSE_BUTTON_LEFT)
	await _frames(2)
	await _click(_screen(spot.x + 130.0, spot.z + 40.0))
	_check(sim.unit_count() == 1 and sim.unit_teams()[0] == 1, "click places a red rifleman")
	ui._team_buttons[0].pressed.emit()
	_check(ui.team == 0, "Blue side button selects blue")

	# Palette: pick the US tank section, place it with a click.
	var idx := _palette_index(ui, "us_tank_section")
	_check(idx >= 0, "palette lists us_tank_section")
	ui._list.item_clicked.emit(idx, Vector2.ZERO, MOUSE_BUTTON_LEFT)
	await _frames(2)
	_check(cmd.placing.get("id", "") == "us_tank_section", "palette pick starts placing")
	var before: int = sim.unit_count()
	var at := _screen(spot.x, spot.z)
	_check(Rect2(Vector2(360, 100), size - Vector2(380, 200)).has_point(at), "placement point on screen: %s" % at)
	await _click(at)
	_check(sim.unit_count() == before + 2, "click places two tanks (%d -> %d)" % [before, sim.unit_count()])
	_check(cmd.placing.is_empty(), "placing ends after one click")
	_check(cmd.selected.size() == 2, "new tanks are selected (%d)" % cmd.selected.size())
	var tanks := cmd.selected.duplicate()

	# Right click: move the selection 120 m north, keeping formation.
	var start: PackedVector3Array = sim.unit_positions()
	await _click(_screen(spot.x, spot.z - 120.0), MOUSE_BUTTON_RIGHT)
	sim.step(400)  # 20 s
	var moved: PackedVector3Array = sim.unit_positions()
	for i in tanks:
		_check(moved[i].z < start[i].z - 40.0, "tank %d drives north (z %.0f -> %.0f)" % [i, start[i].z, moved[i].z])

	# Shift + right click queues waypoints: the route has both points and is drawn.
	await _click(_screen(spot.x + 60.0, spot.z - 140.0), MOUSE_BUTTON_RIGHT)
	await _click(_screen(spot.x + 60.0, spot.z - 40.0), MOUSE_BUTTON_RIGHT, true)
	var route: PackedVector3Array = sim.unit_route(tanks[0])
	_check(route.size() == 2, "Shift + right click adds a waypoint (%d points)" % route.size())
	await _frames(2)
	_check(cmd._routes.get_surface_count() == 1, "the route is drawn")
	await _shot("route")
	sim.step(1200)  # 60 s
	_check(sim.unit_route(tanks[0]).is_empty(), "route done after a minute (%d left)" % sim.unit_route(tanks[0]).size())
	var back: PackedVector3Array = sim.unit_positions()
	_check(back[tanks[0]].z > moved[tanks[0]].z + 40.0, "tank came back south along its route (z %.0f -> %.0f)" % [moved[tanks[0]].z, back[tanks[0]].z])

	# Esc clears, a click on a unit selects it, Shift-click adds, a box selects the lot.
	await _key(KEY_ESCAPE)
	_check(cmd.selected.is_empty(), "Esc clears the selection")
	var pos: PackedVector3Array = sim.unit_positions()
	await _click(cam.unproject_position(pos[tanks[0]] + Vector3(0, 1, 0)))
	_check(cmd.selected == PackedInt32Array([tanks[0]]), "click selects a tank: %s" % cmd.selected)
	await _click(cam.unproject_position(pos[tanks[1]] + Vector3(0, 1, 0)), MOUSE_BUTTON_LEFT, true)
	_check(cmd.selected.size() == 2, "Shift-click adds the other: %s" % cmd.selected)
	await _key(KEY_ESCAPE)
	var a := cam.unproject_position(pos[tanks[0]])
	var b := cam.unproject_position(pos[tanks[1]])
	var box := Rect2(a, Vector2.ZERO).expand(b).grow(30.0)
	await _drag(box.position, box.end)
	_check(cmd.selected.size() == 2, "box selects both tanks: %s" % cmd.selected)

	# Rules of engagement for the selection: the panel shows them, buttons change them.
	_check(ui._roe_panel.visible, "ROE panel shows for a selection")
	await _frames(1)
	_check(ui._activity.text.begins_with("Now: "), "panel says what the selection is doing (%s)" % ui._activity.text)
	_check(ui._roe_fire[0].button_pressed, "fire at will by default")
	ui._roe_fire[3].pressed.emit()
	await _frames(2)
	_check(int(sim.unit_roe(tanks[0])["fire"]) == 3 and int(sim.unit_roe(tanks[1])["fire"]) == 3, "Hold sets both tanks")
	_check(ui._roe_fire[3].button_pressed, "panel shows Hold")
	ui._roe_range[2].pressed.emit()
	await _frames(2)
	_check(is_equal_approx(float(sim.unit_roe(tanks[0])["max_range_m"]), 300.0), "range limit 300 m")
	ui._roe_fire[0].pressed.emit()
	ui._roe_range[0].pressed.emit()
	await _frames(2)
	_check(int(sim.unit_roe(tanks[0])["fire"]) == 0, "back to fire at will")

	# Carriers: a Bradley and a soldier; M sends him in, U lets him out.
	var ifv: int = sim.spawn_unit("m2a4_bradley", 0, spot + Vector3(-80, 0, -60), 0.0)
	var rider: int = sim.spawn_unit("us_rifleman", 0, spot + Vector3(-60, 0, -60), 0.0)
	cmd._set_selection(PackedInt32Array([rider]))
	await _key(KEY_M)
	sim.step(400)  # 20 s
	_check(sim.unit_aboard()[rider] == 1, "M: the soldier got into the Bradley")
	_check(int(sim.unit_load(ifv)["riders"]) == 1, "the Bradley has one rider")
	_check(cmd._alive_selected().is_empty(), "a rider can't stay selected")
	await _click(cam.unproject_position(sim.unit_positions()[ifv] + Vector3(0, 1, 0)))
	_check(cmd.selected == PackedInt32Array([ifv]), "click selects the Bradley, not its rider: %s" % cmd.selected)
	if main.opts.has("ui-shots"):
		# A look at the carriers' stand-ins (only when saving screenshots).
		sim.spawn_unit("btr_82a", 0, spot + Vector3(-60, 0, -75), 0.0)
		var saved := cam.global_transform
		cam.look_from(spot + Vector3(-70, 0, -65), deg_to_rad(-35.0), deg_to_rad(20.0), 28.0)
		await _shot("carriers")
		cam.global_transform = saved
	await _frames(2)
	_check(ui._activity.text.contains("1 of 6 seats"), "panel shows the seats (%s)" % ui._activity.text)
	await _key(KEY_U)
	sim.step(60)  # 3 s
	_check(sim.unit_aboard()[rider] == 0, "U: he got out")
	await _key(KEY_ESCAPE)

	# Hold and advance.
	cmd._set_selection(tanks)
	await _key(KEY_H)
	var p0: PackedVector3Array = sim.unit_positions()
	sim.step(100)
	var p1: PackedVector3Array = sim.unit_positions()
	_check(p0[tanks[0]].distance_to(p1[tanks[0]]) < 0.5, "H holds")
	# An enemy beyond the tanks' weapon range, so G has to drive toward it.
	sim.spawn_unit("ru_rifleman", 1, p1[tanks[0]] + Vector3(1500, 0, 0), PI / 2.0)
	await _key(KEY_G)
	sim.step(400)
	var p2: PackedVector3Array = sim.unit_positions()
	_check(p1[tanks[0]].distance_to(p2[tanks[0]]) > 20.0, "G advances (%.0f m)" % p1[tanks[0]].distance_to(p2[tanks[0]]))

	# A soldier near the camera gets an animated body that walks when he moves.
	var walker: int = sim.spawn_unit("us_rifleman", 0, spot + Vector3(-40, 0, 40), 0.0)
	sim.order_move(PackedInt32Array([walker]), PackedVector3Array([spot + Vector3(-40, 0, -200)]))
	sim.step(4)
	await _frames(20)  # rigs are reassigned every 0.2 s
	var rig: SoldierRig = main.views._rig_of.get(walker)
	_check(rig != null and rig.state == "walk", "moving soldier walks (%s)" % ("no rig" if rig == null else rig.state))

	# Scenario triggers: a message on screen, the timeline, and the end of the battle.
	var trig := {"id": "ui", "name": "UI", "map": {"kind": "flat", "size_m": 1000}, "centre": [0, 0],
		"duration_s": 600, "forces": [],
		"triggers": [
			{"name": "Contact report", "when": {"time_s": 0}, "do": [{"message": "Enemy armour seen"}]},
			{"name": "Ceasefire", "when": {"flag": "stop"}, "do": [{"end": {}}]}]}
	var errs: PackedStringArray = sim.spawn_scenario(JSON.stringify(trig))
	_check(errs.is_empty(), "a scenario with triggers loads: %s" % errs)
	sim.step(2)
	await _frames(2)
	_check(ui._message.text == "Enemy armour seen", "the trigger's message shows (%s)" % ui._message.text)
	_check(ui._timeline.text.ends_with("Contact report"), "and goes on the timeline (%s)" % ui._timeline.text)
	_check(not ui._outcome.visible, "no result yet")

	# Sounds: shots queue up and start once their sound reaches the camera (game time runs again).
	# Its own firefight, so it doesn't depend on who is still alive from the checks above.
	sim.spawn_unit("ru_rifleman", 1, spot + Vector3(80, 0, 40), PI / 2.0)
	await _key(KEY_SPACE)
	_check(not main.paused, "Space resumes")
	var heard := false
	for k in 120:
		await _frames(1)
		for p in main.audio._players:
			heard = heard or (p as AudioStreamPlayer3D).playing
		if heard:
			break
	_check(heard, "battle sounds play (shots so far %d, alive blue %d red %d)" % [
		int(sim.stats()["shots"]), sim.alive_count(0), sim.alive_count(1)])
	if not heard:
		var now_at: PackedVector3Array = sim.unit_positions()
		for i in sim.unit_count():
			print("  unit %d team %d at %s: %s" % [i, sim.unit_teams()[i], now_at[i], sim.unit_activity(i)])
	await _key(KEY_SPACE)

	# V steps the fog of war: what Blue sees, what Red sees, everything.
	await _key(KEY_V)
	_check(main.views.fog_team == 0, "V shows what Blue sees")
	await _key(KEY_V)
	_check(main.views.fog_team == 1, "V again: what Red sees")
	await _key(KEY_V)
	_check(main.views.fog_team == -1, "V again: everything")

	# Placing can be cancelled; Tab hides the panel.
	ui._list.item_clicked.emit(0, Vector2.ZERO, MOUSE_BUTTON_LEFT)
	await _frames(2)
	await _click(at, MOUSE_BUTTON_RIGHT)
	_check(cmd.placing.is_empty(), "right click cancels placing")
	await _key(KEY_TAB)
	_check(not ui._panel.visible, "Tab hides the panel")

	# Save: the battle as it stands goes to a scenario file the game can start from again.
	var save_path := "user://ui_test_save.json"
	var problem: String = main.save_scenario(save_path)
	_check(problem == "", "save writes the file (%s)" % problem)
	var saved := FileAccess.get_file_as_string(save_path)
	var parsed: Variant = JSON.parse_string(saved)
	_check(parsed is Dictionary and (parsed["forces"] as Array).size() >= 3, "the save lists the forces")
	_check(main._check_scenario(saved) == "", "and the game would load it (%s)" % main._check_scenario(saved))
	_check(main._check_scenario('{"map": {"kind": "flat", "size_m": 100}, "forces": []}') != "", "flat maps are refused")
	DirAccess.remove_absolute(ProjectSettings.globalize_path(save_path))

	# A trigger ends the battle: the result shows and the clock stops.
	if main.paused:
		await _key(KEY_SPACE)
	sim.set_flag("stop")
	sim.step(1)
	await _frames(2)
	_check(ui._outcome.visible and ui._outcome.text == "Draw", "the end trigger shows the result (%s)" % ui._outcome.text)
	_check(main.paused, "and stops the clock")

	_finish()


func _palette_index(ui: SandboxUi, id: String) -> int:
	for k in ui._list.item_count:
		if (ui._list.get_item_metadata(k) as Dictionary)["id"] == id:
			return k
	return -1


func _finish() -> void:
	print("UI TEST OK %d" % count if failures == 0 else "UI TEST FAILED %d of %d" % [failures, count])
	main.get_tree().quit(0 if failures == 0 else 1)
