# SPDX-License-Identifier: AGPL-3.0-or-later
extends SceneTree
## Spike A: lists what the 3D Tiles plugin registers in Godot.

func _initialize() -> void:
	for cls in ["CesiumGeoreference", "Cesium3DTileset", "CesiumGDConfig", "CesiumDataSource"]:
		if not ClassDB.class_exists(cls):
			print("MISSING ", cls)
			continue
		var props := []
		for p in ClassDB.class_get_property_list(cls, true):
			if p["usage"] & PROPERTY_USAGE_EDITOR:
				props.append("%s:%s" % [p["name"], type_string(p["type"])])
		var methods := []
		for m in ClassDB.class_get_method_list(cls, true):
			methods.append(m["name"])
		var consts := ClassDB.class_get_integer_constant_list(cls, true)
		print("CLASS %s (%s)\n  props: %s\n  methods: %s\n  consts: %s" % [
			cls, ClassDB.get_parent_class(cls), ", ".join(props), ", ".join(methods), ", ".join(consts)])
	quit(0)
