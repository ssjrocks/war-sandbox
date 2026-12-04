# SPDX-License-Identifier: AGPL-3.0-or-later
class_name SoldierRig
extends Node3D
## One animated soldier: the MPFB body in a uniform colour, a helmet and a rifle, playing the
## clips in soldier_anims.res (tools/build_soldier_anims.gd) for the states the simulation gives:
## "idle", "walk", "run" (routing), "crouch", "crouch_walk" (moving under fire), "prone", "dead".
## The model faces +Z; place it with face_heading().

const BODY := preload("res://assets/models/soldiers/soldier_base.glb")
const ANIMS := preload("res://assets/anim/soldier_anims.res")
const CLIP := {"idle": "Idle", "walk": "Walk", "run": "Jog_Fwd", "crouch": "Crouch_Idle",
	"crouch_walk": "Crouch_Fwd", "prone": "Prone"}
## Uniform colours by catalogue faction (plain stand-ins until textured uniforms).
const UNIFORMS := {"nato": Color(0.46, 0.42, 0.32), "ru": Color(0.27, 0.31, 0.21)}

static var _materials := {}
static var _rifle_mesh: Mesh
static var _helmet_mesh: Mesh

var unit := -1
var state := ""
var kick := 0.0  ## recoil, 1 right after a shot, decays to 0
var _player: AnimationPlayer
var _body_meshes: Array[MeshInstance3D] = []
var _helmet: MeshInstance3D


func _init() -> void:
	var body: Node3D = BODY.instantiate()
	add_child(body)
	_player = AnimationPlayer.new()
	body.add_child(_player)
	_player.root_node = _player.get_path_to(body)
	_player.add_animation_library("", ANIMS)
	for m in body.find_children("*", "MeshInstance3D", true, false):
		_body_meshes.append(m as MeshInstance3D)
	var skel: Skeleton3D = body.find_children("*", "Skeleton3D", true, false)[0]
	_ensure_meshes()
	var hand := BoneAttachment3D.new()
	hand.bone_name = "RightHand"
	skel.add_child(hand)
	var rifle := MeshInstance3D.new()
	rifle.mesh = _rifle_mesh
	rifle.transform = ANIMS.get_meta("rifle_in_right_hand", Transform3D())
	hand.add_child(rifle)
	var head := BoneAttachment3D.new()
	head.bone_name = "Head"
	skel.add_child(head)
	_helmet = MeshInstance3D.new()
	_helmet.mesh = _helmet_mesh
	_helmet.position = Vector3(0, 0.1, 0.01)
	_helmet.scale = Vector3(1.0, 0.85, 1.12)
	head.add_child(_helmet)


static func _ensure_meshes() -> void:
	if _rifle_mesh != null:
		return
	var box := BoxMesh.new()
	box.size = Vector3(0.05, 0.09, 0.86)
	var rm := StandardMaterial3D.new()
	rm.albedo_color = Color(0.07, 0.07, 0.065)
	rm.roughness = 0.6
	box.material = rm
	_rifle_mesh = box
	var dome := SphereMesh.new()
	dome.radius = 0.135
	dome.height = 0.135
	dome.is_hemisphere = true
	dome.radial_segments = 16
	dome.rings = 6
	_helmet_mesh = dome


static func _uniform(faction: String) -> Array[StandardMaterial3D]:
	if not _materials.has(faction):
		var c: Color = UNIFORMS.get(faction, Color(0.4, 0.4, 0.35))
		var cloth := StandardMaterial3D.new()
		cloth.albedo_color = c
		cloth.roughness = 0.95
		var helmet := StandardMaterial3D.new()
		helmet.albedo_color = c.darkened(0.25)
		helmet.roughness = 0.8
		_materials[faction] = [cloth, helmet] as Array[StandardMaterial3D]
	return _materials[faction]


func set_faction(faction: String) -> void:
	var mats := _uniform(faction)
	for m in _body_meshes:
		m.material_override = mats[0]
	_helmet.material_override = mats[1]


## Switches to a state. `snap` jumps straight to it (a rig newly given to a unit), otherwise it
## blends; dying plays the fall (or, from prone, slumps).
func set_state(new_state: String, snap := false) -> void:
	if new_state == state:
		return
	var was := state
	state = new_state
	if new_state == "dead":
		var clip := "Prone_Dead" if was == "prone" or (snap and was == "") else "Death01"
		_player.play(clip, 0.0 if snap else 0.3)
		if snap:
			_player.seek(_player.current_animation_length, true)
		return
	_player.play(CLIP.get(new_state, "Idle"), 0.0 if snap else 0.25)
	if snap:
		_player.seek(randf() * _player.current_animation_length, true)  # out of step with neighbours


## Rotation that makes the model (facing +Z) face a simulation heading.
static func face_heading(heading: float) -> Basis:
	return Basis(Vector3.UP, heading + PI)
