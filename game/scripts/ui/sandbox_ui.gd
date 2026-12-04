# SPDX-License-Identifier: AGPL-3.0-or-later
class_name SandboxUi
extends CanvasLayer
## Sandbox screen furniture: the spawn palette (formations and units from the catalogue, with
## search and a side toggle), the top bar (clock, speed, unit counts), the help box and credits.

signal place_requested(kind: String, id: String, team: int, display_name: String)
signal speed_requested(index: int)  ## -1 = toggle pause

const HELP := """Camera: WASD pan · Q/E turn · R/F tilt · wheel zoom · middle-drag orbit (Shift: pan)
Units: left click / drag to select · right click to move · H hold · G advance · Esc deselect
Time: Space pause · 1 slow · 2 normal · 3 fast · 4 faster · Tab hides the panel · V fog of war"""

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


func setup(units: Array, orbats: Array, credits_text: String) -> void:
	for o in orbats:
		_entries.append({"kind": "orbat", "id": o["id"], "name": "%s (%d)" % [o["name"], o["units"]], "faction": o["faction"]})
	for u in units:
		_entries.append({"kind": "unit", "id": u["id"], "name": u["name"], "faction": u["faction"]})
	_build_panel()
	_build_top_bar()
	_build_footer(credits_text)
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
	var names := ["Pause", "0.25×", "1×", "2×", "4×"]
	for k in names.size():
		var b := Button.new()
		b.text = names[k]
		b.toggle_mode = true
		b.focus_mode = Control.FOCUS_NONE
		b.pressed.connect(func() -> void: speed_requested.emit(k - 1))
		row.add_child(b)
		_speed_buttons.append(b)
	_status = Label.new()
	row.add_child(_status)
	add_child(bar)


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
