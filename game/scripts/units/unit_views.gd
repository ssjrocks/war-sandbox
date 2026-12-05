# SPDX-License-Identifier: AGPL-3.0-or-later
class_name UnitViews
extends Node3D
## Draws the simulation's units. Soldiers: animated bodies (SoldierRig) for the ones nearest the
## camera, coloured capsules in one MultiMesh for the rest. Vehicles: their model (by the
## catalogue's model id), sitting on the slope, turret and gun aimed where the simulation aims, a
## team marker above, blackened when destroyed. Map markers (dots for soldiers, diamonds for
## vehicles) keep every unit visible from afar.

const SOLDIER_HEIGHT := 1.8
const PRONE_HEIGHT := 0.3  ## capsule radius: lying on the ground
const MODELS := "res://assets/models/standins/%s.glb"
const TEAM_COLOURS := [Color(0.25, 0.45, 0.95), Color(0.9, 0.25, 0.2)]
const MARKER_SHADER := preload("res://scripts/units/unit_marker.gdshader")
const MAX_RIGS := 250  ## animated soldiers at once
const RIG_RADIUS := 600.0  ## metres from the camera; beyond, soldiers are a few pixels tall
const RIG_REFRESH_MS := 200

var sim: Object
var height_at: Callable
var type_infos: Array[Dictionary] = []
var soldiers: MultiMesh
var vehicles := {}  ## unit index -> {node, rig, dead}
var _vehicle_ids: PackedInt32Array = []
var _known_units := 0
var _wreck_material: StandardMaterial3D
var _soldier_marks: MultiMesh
var _vehicle_marks: MultiMesh
var camera: Camera3D  ## set by the owner; animated soldiers are picked around it
var _rigs: Array[SoldierRig] = []  ## pool, assigned or free
var _rig_of := {}  ## unit index -> SoldierRig
var _hidden := PackedByteArray()  ## 1 = drawn by a rig, not a capsule
## Fog of war: -1 shows everything; 0 or 1 shows only what that side has had in sight lately.
var fog_team := -1
var _fog := PackedByteArray()  ## 1 = hidden by the fog of war
var _next_refresh := 0


func setup(p_sim: Object, p_height_at: Callable) -> void:
	sim = p_sim
	height_at = p_height_at
	for i in sim.type_count():
		type_infos.append(sim.type_info(i))
	var capsule := CapsuleMesh.new()
	capsule.radius = 0.3
	capsule.height = SOLDIER_HEIGHT
	capsule.radial_segments = 8
	capsule.rings = 2
	var mat := StandardMaterial3D.new()
	mat.vertex_color_use_as_albedo = true
	capsule.material = mat
	soldiers = MultiMesh.new()
	soldiers.transform_format = MultiMesh.TRANSFORM_3D
	soldiers.use_colors = true
	soldiers.mesh = capsule
	var mmi := MultiMeshInstance3D.new()
	mmi.multimesh = soldiers
	mmi.custom_aabb = AABB(Vector3(-1e5, -1e4, -1e5), Vector3(2e5, 2e4, 2e5))
	add_child(mmi)
	_wreck_material = StandardMaterial3D.new()
	_wreck_material.albedo_color = Color(0.06, 0.055, 0.05)
	_wreck_material.roughness = 1.0
	_soldier_marks = add_markers(self, marker_texture("dot"), 7.0)
	_vehicle_marks = add_markers(self, marker_texture("diamond"), 14.0)


## A MultiMesh of fixed-size map markers (see unit_marker.gdshader), added under `parent`.
static func add_markers(parent: Node, shape: Texture2D, size_px: float, priority := 0) -> MultiMesh:
	var mat := ShaderMaterial.new()
	mat.shader = MARKER_SHADER
	mat.set_shader_parameter("shape", shape)
	mat.set_shader_parameter("size_px", size_px)
	mat.render_priority = priority
	var quad := QuadMesh.new()
	quad.material = mat
	var mm := MultiMesh.new()
	mm.transform_format = MultiMesh.TRANSFORM_3D
	mm.use_colors = true
	mm.mesh = quad
	var mmi := MultiMeshInstance3D.new()
	mmi.multimesh = mm
	mmi.custom_aabb = AABB(Vector3(-1e5, -1e4, -1e5), Vector3(2e5, 2e4, 2e5))
	mmi.cast_shadow = GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	parent.add_child(mmi)
	return mm


## White marker shapes with a dark rim, tinted per instance: "dot", "diamond" or "ring".
static func marker_texture(shape: String) -> ImageTexture:
	const N := 32
	var img := Image.create_empty(N, N, false, Image.FORMAT_RGBA8)
	var c := (N - 1) * 0.5
	for y in N:
		for x in N:
			var dx := absf(x - c)
			var dy := absf(y - c)
			var d: float = (dx + dy) * 0.95 if shape == "diamond" else sqrt(dx * dx + dy * dy)
			var col := Color(0, 0, 0, 0)
			if shape == "ring":
				if d > 10.5 and d < 15.0:
					col = Color(1, 1, 1, 1) if d > 12.0 and d < 14.0 else Color(0, 0, 0, 0.8)
			elif d < 15.0:
				col = Color(1, 1, 1, 1) if d < 12.0 else Color(0.05, 0.05, 0.05, 0.9)
			img.set_pixel(x, y, col)
	img.generate_mipmaps()
	return ImageTexture.create_from_image(img)


