# SPDX-License-Identifier: AGPL-3.0-or-later
class_name BattleMap
extends Node3D
## A real-world map made by mapforge: its Terrain3D regions (drawn, textured by slope) and the heights
## in them (handed to the simulation).

const MAPS := "res://assets/maps/"
const TEXTURES := "res://assets/textures/terrain/"
const CREDITS := "Elevation: Copernicus DEM GLO-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018, provided under COPERNICUS by the EU and ESA. Land cover: ESA WorldCover 2021 (CC BY 4.0). Map data © OpenStreetMap contributors (ODbL). Textures: ambientCG (CC0)."

var meta: Dictionary
var heights: PackedFloat32Array
var terrain: Terrain3D
var dressing: MapDressing
var far: FarTerrain


## The on-screen credits line for a map: where it is (its meta.json "place"), then the data's credits.
static func credits(map_meta: Dictionary) -> String:
	return "Map: %s. %s" % [map_meta.get("place", map_meta.get("name", "?")), CREDITS]


## The maps that ship, by place: {name, place, size_m} each.
static func bundled_maps() -> Array[Dictionary]:
	var out: Array[Dictionary] = []
	for n in DirAccess.get_directories_at(MAPS):
		var path := MAPS + n + "/meta.json"
		if not FileAccess.file_exists(path):
			continue
		var meta: Variant = JSON.parse_string(FileAccess.get_file_as_string(path))
		if meta is Dictionary:
			out.append({"name": n, "place": String(meta.get("place", n)), "size_m": float(meta.get("size_m", 0.0))})
	out.sort_custom(func(a: Dictionary, b: Dictionary) -> bool: return String(a["place"]) < String(b["place"]))
	return out


## {"meta": Dictionary, "heights": PackedFloat32Array, "regions": its Terrain3D regions, ...}, or {} if the
## map is missing or incomplete. The heights come from the regions, which hold the same samples as
## mapforge's heights.f32 (the release leaves that file out); the regions stay loaded for build().
static func load_data(map_name: String) -> Dictionary:
	var dir := MAPS + map_name
	var parsed: Variant = JSON.parse_string(FileAccess.get_file_as_string(dir + "/meta.json"))
	if not parsed is Dictionary:
		return {}
	var regions: Array[Terrain3DRegion] = []
	var h := heights_from_regions(dir, parsed, regions)
	if h.size() != int(parsed["width"]) * int(parsed["depth"]):
		return {}
	var out := {"meta": parsed, "heights": h, "regions": regions}
	# Woods and buildings for the simulation (mapforge's obstacles.u8), when the map has them.
	if FileAccess.file_exists(dir + "/obstacles.u8"):
		out["obstacles"] = FileAccess.get_file_as_bytes(dir + "/obstacles.u8")
	# Roads, tracks, water and wetland for movement (mapforge's going.u8).
	if FileAccess.file_exists(dir + "/going.u8"):
		out["going"] = FileAccess.get_file_as_bytes(dir + "/going.u8")
	return out


## Whether there's a map called `map_name` (without loading it).
static func has_map(map_name: String) -> bool:
	return map_name != "" and FileAccess.file_exists(MAPS + map_name + "/meta.json") \
		and DirAccess.dir_exists_absolute(MAPS + map_name + "/terrain")


## The map's height samples (row 0 north, as in heights.f32), put together from its Terrain3D regions
## (region (rx, rz) holds the samples from rx, rz times the region size, counted from the world's
## origin); the regions loaded go into `loaded`. Empty if a region the map needs is missing.
static func heights_from_regions(dir: String, map_meta: Dictionary, loaded: Array[Terrain3DRegion]) -> PackedFloat32Array:
	var rows := {}  ## region location -> its height samples
	var size := 0
	for f in DirAccess.get_files_at(dir + "/terrain"):
		if f.get_extension() != "res":
			continue
		var r := load(dir + "/terrain/" + f) as Terrain3DRegion
		if r == null:
			continue
		var img := r.get_height_map()
		size = img.get_width()
		rows[r.location] = img.get_data().to_float32_array()
		loaded.append(r)
	var out := PackedFloat32Array()
	if size == 0:
		return out
	var w := int(map_meta["width"])
	var d := int(map_meta["depth"])
	var cell := float(map_meta["cell_m"])
	var ox := roundi(float(map_meta["origin_x"]) / cell)
	var oz := roundi(float(map_meta["origin_z"]) / cell)
	for iz in d:
		var rz := floori(float(oz + iz) / size)
		var pz := oz + iz - rz * size
		var ix := 0
		while ix < w:
			var rx := floori(float(ox + ix) / size)
			var px := ox + ix - rx * size
			var n := mini(size - px, w - ix)
			var src: PackedFloat32Array = rows.get(Vector2i(rx, rz), PackedFloat32Array())
			if src.is_empty():
				return PackedFloat32Array()
			out.append_array(src.slice(pz * size + px, pz * size + px + n))
			ix += n
	return out


func build(map_name: String, data: Dictionary) -> void:
	meta = data["meta"]
	heights = data["heights"]
	terrain = Terrain3D.new()
	terrain.vertex_spacing = float(meta["cell_m"])
	var assets := Terrain3DAssets.new()
	var defs := [
		{"name": "ground037", "tint": Color(0.62, 0.74, 0.5), "uv": 0.05},
		{"name": "rock023", "tint": Color(1, 1, 1), "uv": 0.04},
	]
	for i in defs.size():
		var t := Terrain3DTextureAsset.new()
		t.name = defs[i]["name"]
		t.albedo_color = defs[i]["tint"]
		t.albedo_texture = load(TEXTURES + t.name + "_alb_ht.png")
		t.normal_texture = load(TEXTURES + t.name + "_nrm_rgh.png")
		t.uv_scale = defs[i]["uv"]
		t.detiling_rotation = 0.16
		assets.set_texture_asset(i, t)
	terrain.assets = assets
	var mat := Terrain3DMaterial.new()
	mat.auto_shader_enabled = true
	terrain.material = mat
	var regions: Array = data.get("regions", [])
	if regions.is_empty():
		terrain.data_directory = MAPS + map_name + "/terrain"
	add_child(terrain)
	if not regions.is_empty():
		# load_data's regions, rather than loading the directory a second time (0.4 s on 8 km).
		terrain.change_region_size((regions[0] as Terrain3DRegion).region_size)
		for r: Terrain3DRegion in regions:
			r.vertex_spacing = terrain.vertex_spacing
			terrain.data.add_region(r, false)
		terrain.data.update_maps()
	# Terrain3D's auto-shader: base texture on slopes, overlay on flat ground.
	mat.set_shader_param("auto_slope", 0.45)
	mat.set_shader_param("auto_height_reduction", 0.05)
	mat.set_shader_param("auto_base_texture", 1)
	mat.set_shader_param("auto_overlay_texture", 0)
	# The country beyond the map (mapforge's far.f32); with it, Terrain3D draws nothing outside its regions.
	far = FarTerrain.new()
	add_child(far)
	if not "--no-far" in OS.get_cmdline_user_args() and far.build(MAPS + map_name, meta):
		mat.world_background = Terrain3DMaterial.WorldBackground.NONE
	dressing = MapDressing.new()
	add_child(dressing)
	if not "--no-dressing" in OS.get_cmdline_user_args():
		dressing.build(MAPS + map_name, meta, heights)


## World-space rectangle the map covers (x, z).
func bounds() -> Rect2:
	var size := float(meta["size_m"])
	return Rect2(float(meta["origin_x"]), float(meta["origin_z"]), size, size)
