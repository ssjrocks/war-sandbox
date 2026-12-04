# SPDX-License-Identifier: AGPL-3.0-or-later
class_name Commander
extends Node3D
## Mouse and keyboard command of units.
##   Left click: select (Shift adds) · left drag: box select · right click: move, keeping the
##   selection's formation (Shift: add a waypoint after the ones queued) · H: hold · G: advance toward
##   the enemy · M: soldiers get into the nearest carrier · U: carriers let their riders out ·
##   Esc: deselect / stop placing. Selected units show the route they still have to go. Soldiers riding
##   in a carrier can't be selected.
## Editing: right-drag draws a route (waypoints every 15 m) · Delete removes the selection ·
##   Ctrl+C / Ctrl+V copies it and pastes at the mouse · [ and ] turn it 15° · Ctrl+Z / Ctrl+Y undo and
##   redo placing, removing, pasting and turning. Placing: drag from the spot to face that way.
## Placing: after a palette pick, left click puts the unit or formation down (Shift keeps placing),
## right click or Esc stops.
## Tools for the trigger and works editors: the next left press-and-drag paints a circle (area_callback),
## draws a line (line_callback) or picks a spot and a facing (point_callback); right click or Esc
## cancels them.

signal selection_changed(count: int)
signal placing_changed(text: String)
signal works_changed  ## the map's works changed through undo or redo

const PICK_PX := 16.0
const MAX_SPREAD := 160.0
const MAX_ROUTES := 40  ## routes drawn for at most this many selected units
const ROUTE_STEP := 15.0  ## metres between waypoints of a drawn route
const TURN_STEP := PI / 12.0  ## [ and ] turn the selection this much
const LINE_STEP := 5.0  ## metres between the points of a line drawn with line_callback

var sim: Object
var camera: Camera3D
var views: UnitViews
var height_at: Callable
var selected: PackedInt32Array = []
var placing := {}  ## {kind: "unit"|"orbat", id: String, team: int, name: String}

var _drag_from := Vector2.ZERO
var _dragging := false
var _box: ColorRect
var _rings: MultiMesh
var _ring_marks: MultiMesh  ## fixed-size rings around the map markers of the selection
var _ghost: MeshInstance3D
var _routes: ImmediateMesh
var _place_from := Vector2.INF  ## where a placing press went down (drag to set the facing)
var _route_from := Vector2.INF  ## where a right press went down
var _route_pts := PackedVector3Array()  ## a route being drawn with the right button
var clipboard: Array = []  ## unit records (sim.unit_records) from Ctrl+C
## Set by the trigger editor: the next left press-and-drag paints a circle (press at the centre,
## drag out the radius) and calls it with (centre: Vector3, radius: float).
var area_callback := Callable()
## Set by the works editor: the next left press-and-drag draws a line along the ground and calls it with
## (points: PackedVector3Array), at least two LINE_STEP apart.
var line_callback := Callable()
## Set by the works editor: the next left click calls it with (at: Vector3, heading: float), the heading
## (radians, as units have it) set by dragging from the spot toward where it faces, NAN without a drag.
var point_callback := Callable()
## Whether Shift was held when the last tool callback was called (to keep using the tool).
var tool_shift := false
var _line_pts := PackedVector3Array()
var _point_from := Vector2.INF
var show_areas := false  ## draw the triggers' areas (while the trigger editor is open)
var _area_from := Vector3.INF
var _area_r := 0.0
var _areas: ImmediateMesh
## Undo history: {kind: "place" | "remove" | "move" | "works", ids, records | before/after}.
var undo_stack: Array[Dictionary] = []
var redo_stack: Array[Dictionary] = []


