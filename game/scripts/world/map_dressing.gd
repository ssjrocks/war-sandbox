# SPDX-License-Identifier: AGPL-3.0-or-later
class_name MapDressing
extends Node3D
## What stands on a mapforge map: buildings from its OpenStreetMap footprints (features.json), each
## raised to its height from the lowest ground under it, and trees from its tree list (trees.f32,
## made by mapforge's ground.py from land cover and canopy height). Grouped in 512 m tiles: one mesh of
## buildings and one MultiMesh per tree kind each, so far tiles drop out by visibility range.
## Stand-in looks: plaster walls and tiled roofs, cone conifers and round broadleaves.

const TILE := 512.0
const TREE_RANGE := 1800.0  ## trees fade out beyond this (metres from the camera)
const BUILDING_RANGE := 4000.0
const WALLS := [Color(0.86, 0.82, 0.74), Color(0.92, 0.9, 0.86), Color(0.85, 0.78, 0.62),
	Color(0.7, 0.45, 0.35), Color(0.75, 0.75, 0.72)]
const ROOFS := [Color(0.55, 0.22, 0.16), Color(0.42, 0.18, 0.14), Color(0.35, 0.35, 0.37),
	Color(0.3, 0.26, 0.22)]

var meta: Dictionary
var heights: PackedFloat32Array
var building_count := 0
var tree_count := 0


func build(dir: String, p_meta: Dictionary, p_heights: PackedFloat32Array) -> void:
	meta = p_meta
	heights = p_heights
	var t0 := Time.get_ticks_msec()
	if FileAccess.file_exists(dir + "/features.json"):
		_buildings(JSON.parse_string(FileAccess.get_file_as_string(dir + "/features.json")))
	if FileAccess.file_exists(dir + "/trees.f32"):
		_trees(FileAccess.get_file_as_bytes(dir + "/trees.f32").to_float32_array())
	print("MAP DRESSING %d buildings, %d trees, %d ms" % [building_count, tree_count, Time.get_ticks_msec() - t0])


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


func _buildings(feats: Variant) -> void:
	if not feats is Dictionary:
		return
	var tiles := {}  # Vector2i -> SurfaceTool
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
		var top := base + 0.3 + float(b["height"])
		var key := _tile_of(centre.x, centre.y)
		if not tiles.has(key):
			var st := SurfaceTool.new()
			st.begin(Mesh.PRIMITIVE_TRIANGLES)
			tiles[key] = st
		_add_building(tiles[key], poly, base, top, WALLS[rng.randi() % WALLS.size()], ROOFS[rng.randi() % ROOFS.size()])
		building_count += 1
	var mat := StandardMaterial3D.new()
	mat.vertex_color_use_as_albedo = true
	mat.vertex_color_is_srgb = true  # the colours below are picked as sRGB
	mat.roughness = 0.9
	mat.cull_mode = BaseMaterial3D.CULL_DISABLED
	for key in tiles:
		var mi := MeshInstance3D.new()
		mi.mesh = (tiles[key] as SurfaceTool).commit()
		mi.material_override = mat
		mi.visibility_range_end = BUILDING_RANGE
		add_child(mi)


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
		for kind in 2:
			var idx: Array = by_tile[key][kind]
			if idx.is_empty():
				continue
			var mm := MultiMesh.new()
			mm.transform_format = MultiMesh.TRANSFORM_3D
			mm.use_colors = true
			mm.mesh = meshes[kind]
			mm.instance_count = idx.size()
			for n in idx.size():
				var k: int = idx[n]
				var x := data[k * 3]
				var z := data[k * 3 + 1]
				var h := data[k * 3 + 2]
				var s := h / 10.0  # the meshes are 10 m tall
				var basis := Basis(Vector3.UP, fmod(k * 2.3999, TAU)).scaled(Vector3(s, s, s))
				mm.set_instance_transform(n, Transform3D(basis, Vector3(x, ground(x, z) - 0.2, z)))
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
