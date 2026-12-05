# SPDX-License-Identifier: AGPL-3.0-or-later
class_name WorksView
extends Node3D
## Draws the map's works (WarSim.works_json(), a scenario's "works"):
## - craters and trenches in the ground itself: Terrain3D's heights follow the simulation's, and its colour
##   map turns brown where the earth is dug out or heaped up (both undone when the work goes);
## - craters, trenches and anti-tank ditches in the ground itself (above);
## - dragon's teeth as rows of concrete pyramids, barbed wire as coils on pickets, wrecks as burnt-out hulks;
## - ruined buildings, through MapDressing.set_ruins; trees dug out by trenches and ditches, through
##   set_cleared;
## - minefields: warning signs round the marked ones; while the works editor is open (show_mines) a ring
##   round every field and its live mines; otherwise a ring round the fields the viewing side knows of
##   (both sides' in the all-seeing view).
## refresh() after the works change; mines_changed() after mines go off.

const DUG := Color(0.74, 0.42, 0.33)  ## colour-map tint where the ground is 1 m or more lower
const HEAPED := Color(0.95, 0.7, 0.58)  ## where it's 0.3 m or more higher
const TOOTH_STEP := 1.7  ## metres between teeth along a row
const TOOTH_ROWS := [-0.85, 0.85]  ## two staggered rows, this far either side of the line
const SIGN_STEP := 15.0  ## metres between warning signs round a marked field
const TRENCH_TREES_M := 2.0  ## trees this close to a trench's line go (its 1.5 m cut, and a trunk's width)
const DITCH_TREES_M := 3.0  ## and to an anti-tank ditch's (its 2.5 m cut)
const WIRE_STEP := 3.0  ## metres of coiled wire between pickets
const AT_COLOUR := Color(1.0, 0.3, 0.2)
const AP_COLOUR := Color(1.0, 0.65, 0.15)

var sim: RefCounted
var terrain: Terrain3D
var dressing: MapDressing
var views: UnitViews
var show_mines := false:  ## the works editor's view: every field, mines and all
	set(v):
		show_mines = v
		mines_changed()
var ground_samples := 0  ## Terrain3D samples changed by the works (for tests)
var ruin_count := 0
var trees_cleared := 0  ## trees taken out where trenches are dug through woods
var tooth_count := 0
var wire_sections := 0  ## stretches of wire between pickets
var wreck_count := 0
var sign_count := 0
var _drawn: Array = []  ## the works drawn, as parsed JSON (to tell which came and went)
var _old_height := {}  ## Vector2i (Terrain3D pixel) -> its height before the works
var _old_colour := {}  ## Vector2i -> its colour-map value before the works
var _teeth: MultiMesh
var _wire: MultiMesh
var _signs: MultiMesh
var _mines: MultiMesh
var _rings: ImmediateMesh
var _wrecks: Node3D
var _fog_drawn := -2