func setup(p_sim: Object, p_camera: Camera3D, p_views: UnitViews, p_height_at: Callable, overlay: CanvasLayer) -> void:
	sim = p_sim
	camera = p_camera
	views = p_views
	height_at = p_height_at
	_box = ColorRect.new()
	_box.color = Color(1.0, 0.9, 0.3, 0.15)
	_box.visible = false
	_box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	overlay.add_child(_box)
	var torus := TorusMesh.new()
	torus.inner_radius = 0.85
	torus.outer_radius = 1.0
	torus.rings = 24
	torus.ring_segments = 4
	var mat := StandardMaterial3D.new()
	mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	mat.albedo_color = Color(1.0, 0.85, 0.2)
	torus.material = mat
	_rings = MultiMesh.new()
	_rings.transform_format = MultiMesh.TRANSFORM_3D
	_rings.mesh = torus
	var mmi := MultiMeshInstance3D.new()
	mmi.multimesh = _rings
	mmi.custom_aabb = AABB(Vector3(-1e5, -1e4, -1e5), Vector3(2e5, 2e4, 2e5))
	mmi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	add_child(mmi)
	_ring_marks = UnitViews.add_markers(self, UnitViews.marker_texture("ring"), 18.0, 1)
	_areas = ImmediateMesh.new()
	var areas_mi := MeshInstance3D.new()
	areas_mi.mesh = _areas
	var area_mat := StandardMaterial3D.new()
	area_mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	area_mat.vertex_color_use_as_albedo = true
	area_mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	areas_mi.material_override = area_mat
	areas_mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	areas_mi.custom_aabb = AABB(Vector3(-1e5, -1e4, -1e5), Vector3(2e5, 2e4, 2e5))
	add_child(areas_mi)
	_routes = ImmediateMesh.new()
	var routes_mi := MeshInstance3D.new()
	routes_mi.mesh = _routes
	var line_mat := StandardMaterial3D.new()
	line_mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	line_mat.albedo_color = Color(1.0, 0.85, 0.2, 0.85)
	line_mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	routes_mi.material_override = line_mat
	routes_mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	routes_mi.custom_aabb = AABB(Vector3(-1e5, -1e4, -1e5), Vector3(2e5, 2e4, 2e5))
	add_child(routes_mi)
	_ghost = MeshInstance3D.new()
	var cyl := CylinderMesh.new()
	cyl.top_radius = 3.0
	cyl.bottom_radius = 3.0
	cyl.height = 0.4
	var gm := StandardMaterial3D.new()
	gm.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	gm.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	gm.albedo_color = Color(1, 1, 1, 0.45)
	cyl.material = gm
	_ghost.mesh = cyl
	_ghost.visible = false
	add_child(_ghost)


func start_placing(kind: String, id: String, team: int, display_name: String) -> void:
	placing = {"kind": kind, "id": id, "team": team, "name": display_name}
	placing_changed.emit("Placing %s for %s: left click to place (Shift: keep placing), right click to stop." % [
		display_name, "Blue" if team == 0 else "Red"])


func stop_placing() -> void:
	placing = {}
	_ghost.visible = false
	placing_changed.emit("")


## Whether a tool callback (area, line or point) waits for the mouse.
func tool_armed() -> bool:
	return area_callback.is_valid() or line_callback.is_valid() or point_callback.is_valid()


## Drops any tool callback, and the hint that went with it.
func cancel_tools() -> void:
	area_callback = Callable()
	line_callback = Callable()
	point_callback = Callable()
	_area_from = Vector3.INF
	_line_pts = PackedVector3Array()
	_point_from = Vector2.INF
	placing_changed.emit("")


## Where the mouse ray meets the terrain (ray-marched against the simulation's heights).
func ground_point(screen: Vector2) -> Vector3:
	var o := camera.project_ray_origin(screen)
	var d := camera.project_ray_normal(screen)
	var prev := o
	var t := 0.0
	while t < 12000.0:
		t += clampf(t * 0.02, 2.0, 40.0)
		var p := o + d * t
		if p.y < height_at.call(p.x, p.z):
			var lo := prev
			var hi := p
			for k in 12:
				var mid := (lo + hi) * 0.5
				if mid.y < height_at.call(mid.x, mid.z):
					hi = mid
				else:
					lo = mid
			return hi
		prev = p
	return Vector3.INF


