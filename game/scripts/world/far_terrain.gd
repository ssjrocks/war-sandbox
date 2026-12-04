# SPDX-License-Identifier: AGPL-3.0-or-later
class_name FarTerrain
extends MeshInstance3D
## The land beyond a map's playable square, from mapforge's far terrain (far.f32, far_cover.u8 and
## far_collar.f32): one mesh in three parts.
##   The far grid: a coarse surface model of the country round the map, with a hole one cell wider
##     than the map, coloured by cover (fields, woods, water).
##   The collar: a finer band just inside the map's edge, under the map's own ground, which fills the
##     strip Terrain3D leaves out along the edge of its data when seen from afar.
##   Between them, fans from the collar's edge points to the far grid's ring, so there are no cracks; and
##     past the far grid's outer edge a skirt that falls away under the fog.

const SKIRT_M := 8000.0  ## the skirt's reach beyond the far grid
const SKIRT_DROP := 120.0  ## and how far it falls
const FIELDS := [Color(0.29, 0.35, 0.09), Color(0.33, 0.38, 0.1), Color(0.27, 0.33, 0.09), Color(0.35, 0.36, 0.12)]
const WOODS := Color(0.13, 0.2, 0.09)
const WATER := Color(0.2, 0.26, 0.3)
const HAZE := Color(0.3, 0.34, 0.16)  ## the far grid's rim and the skirt: one colour, so no streaks
const FADE_CELLS := 40.0  ## the far grid's colours fade to HAZE over this many cells in from its rim
## WorldCover classes in the map's landcover.u8 that the collar colours differently from fields.
const LANDCOVER := {10: WOODS, 80: WATER, 90: Color(0.26, 0.32, 0.17), 50: Color(0.36, 0.35, 0.3)}

var cells_drawn := 0
var grid_width := 0
var collar_width := 0
var _verts := PackedVector3Array()
var _colours := PackedColorArray()
var _idx := PackedInt32Array()