func setup(p_sim: RefCounted, p_terrain: Terrain3D, p_dressing: MapDressing, p_views: UnitViews) -> void:
	sim = p_sim
	terrain = p_terrain
	dressing = p_dressing
	views = p_views
	var concrete := StandardMaterial3D.new()
	concrete.albedo_color = Color(0.62, 0.61, 0.58)
	concrete.roughness = 0.95
	var tooth := CylinderMesh.new()  # four sides: a pyramid with its top cut off
	tooth.radial_segments = 4
	tooth.rings = 1
	tooth.top_radius = 0.25
	tooth.bottom_radius = 0.9
	tooth.height = 1.3
	tooth.material = concrete
	_teeth = _multimesh(tooth, false)
	_wire = _multimesh(_wire_mesh(), false)
	_signs = _multimesh(_sign_mesh(), false)
	var disc := CylinderMesh.new()
	disc.radial_segments = 8
	disc.rings = 1
	disc.top_radius = 1.0
	disc.bottom_radius = 1.0
	disc.height = 0.12
	var dm := StandardMaterial3D.new()
	dm.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	dm.vertex_color_use_as_albedo = true
	disc.material = dm
	_mines = _multimesh(disc, true)
	_rings = ImmediateMesh.new()
	var rings_mi := MeshInstance3D.new()
	rings_mi.mesh = _rings
	var rm := StandardMaterial3D.new()
	rm.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	rm.vertex_color_use_as_albedo = true
	rm.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	rings_mi.material_override = rm
	rings_mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	rings_mi.custom_aabb = AABB(Vector3(-1e5, -1e4, -1e5), Vector3(2e5, 2e4, 2e5))
	add_child(rings_mi)
	_wrecks = Node3D.new()
	add_child(_wrecks)
	var t0 := Time.get_ticks_usec()
	refresh()
	if not _drawn.is_empty():
		print("MAP WORKS %d works: %d ground samples, %d teeth, %d wire stretches, %d wrecks, %d ruins, %d signs, %d trees cleared, %.0f ms" % [
			_drawn.size(), ground_samples, tooth_count, wire_sections, wreck_count, ruin_count, sign_count, trees_cleared,
			(Time.get_ticks_usec() - t0) / 1000.0])


func _multimesh(mesh: Mesh, colours: bool) -> MultiMesh:
	var mm := MultiMesh.new()
	mm.transform_format = MultiMesh.TRANSFORM_3D
	mm.use_colors = colours
	mm.mesh = mesh
	var mmi := MultiMeshInstance3D.new()
	mmi.multimesh = mm
	mmi.custom_aabb = AABB(Vector3(-1e5, -1e4, -1e5), Vector3(2e5, 2e4, 2e5))
	add_child(mmi)
	return mm


## A warning sign on a post: a red triangle, point down, 1.2 m up.
func _sign_mesh() -> ArrayMesh:
	var st := SurfaceTool.new()
	st.begin(Mesh.PRIMITIVE_TRIANGLES)
	var post := Color(0.4, 0.3, 0.2)
	var w := 0.04
	for k in 4:
		var a := TAU * k / 4.0 + PI / 4.0
		var b := TAU * (k + 1) / 4.0 + PI / 4.0
		var p0 := Vector3(cos(a) * w, 0.0, sin(a) * w)
		var p1 := Vector3(cos(b) * w, 0.0, sin(b) * w)
		for v in [p0, p0 + Vector3(0, 1.25, 0), p1, p1, p0 + Vector3(0, 1.25, 0), p1 + Vector3(0, 1.25, 0)]:
			st.set_color(post)
			st.add_vertex(v)
	for v in [Vector3(-0.3, 1.5, 0.05), Vector3(0.3, 1.5, 0.05), Vector3(0.0, 0.98, 0.05)]:
		st.set_color(Color(0.8, 0.08, 0.06))
		st.add_vertex(v)
	st.generate_normals()
	var mesh := st.commit()
	var mat := StandardMaterial3D.new()
	mat.vertex_color_use_as_albedo = true
	mat.vertex_color_is_srgb = true
	mat.cull_mode = BaseMaterial3D.CULL_DISABLED
	mesh.surface_set_material(0, mat)
	return mesh


## Draws the works as the simulation now has them.
func refresh() -> void:
	var parsed: Variant = JSON.parse_string(sim.works_json())
	var works: Array = parsed if parsed is Array else []
	var boxes: Array[Rect2] = []
	for w in works:
		if not _drawn.has(w):
			boxes.append_array(_ground_boxes(w))
	for w in _drawn:
		if not works.has(w):
			boxes.append_array(_ground_boxes(w))
	_drawn = works
	_redraw_ground(boxes)
	_draw_teeth(works)
	_draw_wire(works)
	_draw_wrecks(works)
	if dressing != null:
		ruin_count = dressing.set_ruins(sim.ruins())
		var lines: Array[PackedVector2Array] = []
		var halves := PackedFloat32Array()
		for x in works:
			if x["kind"] in ["trench", "ditch"]:
				var line := PackedVector2Array()
				for q in x["line"]:
					line.append(_v(q))
				if line.size() >= 2:
					lines.append(line)
					halves.append(TRENCH_TREES_M if x["kind"] == "trench" else DITCH_TREES_M)
		trees_cleared = dressing.set_cleared(lines, halves)
	mines_changed()


