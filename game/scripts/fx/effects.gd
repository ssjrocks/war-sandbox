# SPDX-License-Identifier: AGPL-3.0-or-later
class_name Effects
extends Node3D
## Short-lived effects driven by the simulation's events: muzzle flashes, gun smoke, dust, sparks,
## burning wrecks. Soft camera-facing quads in two MultiMeshes (additive light, blended smoke),
## refilled every frame from a list of live effects.

const MAX_EACH := 3000
const DUST_PER_FRAME := 40  ## caps small-arms ground puffs, the most numerous effect

var ammo_kinds: PackedStringArray
var is_vehicle_unit: Callable  ## func(unit: int) -> bool
var _light: Array[Dictionary] = []  ## {pos, t, life, s0, s1, col}
var _smoke: Array[Dictionary] = []
var _fires: Array[Dictionary] = []  ## {pos, t, life, next}
var _mm_light: MultiMesh
var _mm_smoke: MultiMesh
var _mm_clouds: MultiMesh  ## smoke screens from the simulation
var _flash: OmniLight3D
var _rng := RandomNumberGenerator.new()


func setup(p_ammo_kinds: PackedStringArray, p_is_vehicle_unit: Callable) -> void:
	ammo_kinds = p_ammo_kinds
	is_vehicle_unit = p_is_vehicle_unit
	_rng.seed = 7
	_mm_light = _make_mm(true)
	_mm_smoke = _make_mm(false)
	_mm_clouds = _make_mm(false)
	_flash = OmniLight3D.new()
	_flash.light_color = Color(1.0, 0.75, 0.45)
	_flash.omni_range = 40.0
	_flash.light_energy = 0.0
	add_child(_flash)


func _make_mm(additive: bool) -> MultiMesh:
	var quad := QuadMesh.new()
	var mat := StandardMaterial3D.new()
	mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	mat.vertex_color_use_as_albedo = true
	mat.transparency = BaseMaterial3D.TRANSPARENCY_ALPHA
	mat.blend_mode = BaseMaterial3D.BLEND_MODE_ADD if additive else BaseMaterial3D.BLEND_MODE_MIX
	mat.billboard_mode = BaseMaterial3D.BILLBOARD_ENABLED
	mat.billboard_keep_scale = true
	mat.albedo_texture = _soft_dot()
	mat.no_depth_test = false
	mat.depth_draw_mode = BaseMaterial3D.DEPTH_DRAW_DISABLED
	# Soft particles: fade where a puff meets the ground instead of a hard cut line.
	mat.proximity_fade_enabled = true
	mat.proximity_fade_distance = 3.0
	quad.material = mat
	var mm := MultiMesh.new()
	mm.transform_format = MultiMesh.TRANSFORM_3D
	mm.use_colors = true
	mm.mesh = quad
	var mmi := MultiMeshInstance3D.new()
	mmi.multimesh = mm
	mmi.custom_aabb = AABB(Vector3(-1e5, -1e4, -1e5), Vector3(2e5, 2e4, 2e5))
	mmi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	add_child(mmi)
	return mm


func _soft_dot() -> Texture2D:
	var g := Gradient.new()
	g.set_color(0, Color(1, 1, 1, 1))
	g.set_color(1, Color(1, 1, 1, 0))
	var t := GradientTexture2D.new()
	t.gradient = g
	t.fill = GradientTexture2D.FILL_RADIAL
	t.fill_from = Vector2(0.5, 0.5)
	t.fill_to = Vector2(1.0, 0.5)
	t.width = 64
	t.height = 64
	return t


