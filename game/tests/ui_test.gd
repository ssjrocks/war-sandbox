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


func _seconds(s: float) -> void:
	await main.get_tree().create_timer(s).timeout
	await _frames(1)


func _frames(n: int) -> void:
	for k in n:
		await main.get_tree().process_frame


func _key(code: Key, ctrl := false, shift := false) -> void:
	for pressed in [true, false]:
		var e := InputEventKey.new()
		e.keycode = code
		e.physical_keycode = code
		e.pressed = pressed
		e.ctrl_pressed = ctrl
		e.shift_pressed = shift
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


## Presses at the first point, moves through the others, releases at the last.
func _drag_path(points: Array[Vector2], button := MOUSE_BUTTON_LEFT) -> void:
	var down := InputEventMouseButton.new()
	down.button_index = button
	down.pressed = true
	down.position = points[0]
	down.global_position = points[0]
	Input.parse_input_event(down)
	await _frames(2)
	for k in range(1, points.size()):
		var move := InputEventMouseMotion.new()
		move.position = points[k]
		move.global_position = points[k]
		move.relative = points[k] - points[k - 1]
		move.button_mask = MOUSE_BUTTON_MASK_RIGHT if button == MOUSE_BUTTON_RIGHT else MOUSE_BUTTON_MASK_LEFT
		Input.parse_input_event(move)
		await _frames(1)
	var up := down.duplicate() as InputEventMouseButton
	up.pressed = false
	up.position = points[points.size() - 1]
	up.global_position = up.position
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
	await _key(KEY_0)
	_check(is_equal_approx(main.time_scale, 0.1), "0 = slow motion 0.1x")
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
		cam.look_from(spot + Vector3(-70, 0, -65), deg_to_rad(-35.0), deg_to_rad(20.0), 28.0)
		await _shot("carriers")
		cam.look_from(spot, 0.0, deg_to_rad(60.0), 260.0)  # back to the test's view
		await _frames(3)
	await _frames(2)
	_check(ui._activity.text.contains("1 of 6 seats"), "panel shows the seats (%s)" % ui._activity.text)
	await _key(KEY_U)
	sim.step(60)  # 3 s
	_check(sim.unit_aboard()[rider] == 0, "U: he got out")
	await _key(KEY_ESCAPE)

	# Editor: the inspector, removing with undo and redo, copy and paste, turning, a drawn route,
	# placing with a facing.
	cmd._set_selection(tanks)
	await _seconds(0.4)  # the inspector refreshes four times a second (real time)
	_check(ui._inspector.visible and ui._inspector_text.text.contains("M1A2"),
		"the inspector shows the tank (%s)" % ui._inspector_text.text.get_slice("\n", 0))
	_check(ui._inspector_text.text.contains("m829a4"), "with its rounds left")
	await _shot("inspector")
	var n0: int = sim.alive_count(0)
	await _key(KEY_DELETE)
	_check(sim.alive_count(0) == n0 - 2, "Delete removes the selection")
	await _key(KEY_Z, true)
	_check(sim.alive_count(0) == n0, "Ctrl+Z brings them back")
	await _key(KEY_Y, true)
	_check(sim.alive_count(0) == n0 - 2, "Ctrl+Y removes them again")
	await _key(KEY_Z, true)
	tanks = cmd.selected.duplicate()  # back as new units
	_check(tanks.size() == 2, "undo selects them again (%d)" % tanks.size())
	await _key(KEY_C, true)
	cmd.paste_at(Vector3(spot.x - 150.0, 0.0, spot.z + 100.0))
	_check(sim.alive_count(0) == n0 + 2, "paste adds a copy of both tanks")
	await _key(KEY_Z, true)
	_check(sim.alive_count(0) == n0, "undo takes the copy away")
	cmd._set_selection(tanks)
	var h0: float = sim.unit_headings()[tanks[0]]
	await _key(KEY_BRACKETRIGHT)
	_check(is_equal_approx(wrapf(sim.unit_headings()[tanks[0]] - h0, -PI, PI), PI / 12.0), "] turns the selection 15°")
	await _key(KEY_Z, true)
	_check(is_equal_approx(sim.unit_headings()[tanks[0]], h0), "and undo turns it back")
	var pts: Array[Vector2] = []
	for k in 5:
		pts.append(_screen(spot.x - 100.0 + 40.0 * k, spot.z - 60.0 - 20.0 * k))
	await _drag_path(pts, MOUSE_BUTTON_RIGHT)
	_check(sim.unit_route(tanks[0]).size() >= 3, "right-drag draws a route (%d points)" % sim.unit_route(tanks[0]).size())
	await _shot("drawn_route")
	ui._list.item_clicked.emit(_palette_index(ui, "us_rifleman"), Vector2.ZERO, MOUSE_BUTTON_LEFT)
	await _frames(2)
	var count0: int = sim.unit_count()
	await _drag(_screen(spot.x - 60.0, spot.z + 60.0), _screen(spot.x - 60.0, spot.z + 10.0))
	_check(sim.unit_count() == count0 + 1, "drag places a rifleman")
	var faced: float = sim.unit_headings()[sim.unit_count() - 1]
	_check(absf(wrapf(faced, -PI, PI)) < 0.15, "facing the way it was dragged (north: %.2f)" % faced)
	await _key(KEY_Z, true)
	_check(sim.alive_count(0) == n0, "undo takes the placed rifleman away")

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
	await _seconds(0.5)  # rigs are reassigned every 0.2 s of real time (headless frames are quick)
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
	await _shot("trigger_message")
	_check(not ui._outcome.visible, "no result yet")

	# Trigger editor: a time trigger, an area painted on the map, a named group's losses, delete.
	ui.triggers_requested.emit()
	await _frames(2)
	var te: TriggerEditor = main.triggers
	_check(te.visible and cmd.show_areas, "Triggers opens the editor and shows areas")
	var n_trig: int = sim.trigger_list().size()
	te._name.text = "H-hour"
	te._cond.select(0)
	te._cond_arg.text = "300"
	te._act.select(1)
	te._act_arg.text = "go"
	te.add_from_form()
	_check(sim.trigger_list().size() == n_trig + 1, "a time trigger is added (%s)" % te._error.text)
	te._paint.pressed.emit()
	await _drag(_screen(spot.x + 40.0, spot.z - 40.0), _screen(spot.x + 80.0, spot.z - 40.0))
	_check(not te.area.is_empty() and absf(float(te.area["radius"]) - 40.0) < 6.0,
		"press and drag paints a 40 m area (%s)" % te.area)
	te._name.text = "Red at the bridge"
	te._cond.select(2)
	te._act.select(0)
	te._act_arg.text = "Red is at the bridge"
	te.add_from_form()
	var areas: Array = sim.trigger_areas()
	_check(areas.size() == 1 and int(areas[0]["team"]) == 1, "an area trigger for Red (%s)" % te._error.text)
	await _shot("trigger_editor")
	te._cond.select(4)
	te._cond_arg.text = "nobody 50"
	te._act.select(1)
	te._act_arg.text = "x"
	te.add_from_form()
	_check(te._error.text.contains("no force named"), "unknown force names are refused (%s)" % te._error.text)
	cmd._set_selection(PackedInt32Array([sim.unit_count() - 1]))
	te._group_name.text = "lookouts"
	te._name_button.pressed.emit()
	_check(String(sim.unit_info(sim.unit_count() - 1)["group"]) == "lookouts", "the selected unit's group gets a name")
	te._cond_arg.text = "lookouts 50"
	te.add_from_form()
	_check(te._error.text == "" and sim.trigger_list().size() == n_trig + 3, "a losses trigger on the named group (%s)" % te._error.text)
	te._list.select(n_trig)
	te.get_child(0).get_child(2).pressed.emit()  # "Delete selected trigger"
	_check(sim.trigger_list().size() == n_trig + 2, "delete removes the selected trigger")
	ui.triggers_requested.emit()
	await _frames(2)
	_check(not te.visible and not cmd.show_areas, "Triggers again closes it")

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

	# Spectating: follow, orbit, free flight, unit labels, side status.
	cmd._set_selection(tanks)
	await _key(KEY_T)
	_check(cam.following, "T follows the selection")
	await _seconds(1.0)
	var tank_at: Vector3 = sim.unit_positions()[tanks[0]]
	_check(Vector2(cam.focus.x - tank_at.x, cam.focus.z - tank_at.z).length() < 30.0,
		"the camera moved onto the tank (%.0f m off)" % Vector2(cam.focus.x - tank_at.x, cam.focus.z - tank_at.z).length())
	var y0: float = cam.yaw
	await _key(KEY_O)
	await _seconds(0.5)
	_check(cam.orbiting and cam.yaw > y0, "O orbits")
	await _key(KEY_O)
	await _key(KEY_C)
	_check(cam.free and not cam.following, "C: free camera")
	var flew_from: Vector3 = cam.position
	var w := InputEventKey.new()
	w.keycode = KEY_W
	w.physical_keycode = KEY_W
	w.pressed = true
	Input.parse_input_event(w)
	await _seconds(0.3)
	w = w.duplicate() as InputEventKey
	w.pressed = false
	Input.parse_input_event(w)
	await _frames(2)
	_check(cam.position.distance_to(flew_from) > 5.0, "W flies forward (%.0f m)" % cam.position.distance_to(flew_from))
	await _key(KEY_C)
	_check(not cam.free, "C again: back to the orbit camera")
	cam.look_from(Vector3(tank_at.x, 0.0, tank_at.z + 40.0), 0.0, deg_to_rad(35.0), 90.0)
	await _key(KEY_L)
	await _key(KEY_I)
	await _seconds(0.4)
	_check(main.overlay.label_count() > 0, "L labels the units near the camera (%d)" % main.overlay.label_count())
	_check(main.overlay._panel.visible and main.overlay._panel.text.contains("Blue:"), "I shows each side's status")
	await _shot("spectator")
	await _key(KEY_L)
	await _key(KEY_I)
	cam.look_from(spot, 0.0, deg_to_rad(60.0), 260.0)
	await _frames(3)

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

	# Map works: each kind drawn on the map with the editor's tools, undo and redo, a minefield set off by
	# a tank, saving, deleting. On open ground of their own, with everyone else gone.
	await _works(sim, cmd, ui, cam)

	# The Battles window lists the bundled battles and maps; a click picks one for Start.
	await _battles_window(ui)

	# A trigger ends the battle: the result shows and the clock stops.
	if main.paused:
		await _key(KEY_SPACE)
	sim.set_flag("stop")
	sim.step(1)
	await _frames(2)
	_check(ui._outcome.visible and ui._outcome.text == "Draw", "the end trigger shows the result (%s)" % ui._outcome.text)
	_check(main.paused, "and stops the clock")

	_finish()