func is_vehicle_type(type_index: int) -> bool:
	return type_index >= 0 and type_index < type_infos.size() and bool(type_infos[type_index]["vehicle"])


func sync(alpha: float) -> void:
	var n: int = sim.unit_count()
	_hidden.resize(n)
	_fog.resize(n)
	if fog_team < 0:
		_fog.fill(0)
	else:
		var seen: PackedByteArray = sim.unit_spotted(fog_team, 3.0)
		for i in n:
			_fog[i] = 1 - seen[i]
	if camera != null and Time.get_ticks_msec() >= _next_refresh:
		_next_refresh = Time.get_ticks_msec() + RIG_REFRESH_MS
		_assign_rigs()
	_update_rigs(alpha)
	soldiers.instance_count = n
	_soldier_marks.instance_count = n
	_vehicle_marks.instance_count = n
	if n > 0:
		var capsules_off := _hidden
		if fog_team >= 0:
			capsules_off = _hidden.duplicate()
			for i in n:
				capsules_off[i] |= _fog[i]
		soldiers.buffer = sim.unit_multimesh_buffer(SOLDIER_HEIGHT * 0.5, PRONE_HEIGHT, alpha, capsules_off)
		_soldier_marks.buffer = sim.unit_marker_buffer(false, 1.0, alpha, _fog)
		_vehicle_marks.buffer = sim.unit_marker_buffer(true, 2.0, alpha, _fog)
	if n != _known_units:
		var types: PackedInt32Array = sim.unit_types()
		for i in range(_known_units, n):
			if is_vehicle_type(types[i]):
				_vehicle_ids.append(i)
		_known_units = n
	if _vehicle_ids.is_empty():
		return
	var pos: PackedVector3Array = sim.unit_positions_lerp(alpha)
	var heads: PackedFloat32Array = sim.unit_headings()
	var alive: PackedByteArray = sim.unit_alive()
	var teams: PackedByteArray = sim.unit_teams()
	var types: PackedInt32Array = sim.unit_types()
	var aims: PackedVector3Array = sim.unit_aims(0)
	for i in _vehicle_ids:
		var v: Dictionary = vehicles.get(i, {})
		if v.is_empty():
			v = _make_vehicle(i, types[i], teams[i])
		var node: Node3D = v["node"]
		node.visible = _fog[i] == 0
		node.position = pos[i]
		node.basis = _ground_basis(pos[i], heads[i])
		if alive[i] == 0:
			if not v["dead"]:
				_make_wreck(v)
			continue
		if aims[i] != Vector3.INF and v["rig"] != null:
			(v["rig"] as TurretRig).aim_at(aims[i])


## Gives rigs to the soldiers nearest the camera, taking them from ones that dropped out.
func _assign_rigs() -> void:
	var want: PackedInt32Array = sim.soldiers_near(camera.global_position, MAX_RIGS, RIG_RADIUS)
	var keep := {}
	for i in want:
		keep[i] = true
	for i in _rig_of.keys():
		if not keep.has(i):
			var r: SoldierRig = _rig_of[i]
			r.unit = -1
			r.visible = false
			_rig_of.erase(i)
			_hidden[i] = 0
	var free: Array[SoldierRig] = []
	for r in _rigs:
		if r.unit < 0:
			free.append(r)
	var types: PackedInt32Array = sim.unit_types()
	for i in want:
		if _rig_of.has(i):
			continue
		var r: SoldierRig
		if free.is_empty():
			r = SoldierRig.new()
			add_child(r)
			_rigs.append(r)
		else:
			r = free.pop_back()
		r.unit = i
		r.state = ""
		r.visible = true
		r.set_faction(String(type_infos[types[i]]["faction"]))
		_rig_of[i] = r
		_hidden[i] = 1


func _update_rigs(alpha: float) -> void:
	if _rig_of.is_empty():
		return
	var pos: PackedVector3Array = sim.unit_positions_lerp(alpha)
	var heads: PackedFloat32Array = sim.unit_headings()
	var alive: PackedByteArray = sim.unit_alive()
	var stance: PackedByteArray = sim.unit_stance()
	var moving: PackedByteArray = sim.unit_moving()
	var morale: PackedByteArray = sim.unit_morale()
	var aboard: PackedByteArray = sim.unit_aboard()
	var decay := get_process_delta_time() * 12.0
	for i in _rig_of:
		var r: SoldierRig = _rig_of[i]
		var snap := r.state == ""
		var s := _rig_state(alive[i] == 1, stance[i], moving[i] == 1, morale[i] == 2)
		# Riders are inside their carrier until rigs are handed out again (every 0.2 s).
		r.visible = (_fog.size() <= i or _fog[i] == 0) and (i >= aboard.size() or aboard[i] == 0)
		r.set_state(s, snap)
		if s == "prone" or s == "dead":
			r.basis = _ground_basis(pos[i], heads[i] + PI)
		else:
			r.basis = SoldierRig.face_heading(heads[i])
		r.position = pos[i] - r.basis.z * (0.05 * r.kick)  # recoil shoves the body back a little
		r.kick = maxf(0.0, r.kick - decay)


