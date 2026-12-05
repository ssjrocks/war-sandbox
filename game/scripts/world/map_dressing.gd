# SPDX-License-Identifier: AGPL-3.0-or-later
class_name MapDressing
extends Node3D
## What stands on a mapforge map, from its OpenStreetMap features (features.json) and tree list (trees.f32,
## made by mapforge's ground.py from land cover and canopy height):
## - buildings from their footprints, raised to their heights from the lowest ground under them (as ruins
##   where a scenario's works have ruined them: set_ruins);
## - trees, cone conifers and round broadleaves;
## - roads and tracks as strips on the ground (bridges as decks on piers between their ends);
## - lakes and ponds at the level ground.py worked out for them, rivers as strips;
## - walls, fences and hedges; power lines on pylons, their wires sagging between.
## Grouped in 512 m tiles (one mesh per kind and tile, a MultiMesh per tree kind), so far tiles drop out by
## visibility range. Stand-in looks throughout.

const TILE := 512.0
const TREE_RANGE := 1800.0  ## trees fade out beyond this (metres from the camera)
const BUILDING_RANGE := 4000.0
const ROAD_RANGE := 2500.0  ## beyond, the colour map's road tint is enough
const WATER_RANGE := 8000.0
const BARRIER_RANGE := 1200.0
const POWER_RANGE := 4000.0
## OSM highway kinds drawn as roads (footpaths are left to the colour map), and surfaces of dirt roads.
const ROAD_KINDS := ["motorway", "trunk", "primary", "secondary", "tertiary", "unclassified", "residential",
	"living_street", "service", "motorway_link", "trunk_link", "primary_link", "secondary_link",
	"tertiary_link", "road", "track"]
const UNPAVED := ["unpaved", "dirt", "ground", "gravel", "fine_gravel", "compacted", "sand", "grass", "earth", "mud"]
const ASPHALT := Color(0.33, 0.33, 0.35)
const DIRT := Color(0.56, 0.47, 0.36)
const CONCRETE := Color(0.62, 0.61, 0.58)
const WATER := Color(0.12, 0.2, 0.24)
const BARRIERS := {"wall": [Color(0.6, 0.57, 0.52), 0.35, 1.8], "fence": [Color(0.42, 0.36, 0.3), 0.0, 1.2],
	"hedge": [Color(0.2, 0.33, 0.16), 0.9, 1.6]}  ## colour, thickness (0: a single sheet), height if OSM has none
const PYLON_HEIGHT := 24.0
const WIRES := [Vector3(-5.5, 18.0, 0.0), Vector3(5.5, 18.0, 0.0), Vector3(0.0, 23.5, 0.0)]  ## on a pylon, x across the line
const WALLS := [Color(0.86, 0.82, 0.74), Color(0.92, 0.9, 0.86), Color(0.85, 0.78, 0.62),
	Color(0.7, 0.45, 0.35), Color(0.75, 0.75, 0.72)]
const RUBBLE := Color(0.45, 0.42, 0.38)
const ROOFS := [Color(0.55, 0.22, 0.16), Color(0.42, 0.18, 0.14), Color(0.35, 0.35, 0.37),
	Color(0.3, 0.26, 0.22)]

var meta: Dictionary
var heights: PackedFloat32Array
var building_count := 0
var tree_count := 0
var road_count := 0
var bridge_count := 0
var water_count := 0
var barrier_count := 0
var pylon_count := 0
var _houses := {}  ## tile (Vector2i) -> its buildings: {poly, centre, base, top, wall, roof, id}
var _house_meshes := {}  ## tile -> MeshInstance3D
var _house_mat: StandardMaterial3D
var _ruined := {}  ## building id -> its tile, for the buildings drawn as ruins
var _tree_data: PackedFloat32Array  ## trees.f32: x, z, height per tree
var _tree_tiles := {}  ## tile -> [[MultiMesh, tree indices] per kind] (conifers, broadleaves)
var _cleared := {}  ## tree index -> its tile, for the trees taken out (dug through by a trench)


func build(dir: String, p_meta: Dictionary, p_heights: PackedFloat32Array) -> void:
	meta = p_meta
	heights = p_heights
	var t0 := Time.get_ticks_msec()
	if FileAccess.file_exists(dir + "/features.json"):
		var feats: Variant = JSON.parse_string(FileAccess.get_file_as_string(dir + "/features.json"))
		if feats is Dictionary:
			_buildings(feats)
			_roads(feats)
			_water(feats)
			_barriers(feats)
			_power(feats)
	if FileAccess.file_exists(dir + "/trees.f32"):
		_trees(FileAccess.get_file_as_bytes(dir + "/trees.f32").to_float32_array())
	print("MAP DRESSING %d buildings, %d trees, %d roads (%d bridges), %d water, %d barriers, %d pylons, %d ms" % [
		building_count, tree_count, road_count, bridge_count, water_count, barrier_count, pylon_count,
		Time.get_ticks_msec() - t0])


