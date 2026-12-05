# SPDX-License-Identifier: AGPL-3.0-or-later
extends SceneTree
## GDScript unit tests, no add-ons needed:  godot --headless --path game --script res://tests/run_tests.gd
## Prints one line per failure and "TESTS OK n" / "TESTS FAILED"; exit code 0 / 1.

const AppReportsScript := preload("res://scripts/app/appreports.gd")

var _failures := 0
var _count := 0


func _initialize() -> void:
	_test_version_compare()
	_test_crash_dump_linux()
	_test_crash_dump_windows()
	_test_no_crash_dump()
	_test_crash_dump_godot47()
	_test_update_signature()
	_test_expected_sha256()
	_test_map_dressing()
	_test_far_terrain()
	_test_bundled_maps()
	_test_bundled_battles()
	_test_wire_and_ditch()
	print("TESTS OK %d" % _count if _failures == 0 else "TESTS FAILED %d of %d" % [_failures, _count])
	quit(0 if _failures == 0 else 1)


func _check(cond: bool, what: String) -> void:
	_count += 1
	if not cond:
		_failures += 1
		printerr("FAIL: " + what)


func _test_version_compare() -> void:
	_check(UpdateCheck.is_newer("0.0.2", "0.0.1"), "0.0.2 > 0.0.1")
	_check(UpdateCheck.is_newer("v0.1.0", "0.0.9"), "v0.1.0 > 0.0.9")
	_check(UpdateCheck.is_newer("1.0.0", "0.10.0"), "1.0.0 > 0.10.0")
	_check(not UpdateCheck.is_newer("0.0.1", "0.0.1"), "equal is not newer")
	_check(not UpdateCheck.is_newer("0.0.1", "0.0.2"), "older is not newer")
	_check(UpdateCheck.is_newer("0.1.0", "0.1.0-dev.abc1234"), "release beats its own dev build")
	_check(not UpdateCheck.is_newer("0.1.0-dev.x", "0.1.0"), "dev build doesn't beat release")
	_check(UpdateCheck.is_newer("0.0.10", "0.0.9"), "numeric, not string, compare")


func _test_crash_dump_linux() -> void:
	var log_text := """Godot Engine v4.7.2.stable.official - https://godotengine.org
some line
================================================================
handle_crash: Program crashed with signal 11
Engine version: Godot Engine v4.7.2.stable.official (ed1daf0bf)
Dumping the backtrace. Please include this when reporting the bug to the project developer.
[1] /lib/x86_64-linux-gnu/libc.so.6(+0x45330) [0x7f00000045330] (??:0)
[2] /home/u/war-sandbox/libwarsim_gdext.linux.release.x86_64.so(warsim_step+0x1f) [0x7f1] (??:0)
[3] ./war-sandbox.x86_64() [0x4a5b] (??:0)
-- END OF C++ BACKTRACE --
================================================================
"""
	var d: Dictionary = AppReportsScript.parse_crash_dump(log_text)
	_check(not d.is_empty(), "linux dump found")
	_check(String(d.get("type", "")).begins_with("NativeCrash (signal 11"), "signal in type: %s" % d.get("type"))
	var stack := String(d.get("stack", ""))
	_check(stack.contains("\tat warsim_step(libwarsim_gdext.linux.release.x86_64.so)"), "named frame")
	_check(stack.contains("\tat ?(libc.so.6)"), "unnamed frame keeps module")


func _test_crash_dump_windows() -> void:
	var log_text := """CrashHandlerException: Program crashed
Engine version: Godot Engine v4.7.2.stable.official (ed1daf0bf)
Dumping the backtrace. Please include this when reporting the bug to the project developer.
[0] warsim_gdext.windows.release.x86_64.dll(foo+0x10)
[1] war-sandbox.exe
-- END OF C++ BACKTRACE --
"""
	var d: Dictionary = AppReportsScript.parse_crash_dump(log_text)
	_check(not d.is_empty(), "windows dump found")
	_check(String(d.get("stack", "")).contains("\tat foo(warsim_gdext.windows.release.x86_64.dll)"), "windows frame")