func _unhandled_input(e: InputEvent) -> void:
	if e is InputEventMouseButton:
		var mb := e as InputEventMouseButton
		if mb.button_index == MOUSE_BUTTON_LEFT:
			if area_callback.is_valid():
				# Painting an area: press at the centre, drag out the radius.
				if mb.pressed:
					_area_from = ground_point(mb.position)
					_area_r = 0.0
				elif _area_from != Vector3.INF:
					var at := _area_from
					_area_from = Vector3.INF
					if _area_r >= 5.0:
						var cb := area_callback
						area_callback = Callable()  # before the call, so it can set itself again
						tool_shift = mb.shift_pressed
						cb.call(at, _area_r)
				get_viewport().set_input_as_handled()
				return
			if line_callback.is_valid():
				# Drawing a line: press at one end, drag along it, release at the other.
				if mb.pressed:
					var g := ground_point(mb.position)
					_line_pts = PackedVector3Array([g]) if g != Vector3.INF else PackedVector3Array()
				elif not _line_pts.is_empty():
					var g := ground_point(mb.position)
					if g != Vector3.INF and g.distance_to(_line_pts[_line_pts.size() - 1]) >= 1.0:
						_line_pts.append(g)
					var pts := _line_pts
					_line_pts = PackedVector3Array()
					if pts.size() >= 2:
						var cb := line_callback
						line_callback = Callable()
						tool_shift = mb.shift_pressed
						cb.call(pts)
				get_viewport().set_input_as_handled()
				return
			if point_callback.is_valid():
				# A spot, and a facing if dragged.
				if mb.pressed:
					_point_from = mb.position
				elif _point_from != Vector2.INF:
					var a := ground_point(_point_from)
					var heading := NAN
					if _point_from.distance_to(mb.position) > 12.0:
						var b := ground_point(mb.position)
						if a != Vector3.INF and b != Vector3.INF:
							heading = atan2(-(b.x - a.x), -(b.z - a.z))
					_point_from = Vector2.INF
					if a != Vector3.INF:
						var cb := point_callback
						point_callback = Callable()
						tool_shift = mb.shift_pressed
						cb.call(a, heading)
				get_viewport().set_input_as_handled()
				return
			if not placing.is_empty():
				# Press where it goes, drag toward where it faces, release to place.
				if mb.pressed:
					_place_from = mb.position
				elif _place_from != Vector2.INF:
					var heading := NAN
					if _place_from.distance_to(mb.position) > 12.0:
						var a := ground_point(_place_from)
						var b := ground_point(mb.position)
						if a != Vector3.INF and b != Vector3.INF:
							heading = atan2(-(b.x - a.x), -(b.z - a.z))
					_place(_place_from, mb.shift_pressed, heading)
					_place_from = Vector2.INF
				get_viewport().set_input_as_handled()
				return
			if mb.pressed:
				_drag_from = mb.position
				_dragging = true
			elif _dragging:
				_dragging = false
				_box.visible = false
				if _drag_from.distance_to(mb.position) < 6.0:
					_click_select(mb.position, mb.shift_pressed)
				else:
					_box_select(Rect2(_drag_from, mb.position - _drag_from).abs(), mb.shift_pressed)
		elif mb.button_index == MOUSE_BUTTON_RIGHT:
			if mb.pressed and tool_armed():
				cancel_tools()
				get_viewport().set_input_as_handled()
			elif mb.pressed and not placing.is_empty():
				stop_placing()
			elif mb.pressed:
				_route_from = mb.position
				_route_pts = PackedVector3Array()
				var g := ground_point(mb.position)
				if g != Vector3.INF:
					_route_pts.append(g)
			elif _route_from != Vector2.INF:
				if _route_pts.size() >= 3:
					_follow_route(_route_pts, mb.shift_pressed)
				else:
					_move_to(_route_from if _route_pts.size() < 2 else mb.position, mb.shift_pressed)
				_route_from = Vector2.INF
	elif e is InputEventMouseMotion and not _line_pts.is_empty():
		var g := ground_point((e as InputEventMouseMotion).position)
		if g != Vector3.INF and g.distance_to(_line_pts[_line_pts.size() - 1]) >= LINE_STEP:
			_line_pts.append(g)
	elif e is InputEventMouseMotion and _area_from != Vector3.INF:
		var g := ground_point((e as InputEventMouseMotion).position)
		if g != Vector3.INF:
			_area_r = Vector2(g.x - _area_from.x, g.z - _area_from.z).length()
	elif e is InputEventMouseMotion and _route_from != Vector2.INF:
		var g := ground_point((e as InputEventMouseMotion).position)
		if g != Vector3.INF and (_route_pts.is_empty() or g.distance_to(_route_pts[_route_pts.size() - 1]) >= ROUTE_STEP):
			_route_pts.append(g)
	elif e is InputEventMouseMotion and _dragging:
		var r := Rect2(_drag_from, (e as InputEventMouseMotion).position - _drag_from).abs()
		_box.position = r.position
		_box.size = r.size
		_box.visible = r.size.length() > 6.0
	elif e is InputEventKey and e.pressed and not e.echo:
		var k := e as InputEventKey
		if k.ctrl_pressed or k.meta_pressed:
			match k.keycode:
				KEY_Z:
					if k.shift_pressed:
						redo()
					else:
						undo()
				KEY_Y:
					redo()
				KEY_C:
					copy_selection()
				KEY_V:
					paste_at(ground_point(get_viewport().get_mouse_position()))
			return
		match k.keycode:
			KEY_DELETE, KEY_BACKSPACE:
				remove_selection()
			KEY_BRACKETLEFT:
				turn_selection(-TURN_STEP)
			KEY_BRACKETRIGHT:
				turn_selection(TURN_STEP)
			KEY_H:
				sim.order_hold(_alive_selected())
			KEY_G:
				sim.order_advance(_alive_selected())
			KEY_M:
				sim.order_mount(_alive_selected())
			KEY_U:
				sim.order_unload(_alive_selected())
			KEY_ESCAPE:
				if tool_armed():
					cancel_tools()
				elif not placing.is_empty():
					stop_placing()
				else:
					_set_selection(PackedInt32Array())