## Redraws the minefields (after mines go off, or the view changes).
func mines_changed() -> void:
	if sim == null:
		return
	var fog := views.fog_team if views != null else -1
	_fog_drawn = fog
	var fields: Array = sim.minefields()
	_rings.clear_surfaces()
	var signs: Array[Transform3D] = []
	var mines: Array = []  # [Vector3, radius, Color]
	var begun := false
	for f in fields:
		var c: Vector2 = f["centre"]
		var r: float = f["radius"]
		var colour := AT_COLOUR if f["anti_tank"] else AP_COLOUR
		if f["marked"]:
			var n := maxi(4, ceili(TAU * (r + 3.0) / SIGN_STEP))
			for k in n:
				var a := TAU * k / n
				var x := c.x + cos(a) * (r + 3.0)
				var z := c.y + sin(a) * (r + 3.0)
				# Facing out of the field.
				signs.append(Transform3D(Basis(Vector3.UP, PI / 2.0 - a), Vector3(x, sim.height_at(x, z) - 0.1, z)))
		var known: bool = f["known_blue"] if fog == 0 else (f["known_red"] if fog == 1 else true)
		if not (show_mines or known):
			continue
		if not begun:
			_rings.surface_begin(Mesh.PRIMITIVE_LINES)
			begun = true
		var seg := clampi(int(r / 3.0), 24, 120)
		colour.a = 0.95 if show_mines else 0.6
		for k in seg:
			for q in [k, k + 1]:
				var a := TAU * float(q) / seg
				var x := c.x + cos(a) * r
				var z := c.y + sin(a) * r
				_rings.surface_set_color(colour)
				_rings.surface_add_vertex(Vector3(x, sim.height_at(x, z) + 0.6, z))
		if show_mines:
			for m in (f["mines"] as PackedVector2Array):
				mines.append([Vector3(m.x, sim.height_at(m.x, m.y) + 0.03, m.y), 0.3 if f["anti_tank"] else 0.12, colour])
	if begun:
		_rings.surface_end()
	_signs.instance_count = signs.size()
	for k in signs.size():
		_signs.set_instance_transform(k, signs[k])
	sign_count = signs.size()
	_mines.instance_count = mines.size()
	for k in mines.size():
		var s: float = mines[k][1]
		_mines.set_instance_transform(k, Transform3D(Basis.from_scale(Vector3(s, 1.0, s)), mines[k][0]))
		_mines.set_instance_color(k, mines[k][2])


## Redraws the fields when mines went off (event code 5; returns true) or the fog-of-war view changed.
func handle_events(events: PackedFloat32Array) -> bool:
	var i := 0
	while i + 8 < events.size():
		if int(events[i]) == 5:
			mines_changed()
			return true
		i += 9
	if views != null and views.fog_team != _fog_drawn:
		mines_changed()
	return false


## The boxes (map x, z) whose ground a work changes.
func _ground_boxes(w: Dictionary) -> Array[Rect2]:
	var out: Array[Rect2] = []
	var cell: float = 2.0 if terrain == null else terrain.vertex_spacing
	match String(w.get("kind", "")):
		"crater":
			var r := clampf(float(w.get("radius_m", 2.5)), 0.5, 30.0) * 1.8 + cell
			out.append(_box(_v(w["at"]), r))
		"craters":
			var r := float(w["radius_m"]) + clampf(float(w.get("size_m", 2.5)), 0.5, 30.0) * 1.8 + cell
			out.append(_box(_v(w["centre"]), r))
		"trench", "ditch":
			var half := 1.5 if w["kind"] == "trench" else 2.5
			var pad := maxf(half, cell * 0.75) + 2.0 + cell
			var line: Array = w["line"]
			for k in range(1, line.size()):
				var a := _v(line[k - 1])
				var b := _v(line[k])
				out.append(Rect2(a, Vector2.ZERO).expand(b).grow(pad))
	return out


