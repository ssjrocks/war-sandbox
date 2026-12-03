# SPDX-License-Identifier: AGPL-3.0-or-later
extends SceneTree
## Runs the demo battle headlessly and prints a timeline: shots, kills and who is still alive every
## few seconds, Used to tune the demo layout.
##   godot --headless --path game --script res://tools/demo_trace.gd -- [--seconds=180] [--every=10]
##       [--infantry-x=M] [--tank-x=M] [--centre=X,Z]


func _init() -> void:
	create_timer(120.0).timeout.connect(func() -> void:
		printerr("watchdog: no result after 120 s")
		quit(1))
	var opts := {}
	for a in OS.get_cmdline_user_args():
		var kv := a.trim_prefix("--").split("=", true, 1)
		opts[kv[0]] = kv[1] if kv.size() > 1 else ""
	var seconds := float(opts.get("seconds", "180"))
	var every := float(opts.get("every", "10"))
	var data := BattleMap.load_data("suwalki_4km")
	var s: RefCounted = ClassDB.instantiate("WarSim")
	var errs: PackedStringArray = s.load_catalogue(CatalogueFiles.read_all())
	if not errs.is_empty():
		printerr("catalogue: ", errs)
	var meta: Dictionary = data["meta"]
	s.create_world(data["heights"], int(meta["width"]), int(meta["depth"]), float(meta["cell_m"]),
		float(meta["origin_x"]), float(meta["origin_z"]), 1)
	var centre := DemoBattle.CENTRE
	if opts.has("centre"):
		var c: PackedStringArray = String(opts["centre"]).split(",")
		centre = Vector3(float(c[0]), 0, float(c[1]))
	DemoBattle.spawn(s, float(opts.get("infantry-x", DemoBattle.INFANTRY_X)), float(opts.get("tank-x", DemoBattle.TANK_X)), centre)
	var types: PackedInt32Array = s.unit_types()
	var names := []
	for i in s.type_count():
		names.append(s.type_info(i)["id"])
	var ticks_per := int(round(every / s.tick_seconds()))
	var t := 0.0
	while t < seconds:
		s.step(ticks_per)
		t += every
		var st: Dictionary = s.stats()
		var pos: PackedVector3Array = s.unit_positions()
		var alive: PackedByteArray = s.unit_alive()
		var aims: PackedVector3Array = s.unit_aims(0)
		var tanks := PackedStringArray()
		var inf_x := [[], []]
		var teams: PackedByteArray = s.unit_teams()
		for i in pos.size():
			if String(names[types[i]]).begins_with("m1") or String(names[types[i]]).begins_with("t_"):
				tanks.append("%s@%.0f,%.0f%s%s" % [names[types[i]], pos[i].x, pos[i].z,
					"" if alive[i] else " DEAD", " aim" if aims[i] != Vector3.INF else ""])
			elif alive[i]:
				inf_x[teams[i]].append(pos[i].x)
		var mean := func(a: Array) -> float:
			var m := 0.0
			for v in a:
				m += v
			return m / maxf(1, a.size())
		print("t=%3.0f shots=%d hits=%d kills=%d pens=%d blue=%d red=%d inf_x blue %.0f red %.0f | %s" % [
			t, st["shots"], st["hits"], st["kills"], st["penetrations"], s.alive_count(0), s.alive_count(1),
			mean.call(inf_x[0]), mean.call(inf_x[1]), "  ".join(tanks)])
	quit(0)