## 1 for units that can be selected: in action and not riding inside a carrier.
func _present() -> PackedByteArray:
	var alive: PackedByteArray = sim.unit_alive()
	var aboard: PackedByteArray = sim.unit_aboard()
	for i in alive.size():
		if i < aboard.size() and aboard[i] == 1:
			alive[i] = 0
	return alive


func _alive_selected() -> PackedInt32Array:
	var alive := _present()
	var out := PackedInt32Array()
	for i in selected:
		if i < alive.size() and alive[i] == 1:
			out.append(i)
	return out


func _set_selection(ids: PackedInt32Array) -> void:
	selected = ids
	selection_changed.emit(selected.size())


func _click_select(screen: Vector2, additive: bool) -> void:
	var pos: PackedVector3Array = sim.unit_positions()
	var alive := _present()
	var best := -1
	var best_d := PICK_PX
	for i in pos.size():
		if alive[i] == 0 or camera.is_position_behind(pos[i]):
			continue
		var d := camera.unproject_position(pos[i] + Vector3(0, 1.0, 0)).distance_to(screen)
		if d < best_d:
			best_d = d
			best = i
	var ids := selected.duplicate() if additive else PackedInt32Array()
	if best >= 0 and not best in ids:
		ids.append(best)
	_set_selection(ids)


func _box_select(rect: Rect2, additive: bool) -> void:
	var pos: PackedVector3Array = sim.unit_positions()
	var alive := _present()
	var ids := selected.duplicate() if additive else PackedInt32Array()
	for i in pos.size():
		if alive[i] == 1 and not camera.is_position_behind(pos[i]) \
				and rect.has_point(camera.unproject_position(pos[i])) and not i in ids:
			ids.append(i)
	_set_selection(ids)


## Moves the selection to the clicked point, keeping each unit's place in the group; with `queue`,
## adds the point to the end of each unit's route instead.
func _move_to(screen: Vector2, queue := false) -> void:
	var ids := _alive_selected()
	if ids.is_empty():
		return
	var target := ground_point(screen)
	if target == Vector3.INF:
		return
	var pos: PackedVector3Array = sim.unit_positions()
	var centre := Vector3.ZERO
	for i in ids:
		centre += pos[i]
	centre /= ids.size()
	var targets := PackedVector3Array()
	for i in ids:
		var off := pos[i] - centre
		off.y = 0.0
		targets.append(target + off.limit_length(MAX_SPREAD))
	if queue:
		sim.queue_move(ids, targets)
	else:
		sim.order_move(ids, targets)


func _place(screen: Vector2, keep: bool, heading := NAN) -> void:
	var p := ground_point(screen)
	if p == Vector3.INF:
		return
	var team: int = placing["team"]
	if is_nan(heading):
		heading = -PI / 2.0 if team == 0 else PI / 2.0  # blue faces east, red faces west
	var ids := PackedInt32Array()
	if placing["kind"] == "orbat":
		ids = sim.spawn_orbat(placing["id"], team, p, heading)
	else:
		var i: int = sim.spawn_unit(placing["id"], team, p, heading)
		if i >= 0:
			ids.append(i)
	_record({"kind": "place", "ids": ids, "records": sim.unit_records(ids)})
	if not keep:
		stop_placing()
		_set_selection(ids)