static func _v(p: Array) -> Vector2:
	return Vector2(float(p[0]), float(p[1]))


static func _box(c: Vector2, r: float) -> Rect2:
	return Rect2(c - Vector2(r, r), Vector2(2.0 * r, 2.0 * r))


## Copies the simulation's heights over `boxes` into Terrain3D, tinting dug and heaped ground, and puts
## back the old height and colour where the ground is as it was.
func _redraw_ground(boxes: Array[Rect2]) -> void:
	if boxes.is_empty() or terrain == null or terrain.data == null:
		return
	var data := terrain.data
	var changed := 0
	for b in boxes:
		var hs: Dictionary = sim.heights_in(b.position, b.end)
		if hs.is_empty():
			continue
		var x0: float = hs["x0"]
		var z0: float = hs["z0"]
		var cell: float = hs["cell"]
		var w: int = hs["w"]
		var h: PackedFloat32Array = hs["heights"]
		for iz in int(hs["d"]):
			for ix in w:
				var p := Vector3(x0 + ix * cell, 0.0, z0 + iz * cell)
				var key := Vector2i(roundi(p.x / cell), roundi(p.z / cell))
				var now := h[iz * w + ix]
				if not _old_height.has(key):
					var was := data.get_pixel(Terrain3DRegion.TYPE_HEIGHT, p).r
					if is_nan(was) or absf(now - was) < 0.01:
						continue
					_old_height[key] = was
					_old_colour[key] = data.get_color(p)
				var old_h: float = _old_height[key]
				var dh := now - old_h
				if absf(dh) < 0.01:
					data.set_height(p, old_h)
					data.set_color(p, _old_colour[key])
					_old_height.erase(key)
					_old_colour.erase(key)
				else:
					data.set_height(p, now)
					data.set_color(p, _tint(_old_colour[key], dh))
				changed += 1
	if changed > 0:
		data.update_maps(Terrain3DRegion.TYPE_HEIGHT, true, false)
		data.update_maps(Terrain3DRegion.TYPE_COLOR, true, false)
	ground_samples = _old_height.size()


## Freshly turned earth: browner the deeper it's dug or the higher it's heaped.
static func _tint(c: Color, dh: float) -> Color:
	var t := Color.WHITE.lerp(DUG, sqrt(clampf(-dh, 0.0, 1.0))) if dh < 0.0 \
		else Color.WHITE.lerp(HEAPED, sqrt(clampf(dh / 0.3, 0.0, 1.0)))
	return Color(c.r * t.r, c.g * t.g, c.b * t.b, c.a)


func _draw_teeth(works: Array) -> void:
	var at: Array[Transform3D] = []
	for w in works:
		if w.get("kind", "") != "teeth":
			continue
		var line: Array = w["line"]
		var along := 0.0
		for k in range(1, line.size()):
			var a := _v(line[k - 1])
			var b := _v(line[k])
			var length := a.distance_to(b)
			if length < 0.01:
				continue
			var d := (b - a) / length
			var side := Vector2(-d.y, d.x)
			var yaw := atan2(-d.x, -d.y) + PI / 4.0  # square to the line
			var s := fposmod(-along, TOOTH_STEP)  # the row runs on round corners
			while s < length:
				for row in TOOTH_ROWS.size():
					var off: float = TOOTH_ROWS[row]
					var q := a + d * (s + row * TOOTH_STEP * 0.5) + side * off
					if (s + row * TOOTH_STEP * 0.5) > length:
						continue
					at.append(Transform3D(Basis(Vector3.UP, yaw), Vector3(q.x, sim.height_at(q.x, q.y) + 0.55, q.y)))
				s += TOOTH_STEP
			along += length
	_teeth.instance_count = at.size()
	for k in at.size():
		_teeth.set_instance_transform(k, at[k])
	tooth_count = at.size()


