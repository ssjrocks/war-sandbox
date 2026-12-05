# SPDX-License-Identifier: AGPL-3.0-or-later
class_name WorksEditor
extends PanelContainer
## The map's works: damage (craters, shell holes, ruined buildings, wrecks) and field works (trenches,
## dragon's teeth, minefields, barbed wire, anti-tank ditches). A list with delete, and a form to add one by drawing it on the map:
## click a spot (a wreck: drag toward where it faces), press at a circle's centre and drag out, or drag
## along a line; Shift keeps placing. Every change can be undone with Ctrl+Z. Opened with the top bar's
## Works button; saved in the scenario's "works".

signal changed  ## the works changed (redraw them)

const KINDS := ["Crater", "Shell holes", "Trench", "Dragon's teeth", "Ruined buildings", "Wreck",
	"Anti-tank minefield", "Anti-personnel minefield", "Barbed wire", "Anti-tank ditch"]
## How each kind goes on the map: "point" (a click), "area" (centre and radius), "line".
const TOOLS := ["point", "area", "line", "line", "area", "point", "area", "area", "line", "line"]
## The number each kind takes: [label, default, min, max, step], or [] for none.
const NUMBERS := [["Radius (m)", 2.5, 0.5, 30.0, 0.5], ["Holes", 30, 1, 1000, 1], ["Depth (m)", 1.5, 0.5, 4.0, 0.1],
	[], ["Ruined (%)", 50, 0, 100, 5], [], ["Mines (0: by area)", 0, 0, 5000, 1], ["Mines (0: by area)", 0, 0, 5000, 1],
	[], ["Depth (m)", 3.0, 1.5, 5.0, 0.1]]
const HOW := {"point": "click the spot", "area": "press at the centre and drag out",
	"line": "press at one end and drag along the line"}

var sim: RefCounted
var cmd: Commander
var _list: ItemList
var _kind: OptionButton
var _num_row: HBoxContainer
var _num_label: Label
var _num: SpinBox
var _vehicle_row: HBoxContainer
var _vehicle: OptionButton
var _vehicle_ids := PackedStringArray()
var _mine_row: HBoxContainer
var _marked: CheckBox
var _laid_by: OptionButton
var _place: Button
var _error: Label


## `vehicles`: the catalogue's vehicles, [{id, name}], for wrecks.
func setup(p_sim: RefCounted, p_cmd: Commander, vehicles: Array) -> void:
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
	title.text = "Map works: damage and field works"
	box.add_child(title)
	_list = ItemList.new()
	_list.custom_minimum_size = Vector2(0, 140)
	_list.select_mode = ItemList.SELECT_MULTI
	_list.add_theme_font_size_override("font_size", 12)
	box.add_child(_list)
	var row := HBoxContainer.new()
	for k in 2:
		var b := Button.new()
		b.text = ["Delete selected", "Delete all"][k]
		b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		b.pressed.connect(delete_selected if k == 0 else delete_all)
		row.add_child(b)
	box.add_child(row)
	_kind = _options(box, "Add", KINDS)
	_kind.item_selected.connect(func(_k: int) -> void: _kind_changed())
	_num_row = HBoxContainer.new()
	_num_label = Label.new()
	_num_label.custom_minimum_size = Vector2(140, 0)
	_num_row.add_child(_num_label)
	_num = SpinBox.new()
	_num.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_num_row.add_child(_num)
	box.add_child(_num_row)
	var names := PackedStringArray()
	for v in vehicles:
		_vehicle_ids.append(String(v["id"]))
		names.append(String(v["name"]))
	_vehicle = _options(box, "Vehicle", names)
	_vehicle_row = _vehicle.get_parent()
	_mine_row = HBoxContainer.new()
	_marked = CheckBox.new()
	_marked.text = "Marked (signs round it)"
	_mine_row.add_child(_marked)
	_laid_by = OptionButton.new()
	for n in ["Laid by nobody", "Laid by Blue", "Laid by Red"]:
		_laid_by.add_item(n)
	_laid_by.tooltip_text = "The side that laid a field knows where it is and goes round it"
	_mine_row.add_child(_laid_by)
	box.add_child(_mine_row)
	_place = Button.new()
	_place.text = "Place on the map"
	_place.pressed.connect(arm)
	box.add_child(_place)
	_error = Label.new()
	_error.add_theme_color_override("font_color", Color(1.0, 0.5, 0.4))
	_error.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	box.add_child(_error)
	visible = false
	_kind_changed()
	refresh()