## Builds the mesh; false when the map has no far terrain (or it doesn't fit the map).
func build(dir: String, meta: Dictionary) -> bool:
	if not meta.has("far") or not FileAccess.file_exists(dir + "/far.f32"):
		return false
	var f: Dictionary = meta["far"]
	var n := int(f["width"])
	var cell := float(f["cell_m"])
	var ox := float(f["origin_x"])
	var oz := float(f["origin_z"])
	var h := FileAccess.get_file_as_bytes(dir + "/far.f32").to_float32_array()
	if h.size() != n * int(f["depth"]) or n != int(f["depth"]) or n < 3:
		push_error("far.f32: expected %d x %d heights" % [n, n])
		return false
	var cover := PackedByteArray()
	if f.has("cover") and FileAccess.file_exists(dir + "/" + String(f["cover"]["file"])):
		cover = FileAccess.get_file_as_bytes(dir + "/" + String(f["cover"]["file"]))
	if cover.size() != n * n:
		cover.resize(n * n)
		cover.fill(0)
	# The map's square on the far grid: rows and columns ja..jb (mapforge lines the grid up with it).
	var size := float(meta["size_m"])
	var ja := roundi((float(meta["origin_x"]) - ox) / cell)
	var jb := ja + roundi(size / cell)
	if absf(ox + ja * cell - float(meta["origin_x"])) > 0.01 or absf(oz + ja * cell - float(meta["origin_z"])) > 0.01 \
			or ja < 2 or jb > n - 3:
		push_error("far.f32: its grid doesn't line up with the map; run mapforge's far_terrain.py again")
		return false
	if not f.has("collar") or not FileAccess.file_exists(dir + "/" + String(f["collar"]["file"])):
		push_error("far terrain without its collar; run mapforge's far_terrain.py again")
		return false
	var c: Dictionary = f["collar"]
	var cw := int(c["width"])
	var cc := float(c["cell_m"])
	var q := roundi(cell / cc)
	var ch := FileAccess.get_file_as_bytes(dir + "/" + String(c["file"])).to_float32_array()
	if ch.size() != cw * cw or (cw - 1) * cc != size or q * cc != cell:
		push_error("far_collar.f32 doesn't fit the map")
		return false
	grid_width = n
	collar_width = cw

	# The far grid.
	for i in n:
		for j in n:
			var k := i * n + j
			_verts.append(Vector3(ox + j * cell, h[k], oz + i * cell))
			var rim := mini(mini(i, j), mini(n - 1 - i, n - 1 - j))
			_colours.append(_cover_colour(cover[k], i, j).lerp(HAZE, 1.0 - clampf(rim / FADE_CELLS, 0.0, 1.0)))
	for i in n - 1:
		for j in n - 1:
			if i >= ja - 1 and i <= jb and j >= ja - 1 and j <= jb:
				continue  # the map, and the ring the fans fill
			var a := i * n + j
			_quad(a, a + 1, a + n, a + n + 1)
			cells_drawn += 1
	# The collar, from the map's edge in to band_m.
	var base := _verts.size()
	var lc := _landcover(dir, meta)
	var x0 := float(meta["origin_x"])
	var z0 := float(meta["origin_z"])
	for i in cw:
		for j in cw:
			var x := x0 + j * cc
			var z := z0 + i * cc
			_verts.append(Vector3(x, ch[i * cw + j], z))
			_colours.append(_landcover_colour(meta, lc, x, z, i, j))
	var band := roundi(float(c["band_m"]) / cc)
	for i in cw - 1:
		for j in cw - 1:
			if mini(mini(i, j), mini(cw - 2 - i, cw - 2 - j)) >= band:
				continue
			var a := base + i * cw + j
			_quad(a, a + 1, a + cw, a + cw + 1)
			cells_drawn += 1
	# Fans across the ring: q + 1 collar points on the edge to the 2 far points opposite, each side.
	var far := func(i: int, j: int) -> int: return i * n + j
	var col := func(i: int, j: int) -> int: return base + i * cw + j
	for s in jb - ja:
		var o := ja + s  # far row (or column) along the side
		_fan(far.call(o, ja - 1), far.call(o + 1, ja - 1), range(q + 1).map(func(t): return col.call(s * q + t, 0)))
		_fan(far.call(o, jb + 1), far.call(o + 1, jb + 1), range(q + 1).map(func(t): return col.call(s * q + t, cw - 1)))
		_fan(far.call(ja - 1, o), far.call(ja - 1, o + 1), range(q + 1).map(func(t): return col.call(0, s * q + t)))
		_fan(far.call(jb + 1, o), far.call(jb + 1, o + 1), range(q + 1).map(func(t): return col.call(cw - 1, s * q + t)))
	# The ring's corners: the far corner, the two far points beside it, and the collar's corner.
	for corner in [[ja - 1, ja - 1, 0, 0, 1, 1], [ja - 1, jb + 1, 0, cw - 1, 1, -1],
			[jb + 1, ja - 1, cw - 1, 0, -1, 1], [jb + 1, jb + 1, cw - 1, cw - 1, -1, -1]]:
		var fi: int = corner[0]
		var fj: int = corner[1]
		var k: int = col.call(corner[2], corner[3])
		_tri(far.call(fi, fj), far.call(fi, fj + corner[5]), k)
		_tri(far.call(fi, fj), k, far.call(fi + corner[4], fj))
	# The skirt: each point round the far grid's edge, and one far out and lower, in order round it.
	var ring := PackedInt32Array()
	for j in n:
		ring.append(j)
	for i in range(1, n):
		ring.append(i * n + n - 1)
	for j in range(n - 2, -1, -1):
		ring.append((n - 1) * n + j)
	for i in range(n - 2, 0, -1):
		ring.append(i * n)
	var centre := Vector3(ox + (n - 1) * cell * 0.5, 0.0, oz + (n - 1) * cell * 0.5)
	var rim := PackedVector3Array()
	for r in ring:
		rim.append(_verts[r])
	_commit()
	# In a surface of its own, so its shading doesn't pick up the far grid's bumps (streaks): Godot
	# smooths normals across every point at one place within a surface.
	for v in rim:
		_verts.append(v)
		_colours.append(HAZE)
	for v in rim:
		var out := Vector3(v.x - centre.x, 0.0, v.z - centre.z).normalized() * SKIRT_M
		_verts.append(Vector3(v.x + out.x, v.y - SKIRT_DROP, v.z + out.z))
		_colours.append(HAZE)
	var m := rim.size()
	for k in m:
		var k2 := (k + 1) % m
		_tri(k, m + k, k2)
		_tri(k2, m + k, m + k2)
	_commit()
	var mat := StandardMaterial3D.new()
	mat.vertex_color_use_as_albedo = true
	mat.vertex_color_is_srgb = true
	mat.roughness = 1.0
	mat.metallic_specular = 0.0
	mat.cull_mode = BaseMaterial3D.CULL_DISABLED
	material_override = mat
	cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	return true