## Ground height at (x, z), bilinear between height samples.
func ground(x: float, z: float) -> float:
	var cell := float(meta["cell_m"])
	var w := int(meta["width"])
	var d := int(meta["depth"])
	var fx := clampf((x - float(meta["origin_x"])) / cell, 0.0, w - 1.001)
	var fz := clampf((z - float(meta["origin_z"])) / cell, 0.0, d - 1.001)
	var i := int(fz)
	var j := int(fx)
	var tx := fx - j
	var tz := fz - i
	var a := heights[i * w + j]
	var b := heights[i * w + j + 1]
	var c := heights[(i + 1) * w + j]
	var e := heights[(i + 1) * w + j + 1]
	return lerpf(lerpf(a, b, tx), lerpf(c, e, tx), tz)


func _tile_of(x: float, z: float) -> Vector2i:
	return Vector2i(floori(x / TILE), floori(z / TILE))


func _buildings(feats: Dictionary) -> void:
	var rng := RandomNumberGenerator.new()
	rng.seed = 5
	for b in feats.get("buildings", []):
		var pts: Array = b["points"]
		if pts.size() > 3 and pts[0] == pts[pts.size() - 1]:
			pts = pts.slice(0, pts.size() - 1)
		if pts.size() < 3:
			continue
		var poly := PackedVector2Array()
		var base := INF
		var centre := Vector2.ZERO
		for p in pts:
			var v := Vector2(float(p[0]), float(p[1]))
			poly.append(v)
			centre += v
			base = minf(base, ground(v.x, v.y))
		centre /= poly.size()
		base -= 0.3  # sink it a little so slopes don't show a gap
		var key := _tile_of(centre.x, centre.y)
		if not _houses.has(key):
			_houses[key] = []
		(_houses[key] as Array).append({"poly": poly, "centre": centre, "base": base,
			"top": base + 0.3 + float(b["height"]), "wall": WALLS[rng.randi() % WALLS.size()],
			"roof": ROOFS[rng.randi() % ROOFS.size()], "id": building_count})
		building_count += 1
	_house_mat = StandardMaterial3D.new()
	_house_mat.vertex_color_use_as_albedo = true
	_house_mat.vertex_color_is_srgb = true  # the colours below are picked as sRGB
	_house_mat.roughness = 0.9
	_house_mat.cull_mode = BaseMaterial3D.CULL_DISABLED
	for key in _houses:
		_house_tile(key)


## (Re)builds tile `key`'s buildings as one mesh, the ruined ones as ruins.
func _house_tile(key: Vector2i) -> void:
	if _house_meshes.has(key):
		(_house_meshes[key] as Node).queue_free()
	var st := SurfaceTool.new()
	st.begin(Mesh.PRIMITIVE_TRIANGLES)
	for h in _houses[key]:
		if _ruined.has(h["id"]):
			_add_ruin(st, h["poly"], h["base"], h["top"], h["wall"], int(h["id"]))
		else:
			_add_building(st, h["poly"], h["base"], h["top"], h["wall"], h["roof"])
	var mi := MeshInstance3D.new()
	mi.mesh = st.commit()
	mi.material_override = _house_mat
	mi.visibility_range_end = BUILDING_RANGE
	add_child(mi)
	_house_meshes[key] = mi


## Draws the buildings whose middle is in one of `boxes` ([centre x, centre z, half width, half depth]
## each, WarSim.ruins()) as ruins, and the rest whole again. Returns how many are ruins.
func set_ruins(boxes: PackedFloat32Array) -> int:
	var now := {}
	for k in range(0, boxes.size() - 3, 4):
		var c := Vector2(boxes[k], boxes[k + 1])
		var half := Vector2(boxes[k + 2], boxes[k + 3]) + Vector2(1.5, 1.5)
		var lo := _tile_of(c.x - half.x, c.y - half.y)
		var hi := _tile_of(c.x + half.x, c.y + half.y)
		for tx in range(lo.x, hi.x + 1):
			for tz in range(lo.y, hi.y + 1):
				for h in _houses.get(Vector2i(tx, tz), []):
					var d: Vector2 = (h["centre"] as Vector2) - c
					if absf(d.x) <= half.x and absf(d.y) <= half.y:
						now[h["id"]] = Vector2i(tx, tz)
	var changed := {}
	for id in now:
		if not _ruined.has(id):
			changed[now[id]] = true
	for id in _ruined:
		if not now.has(id):
			changed[_ruined[id]] = true
	_ruined = now
	for key in changed:
		_house_tile(key)
	return _ruined.size()


