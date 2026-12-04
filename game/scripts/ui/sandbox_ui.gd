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

const ROE_FIRE := ["Free", "Tight", "Return fire", "Hold"]
const ROE_FIRE_TIPS := ["Engage any enemy spotted", "Only enemies made out as hostile (close) or shooting at us",
	"Only groups that shot at us", "Don't fire"]
const ROE_RANGES := [0.0, 500.0, 300.0, 150.0]
const ROE_RETREATS := [1.0, 0.5, 0.25]

const HELP := """Camera: WASD pan · Q/E turn · R/F tilt · wheel zoom · middle-drag orbit (Shift: pan)
Units: left click / drag to select · right click to move (Shift: add a waypoint) · H hold · G advance · M get in · U get out · Esc deselect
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
var _roe_panel: PanelContainer
var _roe_title: Label
var _activity: Label
var _roe_fire: Array[Button] = []
var _roe_range: Array[Button] = []
var _roe_retreat: Array[Button] = []


func setup(units: Array, orbats: Array, credits_text: String) -> void:
	for o in orbats:
		_entries.append({"kind": "orbat", "id": o["id"], "name": "%s (%d)" % [o["name"], o["units"]], "faction": o["faction"]})
	for u in units:
		_entries.append({"kind": "unit", "id": u["id"], "name": u["name"], "faction": u["faction"]})
	_build_panel()
	_build_top_bar()
	_build_roe_panel()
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