## Adds what's in _verts, _colours and _idx to the mesh as a surface, and empties them.
func _commit() -> void:
	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = _verts
	arrays[Mesh.ARRAY_COLOR] = _colours
	arrays[Mesh.ARRAY_INDEX] = _idx
	var st := SurfaceTool.new()
	st.create_from_arrays(arrays)
	st.generate_normals()
	if mesh == null:
		mesh = ArrayMesh.new()
	st.commit(mesh)
	_verts = PackedVector3Array()
	_colours = PackedColorArray()
	_idx = PackedInt32Array()


## A triangle facing up, whatever order its corners come in.
func _tri(a: int, b: int, c: int) -> void:
	var up := (_verts[b] - _verts[a]).cross(_verts[c] - _verts[a]).y < 0.0
	_idx.append_array([a, b, c] if up else [a, c, b])


## The two triangles of a grid cell: a, b along its north side, c, d along its south side (the
## order faces up, so no test needed: the grids have hundreds of thousands).
func _quad(a: int, b: int, c: int, d: int) -> void:
	_idx.append_array([a, b, c, b, d, c])


## Triangles from a run of edge points to the two far points opposite: the first half to o0, the
## second to o1, and one across the middle.
func _fan(o0: int, o1: int, edge: Array) -> void:
	var mid := edge.size() / 2
	for t in mid:
		_tri(o0, edge[t], edge[t + 1])
	_tri(o0, edge[mid], o1)
	for t in range(mid, edge.size() - 1):
		_tri(o1, edge[t], edge[t + 1])


func _cover_colour(kind: int, i: int, j: int) -> Color:
	match kind:
		1: return WOODS
		2: return WATER
	return FIELDS[(i * 7 + j * 13 + (i * j) % 5) % FIELDS.size()]


## The map's own land cover (WorldCover classes), for the collar's colours; empty if it has none.
static func _landcover(dir: String, meta: Dictionary) -> PackedByteArray:
	if not meta.has("landcover"):
		return PackedByteArray()
	var path := dir + "/" + String(meta["landcover"]["file"])
	return FileAccess.get_file_as_bytes(path) if FileAccess.file_exists(path) else PackedByteArray()


func _landcover_colour(meta: Dictionary, lc: PackedByteArray, x: float, z: float, i: int, j: int) -> Color:
	var field: Color = FIELDS[(i * 7 + j * 13) % FIELDS.size()]
	if lc.is_empty():
		return field
	var l: Dictionary = meta["landcover"]
	var w := int(l["width"])
	var d := int(l["depth"])
	var lj := clampi(int((x - float(l["origin_x"])) / float(l["cell_m"])), 0, w - 1)
	var li := clampi(int((z - float(l["origin_z"])) / float(l["cell_m"])), 0, d - 1)
	return LANDCOVER.get(lc[li * w + lj], field)


## The map's ground at (x, z), bilinear between its height samples.
static func _ground(meta: Dictionary, heights: PackedFloat32Array, x: float, z: float) -> float:
	var cell := float(meta["cell_m"])
	var w := int(meta["width"])
	var d := int(meta["depth"])
	var fx := clampf((x - float(meta["origin_x"])) / cell, 0.0, w - 1.001)
	var fz := clampf((z - float(meta["origin_z"])) / cell, 0.0, d - 1.001)
	var i := int(fz)
	var j := int(fx)
	var tx := fx - j
	var tz := fz - i
	return lerpf(lerpf(heights[i * w + j], heights[i * w + j + 1], tx),
		lerpf(heights[(i + 1) * w + j], heights[(i + 1) * w + j + 1], tx), tz)