## Turns a packed event list from WarSim.take_events() into effects.
func handle(events: PackedFloat32Array) -> void:
	var dust_budget := DUST_PER_FRAME
	var i := 0
	while i + 8 < events.size():
		var kind := int(events[i])
		var unit := int(events[i + 1])
		var pos := Vector3(events[i + 2], events[i + 3], events[i + 4])
		match kind:
			0:  # shot
				var big := _kind(int(events[i + 8])) != "ball"
				if big:
					_add(_light, pos, 0.12, 2.5, 4.0, Color(1.0, 0.8, 0.45, 1.0))
					_add(_smoke, pos, 3.0, 1.5, 8.0, Color(0.55, 0.53, 0.5, 0.55))
					_flash.global_position = pos
					_flash.light_energy = 8.0
				else:
					_add(_light, pos, 0.05, 0.35, 0.5, Color(1.0, 0.85, 0.5, 1.0))
			1:  # impact
				var code := int(events[i + 8])
				var big := _kind(int(events[i + 5])) != "ball"
				match code:
					0:
						if big:
							_add(_smoke, pos, 2.0, 2.0, 7.0, Color(0.42, 0.36, 0.28, 0.7))
						elif dust_budget > 0:
							dust_budget -= 1
							_add(_smoke, pos, 0.6, 0.3, 1.2, Color(0.5, 0.45, 0.36, 0.45))
					1:
						if dust_budget > 0:
							dust_budget -= 1
							_add(_smoke, pos, 0.4, 0.2, 0.6, Color(0.45, 0.4, 0.34, 0.35))
					2:
						_add(_light, pos, 0.2, 3.0, 1.0, Color(1.0, 0.9, 0.6, 1.0))
						_add(_smoke, pos, 1.5, 1.0, 4.0, Color(0.2, 0.2, 0.2, 0.6))
					3:
						_add(_light, pos, 0.08, 1.2 if big else 0.25, 0.2, Color(1.0, 0.95, 0.8, 1.0))
			3:  # high-explosive burst: flash, a thrown-up column of earth, a lingering dust cloud
				_add(_light, pos + Vector3(0, 1.0, 0), 0.15, 3.0, 9.0, Color(1.0, 0.75, 0.4, 1.0))
				for k in 3:
					var j := Vector3(_rng.randf_range(-1.5, 1.5), 0.0, _rng.randf_range(-1.5, 1.5))
					_add(_smoke, pos + j + Vector3(0, 2.0 + 2.5 * k, 0), 3.0 + k, 2.5, 7.0,
						Color(0.27, 0.22, 0.17, 0.95))
				_add(_smoke, pos + Vector3(0, 2.0, 0), 9.0, 6.0, 16.0, Color(0.42, 0.37, 0.3, 0.7))
				_flash.global_position = pos + Vector3(0, 2.0, 0)
				_flash.light_energy = 12.0
			5:  # a mine going off: anti-tank (code 1) like a heavy shell, anti-personnel a small burst
				var at := int(events[i + 8]) == 1
				var s := 1.0 if at else 0.4
				_add(_light, pos + Vector3(0, 0.5, 0), 0.12, 2.5 * s, 7.0 * s, Color(1.0, 0.75, 0.4, 1.0))
				for k in (3 if at else 1):
					var j := Vector3(_rng.randf_range(-1.0, 1.0), 0.0, _rng.randf_range(-1.0, 1.0)) * s
					_add(_smoke, pos + j + Vector3(0, (2.0 + 2.5 * k) * s, 0), 3.0 + k, 2.5 * s, 7.0 * s,
						Color(0.27, 0.22, 0.17, 0.95))
				_add(_smoke, pos + Vector3(0, 1.5, 0), 6.0 * s + 2.0, 4.0 * s, 12.0 * s, Color(0.42, 0.37, 0.3, 0.7))
				_flash.global_position = pos + Vector3(0, 1.5, 0)
				_flash.light_energy = 10.0 * s
			2:  # out of action; for vehicles code 1 abandoned, 2 burning, 3 catastrophic
				var how := int(events[i + 8])
				if is_vehicle_unit.call(unit) and how >= 2:
					_add(_light, pos + Vector3(0, 1.5, 0), 0.4, 6.0, 2.0, Color(1.0, 0.6, 0.25, 1.0))
					add_fire(pos)
				if how == 3:
					# Ammunition detonation: a big flash and a column of dark smoke.
					_add(_light, pos + Vector3(0, 3.0, 0), 0.6, 8.0, 18.0, Color(1.0, 0.7, 0.35, 1.0))
					_add(_smoke, pos + Vector3(0, 6.0, 0), 12.0, 6.0, 22.0, Color(0.12, 0.11, 0.1, 0.75))
					_flash.global_position = pos + Vector3(0, 3.0, 0)
					_flash.light_energy = 20.0
		i += 9


