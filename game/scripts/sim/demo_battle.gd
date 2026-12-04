# SPDX-License-Identifier: AGPL-3.0-or-later
class_name DemoBattle
extends RefCounted
## The battle the sandbox starts with, read from a scenario file (forces, positions, orders): a US
## rifle platoon and two Abrams against a Russian motor rifle platoon (dismounted) and two T-90M on
## an open slope west of Sejny (site chosen with tools/mapforge/find_battle_site.py). The headless
## runner plays the same file (`cargo run -p warsim --bin battle`).

const SCENARIO := "res://data/scenarios/demo_sejny.json"
## Camera framing for the demo's layout: infantry lines 250 m east and west of the centre, tanks
## 400 m out and 60 m to the side.
const INFANTRY_X := 250.0
const TANK_X := 400.0
const TANK_Z := 60.0

static var _data := {}


static func data() -> Dictionary:
	if _data.is_empty():
		var parsed: Variant = JSON.parse_string(FileAccess.get_file_as_string(SCENARIO))
		_data = parsed if parsed is Dictionary else {}
	return _data


## The scenario's centre (where cameras look first), on the ground plane.
static func centre() -> Vector3:
	var c: Array = data().get("centre", [0.0, 0.0])
	return Vector3(float(c[0]), 0.0, float(c[1]))


## Spawns the scenario's forces into the sim; returns problems (empty when it worked).
static func spawn(s: RefCounted, path := SCENARIO) -> PackedStringArray:
	var errs: PackedStringArray = s.spawn_scenario(FileAccess.get_file_as_string(path))
	for e in errs:
		push_error("scenario %s: %s" % [path, e])
	return errs
