# SPDX-License-Identifier: AGPL-3.0-or-later
class_name CatalogueFiles
## Reads res://data/catalogue/<kind>/*.json into the shape WarSim.load_catalogue() takes:
## {kind: [[file_name, json_text], ...]}.

const ROOT := "res://data/catalogue/"
const KINDS := ["ammo", "weapons", "factions", "units", "orbats"]


static func read_all() -> Dictionary:
	var out := {}
	for kind in KINDS:
		var list := []
		var dir: String = ROOT + kind
		for f in DirAccess.get_files_at(dir):
			if f.ends_with(".json"):
				list.append(PackedStringArray([f, FileAccess.get_file_as_string(dir.path_join(f))]))
		out[kind] = list
	return out
