# SPDX-License-Identifier: AGPL-3.0-or-later
class_name SpectatorOverlay
extends Control
## For watching a battle: labels over the units near the camera (L), with name and what each is
## doing, and a panel with each side's state (I): units in action, vehicles, shots fired.

const MAX_LABELS := 60
const LABEL_RANGE := 900.0  ## metres from the camera

var labels := false
var stats := false
var sim: RefCounted
var cam: Camera3D
var views: UnitViews
var _texts := {}  ## unit -> label text, refreshed a few times a second
var _heights := {}  ## unit -> metres above its position to put the label (clear of its map marker)
var _refresh_in := 0.0
var _panel: Label


func setup(p_sim: RefCounted, p_cam: Camera3D, p_views: UnitViews) -> void:
	sim = p_sim
	cam = p_cam
	views = p_views
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	_panel = Label.new()
	_panel.add_theme_font_size_override("font_size", 14)
	_panel.add_theme_color_override("font_outline_color", Color.BLACK)
	_panel.add_theme_constant_override("outline_size", 4)
	_panel.set_anchors_and_offsets_preset(Control.PRESET_CENTER_TOP)
	_panel.grow_horizontal = Control.GROW_DIRECTION_BOTH
	_panel.offset_top = 140
	_panel.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_panel.visible = false
	add_child(_panel)


func _process(delta: float) -> void:
	_refresh_in -= delta
	if _refresh_in <= 0.0:
		_refresh_in = 0.25
		if labels:
			_refresh_labels()
		_panel.visible = stats
		if stats:
			_panel.text = "%s\n%s" % [_side_line("Blue", 0), _side_line("Red", 1)]
	queue_redraw()


func _side_line(name: String, team: int) -> String:
	var s: Dictionary = sim.side_summary(team)
	var line := "%s: %d of %d in action (%d fighting)" % [name, int(s["alive"]), int(s["units"]), int(s["fighting"])]
	if int(s["vehicles"]) > 0:
		line += " · vehicles %d of %d" % [int(s["vehicles_alive"]), int(s["vehicles"])]
	var shots := int(s["shots"])
	return line + " · %d %s fired" % [shots, "round" if shots == 1 else "rounds"]


## Labels for the units nearest the camera that are in action and on view.
func _refresh_labels() -> void:
	_texts.clear()
	_heights.clear()
	var pos: PackedVector3Array = sim.unit_positions()
	var alive: PackedByteArray = sim.unit_alive()
	var aboard: PackedByteArray = sim.unit_aboard()
	var types: PackedInt32Array = sim.unit_types()
	var near: Array = []
	for i in pos.size():
		if alive[i] == 0 or aboard[i] == 1 or (views._fog.size() > i and views._fog[i] == 1):
			continue
		var d := cam.global_position.distance_to(pos[i])
		if d < LABEL_RANGE and not cam.is_position_behind(pos[i]):
			near.append([d, i])
	near.sort_custom(func(a: Array, b: Array) -> bool: return a[0] < b[0])
	for k in mini(near.size(), MAX_LABELS):
		var i: int = near[k][1]
		var info: Dictionary = views.type_infos[types[i]]
		_texts[i] = "%s\n%s" % [String(info.get("name", "")).get_slice(" (", 0), sim.unit_activity(i)]
		var size: Vector3 = info.get("size", Vector3(1, 2, 1))
		_heights[i] = size.y + (6.0 if views.is_vehicle_type(types[i]) else 4.0)


func _draw() -> void:
	if not labels or _texts.is_empty():
		return
	var pos: PackedVector3Array = sim.unit_positions()
	var teams: PackedByteArray = sim.unit_teams()
	var font := get_theme_default_font()
	for i in _texts:
		if i >= pos.size() or cam.is_position_behind(pos[i]):
			continue
		var p := cam.unproject_position(pos[i] + Vector3(0, float(_heights.get(i, 4.0)), 0)) - Vector2(0, 14)
		var colour := Color(0.65, 0.8, 1.0) if teams[i] == 0 else Color(1.0, 0.7, 0.65)
		var lines := String(_texts[i]).split("\n")
		for k in lines.size():
			var at := p + Vector2(-100, 13 * k)  # centred in a 200 px box over the unit
			draw_string_outline(font, at, lines[k], HORIZONTAL_ALIGNMENT_CENTER, 200, 11, 3, Color.BLACK)
			draw_string(font, at, lines[k], HORIZONTAL_ALIGNMENT_CENTER, 200, 11, colour)


## How many labels are up (tests).
func label_count() -> int:
	return _texts.size() if labels else 0