func _options(box: VBoxContainer, label: String, names: Array) -> OptionButton:
	var row := HBoxContainer.new()
	var l := Label.new()
	l.text = label
	l.custom_minimum_size = Vector2(60, 0)
	row.add_child(l)
	var o := OptionButton.new()
	for n in names:
		o.add_item(n)
	o.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(o)
	box.add_child(row)
	return o


func _kind_changed() -> void:
	var k := _kind.selected
	var n: Array = NUMBERS[k]
	_num_row.visible = not n.is_empty()
	if not n.is_empty():
		_num_label.text = n[0]
		_num.min_value = n[2]
		_num.max_value = n[3]
		_num.step = n[4]
		_num.value = n[1]
	_vehicle_row.visible = k == 5
	_mine_row.visible = k == 6 or k == 7
	if cmd != null and cmd.tool_armed():
		cmd.cancel_tools()


## Waits for the work to be drawn on the map (Commander's tools).
func arm() -> void:
	_error.text = ""
	var k := _kind.selected
	if k == 5 and _vehicle_ids.is_empty():
		_error.text = "The catalogue has no vehicles"
		return
	cmd.cancel_tools()
	cmd.stop_placing()
	match TOOLS[k]:
		"point":
			cmd.point_callback = func(at: Vector3, heading: float) -> void: _placed(_point_work(k, at, heading))
		"area":
			cmd.area_callback = func(centre: Vector3, radius: float) -> void: _placed(_area_work(k, centre, radius))
		"line":
			cmd.line_callback = func(points: PackedVector3Array) -> void: _placed(_line_work(k, points))
	cmd.placing_changed.emit("Placing: %s. To place it, %s (Shift keeps placing). Right click or Esc stops." % [
		KINDS[k].to_lower(), HOW[TOOLS[k]] + (", dragging toward where it faces" if k == 5 else "")])


func _placed(work: Dictionary) -> void:
	add_work(work)
	if cmd.tool_shift and visible:
		arm()
	else:
		cmd.placing_changed.emit("")


static func _xz(p: Vector3) -> Array:
	return [snappedf(p.x, 0.1), snappedf(p.z, 0.1)]


func _point_work(k: int, at: Vector3, heading: float) -> Dictionary:
	if k == 5:
		var facing := 0.0 if is_nan(heading) else fposmod(-rad_to_deg(heading), 360.0)
		return {"kind": "wreck", "at": _xz(at), "facing_deg": roundf(facing),
			"unit": _vehicle_ids[clampi(_vehicle.selected, 0, _vehicle_ids.size() - 1)]}
	return {"kind": "crater", "at": _xz(at), "radius_m": _num.value}


func _area_work(k: int, centre: Vector3, radius: float) -> Dictionary:
	var r := snappedf(radius, 0.5)
	match k:
		1:
			return {"kind": "craters", "centre": _xz(centre), "radius_m": r, "count": int(_num.value)}
		4:
			return {"kind": "ruins", "centre": _xz(centre), "radius_m": r, "share": _num.value / 100.0}
	var w := {"kind": "minefield", "centre": _xz(centre), "radius_m": r,
		"mine": "anti_tank" if k == 6 else "anti_personnel", "mines": int(_num.value), "marked": _marked.button_pressed}
	if _laid_by.selected > 0:
		w["laid_by"] = "blue" if _laid_by.selected == 1 else "red"
	return w