## Redraws selection rings and the placement ghost.
func update_view(alpha: float) -> void:
	var ids := _alive_selected()
	_rings.instance_count = ids.size()
	_ring_marks.instance_count = ids.size()
	if not ids.is_empty():
		var pos: PackedVector3Array = sim.unit_positions_lerp(alpha)
		var types: PackedInt32Array = sim.unit_types()
		var prone: PackedByteArray = sim.unit_prone()
		for k in ids.size():
			var i := ids[k]
			var size: Vector3 = views.type_infos[types[i]]["size"]
			var r := maxf(0.7, maxf(size.x, size.z) * 0.6)
			_rings.set_instance_transform(k, Transform3D(Basis.from_scale(Vector3(r, 0.4, r)), pos[i] + Vector3(0, 0.15, 0)))
			# Same height as the unit's map marker (UnitViews.sync).
			var above := size.y + 2.0 if views.is_vehicle_type(types[i]) else (0.5 if prone[i] else size.y) + 1.0
			_ring_marks.set_instance_transform(k, Transform3D(Basis(), pos[i] + Vector3(0, above, 0)))
			_ring_marks.set_instance_color(k, Color(1.0, 0.85, 0.2))
	_draw_routes(ids)
	_draw_areas()
	_ghost.visible = not placing.is_empty()
	if _ghost.visible:
		var p := ground_point(get_viewport().get_mouse_position())
		_ghost.visible = p != Vector3.INF
		if _ghost.visible:
			_ghost.position = p + Vector3(0, 0.2, 0)


## Lines along the routes the selected units still have to go (one line for units sharing a route,
## like a group moving in formation), following the ground.
func _draw_routes(ids: PackedInt32Array) -> void:
	_routes.clear_surfaces()
	if ids.is_empty():
		return
	var pos: PackedVector3Array = sim.unit_positions()
	var seen := {}
	var begun := false
	for k in mini(ids.size(), MAX_ROUTES):
		var route: PackedVector3Array = sim.unit_route(ids[k])
		if route.is_empty():
			continue
		var key := "%s/%d" % [route[route.size() - 1], route.size()]
		if seen.has(key):
			continue
		seen[key] = true
		if not begun:
			_routes.surface_begin(Mesh.PRIMITIVE_LINES)
			begun = true
		var prev := pos[ids[k]]
		for p in route:
			_ground_line(prev, p)
			prev = p
	if begun:
		_routes.surface_end()


func _ground_line(a: Vector3, b: Vector3) -> void:
	var n := maxi(1, ceili(a.distance_to(b) / 15.0))
	var prev := Vector3(a.x, float(height_at.call(a.x, a.z)) + 0.6, a.z)
	for s in range(1, n + 1):
		var q := a.lerp(b, float(s) / n)
		q.y = float(height_at.call(q.x, q.z)) + 0.6
		_routes.surface_add_vertex(prev)
		_routes.surface_add_vertex(q)
		prev = q


## Every unit of the selection follows the drawn route, keeping its place in the group.
func _follow_route(pts: PackedVector3Array, queue: bool) -> void:
	var ids := _alive_selected()
	if ids.is_empty():
		return
	var pos: PackedVector3Array = sim.unit_positions()
	var centre := Vector3.ZERO
	for i in ids:
		centre += pos[i]
	centre /= ids.size()
	for k in pts.size():
		var targets := PackedVector3Array()
		for i in ids:
			var off := pos[i] - centre
			off.y = 0.0
			targets.append(pts[k] + off.limit_length(MAX_SPREAD))
		if k == 0 and not queue:
			sim.order_move(ids, targets)
		else:
			sim.queue_move(ids, targets)


func _record(entry: Dictionary) -> void:
	if (entry.get("ids", PackedInt32Array()) as PackedInt32Array).is_empty() and not entry["kind"] in ["remove", "works"]:
		return
	undo_stack.append(entry)
	redo_stack.clear()


## Takes the selection out of the battle (undoable).
func remove_selection() -> void:
	var ids := _alive_selected()
	if ids.is_empty():
		return
	var records: Array = sim.unit_records(ids)
	sim.remove_units(ids)
	_record({"kind": "remove", "ids": ids, "records": records})
	_set_selection(PackedInt32Array())


func copy_selection() -> void:
	var ids := _alive_selected()
	if not ids.is_empty():
		clipboard = sim.unit_records(ids)