## A ruin: walls broken off at a jagged height (a fifth to a half of the building's), blackened, round a
## heap of rubble.
func _add_ruin(st: SurfaceTool, poly: PackedVector2Array, base: float, top: float, wall: Color, id: int) -> void:
	var h := top - base
	var rng := RandomNumberGenerator.new()
	rng.seed = id + 1
	var tops := PackedFloat32Array()
	for k in poly.size():
		tops.append(base + h * rng.randf_range(0.2, 0.5))
	var area := 0.0
	for k in poly.size():
		var a := poly[k]
		var b := poly[(k + 1) % poly.size()]
		area += a.x * b.y - b.x * a.y
	var sign := 1.0 if area > 0.0 else -1.0
	var soot := wall.darkened(0.55)
	for k in poly.size():
		var k1 := (k + 1) % poly.size()
		var a := poly[k]
		var b := poly[k1]
		var d := (b - a).normalized()
		var n := Vector3(d.y, 0.0, -d.x) * sign
		var q := [Vector3(a.x, base, a.y), Vector3(b.x, base, b.y), Vector3(b.x, tops[k1], b.y), Vector3(a.x, tops[k], a.y)]
		for idx in [0, 1, 2, 0, 2, 3]:
			st.set_color(soot)
			st.set_normal(n)
			st.add_vertex(q[idx])
	var heap := base + h * 0.15 + 0.3
	var tri := Geometry2D.triangulate_polygon(poly)
	for k in tri.size():
		var v := poly[tri[k]]
		st.set_color(RUBBLE)
		st.set_normal(Vector3.UP)
		st.add_vertex(Vector3(v.x, heap, v.y))


func _add_building(st: SurfaceTool, poly: PackedVector2Array, base: float, top: float, wall: Color, roof: Color) -> void:
	# Outward normals: the polygon's winding decides which side of each edge is outside.
	var area := 0.0
	for k in poly.size():
		var a := poly[k]
		var b := poly[(k + 1) % poly.size()]
		area += a.x * b.y - b.x * a.y
	var sign := 1.0 if area > 0.0 else -1.0
	for k in poly.size():
		var a := poly[k]
		var b := poly[(k + 1) % poly.size()]
		var d := (b - a).normalized()
		var n := Vector3(d.y, 0.0, -d.x) * sign
		var shade := wall.darkened(0.08 * (1.0 - absf(n.x)))  # faces differ a little
		var q := [Vector3(a.x, base, a.y), Vector3(b.x, base, b.y), Vector3(b.x, top, b.y), Vector3(a.x, top, a.y)]
		for idx in [0, 1, 2, 0, 2, 3]:
			st.set_color(shade)
			st.set_normal(n)
			st.add_vertex(q[idx])
	var tri := Geometry2D.triangulate_polygon(poly)
	for k in tri.size():
		var v := poly[tri[k]]
		st.set_color(roof)
		st.set_normal(Vector3.UP)
		st.add_vertex(Vector3(v.x, top, v.y))


func _trees(data: PackedFloat32Array) -> void:
	_tree_data = data
	var count := data.size() / 3
	# Vector2i -> [conifer indices, broadleaf indices]; plain Arrays, as packed arrays are values in
	# GDScript and appending through the dictionary would append to a copy.
	var by_tile := {}
	for k in count:
		var key := _tile_of(data[k * 3], data[k * 3 + 1])
		if not by_tile.has(key):
			by_tile[key] = [[], []]
		# About two in three are conifers (pine and spruce woods around Sejny).
		var kind := 0 if (k * 2654435761) % 100 < 65 else 1
		(by_tile[key][kind] as Array).append(k)
	var meshes := [_conifer_mesh(), _broadleaf_mesh()]
	var mat := StandardMaterial3D.new()
	mat.vertex_color_use_as_albedo = true
	mat.vertex_color_is_srgb = true  # the colours below are picked as sRGB
	mat.roughness = 0.95
	mat.cull_mode = BaseMaterial3D.CULL_DISABLED
	for key in by_tile:
		_tree_tiles[key] = []
		for kind in 2:
			var idx: Array = by_tile[key][kind]
			if idx.is_empty():
				continue
			var mm := MultiMesh.new()
			mm.transform_format = MultiMesh.TRANSFORM_3D
			mm.use_colors = true
			mm.mesh = meshes[kind]
			mm.instance_count = idx.size()
			(_tree_tiles[key] as Array).append([mm, idx])
			for n in idx.size():
				var k: int = idx[n]
				mm.set_instance_transform(n, _tree_transform(k))
				var g := 0.85 + 0.3 * fmod(k * 0.618034, 1.0)
				mm.set_instance_color(n, Color(g, g, g))
			var mmi := MultiMeshInstance3D.new()
			mmi.multimesh = mm
			mmi.material_override = mat
			mmi.visibility_range_end = TREE_RANGE
			mmi.visibility_range_end_margin = 200.0
			mmi.visibility_range_fade_mode = GeometryInstance3D.VISIBILITY_RANGE_FADE_SELF
			add_child(mmi)
			tree_count += idx.size()


