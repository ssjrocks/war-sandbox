# SPDX-License-Identifier: AGPL-3.0-or-later
class_name SandboxUi
extends CanvasLayer
## Sandbox screen furniture: the spawn palette (formations and units from the catalogue, with
## search and a side toggle), the top bar (clock, speed, unit counts), the help box and credits.

signal place_requested(kind: String, id: String, team: int, display_name: String)
signal speed_requested(index: int)  ## -1 = toggle pause
## Rules of engagement for the selection: fire 0 free / 1 tight / 2 return fire / 3 hold; max range
## (0 = no limit); pull back at casualty share (1 = never). -1 leaves a field as it is.
signal roe_requested(fire: int, max_range_m: float, retreat_at: float)
signal save_requested(path: String)
signal triggers_requested
signal works_requested
signal load_requested(path: String)
## From the Battles window: a bundled battle (its scenario file), or a map to open with no units.
signal scenario_chosen(path: String)
signal map_chosen(map_name: String)

const ROE_FIRE := ["Free", "Tight", "Return fire", "Hold"]
const ROE_FIRE_TIPS := ["Engage any enemy spotted", "Only enemies made out as hostile (close) or shooting at us",
	"Only groups that shot at us", "Don't fire"]
const ROE_RANGES := [0.0, 500.0, 300.0, 150.0]
const ROE_RETREATS := [1.0, 0.5, 0.25]

const HELP := """Camera: WASD pan · Q/E turn · R/F tilt · wheel zoom · middle-drag orbit (Shift: pan)
Units: left click / drag to select · right click to move (Shift: add a waypoint) · H hold · G advance · M get in · U get out · Esc deselect
Edit: drag to place facing · right-drag a route · Del remove · Ctrl+C/V copy, paste · [ ] turn · Ctrl+Z/Y undo, redo
Time: Space pause · 0 slow motion · 1 slow · 2 normal · 3 fast · 4 faster · Tab hides the panel · V fog of war
Watch: T follow the selection · O orbit · C free camera · L unit labels · I side status"""

## Where the Save and Load dialogs open.
const SCENARIO_DIR := "user://scenarios"
## The battles that ship with the game (the Battles window lists this folder, not its subfolders).
const BUNDLED_SCENARIOS := "res://data/scenarios/"

var team := 0
var _list: ItemList
var _search: LineEdit
var _entries: Array[Dictionary] = []  ## {kind, id, name, faction}
var _status: Label
var _clock: Label
var _hint: Label
var _panel: PanelContainer
var _team_buttons: Array[Button] = []
var _speed_buttons: Array[Button] = []
var _roe_panel: PanelContainer
var _roe_title: Label
var _activity: Label
var _roe_fire: Array[Button] = []
var _roe_range: Array[Button] = []
var _roe_retreat: Array[Button] = []
var _message: Label  ## a scenario trigger's message, fading after a few seconds
var _message_left := 0.0
var _timeline: Label  ## triggers fired so far, newest last
var _timeline_lines: PackedStringArray = []
var _outcome: Label
var _inspector: PanelContainer
var _inspector_text: Label
var _battles: PanelContainer  ## the Battles window: bundled battles and empty maps
var _battle_list: ItemList
var _map_list: ItemList
var _battle_about: Label
var _battle_start: Button


func setup(units: Array, orbats: Array, credits_text: String) -> void:
	for o in orbats:
		_entries.append({"kind": "orbat", "id": o["id"], "name": "%s (%d)" % [o["name"], o["units"]], "faction": o["faction"]})
	for u in units:
		_entries.append({"kind": "unit", "id": u["id"], "name": u["name"], "faction": u["faction"]})
	_build_panel()
	_build_top_bar()
	_build_roe_panel()
	_build_footer(credits_text)
	_build_scenario_labels()
	_build_battles()
	_refresh()


func _build_panel() -> void:
	_panel = PanelContainer.new()
	_panel.position = Vector2(10, 64)
	_panel.custom_minimum_size = Vector2(330, 0)
	var box := VBoxContainer.new()
	_panel.add_child(box)
	var title := Label.new()
	title.text = "Add to the battle"
	box.add_child(title)
	var sides := HBoxContainer.new()
	for t in 2:
		var b := Button.new()
		b.text = "Blue side" if t == 0 else "Red side"
		b.toggle_mode = true
		b.button_pressed = t == team
		b.pressed.connect(_set_team.bind(t))
		sides.add_child(b)
		_team_buttons.append(b)
	box.add_child(sides)
	_search = LineEdit.new()
	_search.placeholder_text = "Search units and formations"
	_search.text_changed.connect(func(_t: String) -> void: _refresh())
	box.add_child(_search)
	_list = ItemList.new()
	_list.custom_minimum_size = Vector2(320, 300)
	_list.item_activated.connect(_pick)
	_list.item_clicked.connect(func(index: int, _p: Vector2, _b: int) -> void: _pick(index))
	box.add_child(_list)
	var tip := Label.new()
	tip.text = "Pick one, then click the map to place it."
	tip.add_theme_font_size_override("font_size", 12)
	box.add_child(tip)
	add_child(_panel)