func _line_work(k: int, points: PackedVector3Array) -> Dictionary:
	var line := []
	for p in points:
		line.append(_xz(p))
	match k:
		2:
			return {"kind": "trench", "line": line, "depth_m": _num.value}
		8:
			return {"kind": "wire", "line": line}
		9:
			return {"kind": "ditch", "line": line, "depth_m": _num.value}
	return {"kind": "teeth", "line": line}


## The works as the simulation has them (parsed JSON).
func works() -> Array:
	var parsed: Variant = JSON.parse_string(sim.works_json())
	return parsed if parsed is Array else []


func add_work(work: Dictionary) -> bool:
	var list := works()
	list.append(work)
	return apply(list)


func delete_selected() -> void:
	var picked := _list.get_selected_items()
	if picked.is_empty():
		return
	var list := works()
	picked.sort()
	for n in range(picked.size() - 1, -1, -1):
		list.remove_at(picked[n])
	apply(list)


func delete_all() -> void:
	apply([])


## Replaces the works (undoable); returns false, with the problem shown, if the simulation refuses them.
func apply(list: Array) -> bool:
	var before: String = sim.works_json()
	var problem: String = sim.set_works(JSON.stringify(_whole(list)))
	_error.text = problem
	if problem != "":
		return false
	cmd.record_works(before, sim.works_json())
	changed.emit()
	refresh()
	return true


## Godot reads every JSON number as a float and writes 30.0 back; counts must go out as 30.
static func _whole(v: Variant) -> Variant:
	if v is float and is_finite(v) and v == floorf(v) and absf(v) < 1e9:
		return int(v)
	if v is Array:
		var out := []
		for x in v:
			out.append(_whole(x))
		return out
	if v is Dictionary:
		var out := {}
		for key in v:
			out[key] = _whole(v[key])
		return out
	return v


## Lists the works, a line each.
func refresh() -> void:
	_list.clear()
	var fields: Array = sim.minefields()
	var f := 0
	for w in works():
		var text := describe(w)
		if w["kind"] == "minefield" and f < fields.size():
			text += ", %d live" % int(fields[f]["live"])
			f += 1
		_list.add_item(text)


## "Trench, 140 m long, 1.5 m deep" and so on.
func describe(w: Dictionary) -> String:
	match String(w["kind"]):
		"crater":
			return "Crater, %.1f m across" % (2.0 * float(w["radius_m"]))
		"craters":
			return "%d shell holes over %.0f m" % [int(w["count"]), 2.0 * float(w["radius_m"])]
		"trench":
			return "Trench, %.0f m long, %.1f m deep" % [_length(w["line"]), float(w["depth_m"])]
		"teeth":
			return "Dragon's teeth, %.0f m" % _length(w["line"])
		"wire":
			return "Barbed wire, %.0f m" % _length(w["line"])
		"ditch":
			return "Anti-tank ditch, %.0f m long, %.1f m deep" % [_length(w["line"]), float(w.get("depth_m", 3.0))]
		"ruins":
			return "Ruins: %.0f%% of the buildings within %.0f m" % [100.0 * float(w["share"]), float(w["radius_m"])]
		"wreck":
			var k := _vehicle_ids.find(String(w["unit"]))
			return "Wreck: %s, facing %.0f°" % [_vehicle.get_item_text(k) if k >= 0 else w["unit"], float(w["facing_deg"])]
		"minefield":
			var text := "%s minefield, %.0f m across" % ["Anti-tank" if w["mine"] == "anti_tank" else "Anti-personnel",
				2.0 * float(w["radius_m"])]
			if w.get("marked", false):
				text += ", marked"
			if w.has("laid_by"):
				text += ", laid by " + String(w["laid_by"]).capitalize()
			return text
	return String(w["kind"])


static func _length(line: Array) -> float:
	var total := 0.0
	for k in range(1, line.size()):
		total += Vector2(float(line[k][0]), float(line[k][1])).distance_to(Vector2(float(line[k - 1][0]), float(line[k - 1][1])))
	return total