## Tree `k` standing where trees.f32 puts it, turned and scaled to its height (the meshes are 10 m tall).
func _tree_transform(k: int) -> Transform3D:
	var x := _tree_data[k * 3]
	var z := _tree_data[k * 3 + 1]
	var s := _tree_data[k * 3 + 2] / 10.0
	var basis := Basis(Vector3.UP, fmod(k * 2.3999, TAU)).scaled(Vector3(s, s, s))
	return Transform3D(basis, Vector3(x, ground(x, z) - 0.2, z))


## Takes out the trees standing within `halves[i]` metres of `lines[i]` (trenches and ditches dug
## through woods: the simulation clears them too), and puts back those taken out before that no longer
## are. Returns how many are out.
func set_cleared(lines: Array[PackedVector2Array], halves: PackedFloat32Array) -> int:
	var tiles := {}
	var half := 0.0
	for h in halves:
		half = maxf(half, h)
	for line in lines:
		var box := Rect2(line[0], Vector2.ZERO)
		for v in line:
			box = box.expand(v)
		var lo := _tile_of(box.position.x - half, box.position.y - half)
		var hi := _tile_of(box.end.x + half, box.end.y + half)
		for tx in range(lo.x, hi.x + 1):
			for tz in range(lo.y, hi.y + 1):
				tiles[Vector2i(tx, tz)] = true
	for k in _cleared:
		tiles[_cleared[k]] = true
	var now := {}
	var gone := Transform3D(Basis.from_scale(Vector3.ZERO), Vector3.ZERO)
	for key in tiles:
		for entry in _tree_tiles.get(key, []):
			var mm: MultiMesh = entry[0]
			var idx: Array = entry[1]
			for n in idx.size():
				var k: int = idx[n]
				var p := Vector2(_tree_data[k * 3], _tree_data[k * 3 + 1])
				var out := false
				for li in lines.size():
					var line := lines[li]
					for j in line.size() - 1:
						if p.distance_to(Geometry2D.get_closest_point_to_segment(p, line[j], line[j + 1])) <= halves[li]:
							out = true
							break
					if out:
						break
				if out:
					now[k] = key
				if out != _cleared.has(k):
					mm.set_instance_transform(n, gone if out else _tree_transform(k))
	_cleared = now
	return _cleared.size()


## A 10 m conifer: a thin trunk and two stacked cones.
func _conifer_mesh() -> ArrayMesh:
	var st := SurfaceTool.new()
	st.begin(Mesh.PRIMITIVE_TRIANGLES)
	_cone(st, 0.0, 3.0, 0.18, 0.12, 5, Color(0.35, 0.25, 0.18))
	_cone(st, 2.0, 7.0, 1.9, 0.6, 7, Color(0.16, 0.3, 0.17))
	_cone(st, 5.5, 10.0, 1.2, 0.0, 7, Color(0.18, 0.33, 0.18))
	st.generate_normals()
	return st.commit()


## A 10 m broadleaf: a trunk and a rough round crown (two cones base to base).
func _broadleaf_mesh() -> ArrayMesh:
	var st := SurfaceTool.new()
	st.begin(Mesh.PRIMITIVE_TRIANGLES)
	_cone(st, 0.0, 4.5, 0.25, 0.18, 5, Color(0.36, 0.28, 0.2))
	_cone(st, 3.5, 7.5, 0.8, 3.0, 8, Color(0.26, 0.4, 0.18))
	_cone(st, 7.5, 10.0, 3.0, 0.6, 8, Color(0.28, 0.43, 0.2))
	st.generate_normals()
	return st.commit()


