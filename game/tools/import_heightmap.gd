# SPDX-License-Identifier: AGPL-3.0-or-later
extends SceneTree
## Imports a mapforge heightmap (heights.f32 + meta.json) into Terrain3D region files.
##
##   godot --headless --path game --script res://tools/import_heightmap.gd -- \
##       --in=../build/maps/NAME --out=res://maps/NAME [--region-size=1024]
##
## Writes <out>/terrain/ (Terrain3D regions) plus copies of meta.json and heights.f32 (the sim
## loads the same heights), then checks Terrain3D's heights against mapforge's check points.
## A colour.png beside the heights (mapforge's ground.py) becomes the terrain's colour map. --in and
## --out may be the same folder (re-importing a map in place).


func _initialize() -> void:
	# A script error stops this function before quit(), which would leave Godot idling forever.
	create_timer(900.0).timeout.connect(func() -> void: _fail("watchdog: no result after 900 s"))
	_run()


func _run() -> void:
	var args := {}
	for a in OS.get_cmdline_user_args():
		var kv := a.trim_prefix("--").split("=", true, 1)
		args[kv[0]] = kv[1] if kv.size() > 1 else ""
	var src: String = args.get("in", "")
	var out: String = args.get("out", "")
	if src.is_empty() or out.is_empty():
		_fail("usage: --in=<mapforge output dir> --out=res://maps/<name>")
		return
	if src.is_relative_path():
		src = ProjectSettings.globalize_path("res://").path_join(src).simplify_path()

	var meta: Variant = JSON.parse_string(FileAccess.get_file_as_string(src.path_join("meta.json")))
	if not meta is Dictionary:
		_fail("can't read %s/meta.json" % src)
		return
	var w := int(meta["width"])
	var d := int(meta["depth"])
	var cell := float(meta["cell_m"])
	var bytes := FileAccess.get_file_as_bytes(src.path_join("heights.f32"))
	if bytes.size() != w * d * 4:
		_fail("heights.f32 has %d bytes, expected %d" % [bytes.size(), w * d * 4])
		return

	var t0 := Time.get_ticks_msec()
	var img := Image.create_from_data(w, d, false, Image.FORMAT_RF, bytes)
	var terrain := Terrain3D.new()
	terrain.vertex_spacing = cell
	root.add_child(terrain)
	await process_frame  # Terrain3D creates its data object once it has been in the tree a frame
	if terrain.data == null:
		_fail("Terrain3D has no data object")
		return
	# Setting Terrain3D.region_size directly is ignored; the data object owns the size.
	terrain.data.change_region_size(int(args.get("region-size", "1024")))
	var images: Array[Image] = []
	images.resize(Terrain3DRegion.TYPE_MAX)
	images[Terrain3DRegion.TYPE_HEIGHT] = img
	var colour_path := src.path_join("colour.png")
	if FileAccess.file_exists(colour_path):
		var colour := Image.load_from_file(colour_path)
		if colour == null or colour.get_width() != w or colour.get_height() != d:
			_fail("colour.png must be %d x %d" % [w, d])
			return
		colour.convert(Image.FORMAT_RGBA8)
		images[Terrain3DRegion.TYPE_COLOR] = colour
	terrain.data.import_images(images, Vector3(float(meta["origin_x"]), 0.0, float(meta["origin_z"])), 0.0, 1.0)

	var out_abs := ProjectSettings.globalize_path(out)
	DirAccess.make_dir_recursive_absolute(out_abs.path_join("terrain"))
	terrain.data.save_directory(out.path_join("terrain"))
	if src.simplify_path() != out_abs.simplify_path():
		for f in ["meta.json", "heights.f32"]:
			DirAccess.copy_absolute(src.path_join(f), out_abs.path_join(f))

	var worst := 0.0
	for c in meta["checks"]:
		var h: float = terrain.data.get_height(Vector3(c["x"], 0.0, c["z"]))
		worst = maxf(worst, absf(h - float(c["h"])))
	print("IMPORT OK %s: %d regions of %.0f m, worst check difference %.4f m, %d ms" % [
		meta["name"], terrain.data.get_region_count(), terrain.region_size * terrain.vertex_spacing,
		worst, Time.get_ticks_msec() - t0])
	quit(0 if worst < 0.01 else 1)


func _fail(msg: String) -> void:
	printerr("IMPORT FAIL: " + msg)
	quit(1)