func _build_top_bar() -> void:
	var bar := PanelContainer.new()
	bar.position = Vector2(10, 8)
	var row := HBoxContainer.new()
	bar.add_child(row)
	_clock = Label.new()
	_clock.custom_minimum_size = Vector2(90, 0)
	row.add_child(_clock)
	var names := ["Pause", "0.1×", "0.25×", "1×", "2×", "4×"]
	for k in names.size():
		var b := Button.new()
		b.text = names[k]
		b.toggle_mode = true
		b.focus_mode = Control.FOCUS_NONE
		b.pressed.connect(func() -> void: speed_requested.emit(k - 1))
		row.add_child(b)
		_speed_buttons.append(b)
	var trig := Button.new()
	trig.text = "Triggers"
	trig.focus_mode = Control.FOCUS_NONE
	trig.tooltip_text = "Show the battle's triggers and add new ones"
	trig.pressed.connect(func() -> void: triggers_requested.emit())
	row.add_child(trig)
	var works := Button.new()
	works.text = "Works"
	works.focus_mode = Control.FOCUS_NONE
	works.tooltip_text = "Damage and field works on the map: craters, trenches, dragon's teeth, barbed wire, anti-tank ditches, ruins, wrecks, minefields"
	works.pressed.connect(func() -> void: works_requested.emit())
	row.add_child(works)
	var battles := Button.new()
	battles.text = "Battles"
	battles.focus_mode = Control.FOCUS_NONE
	battles.tooltip_text = "Start one of the battles that come with the game, or a map with no units on it"
	battles.pressed.connect(toggle_battles)
	row.add_child(battles)
	for k in 2:
		var b := Button.new()
		b.text = ["Save", "Load"][k]
		b.focus_mode = Control.FOCUS_NONE
		b.tooltip_text = ["Save the battle as it stands to a scenario file", "Start a battle from a scenario file"][k]
		b.pressed.connect(_ask_file.bind(k == 0))
		row.add_child(b)
	_status = Label.new()
	row.add_child(_status)
	add_child(bar)


## A file dialog for saving (or loading) a scenario; the choice goes out as save_requested /
## load_requested.
func _ask_file(saving: bool) -> void:
	var d := FileDialog.new()
	d.file_mode = FileDialog.FILE_MODE_SAVE_FILE if saving else FileDialog.FILE_MODE_OPEN_FILE
	d.access = FileDialog.ACCESS_FILESYSTEM
	d.filters = PackedStringArray(["*.json ; Scenario"])
	d.current_dir = ProjectSettings.globalize_path(SCENARIO_DIR)
	DirAccess.make_dir_recursive_absolute(SCENARIO_DIR)
	if saving:
		d.current_file = "battle.json"
	d.file_selected.connect(func(path: String) -> void:
		(save_requested if saving else load_requested).emit(path)
		d.queue_free())
	d.canceled.connect(d.queue_free)
	add_child(d)
	d.popup_centered_ratio(0.6)


## The battles that ship with the game, by name: {path, name, description, map} each.
static func bundled_battles() -> Array[Dictionary]:
	var out: Array[Dictionary] = []
	for f in DirAccess.get_files_at(BUNDLED_SCENARIOS):
		if not f.ends_with(".json"):
			continue
		var path := BUNDLED_SCENARIOS + f
		var s: Variant = JSON.parse_string(FileAccess.get_file_as_string(path))
		if not s is Dictionary:
			continue
		var m: Variant = s.get("map", {})
		out.append({"path": path, "name": String(s.get("name", f.get_basename())),
			"description": String(s.get("description", "")),
			"map": String(m.get("name", "")) if m is Dictionary else ""})
	out.sort_custom(func(a: Dictionary, b: Dictionary) -> bool: return String(a["name"]) < String(b["name"]))
	return out