## Pastes the clipboard centred on `at` (new groups); selects the copies (undoable).
func paste_at(at: Vector3) -> void:
	if clipboard.is_empty() or at == Vector3.INF:
		return
	var centre := Vector3.ZERO
	for r in clipboard:
		centre += (r as Dictionary)["pos"]
	centre /= clipboard.size()
	var ids: PackedInt32Array = sim.place_records(clipboard, at - centre, false)
	_record({"kind": "place", "ids": ids, "records": sim.unit_records(ids)})
	_set_selection(ids)


## Turns the selection about its centre (undoable).
func turn_selection(angle: float) -> void:
	var ids := _alive_selected()
	if ids.is_empty():
		return
	var before := _poses(ids)
	sim.rotate_units(ids, angle)
	_record({"kind": "move", "ids": ids, "before": before, "after": _poses(ids)})


func _poses(ids: PackedInt32Array) -> Dictionary:
	var pos: PackedVector3Array = sim.unit_positions()
	var heads: PackedFloat32Array = sim.unit_headings()
	var p := PackedVector3Array()
	var h := PackedFloat32Array()
	for i in ids:
		p.append(pos[i])
		h.append(heads[i])
	return {"pos": p, "head": h}


## Records a change to the map's works (their JSON before and after) for undo.
func record_works(before: String, after: String) -> void:
	if before != after:
		_record({"kind": "works", "before": before, "after": after})


func undo() -> void:
	if undo_stack.is_empty():
		return
	var e: Dictionary = undo_stack.pop_back()
	if e["kind"] == "works":
		sim.set_works(e["before"])
		redo_stack.append(e)
		works_changed.emit()
		return
	match e["kind"]:
		"place":
			sim.remove_units(e["ids"])
		"remove":
			e["ids"] = sim.place_records(e["records"], Vector3.ZERO, true)
		"move":
			sim.teleport_units(e["ids"], e["before"]["pos"], e["before"]["head"])
	redo_stack.append(e)
	_set_selection(PackedInt32Array() if e["kind"] == "place" else e["ids"])


func redo() -> void:
	if redo_stack.is_empty():
		return
	var e: Dictionary = redo_stack.pop_back()
	if e["kind"] == "works":
		sim.set_works(e["after"])
		undo_stack.append(e)
		works_changed.emit()
		return
	match e["kind"]:
		"place":
			e["ids"] = sim.place_records(e["records"], Vector3.ZERO, false)
		"remove":
			sim.remove_units(e["ids"])
		"move":
			sim.teleport_units(e["ids"], e["after"]["pos"], e["after"]["head"])
	undo_stack.append(e)
	_set_selection(PackedInt32Array() if e["kind"] == "remove" else e["ids"])


## The triggers' areas (in their side's colour, faded once fired) and the one being painted.
func _draw_areas() -> void:
	_areas.clear_surfaces()
	var circles: Array = []
	if show_areas:
		for a in sim.trigger_areas():
			var colour := Color(0.35, 0.55, 1.0) if int(a["team"]) == 0 else Color(1.0, 0.35, 0.3)
			colour.a = 0.35 if a["fired"] else 0.9
			circles.append([a["centre"], float(a["radius"]), colour])
	if _area_from != Vector3.INF and _area_r > 0.0:
		circles.append([_area_from, _area_r, Color(1.0, 0.9, 0.3, 0.9)])
	if circles.is_empty() and _line_pts.size() < 2:
		return
	_areas.surface_begin(Mesh.PRIMITIVE_LINES)
	for k in range(1, _line_pts.size()):  # a line being drawn
		for q in [_line_pts[k - 1], _line_pts[k]]:
			_areas.surface_set_color(Color(1.0, 0.9, 0.3, 0.9))
			_areas.surface_add_vertex(Vector3(q.x, float(height_at.call(q.x, q.z)) + 0.8, q.z))
	for c in circles:
		var centre: Vector3 = c[0]
		var r: float = c[1]
		var n := clampi(int(r / 4.0), 24, 96)
		var prev := Vector3.INF
		for k in n + 1:
			var a := TAU * k / n
			var x := centre.x + cos(a) * r
			var z := centre.z + sin(a) * r
			var p := Vector3(x, float(height_at.call(x, z)) + 0.8, z)
			if prev != Vector3.INF:
				_areas.surface_set_color(c[2])
				_areas.surface_add_vertex(prev)
				_areas.surface_set_color(c[2])
				_areas.surface_add_vertex(p)
			prev = p
	_areas.surface_end()