## A truncated cone (frustum) side from y0 (radius r0) to y1 (radius r1).
func _cone(st: SurfaceTool, y0: float, y1: float, r0: float, r1: float, sides: int, colour: Color) -> void:
	for k in sides:
		var a0 := TAU * k / sides
		var a1 := TAU * (k + 1) / sides
		var p00 := Vector3(cos(a0) * r0, y0, sin(a0) * r0)
		var p01 := Vector3(cos(a1) * r0, y0, sin(a1) * r0)
		var p10 := Vector3(cos(a0) * r1, y1, sin(a0) * r1)
		var p11 := Vector3(cos(a1) * r1, y1, sin(a1) * r1)
		for v in [p00, p10, p01, p01, p10, p11]:
			st.set_color(colour)
			st.add_vertex(v)


## A plain vertex-coloured material (colours picked as sRGB), both sides drawn.
func _material(roughness: float) -> StandardMaterial3D:
	var mat := StandardMaterial3D.new()
	mat.vertex_color_use_as_albedo = true
	mat.vertex_color_is_srgb = true
	mat.roughness = roughness
	mat.cull_mode = BaseMaterial3D.CULL_DISABLED
	return mat


## The SurfaceTool of tile `key` in `tiles`, begun on first use.
func _tile(tiles: Dictionary, key: Vector2i) -> SurfaceTool:
	if not tiles.has(key):
		var st := SurfaceTool.new()
		st.begin(Mesh.PRIMITIVE_TRIANGLES)
		tiles[key] = st
	return tiles[key]


## One MeshInstance3D per tile (normals from the faces; a two-sided material lights either side).
func _commit(tiles: Dictionary, mat: Material, range_end: float, shadows: bool) -> void:
	for key in tiles:
		var st: SurfaceTool = tiles[key]
		st.generate_normals()
		var mi := MeshInstance3D.new()
		mi.mesh = st.commit()
		mi.material_override = mat
		mi.visibility_range_end = range_end
		if not shadows:
			mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		add_child(mi)


## Whether map point (x, z) is on the map.
func _on_map(v: Vector2) -> bool:
	var cell := float(meta["cell_m"])
	var x0 := float(meta["origin_x"])
	var z0 := float(meta["origin_z"])
	return v.x >= x0 and v.y >= z0 and v.x <= x0 + (int(meta["width"]) - 1) * cell \
		and v.y <= z0 + (int(meta["depth"]) - 1) * cell


## The parts of a polyline (points every `step` metres or closer) that lie on the map: OSM ways run on
## past its edge.
func _runs(pts: Array, step: float) -> Array[PackedVector2Array]:
	var out: Array[PackedVector2Array] = []
	var run := PackedVector2Array()
	for v in _line(pts, step):
		if _on_map(v):
			run.append(v)
		else:
			if run.size() >= 2:
				out.append(run)
			run = PackedVector2Array()
	if run.size() >= 2:
		out.append(run)
	return out


## A polyline's points as Vector2 (x, z), every `step` metres or closer.
func _line(pts: Array, step: float) -> PackedVector2Array:
	var out := PackedVector2Array()
	for k in pts.size():
		var v := Vector2(float(pts[k][0]), float(pts[k][1]))
		if k > 0:
			var a := out[out.size() - 1]
			var n := int(ceil(a.distance_to(v) / step))
			for s in range(1, n):
				out.append(a.lerp(v, float(s) / n))
		if out.is_empty() or out[out.size() - 1] != v:
			out.append(v)
	return out


## Sideways unit vector at point k of a polyline (x, z), averaged over its two segments.
func _side(line: PackedVector2Array, k: int) -> Vector2:
	var a := line[maxi(k - 1, 0)]
	var b := line[mini(k + 1, line.size() - 1)]
	var d := (b - a).normalized()
	return Vector2(-d.y, d.x)


## A strip of `width` along `line`, its edges at heights `left_y` and `right_y` per point.
func _strip(st: SurfaceTool, line: PackedVector2Array, width: float, left_y: PackedFloat32Array,
		right_y: PackedFloat32Array, colour: Color) -> void:
	for k in line.size() - 1:
		var q := []
		for j in [k, k + 1]:
			var s := _side(line, j) * width * 0.5
			q.append(Vector3(line[j].x + s.x, left_y[j], line[j].y + s.y))
			q.append(Vector3(line[j].x - s.x, right_y[j], line[j].y - s.y))
		for idx in [0, 1, 2, 2, 1, 3]:
			st.set_color(colour)
			st.add_vertex(q[idx])