## The Battles window (hidden until the top bar's Battles button): the bundled battles, each with
## its description, and the maps to open with no units on them.
func _build_battles() -> void:
	_battles = PanelContainer.new()
	_battles.visible = false
	_battles.set_anchors_and_offsets_preset(Control.PRESET_CENTER)
	_battles.grow_horizontal = Control.GROW_DIRECTION_BOTH
	_battles.grow_vertical = Control.GROW_DIRECTION_BOTH
	var box := VBoxContainer.new()
	_battles.add_child(box)
	var title := Label.new()
	title.text = "Battles"
	box.add_child(title)
	_battle_list = ItemList.new()
	_battle_list.custom_minimum_size = Vector2(720, 0)
	_battle_list.auto_height = true  # as tall as its battles (no scroll bar for a handful)
	box.add_child(_battle_list)
	_battle_about = Label.new()
	_battle_about.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	_battle_about.custom_minimum_size = Vector2(720, 100)
	_battle_about.text = "Pick a battle, or a map to fill yourself."
	box.add_child(_battle_about)
	var maps_title := Label.new()
	maps_title.text = "Empty maps"
	box.add_child(maps_title)
	_map_list = ItemList.new()
	_map_list.custom_minimum_size = Vector2(720, 0)
	_map_list.auto_height = true
	box.add_child(_map_list)
	var row := HBoxContainer.new()
	_battle_start = Button.new()
	_battle_start.text = "Start"
	_battle_start.disabled = true
	_battle_start.pressed.connect(_start_choice)
	row.add_child(_battle_start)
	var close := Button.new()
	close.text = "Close"
	close.pressed.connect(func() -> void: _battles.visible = false)
	row.add_child(close)
	box.add_child(row)
	add_child(_battles)

	var places := {}
	for m in BattleMap.bundled_maps():
		places[m["name"]] = m["place"]
		var km := float(m["size_m"]) / 1000.0
		_map_list.add_item("%s  ·  %.0f × %.0f km" % [m["place"], km, km])
		_map_list.set_item_metadata(_map_list.item_count - 1, m)
	for b in bundled_battles():
		_battle_list.add_item("%s  ·  %s" % [b["name"], places.get(b["map"], b["map"])])
		_battle_list.set_item_metadata(_battle_list.item_count - 1, b)
	_battle_list.item_selected.connect(func(i: int) -> void:
		_map_list.deselect_all()
		_battle_about.text = String((_battle_list.get_item_metadata(i) as Dictionary)["description"])
		_battle_start.disabled = false)
	_map_list.item_selected.connect(func(i: int) -> void:
		_battle_list.deselect_all()
		var m: Dictionary = _map_list.get_item_metadata(i)
		_battle_about.text = "%s, with nothing on it: add units from the palette, works and triggers, then Save." % m["place"]
		_battle_start.disabled = false)
	_battle_list.item_activated.connect(func(_i: int) -> void: _start_choice())
	_map_list.item_activated.connect(func(_i: int) -> void: _start_choice())


## Shows or hides the Battles window.
func toggle_battles() -> void:
	_battles.visible = not _battles.visible


## What Start would open: {"scenario": path} or {"map": name}, or {} with nothing picked.
func battle_choice() -> Dictionary:
	var b := _battle_list.get_selected_items()
	if not b.is_empty():
		return {"scenario": (_battle_list.get_item_metadata(b[0]) as Dictionary)["path"]}
	var m := _map_list.get_selected_items()
	if not m.is_empty():
		return {"map": (_map_list.get_item_metadata(m[0]) as Dictionary)["name"]}
	return {}


func _start_choice() -> void:
	var c := battle_choice()
	if c.has("scenario"):
		scenario_chosen.emit(String(c["scenario"]))
	elif c.has("map"):
		map_chosen.emit(String(c["map"]))
	else:
		return
	_battles.visible = false


func _build_roe_panel() -> void:
	_roe_panel = PanelContainer.new()
	_roe_panel.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_LEFT)
	_roe_panel.grow_vertical = Control.GROW_DIRECTION_BEGIN
	_roe_panel.offset_left = 10
	_roe_panel.offset_bottom = -30
	var box := VBoxContainer.new()
	_roe_panel.add_child(box)
	_roe_title = Label.new()
	box.add_child(_roe_title)
	_activity = Label.new()
	_activity.add_theme_font_size_override("font_size", 12)
	_activity.add_theme_color_override("font_color", Color(0.85, 0.85, 0.7))
	box.add_child(_activity)
	var row := func(label: String, names: Array, into: Array[Button], emit: Callable) -> void:
		var h := HBoxContainer.new()
		var l := Label.new()
		l.text = label
		l.custom_minimum_size = Vector2(86, 0)
		h.add_child(l)
		for k in names.size():
			var b := Button.new()
			b.text = names[k]
			b.toggle_mode = true
			b.focus_mode = Control.FOCUS_NONE
			b.pressed.connect(emit.bind(k))
			h.add_child(b)
			into.append(b)
		box.add_child(h)
	row.call("Fire", ROE_FIRE, _roe_fire, func(k: int) -> void: roe_requested.emit(k, -1.0, -1.0))
	for k in _roe_fire.size():
		_roe_fire[k].tooltip_text = ROE_FIRE_TIPS[k]
	row.call("Range", ["Any", "500 m", "300 m", "150 m"], _roe_range,
		func(k: int) -> void: roe_requested.emit(-1, ROE_RANGES[k], -1.0))
	row.call("Pull back", ["Never", "at 50 %", "at 25 %"], _roe_retreat,
		func(k: int) -> void: roe_requested.emit(-1, -1.0, ROE_RETREATS[k]))
	_roe_panel.visible = false
	add_child(_roe_panel)