## Pins the key built into the updater to the real signing key: this signature was made with the
## private key (kept outside the repo) over the text below. If it stops verifying, the embedded
## public key no longer matches and no release could be installed.
func _test_update_signature() -> void:
	var data := "war-sandbox update key check\n".to_utf8_buffer()
	var sig := Marshalls.base64_to_raw("MEYCIQDSipgK7HVIMFaJowmmg6/4RmwHE4mS+KFaKozOEs8CGwIhAOXp6ElBOzTRh4JbZsp0omIt40F06yCD5n4JTiyxknlC")
	_check(Updater.signature_ok(data, sig), "embedded public key matches the signing key")
	var tampered := data.duplicate()
	tampered[0] = tampered[0] ^ 1
	_check(not Updater.signature_ok(tampered, sig), "tampered data is rejected")
	_check(not Updater.signature_ok(data, PackedByteArray()), "missing signature is rejected")


func _test_expected_sha256() -> void:
	var sums := "%s  war-sandbox-0.0.3-linux-x86_64.tar.gz\n%s  war-sandbox-0.0.3-windows-x86_64.zip\n" % ["a".repeat(64), "B".repeat(64)]
	_check(Updater.expected_sha256(sums, "war-sandbox-0.0.3-linux-x86_64.tar.gz") == "a".repeat(64), "sums lookup")
	_check(Updater.expected_sha256(sums, "war-sandbox-0.0.3-windows-x86_64.zip") == "b".repeat(64), "sums lowercased")
	_check(Updater.expected_sha256(sums, "other.zip").is_empty(), "unknown file has no sum")


## Lines from a real Godot 4.7.2 crash dump (Spike A, 2026-12-03).
func _test_crash_dump_godot47() -> void:
	var log_text := """================================================================
handle_crash: Program crashed with signal 11
Engine version: Godot Engine v4.7.2.stable.official (ed1daf0bf001b61586d9930840f2f1394092c079)
Dumping the backtrace. Please include this when reporting the bug on: https://github.com/godotengine/godot/issues
Load address: 400000

[1] 7a517bc45cb0 (libc.so.6+45cb0) - /usr/lib/x86_64-linux-gnu/libc.so.6(+0x45cb0) [0x7a517bc45cb0]
[2] 7a51704c357e (libstdc++.so.6+c357e) - std::rethrow_exception(std::__exception_ptr::exception_ptr)
[3] 7a510eee90fb (libGodot3DTiles.linux.template_release.x86_64.so+8e90fb) - /x/bin/libGodot3DTiles.linux.template_release.x86_64.so(+0x8e90fb) [0x7a510eee90fb
[28] 42c157 (main+2c157) - godot() [0x42c157]
-- END OF C++ BACKTRACE --
"""
	var d: Dictionary = AppReportsScript.parse_crash_dump(log_text)
	var stack := String(d.get("stack", ""))
	_check(stack.contains("\tat +45cb0(libc.so.6)"), "path-only frame keeps module offset")
	_check(stack.contains("\tat std::rethrow_exception(libstdc++.so.6)"), "symbol frame")
	_check(stack.contains("\tat +8e90fb(libGodot3DTiles.linux.template_release.x86_64.so)"), "truncated path frame")
	_check(stack.contains("\tat +2c157(main)"), "main executable frame")
	_check(not stack.contains("7a517bc45cb0("), "no raw addresses as names")


func _test_no_crash_dump() -> void:
	_check(AppReportsScript.parse_crash_dump("normal log\nERROR: something\n").is_empty(), "no dump in normal log")


