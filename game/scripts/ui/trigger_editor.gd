# SPDX-License-Identifier: AGPL-3.0-or-later
class_name TriggerEditor
extends PanelContainer
## The battle's triggers, and a form to add one: a condition (time, a side entering an area painted
## on the map, a flag, a named force's losses) and an action (a message, a flag, a named force told
## to fire at will or hold fire, the end of the battle). Also names the selected unit's group, so
## triggers can refer to it. Opened with the top bar's Triggers button.

const CONDITIONS := ["At time (s)", "Blue enters area", "Red enters area", "Flag is set", "Force losses (name %)"]
const ACTIONS := ["Show message", "Set flag", "Force fires at will", "Force holds fire", "End: Blue wins",
	"End: Red wins", "End: draw"]

var sim: RefCounted
var cmd: Commander
var _list: ItemList
var _name: LineEdit
var _cond: OptionButton
var _cond_arg: LineEdit
var _act: OptionButton
var _act_arg: LineEdit
var _area_label: Label
var _error: Label
var _group_name: LineEdit
var _paint: Button
var _name_button: Button
var area := {}  ## the area painted for the next trigger: {centre: Vector3, radius: float}


func setup(p_sim: RefCounted, p_cmd: Commander) -> void:
	sim = p_sim
	cmd = p_cmd
	set_anchors_and_offsets_preset(Control.PRESET_TOP_RIGHT)
	grow_horizontal = Control.GROW_DIRECTION_BEGIN
	offset_top = 190
	offset_right = -10
	custom_minimum_size = Vector2(380, 0)
	var box := VBoxContainer.new()
	add_child(box)
	var title := Label.new()
	title.text = "Triggers"
	box.add_child(title)
	_list = ItemList.new()
	_list.custom_minimum_size = Vector2(0, 110)
	_list.add_theme_font_size_override("font_size", 12)
	box.add_child(_list)
	var del := Button.new()
	del.text = "Delete selected trigger"
	del.pressed.connect(func() -> void:
		for k in _list.get_selected_items():
			sim.remove_trigger(k)
		refresh())
	box.add_child(del)
	_name = _line(box, "Name", "e.g. Ambush sprung")
	_cond = _options(box, "When", CONDITIONS)
	_cond_arg = _line(box, "", "seconds / flag / force name and %")
	var paint := Button.new()
	_paint = paint
	paint.text = "Paint the area on the map (press at the centre, drag out)"
	paint.pressed.connect(func() -> void:
		cmd.area_callback = func(centre: Vector3, radius: float) -> void:
			area = {"centre": centre, "radius": radius}
			_area_label.text = "Area: %.0f m across" % (2.0 * radius))
	box.add_child(paint)
	_area_label = Label.new()
	_area_label.text = "Area: none yet"
	box.add_child(_area_label)
	_act = _options(box, "Then", ACTIONS)
	_act_arg = _line(box, "", "message / flag / force name")
	var add := Button.new()
	add.text = "Add trigger"
	add.pressed.connect(add_from_form)
	box.add_child(add)
	_error = Label.new()
	_error.add_theme_color_override("font_color", Color(1.0, 0.5, 0.4))
	box.add_child(_error)
	var row := HBoxContainer.new()
	_group_name = LineEdit.new()
	_group_name.placeholder_text = "name for the selected unit's group"
	_group_name.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(_group_name)
	var name_it := Button.new()
	_name_button = name_it
	name_it.text = "Name"
	name_it.pressed.connect(func() -> void:
		var ids := cmd._alive_selected()
		if ids.is_empty() or _group_name.text.strip_edges() == "":
			_error.text = "Select a unit and type a name"
			return
		sim.name_group_of(ids[0], _group_name.text.strip_edges())
		_error.text = "")
	row.add_child(name_it)
	box.add_child(row)
	visible = false
	refresh()


func _line(box: VBoxContainer, label: String, hint: String) -> LineEdit:
	var row := HBoxContainer.new()
	if label != "":
		var l := Label.new()
		l.text = label
		l.custom_minimum_size = Vector2(50, 0)
		row.add_child(l)
	var e := LineEdit.new()
	e.placeholder_text = hint
	e.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(e)
	box.add_child(row)
	return e


func _options(box: VBoxContainer, label: String, names: Array) -> OptionButton:
	var row := HBoxContainer.new()
	var l := Label.new()
	l.text = label
	l.custom_minimum_size = Vector2(50, 0)
	row.add_child(l)
	var o := OptionButton.new()
	for n in names:
		o.add_item(n)
	o.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(o)
	box.add_child(row)
	return o


## Lists the battle's triggers ("name: when → do", greyed once fired).
func refresh() -> void:
	_list.clear()
	for t in sim.trigger_list():
		var name: String = t["name"]
		var k := _list.add_item(("%s: " % name if name != "" else "") + String(t["text"]))
		if t["fired"]:
			_list.set_item_custom_fg_color(k, Color(0.6, 0.6, 0.6))


## The trigger the form describes, as a scenario trigger, or {"error": why}.
func build() -> Dictionary:
	var arg := _cond_arg.text.strip_edges()
	var when := {}
	match _cond.selected:
		0:
			if not arg.is_valid_float():
				return {"error": "Give the time in seconds"}
			when = {"time_s": float(arg)}
		1, 2:
			if area.is_empty():
				return {"error": "Paint the area first"}
			var c: Vector3 = area["centre"]
			when = {"area": {"centre": [c.x, c.z], "radius_m": area["radius"],
				"side": "blue" if _cond.selected == 1 else "red"}}
		3:
			if arg == "":
				return {"error": "Name the flag"}
			when = {"flag": arg}
		4:
			var parts := arg.split(" ", false)
			if parts.size() != 2 or not parts[1].is_valid_float():
				return {"error": "Give a force name and a share, e.g. convoy 50"}
			when = {"losses": {"force": parts[0], "share": float(parts[1]) / 100.0}}
	var a := _act_arg.text.strip_edges()
	var action := {}
	match _act.selected:
		0:
			action = {"message": a}
		1:
			action = {"set_flag": a}
		2, 3:
			action = {"roe": {"force": a, "roe": {"fire": "free" if _act.selected == 2 else "hold"}}}
		4, 5:
			action = {"end": {"winner": "blue" if _act.selected == 4 else "red"}}
		6:
			action = {"end": {}}
	if _act.selected <= 3 and a == "":
		return {"error": "Fill in the action (message, flag or force name)"}
	return {"name": _name.text.strip_edges(), "when": when, "do": [action]}


func add_from_form() -> void:
	var t := build()
	if t.has("error"):
		_error.text = t["error"]
		return
	var problem: String = sim.add_trigger(JSON.stringify(t))
	_error.text = problem
	if problem == "":
		area = {}
		_area_label.text = "Area: none yet"
		refresh()