## Shows the rules of engagement of the selection (`roe` from WarSim.unit_roe of its first unit),
## or hides the panel when nothing is selected.
func show_roe(count: int, roe: Dictionary) -> void:
	_roe_panel.visible = count > 0 and not roe.is_empty()
	if not _roe_panel.visible:
		return
	_roe_title.text = "Rules of engagement · %d selected" % count
	var fire: int = roe.get("fire", 0)
	for k in _roe_fire.size():
		_roe_fire[k].set_pressed_no_signal(k == fire)
	var r: float = roe.get("max_range_m", 0.0)
	for k in _roe_range.size():
		_roe_range[k].set_pressed_no_signal(is_equal_approx(ROE_RANGES[k], r))
	var at: float = roe.get("retreat_at", 1.0)
	for k in _roe_retreat.size():
		_roe_retreat[k].set_pressed_no_signal(is_equal_approx(ROE_RETREATS[k], at))


## What the first selected unit is doing ("bounding forward"...), under the panel's title.
func set_activity(text: String) -> void:
	_activity.text = "Now: " + text if text != "" else ""


func _build_scenario_labels() -> void:
	_message = Label.new()
	_message.add_theme_font_size_override("font_size", 20)
	_message.add_theme_color_override("font_color", Color(1.0, 0.92, 0.6))
	_message.add_theme_color_override("font_outline_color", Color.BLACK)
	_message.add_theme_constant_override("outline_size", 5)
	_message.set_anchors_and_offsets_preset(Control.PRESET_CENTER_TOP)
	_message.grow_horizontal = Control.GROW_DIRECTION_BOTH
	_message.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_message.offset_top = 95
	add_child(_message)
	_timeline = Label.new()
	_timeline.add_theme_font_size_override("font_size", 12)
	_timeline.add_theme_color_override("font_outline_color", Color.BLACK)
	_timeline.add_theme_constant_override("outline_size", 3)
	_timeline.set_anchors_and_offsets_preset(Control.PRESET_TOP_RIGHT)
	_timeline.grow_horizontal = Control.GROW_DIRECTION_BEGIN
	_timeline.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	_timeline.offset_top = 52
	_timeline.offset_right = -14
	add_child(_timeline)
	_outcome = Label.new()
	_outcome.add_theme_font_size_override("font_size", 40)
	_outcome.add_theme_color_override("font_outline_color", Color.BLACK)
	_outcome.add_theme_constant_override("outline_size", 8)
	_outcome.set_anchors_and_offsets_preset(Control.PRESET_CENTER)
	_outcome.grow_horizontal = Control.GROW_DIRECTION_BOTH
	_outcome.grow_vertical = Control.GROW_DIRECTION_BOTH
	_outcome.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_outcome.visible = false
	add_child(_outcome)
	_inspector = PanelContainer.new()
	_inspector.set_anchors_and_offsets_preset(Control.PRESET_CENTER_RIGHT)
	_inspector.grow_horizontal = Control.GROW_DIRECTION_BEGIN
	_inspector.offset_right = -10
	_inspector_text = Label.new()
	_inspector_text.add_theme_font_size_override("font_size", 12)
	_inspector.add_child(_inspector_text)
	_inspector.visible = false
	add_child(_inspector)