## Draws the simulation's smoke screens: [x, y, z, radius] per cloud (WarSim.smoke_clouds()), each as
## a cluster of soft grey puffs that drift a little.
func update_clouds(clouds: PackedFloat32Array, time: float) -> void:
	const PUFFS := 9
	var n := clouds.size() / 4
	_mm_clouds.instance_count = n * PUFFS
	for c in n:
		var centre := Vector3(clouds[c * 4], clouds[c * 4 + 1], clouds[c * 4 + 2])
		var r: float = clouds[c * 4 + 3]
		for k in PUFFS:
			# Fixed spread per puff (golden-angle spiral), slow drift.
			var a := k * 2.39996 + c * 1.3
			var d := r * 0.55 * sqrt((k + 0.5) / PUFFS)
			var drift := Vector3(sin(time * 0.05 + k), 0.0, cos(time * 0.04 + k)) * 1.5
			var p := centre + Vector3(cos(a) * d, (k % 3 - 1) * r * 0.18, sin(a) * d) + drift
			_mm_clouds.set_instance_transform(c * PUFFS + k, Transform3D(Basis.from_scale(Vector3.ONE * r * 1.15), p))
			_mm_clouds.set_instance_color(c * PUFFS + k, Color(0.74, 0.74, 0.72, 0.5))


## A wreck burning at `pos` (ground level) for `life` seconds.
func add_fire(pos: Vector3, life := 120.0) -> void:
	_fires.append({"pos": pos + Vector3(0, 1.8, 0), "t": 0.0, "life": life, "next": 0.0})


func _kind(ammo: int) -> String:
	return ammo_kinds[ammo] if ammo >= 0 and ammo < ammo_kinds.size() else "ball"


func _add(list: Array[Dictionary], pos: Vector3, life: float, s0: float, s1: float, col: Color) -> void:
	if list.size() >= MAX_EACH:
		return
	list.append({"pos": pos, "t": 0.0, "life": life, "s0": s0, "s1": s1, "col": col,
		"drift": Vector3(_rng.randf_range(-0.3, 0.3), _rng.randf_range(0.2, 0.8), _rng.randf_range(-0.3, 0.3))})


## Advances effects by `dt` seconds of game time and redraws them.
func update(dt: float) -> void:
	for f in _fires:
		f["t"] += dt
		f["next"] -= dt
		if f["next"] <= 0.0 and f["t"] < f["life"]:
			f["next"] = 0.35
			var p: Vector3 = f["pos"] + Vector3(_rng.randf_range(-0.8, 0.8), 0, _rng.randf_range(-0.8, 0.8))
			_add(_light, p, 0.6, 1.6, 0.6, Color(1.0, 0.5, 0.15, 0.9))
			_add(_smoke, p + Vector3(0, 1.5, 0), 9.0, 2.0, 12.0, Color(0.1, 0.1, 0.1, 0.5))
	_fires = _fires.filter(func(f: Dictionary) -> bool: return f["t"] < f["life"])
	_flash.light_energy = maxf(0.0, _flash.light_energy - dt * 60.0)
	_draw(_light, _mm_light, dt, 0.0)
	_draw(_smoke, _mm_smoke, dt, 1.6)


func _draw(list: Array[Dictionary], mm: MultiMesh, dt: float, rise: float) -> void:
	var keep: Array[Dictionary] = []
	for e in list:
		e["t"] += dt
		if e["t"] < e["life"]:
			keep.append(e)
	list.assign(keep)
	mm.instance_count = list.size()
	for k in list.size():
		var e: Dictionary = list[k]
		var f: float = e["t"] / e["life"]
		var s: float = lerpf(e["s0"], e["s1"], sqrt(f))
		var p: Vector3 = e["pos"] + (e["drift"] as Vector3) * rise * e["t"]
		mm.set_instance_transform(k, Transform3D(Basis.from_scale(Vector3.ONE * s), p))
		var c: Color = e["col"]
		c.a *= 1.0 - f
		mm.set_instance_color(k, c)
