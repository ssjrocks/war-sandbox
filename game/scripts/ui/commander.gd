# SPDX-License-Identifier: AGPL-3.0-or-later
class_name Commander
extends Node3D
## Mouse and keyboard command of units.
##   Left click: select (Shift adds) · left drag: box select · right click: move, keeping the
##   selection's formation (Shift: add a waypoint after the ones queued) · H: hold · G: advance toward
##   the enemy · M: soldiers get into the nearest carrier · U: carriers let their riders out ·
##   Esc: deselect / stop placing. Selected units show the route they still have to go. Soldiers riding
##   in a carrier can't be selected.
## Placing: after a palette pick, left click puts the unit or formation down (Shift keeps placing),
## right click or Esc stops.

signal selection_changed(count: int)
signal placing_changed(text: String)

const PICK_PX := 16.0
const MAX_SPREAD := 160.0
const MAX_ROUTES := 40  ## routes drawn for at most this many selected units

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
			if mb.pressed:
				if not placing.is_empty():
					_place(mb.position, mb.shift_pressed)
					get_viewport().set_input_as_handled()
					return
				_drag_from = mb.position
				_dragging = true
			elif _dragging:
				_dragging = false
				_box.visible = false
				if _drag_from.distance_to(mb.position) < 6.0:
					_click_select(mb.position, mb.shift_pressed)
				else:
					_box_select(Rect2(_drag_from, mb.position - _drag_from).abs(), mb.shift_pressed)
		elif mb.button_index == MOUSE_BUTTON_RIGHT and mb.pressed:
			if not placing.is_empty():
				stop_placing()
			else:
				_move_to(mb.position, mb.shift_pressed)
	elif e is InputEventMouseMotion and _dragging:
		var r := Rect2(_drag_from, (e as InputEventMouseMotion).position - _drag_from).abs()
		_box.position = r.position
		_box.size = r.size
		_box.visible = r.size.length() > 6.0
	elif e is InputEventKey and e.pressed and not e.echo:
		match (e as InputEventKey).keycode:
			KEY_H:
				sim.order_hold(_alive_selected())
			KEY_G:
				sim.order_advance(_alive_selected())
			KEY_M:
				sim.order_mount(_alive_selected())
			KEY_U:
				sim.order_unload(_alive_selected())
			KEY_ESCAPE:
				if not placing.is_empty():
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


func _place(screen: Vector2, keep: bool) -> void:
	var p := ground_point(screen)
	if p == Vector3.INF:
		return
	var team: int = placing["team"]
	var heading := -PI / 2.0 if team == 0 else PI / 2.0  # blue faces east, red faces west
	var ids := PackedInt32Array()
	if placing["kind"] == "orbat":
		ids = sim.spawn_orbat(placing["id"], team, p, heading)
	else:
		var i: int = sim.spawn_unit(placing["id"], team, p, heading)
		if i >= 0:
			ids.append(i)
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