## The unit inspector: what sim.unit_info says about the first selected unit (hidden if empty).
func show_inspector(info: Dictionary) -> void:
	_inspector.visible = not info.is_empty()
	if not _inspector.visible:
		return
	var lines := PackedStringArray()
	lines.append("%s · %s" % [info["name"], "Blue" if int(info["team"]) == 0 else "Red"])
	var state: String = info["activity"]
	if info["class"] in ["rifleman", "machine_gunner"]:
		state += " · %s · %s" % [info["wound"], info["stance"]]
	lines.append("%s · morale %s · suppression %d %%" % [state, info["morale"], int(100.0 * float(info["suppression"]))])
	var group: String = info["group"]
	lines.append(String(info["roe"]) + (" · %s" % group if group != "" else ""))
	for m in info["mounts"]:
		var rounds := PackedStringArray()
		for r in m["rounds"]:
			rounds.append("%s %d" % [r["ammo"], int(r["left"])])
		lines.append("%s: %s" % [m["weapon"], ", ".join(rounds)])
	if info.has("vehicle"):
		var v: Dictionary = info["vehicle"]
		var damage := PackedStringArray()
		if int(v["crew_lost"]) > 0:
			damage.append("%d crew lost" % int(v["crew_lost"]))
		if v["mobility_kill"]:
			damage.append("immobilised")
		if v["firepower_kill"]:
			damage.append("can't fire")
		if v["burning"]:
			damage.append("burning")
		lines.append("damage: " + (", ".join(damage) if not damage.is_empty() else "none"))
	if int(info["seats"]) > 0:
		lines.append("%d of %d seats taken" % [int(info["riders"]), int(info["seats"])])
	_inspector_text.text = "\n".join(lines)


## Shows a scenario message for `seconds` (real time).
func show_message(text: String, seconds := 8.0) -> void:
	_message.text = text
	_message.modulate.a = 1.0
	_message_left = seconds


## Adds a fired trigger to the timeline ("01:23  Ambush sprung"), keeping the last eight.
func add_timeline(game_time: float, text: String) -> void:
	var t := int(game_time)
	_timeline_lines.append("%02d:%02d  %s" % [t / 60, t % 60, text])
	if _timeline_lines.size() > 8:
		_timeline_lines = _timeline_lines.slice(_timeline_lines.size() - 8)
	_timeline.text = "\n".join(_timeline_lines)


## The battle is over: a banner across the middle.
func show_outcome(text: String) -> void:
	_outcome.text = text
	_outcome.visible = true


func _process(delta: float) -> void:
	if _message_left > 0.0:
		_message_left -= delta
		_message.modulate.a = clampf(_message_left, 0.0, 1.0)  # fade out over the last second


func _build_footer(credits_text: String) -> void:
	var help := Label.new()
	help.text = HELP
	help.add_theme_font_size_override("font_size", 12)
	help.add_theme_color_override("font_outline_color", Color.BLACK)
	help.add_theme_constant_override("outline_size", 3)
	help.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_RIGHT)
	help.grow_horizontal = Control.GROW_DIRECTION_BEGIN
	help.grow_vertical = Control.GROW_DIRECTION_BEGIN
	help.offset_bottom = -26
	help.offset_right = -12
	help.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	add_child(help)
	_hint = Label.new()
	_hint.add_theme_color_override("font_outline_color", Color.BLACK)
	_hint.add_theme_constant_override("outline_size", 4)
	_hint.set_anchors_and_offsets_preset(Control.PRESET_CENTER_TOP)
	_hint.offset_top = 60
	add_child(_hint)
	var credits := Label.new()
	credits.text = credits_text
	credits.add_theme_font_size_override("font_size", 11)
	credits.add_theme_color_override("font_outline_color", Color.BLACK)
	credits.add_theme_constant_override("outline_size", 3)
	credits.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_WIDE)
	credits.offset_top = -20
	credits.offset_left = 12
	add_child(credits)


func _set_team(t: int) -> void:
	team = t
	for k in _team_buttons.size():
		_team_buttons[k].set_pressed_no_signal(k == t)


func _refresh() -> void:
	_list.clear()
	var q := _search.text.strip_edges().to_lower()
	for e in _entries:
		var label: String = ("▦ " if e["kind"] == "orbat" else "• ") + e["name"]
		if q.is_empty() or label.to_lower().contains(q) or String(e["id"]).contains(q):
			var idx := _list.add_item(label)
			_list.set_item_metadata(idx, e)
			_list.set_item_tooltip(idx, "%s · %s" % [e["id"], String(e["faction"]).to_upper()])


func _pick(index: int) -> void:
	var e: Dictionary = _list.get_item_metadata(index)
	place_requested.emit(e["kind"], e["id"], team, e["name"])


func set_speed_state(index: int) -> void:
	for k in _speed_buttons.size():
		_speed_buttons[k].set_pressed_no_signal(k == index + 1)


func set_clock(seconds: float) -> void:
	_clock.text = "%02d:%02d" % [int(seconds) / 60, int(seconds) % 60]


func set_status(text: String) -> void:
	_status.text = "  " + text


func set_hint(text: String) -> void:
	_hint.text = text


func toggle_panel() -> void:
	_panel.visible = not _panel.visible