## Trees and buildings for the bundled map: everything in its lists is placed, on the ground.
func _test_map_dressing() -> void:
	var data := BattleMap.load_data("suwalki_4km")
	if data.is_empty():
		_check(false, "map suwalki_4km loads")
		return
	var meta: Dictionary = data["meta"]
	var d := MapDressing.new()
	d.build(BattleMap.MAPS + "suwalki_4km", meta, data["heights"])
	_check(d.tree_count == int(meta["trees"]["count"]) and d.tree_count > 10000,
		"every tree placed (%d of %d)" % [d.tree_count, int(meta["trees"]["count"])])
	var feats: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(BattleMap.MAPS + "suwalki_4km/features.json"))
	var footprints := 0
	for b in feats["buildings"]:
		footprints += int((b["points"] as Array).size() >= 4)
	_check(d.building_count == footprints and d.building_count > 2000,
		"every footprint built (%d of %d)" % [d.building_count, footprints])
	var w := int(meta["width"])
	var cell := float(meta["cell_m"])
	var x := float(meta["origin_x"]) + 100.0 * cell
	var z := float(meta["origin_z"]) + 200.0 * cell
	_check(is_equal_approx(d.ground(x, z), (data["heights"] as PackedFloat32Array)[200 * w + 100]),
		"ground() reads the height grid")
	# A building's walls start at or below the ground under every corner (no gap on a slope).
	var b0: Dictionary = feats["buildings"][0]
	var lowest := INF
	for p in b0["points"]:
		lowest = minf(lowest, d.ground(float(p[0]), float(p[1])))
	var meshes := d.find_children("*", "MeshInstance3D", false, false)
	var bottom := INF
	for m in meshes:
		bottom = minf(bottom, (m as MeshInstance3D).get_aabb().position.y)
	_check(bottom <= lowest, "buildings sink into the ground, not float (%.1f <= %.1f)" % [bottom, lowest])
	# Roads for vehicles and every bridge; water areas with a level and rivers 3 m or wider; every barrier.
	# (Ways that run off the map count when they have a point on it.)
	var roads := 0
	var bridges := 0
	for r in feats["roads"]:
		var is_bridge: bool = r.get("bridge", false)
		var on_map := false
		for q in r["points"]:
			on_map = on_map or d._on_map(Vector2(float(q[0]), float(q[1])))
		if (MapDressing.ROAD_KINDS.has(r["kind"]) or is_bridge) and (r["points"] as Array).size() >= 2 and on_map:
			roads += 1
			bridges += int(is_bridge)
	_check(absi(d.road_count - roads) <= 2 and roads > 300 and d.bridge_count == bridges and bridges > 0,
		"every road and bridge laid (%d of %d, bridges %d of %d)" % [d.road_count, roads, d.bridge_count, bridges])
	var water := 0
	for wa in feats["water"]:
		water += int(wa.has("level") and (wa["points"] as Array).size() >= 4)
	for r in feats["waterways"]:
		water += int(float(r.get("width", 0.0)) >= 3.0)
	_check(d.water_count == water and water > 0, "every lake, pond and river (%d of %d)" % [d.water_count, water])
	_check(d.barrier_count == (feats["barriers"] as Array).size(), "every wall, fence and hedge")
	_check(d.pylon_count >= 5, "pylons along the power lines on the map (%d)" % d.pylon_count)
	# Water lies no higher than its shore's lowest point (no slab floating over dry land).
	var floating := 0
	for wa in feats["water"]:
		if not wa.has("level"):
			continue
		var shore := INF
		for q in wa["points"]:
			shore = minf(shore, d.ground(float(q[0]), float(q[1])))
		floating += int(float(wa["level"]) > shore + 0.5)  # 0.25 m, plus nearest vs bilinear ground
	_check(floating == 0, "water levels sit at their shores (%d too high)" % floating)
	d.free()