## A wall of `thickness` (0: a single sheet) and `height` along `line`, from just under the ground.
func _wall(st: SurfaceTool, line: PackedVector2Array, thickness: float, height: float, colour: Color) -> void:
	for k in line.size() - 1:
		var a := line[k]
		var b := line[k + 1]
		var ga := ground(a.x, a.y) - 0.2
		var gb := ground(b.x, b.y) - 0.2
		var d := (b - a).normalized()
		var s := Vector2(-d.y, d.x) * thickness * 0.5
		# Each face: its start point and ground height, then its end point and ground height.
		var faces := [[a + s, ga, b + s, gb]]
		if thickness > 0.0:
			faces.append([b - s, gb, a - s, ga])
		for f in faces:
			var p: Vector2 = f[0]
			var r: Vector2 = f[2]
			var y0: float = f[1]
			var y1: float = f[3]
			var q := [Vector3(p.x, y0, p.y), Vector3(r.x, y1, r.y), Vector3(r.x, y1 + height + 0.2, r.y),
				Vector3(p.x, y0 + height + 0.2, p.y)]
			for idx in [0, 1, 2, 0, 2, 3]:
				st.set_color(colour)
				st.add_vertex(q[idx])
		if thickness > 0.0:  # the top
			var q := [Vector3(a.x + s.x, ga + height + 0.2, a.y + s.y), Vector3(b.x + s.x, gb + height + 0.2, b.y + s.y),
				Vector3(b.x - s.x, gb + height + 0.2, b.y - s.y), Vector3(a.x - s.x, ga + height + 0.2, a.y - s.y)]
			for idx in [0, 1, 2, 0, 2, 3]:
				st.set_color(colour.lightened(0.08))
				st.add_vertex(q[idx])


## An upright box from (x, z) at y0 up to y1, `w` across.
func _post(st: SurfaceTool, x: float, z: float, y0: float, y1: float, w: float, colour: Color) -> void:
	var h := w * 0.5
	var c := [Vector2(-h, -h), Vector2(h, -h), Vector2(h, h), Vector2(-h, h)]
	for k in 4:
		var a: Vector2 = c[k]
		var b: Vector2 = c[(k + 1) % 4]
		var q := [Vector3(x + a.x, y0, z + a.y), Vector3(x + b.x, y0, z + b.y), Vector3(x + b.x, y1, z + b.y),
			Vector3(x + a.x, y1, z + a.y)]
		for idx in [0, 1, 2, 0, 2, 3]:
			st.set_color(colour)
			st.add_vertex(q[idx])


func _roads(feats: Dictionary) -> void:
	var tiles := {}
	var bridges := {}
	for r in feats.get("roads", []):
		var kind: String = r["kind"]
		var is_bridge: bool = r.get("bridge", false)
		# Roads for vehicles, and footbridges (a path's bridge is still a bridge).
		if not ROAD_KINDS.has(kind) and not is_bridge:
			continue
		var runs := _runs(r["points"], 4.0)
		if runs.is_empty():
			continue
		for line in runs:
			_road(line, r, kind, is_bridge, tiles, bridges)
		road_count += 1
		bridge_count += int(is_bridge)
	_commit(tiles, _material(0.85), ROAD_RANGE, false)
	_commit(bridges, _material(0.8), BUILDING_RANGE, true)


