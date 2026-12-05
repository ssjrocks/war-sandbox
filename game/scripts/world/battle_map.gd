# SPDX-License-Identifier: AGPL-3.0-or-later
class_name BattleMap
extends Node3D
## A real-world map made by mapforge: its heights (handed to the simulation) and its Terrain3D
## regions (for drawing), textured by slope.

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


## {"meta": Dictionary, "heights": PackedFloat32Array}, or {} if the map is missing or incomplete.
static func load_data(map_name: String) -> Dictionary:
	var dir := MAPS + map_name
	var parsed: Variant = JSON.parse_string(FileAccess.get_file_as_string(dir + "/meta.json"))
	if not parsed is Dictionary:
		return {}
	var h := FileAccess.get_file_as_bytes(dir + "/heights.f32").to_float32_array()
	if h.size() != int(parsed["width"]) * int(parsed["depth"]):
		return {}
	var out := {"meta": parsed, "heights": h}
	# Woods and buildings for the simulation (mapforge's obstacles.u8), when the map has them.
	if FileAccess.file_exists(dir + "/obstacles.u8"):
		out["obstacles"] = FileAccess.get_file_as_bytes(dir + "/obstacles.u8")
	# Roads, tracks, water and wetland for movement (mapforge's going.u8).
	if FileAccess.file_exists(dir + "/going.u8"):
		out["going"] = FileAccess.get_file_as_bytes(dir + "/going.u8")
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
	terrain.data_directory = MAPS + map_name + "/terrain"
	add_child(terrain)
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