func _works(sim: RefCounted, cmd: Commander, ui: SandboxUi, cam: RtsCamera) -> void:
	var everyone := PackedInt32Array()
	for i in sim.unit_count():
		everyone.append(i)
	sim.remove_units(everyone)
	var ws := Vector3(-1408, 0, 152)  # 240 m of open, nearly flat fields
	cam.look_from(ws, 0.0, deg_to_rad(60.0), 300.0)
	await _frames(3)
	ui.works_requested.emit()
	await _frames(2)
	var we: WorksEditor = main.works_editor
	var wv: WorksView = main.works_view
	var data: Terrain3DData = main.map.terrain.data
	_check(we.visible and wv.show_mines and not main.triggers.visible, "Works opens the works editor")
	# A crater: click the spot.
	we._kind.select(0)
	we._kind_changed()
	we._num.value = 4.0
	we._place.pressed.emit()
	_check(cmd.point_callback.is_valid(), "Place waits for a click")
	await _key(KEY_ESCAPE)
	_check(not cmd.tool_armed(), "Esc stops placing")
	var probe := Vector3(ws.x - 60.0, 0.0, ws.z - 40.0)
	var before := data.get_height(probe)
	we._place.pressed.emit()
	await _click(_screen(probe.x, probe.z))
	var list := we.works()
	_check(list.size() == 1 and list[0]["kind"] == "crater", "a click makes a crater (%s)" % [list])
	if list.size() == 1:
		probe = Vector3(float(list[0]["at"][0]), 0.0, float(list[0]["at"][1]))
	_check(absf(data.get_height(probe) - sim.height_at(probe.x, probe.z)) < 0.05 and data.get_height(probe) < before - 1.5,
		"the drawn ground follows the crater (%.2f, sim %.2f, was %.2f)" % [data.get_height(probe), sim.height_at(probe.x, probe.z), before])
	await _key(KEY_Z, true)
	_check(we.works().is_empty() and wv.ground_samples == 0 and absf(data.get_height(probe) - before) < 0.02,
		"Ctrl+Z takes the crater away, ground and all (%.2f)" % data.get_height(probe))
	await _key(KEY_Y, true)
	_check(we.works().size() == 1 and data.get_height(probe) < before - 1.5, "Ctrl+Y puts it back")
	# A trench and dragon's teeth: drag along the line.
	for kind in [2, 3]:
		we._kind.select(kind)
		we._kind_changed()
		we._place.pressed.emit()
		var z := ws.z + (0.0 if kind == 2 else 30.0)
		var path: Array[Vector2] = []
		for k in 9:
			path.append(_screen(ws.x - 80.0 + 20.0 * k, z))
		await _drag_path(path)
	list = we.works()
	_check(list.size() == 3 and list[1]["kind"] == "trench" and list[2]["kind"] == "teeth"
		and WorksEditor._length(list[1]["line"]) > 140.0, "dragging draws a trench and a row of teeth (%s)" % we.describe(list[1]) if list.size() > 1 else "")
	_check(sim.height_at(ws.x, ws.z) < data.get_height(Vector3(ws.x, 0, ws.z + 6.0)) - 1.0
		and absf(data.get_height(Vector3(ws.x, 0, ws.z)) - sim.height_at(ws.x, ws.z)) < 0.05, "the trench is dug in the drawn ground too")
	_check(wv.tooth_count > 150, "the teeth stand in two rows (%d)" % wv.tooth_count)
	# A wreck, dragged to face north.
	we._kind.select(5)
	we._kind_changed()
	we._place.pressed.emit()
	await _drag(_screen(ws.x + 40.0, ws.z + 60.0), _screen(ws.x + 40.0, ws.z + 20.0))
	list = we.works()
	var facing := float(list[list.size() - 1].get("facing_deg", -1.0))
	_check(wv.wreck_count == 1 and (facing < 10.0 or facing > 350.0), "a wreck, facing where it was dragged (%.0f)" % facing)
	# A marked anti-personnel field (signs round it) and an anti-tank one only Blue knows of.
	we._kind.select(7)
	we._kind_changed()
	we._marked.button_pressed = true
	we._laid_by.select(0)
	we._place.pressed.emit()
	await _drag(_screen(ws.x - 50.0, ws.z + 75.0), _screen(ws.x - 35.0, ws.z + 75.0))
	we._kind.select(6)
	we._kind_changed()
	we._num.value = 200
	we._marked.button_pressed = false
	we._laid_by.select(1)
	we._place.pressed.emit()
	await _drag(_screen(ws.x, ws.z - 90.0), _screen(ws.x + 30.0, ws.z - 90.0))
	var fields: Array = sim.minefields()
	_check(fields.size() == 2 and fields[0]["known_red"] and not fields[1]["known_red"] and fields[1]["known_blue"]
		and int(fields[1]["live"]) == 200, "two minefields: one marked, one Blue laid (%s)" % [fields])
	_check(wv.sign_count >= 6, "warning signs round the marked field (%d)" % wv.sign_count)
	_check(wv._mines.instance_count > 200, "the editor shows the mines (%d)" % wv._mines.instance_count)
	# Ruins: all the buildings round the first one on the map.
	var first: Dictionary = (main.map.dressing._houses.values()[0] as Array)[0]
	var bc: Vector2 = first["centre"]
	we.add_work({"kind": "ruins", "centre": [bc.x, bc.y], "radius_m": 40.0, "share": 1.0})
	_check(wv.ruin_count > 0 and sim.ruins().size() > 0, "ruined buildings are drawn as ruins (%d)" % wv.ruin_count)
	await _shot("works")
	# A red tank drives into the field Red doesn't know of.
	var tank_id := ""
	for t in main.views.type_infos:
		if t["class"] == "mbt":
			tank_id = t["id"]
	var tank: int = sim.spawn_unit(tank_id, 1, Vector3(ws.x, 0, ws.z - 150.0), PI)
	sim.order_move(PackedInt32Array([tank]), PackedVector3Array([Vector3(ws.x, 0, ws.z - 30.0)]))
	for k in 60:
		sim.step(20)
		await _frames(1)
		if int(sim.stats()["mines"]) > 0:
			break
	fields = sim.minefields()
	_check(int(sim.stats()["mines"]) > 0 and int(fields[1]["live"]) < 200 and fields[1]["known_red"],
		"a mine goes off under the tank, and Red learns of the field (%d mines)" % int(sim.stats()["mines"]))
	_check(we._list.get_item_text(we._list.item_count - 2).contains("%d live" % int(fields[1]["live"])),
		"the list shows the mines left (%s)" % we._list.get_item_text(we._list.item_count - 2))
	# Saved with the scenario.
	var path := "user://ui_test_works.json"
	_check(main.save_scenario(path) == "", "save with works")
	var saved: Variant = JSON.parse_string(FileAccess.get_file_as_string(path))
	_check(saved is Dictionary and (saved.get("works", []) as Array).size() == 7, "the save lists the 7 works")
	DirAccess.remove_absolute(ProjectSettings.globalize_path(path))
	# Delete one, then all.
	we._list.select(0)
	we.delete_selected()
	_check(we.works().size() == 6 and we.works()[0]["kind"] == "trench", "Delete selected removes the crater")
	we.delete_all()
	_check(we.works().is_empty() and wv.ground_samples == 0 and wv.tooth_count == 0 and wv.wreck_count == 0
		and wv.ruin_count == 0 and wv.sign_count == 0, "Delete all takes everything away (%d samples)" % wv.ground_samples)
	ui.works_requested.emit()
	await _frames(2)
	_check(not we.visible and not wv.show_mines, "Works again closes it")