## One stretch of road (or bridge) on the map.
func _road(line: PackedVector2Array, r: Dictionary, kind: String, is_bridge: bool, tiles: Dictionary,
		bridges: Dictionary) -> void:
	var unpaved: bool = kind == "track" or UNPAVED.has(str(r.get("surface", "")))
	var colour := DIRT if unpaved else ASPHALT
	var width := clampf(float(r.get("width", 4.0)), 2.0, 14.0)
	var mid := line[line.size() / 2]
	var left := PackedFloat32Array()
	var right := PackedFloat32Array()
	if is_bridge:
		# A deck in a straight run between the ground at its two ends, clear of the ground between.
		var y0 := ground(line[0].x, line[0].y) + 0.3
		var y1 := ground(line[line.size() - 1].x, line[line.size() - 1].y) + 0.3
		var total := 0.0
		var along := PackedFloat32Array([0.0])
		for k in range(1, line.size()):
			total += line[k].distance_to(line[k - 1])
			along.append(total)
		for k in line.size():
			var y := maxf(lerpf(y0, y1, along[k] / maxf(total, 0.01)), ground(line[k].x, line[k].y) + 0.3)
			left.append(y)
			right.append(y)
		var st := _tile(bridges, _tile_of(mid.x, mid.y))
		_strip(st, line, width + 0.6, left, right, CONCRETE)
		var under := PackedFloat32Array()
		for y in left:
			under.append(y - 0.6)
		_strip(st, line, width + 0.6, under, under, CONCRETE.darkened(0.3))
		# Parapets along both edges, and piers down to the ground every 15 m where it falls away.
		for sgn: float in [-1.0, 1.0]:
			for k in line.size() - 1:
				var sa := _side(line, k) * (width * 0.5 + 0.2) * sgn
				var sb := _side(line, k + 1) * (width * 0.5 + 0.2) * sgn
				var q := [Vector3(line[k].x + sa.x, left[k], line[k].y + sa.y),
					Vector3(line[k + 1].x + sb.x, left[k + 1], line[k + 1].y + sb.y),
					Vector3(line[k + 1].x + sb.x, left[k + 1] + 1.0, line[k + 1].y + sb.y),
					Vector3(line[k].x + sa.x, left[k] + 1.0, line[k].y + sa.y)]
				for idx in [0, 1, 2, 0, 2, 3]:
					st.set_color(CONCRETE)
					st.add_vertex(q[idx])
		var next_pier := 15.0
		for k in line.size():
			if along[k] >= next_pier and along[k] < total - 5.0:
				next_pier += 15.0
				var g := ground(line[k].x, line[k].y)
				if left[k] - g > 1.5:
					_post(st, line[k].x, line[k].y, g - 0.5, left[k] - 0.6, 1.2, CONCRETE.darkened(0.15))
	else:
		# Each edge a little above the ground under it, paved roads over dirt where they meet.
		var lift := 0.12 if unpaved else 0.16
		for k in line.size():
			var s := _side(line, k) * width * 0.5
			left.append(ground(line[k].x + s.x, line[k].y + s.y) + lift)
			right.append(ground(line[k].x - s.x, line[k].y - s.y) + lift)
		_strip(_tile(tiles, _tile_of(mid.x, mid.y)), line, width, left, right, colour)


func _water(feats: Dictionary) -> void:
	var tiles := {}
	for w in feats.get("water", []):
		var pts: Array = w["points"]
		if pts.size() < 4 or not w.has("level"):
			continue
		var poly := PackedVector2Array()
		for k in pts.size() - 1:  # the outline is closed: the last point repeats the first
			poly.append(Vector2(float(pts[k][0]), float(pts[k][1])))
		var tri := Geometry2D.triangulate_polygon(poly)
		if tri.is_empty():
			continue
		var level := float(w["level"])
		var centre := Vector2.ZERO
		for v in poly:
			centre += v
		centre /= poly.size()
		var st := _tile(tiles, _tile_of(centre.x, centre.y))
		for k in tri.size():
			st.set_color(WATER)
			st.add_vertex(Vector3(poly[tri[k]].x, level, poly[tri[k]].y))
		water_count += 1
	# Rivers wide enough to show (ditches are left to the colour map): a strip a little above the ground.
	for r in feats.get("waterways", []):
		var width := float(r.get("width", 0.0))
		if width < 3.0:
			continue
		var runs := _runs(r["points"], 4.0)
		for line in runs:
			var ys := PackedFloat32Array()
			for v in line:
				ys.append(ground(v.x, v.y) + 0.2)
			var mid := line[line.size() / 2]
			_strip(_tile(tiles, _tile_of(mid.x, mid.y)), line, width, ys, ys, WATER)
		water_count += int(not runs.is_empty())
	var mat := _material(0.06)
	mat.metallic_specular = 0.8
	for key in tiles:
		var st: SurfaceTool = tiles[key]
		st.generate_normals()
		var mi := MeshInstance3D.new()
		mi.mesh = st.commit()
		mi.material_override = mat
		mi.visibility_range_end = WATER_RANGE
		mi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		add_child(mi)


func _barriers(feats: Dictionary) -> void:
	var tiles := {}
	for b in feats.get("barriers", []):
		var look: Array = BARRIERS.get(str(b["kind"]), BARRIERS["fence"])
		var runs := _runs(b["points"], 3.0)
		if runs.is_empty():
			continue
		var height := float(b.get("height", 0.0))
		if height <= 0.0:
			height = float(look[2])
		for line in runs:
			var mid := line[line.size() / 2]
			var st := _tile(tiles, _tile_of(mid.x, mid.y))
			_wall(st, line, float(look[1]), height, look[0])
			if float(look[1]) <= 0.0:  # a fence: posts every 3 m
				for v in line:
					var g := ground(v.x, v.y)
					_post(st, v.x, v.y, g - 0.2, g + height + 0.15, 0.12, (look[0] as Color).darkened(0.25))
		barrier_count += 1
	_commit(tiles, _material(0.95), BARRIER_RANGE, true)