## Coils of barbed wire on pickets, WIRE_STEP apart along each line (the last stretch cut short).
func _draw_wire(works: Array) -> void:
	var at: Array[Transform3D] = []
	for w in works:
		if w.get("kind", "") != "wire":
			continue
		var line: Array = w["line"]
		for k in range(1, line.size()):
			var a := _v(line[k - 1])
			var b := _v(line[k])
			var length := a.distance_to(b)
			if length < 0.01:
				continue
			var d := (b - a) / length
			var basis := Basis(Vector3.UP, atan2(-d.y, d.x))  # the mesh's +x along the line
			var s := 0.0
			while s < length:
				var part := minf(WIRE_STEP, length - s)
				var q := a + d * s
				var m := a + d * (s + part * 0.5)
				at.append(Transform3D(basis.scaled_local(Vector3(part / WIRE_STEP, 1.0, 1.0)),
					Vector3(q.x, sim.height_at(m.x, m.y) - 0.05, q.y)))
				s += WIRE_STEP
	_wire.instance_count = at.size()
	for k in at.size():
		_wire.set_instance_transform(k, at[k])
	wire_sections = at.size()


## One stretch of concertina wire along +x, WIRE_STEP long: a coil 0.9 m high (a thin three-sided
## tube along a helix) and a picket at its start.
static func _wire_mesh() -> ArrayMesh:
	var st := SurfaceTool.new()
	st.begin(Mesh.PRIMITIVE_TRIANGLES)
	var r := 0.45
	var per_turn := 10
	var n := 8 * per_turn  # eight loops a stretch
	var thick := 0.03  # thicker than real wire, so a coil still shows from 50 m
	var prev := PackedVector3Array()
	for k in n + 1:
		var a := TAU * k / per_turn
		var c := Vector3(WIRE_STEP * k / n, r + r * sin(a), r * cos(a))
		var ring := PackedVector3Array()
		for j in 3:
			var b := TAU * j / 3.0
			ring.append(c + Vector3(0.0, cos(b) * thick, sin(b) * thick))
		if not prev.is_empty():
			for j in 3:
				var j2 := (j + 1) % 3
				for v in [prev[j], ring[j], ring[j2], prev[j], ring[j2], prev[j2]]:
					st.add_vertex(v)
		prev = ring
	var pw := 0.025  # the picket: a thin square post, 1.1 m above the ground
	for k in 4:
		var p0 := Vector3(cos(TAU * k / 4.0 + PI / 4.0) * pw, 0.0, sin(TAU * k / 4.0 + PI / 4.0) * pw)
		var p1 := Vector3(cos(TAU * (k + 1) / 4.0 + PI / 4.0) * pw, 0.0, sin(TAU * (k + 1) / 4.0 + PI / 4.0) * pw)
		var up := Vector3(0.0, 1.15, 0.0)
		for v in [p0, p0 + up, p1, p1, p0 + up, p1 + up]:
			st.add_vertex(v)
	st.generate_normals()
	var mesh := st.commit()
	var mat := StandardMaterial3D.new()
	mat.albedo_color = Color(0.28, 0.27, 0.25)
	mat.metallic = 0.5
	mat.roughness = 0.6
	mat.cull_mode = BaseMaterial3D.CULL_DISABLED
	mesh.surface_set_material(0, mat)
	return mesh


func _draw_wrecks(works: Array) -> void:
	for c in _wrecks.get_children():
		c.queue_free()
	wreck_count = 0
	if views == null:
		return
	for w in works:
		if w.get("kind", "") != "wreck":
			continue
		var node := views.wreck_model(String(w["unit"]))
		var p := _v(w["at"])
		var pos := Vector3(p.x, sim.height_at(p.x, p.y), p.y)
		node.transform = Transform3D(views.ground_basis(pos, -deg_to_rad(float(w.get("facing_deg", 0.0)))), pos)
		_wrecks.add_child(node)
		wreck_count += 1