## Opens the Battles window, picks a battle and then a map by clicking them (without pressing Start,
## which would reload the scene under the test), and closes it.
func _battles_window(ui: SandboxUi) -> void:
	ui.toggle_battles()
	await _frames(2)
	_check(ui._battles.visible, "Battles opens the battles window")
	var names := PackedStringArray()
	var west_end := -1
	for i in ui._battle_list.item_count:
		names.append(ui._battle_list.get_item_text(i))
		if String((ui._battle_list.get_item_metadata(i) as Dictionary)["path"]).ends_with("/suwalki_west_end.json"):
			west_end = i
	_check(ui._battle_list.item_count >= 5 and ui._map_list.item_count >= 3,
		"it lists the bundled battles and maps (%d, %d)" % [ui._battle_list.item_count, ui._map_list.item_count])
	_check("; ".join(names).contains("Szypliszki") and "; ".join(names).contains("Suwałki, Poland"),
		"each battle with its place (%s)" % "; ".join(names))
	_check(west_end >= 0, "the Suwałki battle is there")
	if west_end < 0:
		return
	await _shot("battles")
	await _click(ui._battle_list.get_global_rect().position + ui._battle_list.get_item_rect(west_end).get_center())
	_check(String(ui.battle_choice().get("scenario", "")) == "res://data/scenarios/suwalki_west_end.json"
		and not ui._battle_start.disabled and ui._battle_about.text.begins_with("A company attack"),
		"clicking a battle picks it and says what it is (%s)" % ui.battle_choice())
	await _click(ui._map_list.get_global_rect().position + ui._map_list.get_item_rect(0).get_center())
	_check(ui.battle_choice().has("map") and ui._battle_list.get_selected_items().is_empty(),
		"clicking a map picks that instead (%s)" % ui.battle_choice())
	ui.toggle_battles()
	await _frames(2)
	_check(not ui._battles.visible, "Battles again closes it")


func _palette_index(ui: SandboxUi, id: String) -> int:
	for k in ui._list.item_count:
		if (ui._list.get_item_metadata(k) as Dictionary)["id"] == id:
			return k
	return -1


func _finish() -> void:
	# Frames used, against the --quit-after limit CI gives the test (9000).
	var frames := " (%d frames)" % Engine.get_process_frames()
	print(("UI TEST OK %d" % count if failures == 0 else "UI TEST FAILED %d of %d" % [failures, count]) + frames)
	main.get_tree().quit(0 if failures == 0 else 1)