func _power(feats: Dictionary) -> void:
	var pylons := SurfaceTool.new()
	pylons.begin(Mesh.PRIMITIVE_TRIANGLES)
	var wires := {}
	var steel := Color(0.45, 0.46, 0.47)
	for line_data in feats.get("power", []):
		var pts: Array = line_data["points"]
		if pts.size() < 2:
			continue
		# OSM puts a node at each tower; one closer than 40 m to the last is a kink, not a tower.
		var towers := PackedVector2Array()
		for p in pts:
			var v := Vector2(float(p[0]), float(p[1]))
			if _on_map(v) and (towers.is_empty() or towers[towers.size() - 1].distance_to(v) >= 40.0):
				towers.append(v)
		var tops := []  # per tower: its wire points in the world
		for k in towers.size():
			var v := towers[k]
			var across := _side(towers, k)
			var g := ground(v.x, v.y)
			_pylon(pylons, v, across, g, steel)
			var pts3 := []
			for wpt in WIRES:
				var o := across * (wpt as Vector3).x
				pts3.append(Vector3(v.x + o.x, g + (wpt as Vector3).y, v.y + o.y))
			tops.append(pts3)
			pylon_count += 1
		# Wires between towers, sagging 3 % of the span at the middle.
		for k in towers.size() - 1:
			var mid := (towers[k] + towers[k + 1]) * 0.5
			var st := _tile(wires, _tile_of(mid.x, mid.y))
			var sag := towers[k].distance_to(towers[k + 1]) * 0.03
			for w in WIRES.size():
				var a: Vector3 = tops[k][w]
				var b: Vector3 = tops[k + 1][w]
				for s in 10:
					var t0 := s / 10.0
					var t1 := (s + 1) / 10.0
					var p0 := a.lerp(b, t0) - Vector3(0.0, sag * 4.0 * t0 * (1.0 - t0), 0.0)
					var p1 := a.lerp(b, t1) - Vector3(0.0, sag * 4.0 * t1 * (1.0 - t1), 0.0)
					var q := [p0, p1, p1 + Vector3(0, 0.07, 0), p0 + Vector3(0, 0.07, 0)]
					for idx in [0, 1, 2, 0, 2, 3]:
						st.set_color(Color(0.2, 0.2, 0.22))
						st.add_vertex(q[idx])
	if pylon_count > 0:
		pylons.generate_normals()
		var mi := MeshInstance3D.new()
		mi.mesh = pylons.commit()
		mi.material_override = _material(0.6)
		mi.visibility_range_end = POWER_RANGE
		add_child(mi)
	_commit(wires, _material(0.6), POWER_RANGE, false)


## A lattice pylon stand-in: four legs tapering to a mast, two cross-arms across the line.
func _pylon(st: SurfaceTool, at: Vector2, across: Vector2, g: float, colour: Color) -> void:
	var along := Vector2(across.y, -across.x)
	var base := 3.0
	var waist := 0.8
	for c: Vector2 in [Vector2(-1, -1), Vector2(1, -1), Vector2(1, 1), Vector2(-1, 1)]:
		var foot := at + (across * c.x + along * c.y) * base
		var top := at + (across * c.x + along * c.y) * waist
		_beam(st, Vector3(foot.x, g - 0.3, foot.y), Vector3(top.x, g + PYLON_HEIGHT - 2.0, top.y), 0.25, colour)
	_beam(st, Vector3(at.x, g + PYLON_HEIGHT - 2.0, at.y), Vector3(at.x, g + PYLON_HEIGHT, at.y), 0.5, colour)
	for y in [18.0, 23.5]:
		var half := 5.5 if y < 20.0 else 2.0
		var a := at - across * half
		var b := at + across * half
		_beam(st, Vector3(a.x, g + y, a.y), Vector3(b.x, g + y, b.y), 0.35, colour)


## A square beam `w` thick from a to b.
func _beam(st: SurfaceTool, a: Vector3, b: Vector3, w: float, colour: Color) -> void:
	var d := (b - a).normalized()
	var u := d.cross(Vector3.UP if absf(d.y) < 0.9 else Vector3.RIGHT).normalized() * w * 0.5
	var v := d.cross(u).normalized() * w * 0.5
	var c := [u + v, u - v, -u - v, -u + v]
	for k in 4:
		var p: Vector3 = c[k]
		var r: Vector3 = c[(k + 1) % 4]
		var q := [a + p, a + r, b + r, b + p]
		for idx in [0, 1, 2, 0, 2, 3]:
			st.set_color(colour)
			st.add_vertex(q[idx])