## Every map the game ships loads whole: heights (rebuilt from its regions) and the sim's layers, a place for the credits, all
## its Terrain3D regions, its far terrain, and its trees and buildings.
func _test_bundled_maps() -> void:
	var names := PackedStringArray()
	for n in DirAccess.get_directories_at(BattleMap.MAPS):
		if FileAccess.file_exists(BattleMap.MAPS + n + "/meta.json"):
			names.append(n)
	_check(names.size() >= 3, "three or more maps ship (%s)" % ", ".join(names))
	for n in names:
		var data := BattleMap.load_data(n)
		if data.is_empty():
			_check(false, "map %s loads" % n)
			continue
		var meta: Dictionary = data["meta"]
		_check(data.has("obstacles") and data.has("going"), "%s has obstacles and going" % n)
		# The game reads its heights from the regions; they must be mapforge's heights.f32 exactly
		# (the file stays in the repo for the tools, the release leaves it out).
		var raw := FileAccess.get_file_as_bytes(BattleMap.MAPS + n + "/heights.f32")
		_check(raw.size() == 0 or raw == data["heights"].to_byte_array(), "%s heights from its regions are heights.f32" % n)
		_check(not BattleMap.has_map("no_such_map") and BattleMap.has_map(n), "has_map knows %s" % n)
		_check(String(meta.get("place", "")) != "" and BattleMap.credits(meta).begins_with("Map: " + meta["place"]),
			"%s credits say where it is" % n)
		var regions := 0
		for f in DirAccess.get_files_at(BattleMap.MAPS + n + "/terrain"):
			regions += int(f.get_extension() == "res")
		var side := roundi(float(meta["size_m"]) / (1024.0 * float(meta["cell_m"])))
		_check(regions == side * side, "%s has all %d terrain regions (%d)" % [n, side * side, regions])
		var f := FarTerrain.new()
		_check(f.build(BattleMap.MAPS + n, meta) and f.cells_drawn > 0, "%s far terrain builds" % n)
		f.free()
		var d := MapDressing.new()
		d.build(BattleMap.MAPS + n, meta, data["heights"])
		_check(d.tree_count == int(meta["trees"]["count"]) and d.building_count > 1000 and d.road_count > 300,
			"%s dressed (%d trees, %d buildings, %d roads)" % [n, d.tree_count, d.building_count, d.road_count])
		if n == "suwalki_4km":
			_test_trench_clears_trees(d)
		d.free()



## The Battles window's lists: every bundled battle parses, is on a map that ships, and has a name and
## a description; every map that ships is listed.
func _test_bundled_battles() -> void:
	var maps := {}
	for m in BattleMap.bundled_maps():
		maps[m["name"]] = m
	_check(maps.size() == DirAccess.get_directories_at(BattleMap.MAPS).size(), "every map folder is listed (%s)" % ", ".join(maps.keys()))
	var battles := SandboxUi.bundled_battles()
	var files := 0
	for f in DirAccess.get_files_at(SandboxUi.BUNDLED_SCENARIOS):
		files += int(f.ends_with(".json"))
	_check(battles.size() == files and files >= 5, "every bundled battle is listed (%d of %d)" % [battles.size(), files])
	var seen := {}
	for b in battles:
		_check(maps.has(b["map"]), "%s is on a map that ships (%s)" % [b["path"].get_file(), b["map"]])
		_check(String(b["description"]).length() > 40 and not seen.has(b["name"]), "%s has its own name and a description" % b["path"].get_file())
		seen[b["name"]] = true



## Barbed wire stands in stretches between pickets along its line; an anti-tank ditch is dug 3 m into the
## simulation's ground; the works editor describes both.
func _test_wire_and_ditch() -> void:
	var s: RefCounted = ClassDB.instantiate("WarSim")
	s.load_catalogue(CatalogueFiles.read_all())
	var h := PackedFloat32Array()
	h.resize(201 * 201)
	h.fill(100.0)
	s.create_world(h, 201, 201, 2.0, -200.0, -200.0, 1)
	var problem: String = s.set_works(JSON.stringify([
		{"kind": "wire", "line": [[-100, 0], [0, 0], [10, 50]]},
		{"kind": "ditch", "line": [[-100, 80], [100, 80]], "depth_m": 3.0}]))
	_check(problem == "", "wire and a ditch go on the map (%s)" % problem)
	var wv := WorksView.new()
	wv.setup(s, null, null, null)
	# 100 m (34 stretches, the last cut short) and 51 m (17).
	_check(wv.wire_sections == 34 + 17, "the wire stands in 3 m stretches (%d)" % wv.wire_sections)
	_check(absf(float(s.height_at(0.0, 80.0)) - 97.0) < 0.01, "the ditch is 3 m deep (%.2f)" % s.height_at(0.0, 80.0))
	var we := WorksEditor.new()
	_check(we.describe({"kind": "wire", "line": [[0, 0], [30, 40]]}) == "Barbed wire, 50 m"
		and we.describe({"kind": "ditch", "line": [[0, 0], [0, 120]], "depth_m": 3.0}) == "Anti-tank ditch, 120 m long, 3.0 m deep",
		"the works editor describes wire and ditches")
	_check(WorksEditor.KINDS.size() == WorksEditor.TOOLS.size() and WorksEditor.KINDS.size() == WorksEditor.NUMBERS.size(),
		"every kind of work has a tool and its number")
	wv.free()
	we.free()