## Animation state for a soldier: stance 0 stand / 1 crouch / 2 prone; `routed` = his group broke.
static func _rig_state(alive: bool, stance: int, moving: bool, routed: bool) -> String:
	if not alive:
		return "dead"
	if moving:
		if stance == 1:
			return "crouch_walk"
		return "run" if routed else "walk"
	match stance:
		2:
			return "prone"
		1:
			return "crouch"
	return "idle"


## Starts the recoil of animated soldiers that fired (shot events from WarSim.take_events()).
func handle_events(events: PackedFloat32Array) -> void:
	if _rig_of.is_empty():
		return
	var i := 0
	while i + 8 < events.size():
		if int(events[i]) == 0:
			var r: SoldierRig = _rig_of.get(int(events[i + 1]))
			if r != null:
				r.kick = 1.0
		i += 9


func _make_vehicle(i: int, type_index: int, team: int) -> Dictionary:
	var info: Dictionary = type_infos[type_index]
	var path := MODELS % info["model"]
	var node: Node3D
	if ResourceLoader.exists(path):
		node = load(path).instantiate()
	else:
		node = MeshInstance3D.new()
		var box := BoxMesh.new()
		box.size = info["size"]
		(node as MeshInstance3D).mesh = box
	add_child(node)
	var rig := TurretRig.new()
	node.add_child(rig)
	if not rig.setup(node):
		rig = null
	# Team marker: a small coloured diamond floating above the vehicle.
	var marker := MeshInstance3D.new()
	var prism := PrismMesh.new()
	prism.size = Vector3(1.2, 1.2, 0.3)
	var mm := StandardMaterial3D.new()
	mm.albedo_color = TEAM_COLOURS[clampi(team, 0, 1)]
	mm.emission_enabled = true
	mm.emission = TEAM_COLOURS[clampi(team, 0, 1)] * 0.6
	mm.billboard_mode = BaseMaterial3D.BILLBOARD_FIXED_Y
	prism.material = mm
	marker.mesh = prism
	marker.position = Vector3(0, (info["size"] as Vector3).y + 3.0, 0)
	marker.rotation_degrees = Vector3(0, 0, 180)
	node.add_child(marker)
	var v := {"node": node, "rig": rig, "dead": false, "marker": marker}
	vehicles[i] = v
	return v


func _make_wreck(v: Dictionary) -> void:
	v["dead"] = true
	(v["marker"] as Node3D).visible = false
	for mi in (v["node"] as Node).find_children("*", "MeshInstance3D", true, false):
		(mi as MeshInstance3D).material_override = _wreck_material


## The burnt-out hulk of catalogue unit `unit_id` (a dark box of its size, or 7 x 2.4 x 3.5 m if the
## catalogue hasn't got it), for a map's wrecks. Not added to the tree.
func wreck_model(unit_id: String) -> Node3D:
	var info := {}
	for t in type_infos:
		if t["id"] == unit_id:
			info = t
	var node: Node3D
	if not info.is_empty() and ResourceLoader.exists(MODELS % info["model"]):
		node = load(MODELS % info["model"]).instantiate()
	else:
		node = MeshInstance3D.new()
		var box := BoxMesh.new()
		box.size = info.get("size", Vector3(3.5, 2.4, 7.0))
		box.size.y = minf(box.size.y, 2.4)
		(node as MeshInstance3D).mesh = box
		node.position.y = box.size.y * 0.5
		var holder := Node3D.new()
		holder.add_child(node)
		node = holder
	for mi in node.find_children("*", "MeshInstance3D", true, false):
		(mi as MeshInstance3D).material_override = _wreck_material
	return node


## The basis of something standing on the ground at `p`, facing `heading` (radians about +Y).
func ground_basis(p: Vector3, heading: float) -> Basis:
	return _ground_basis(p, heading)


## Yaw about +Y, tilted to the ground's slope under the unit.
func _ground_basis(p: Vector3, heading: float) -> Basis:
	var e := 2.5
	var n := Vector3(height_at.call(p.x - e, p.z) - height_at.call(p.x + e, p.z), 2.0 * e,
		height_at.call(p.x, p.z - e) - height_at.call(p.x, p.z + e)).normalized()
	return Basis(Quaternion(Vector3.UP, n)) * Basis(Vector3.UP, heading)