## A trench dug through a tree takes it out of the dressing, and only trees that close to it; taking the
## trench away puts them back. (Headless, a MultiMesh keeps no transforms to look at: the screenshot
## checks how it looks.)
func _test_trench_clears_trees(d: MapDressing) -> void:
	var tree := Vector2(d._tree_data[0], d._tree_data[1])
	var line := PackedVector2Array([tree - Vector2(30, 0), tree + Vector2(30, 0)])
	var out := d.set_cleared([line] as Array[PackedVector2Array], PackedFloat32Array([2.0]))
	var near := 0
	for k in d._tree_data.size() / 3:
		var p := Vector2(d._tree_data[k * 3], d._tree_data[k * 3 + 1])
		near += int(absf(p.y - tree.y) <= 2.0 and absf(p.x - tree.x) <= 30.0)
	_check(out >= 1 and d._cleared.has(0) and out == near, "a trench through a tree takes out the trees in it (%d of %d)" % [out, near])
	_check(d.set_cleared([] as Array[PackedVector2Array], PackedFloat32Array()) == 0 and d._cleared.is_empty(),
		"and without the trench they stand again")


func _test_far_terrain() -> void:
	var data := BattleMap.load_data("suwalki_4km")
	if data.is_empty():
		_check(false, "map suwalki_4km loads")
		return
	var meta: Dictionary = data["meta"]
	var heights: PackedFloat32Array = data["heights"]
	var f := FarTerrain.new()
	_check(f.build(BattleMap.MAPS + "suwalki_4km", meta), "far terrain builds")
	var n := int(meta["far"]["width"])
	_check(f.cells_drawn > 0 and f.collar_width > 0, "far grid and collar drawn (%d cells)" % f.cells_drawn)
	_check(f.mesh.get_surface_count() == 2, "the skirt in a surface of its own")
	var arrays := f.mesh.surface_get_arrays(0)
	var verts: PackedVector3Array = arrays[Mesh.ARRAY_VERTEX]
	var idx: PackedInt32Array = arrays[Mesh.ARRAY_INDEX]
	# Nothing of it stands over the map: every point of it on the map (corners and the middle of each
	# triangle) is under the map's own ground.
	var size := float(meta["size_m"])
	var x0 := float(meta["origin_x"])
	var z0 := float(meta["origin_z"])
	var x1 := x0 + size - float(meta["cell_m"])
	var z1 := z0 + size - float(meta["cell_m"])
	var above := 0
	var on_map := 0
	var down := 0
	for t in range(0, idx.size(), 3):
		var a := verts[idx[t]]
		var b := verts[idx[t + 1]]
		var c := verts[idx[t + 2]]
		down += int((b - a).cross(c - a).y > 0.0)
		for p in [a, b, c, (a + b + c) / 3.0, (a + b) / 2.0]:
			var v: Vector3 = p
			if v.x >= x0 and v.x <= x1 and v.z >= z0 and v.z <= z1:
				on_map += 1
				above += int(v.y > FarTerrain._ground(meta, heights, v.x, v.z) - 0.05)
	_check(on_map > 0 and above == 0, "under the map's ground where they overlap (%d of %d above)" % [above, on_map])
	_check(down == 0, "every triangle faces up (%d don't)" % down)
	# No cracks: an edge used by one triangle only lies on the far grid's rim (the skirt is a surface
	# of its own) or the collar's inner rim; everywhere else two triangles share it.
	var uses := {}
	for t in range(0, idx.size(), 3):
		for e in 3:
			var p0 := idx[t + e]
			var p1 := idx[t + (e + 1) % 3]
			var key := mini(p0, p1) * 4194304 + maxi(p0, p1)
			uses[key] = int(uses.get(key, 0)) + 1
	var once := 0
	var more := 0
	for k in uses:
		once += int(uses[k] == 1)
		more += int(uses[k] > 2)
	var cw := f.collar_width
	var band := roundi(float(meta["far"]["collar"]["band_m"]) / float(meta["far"]["collar"]["cell_m"]))
	var rims := 4 * (n - 1) + 4 * (cw - 1 - 2 * band)
	_check(once == rims and more == 0, "watertight: %d open edges (rims %d), %d shared by 3+" % [once, rims, more])
	f.free()
