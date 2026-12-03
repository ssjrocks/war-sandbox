# SPDX-License-Identifier: AGPL-3.0-or-later
class_name TurretRig
extends Node
## Drives a vehicle model that follows the model convention (CONTRIBUTING.md): turns `turret`
## about its Y axis and elevates `gun` about its X axis toward a target, at limited rates and within
## elevation limits, and reports where the muzzle points. Damage-zone boxes (`hit_*`) are hidden.

@export var traverse_rate_deg := 40.0
@export var elevation_rate_deg := 10.0
@export var min_elevation_deg := -6.0
@export var max_elevation_deg := 18.0

var turret: Node3D
var gun: Node3D
var muzzle: Node3D
var target := Vector3.ZERO
var has_target := false


## Finds the convention nodes under `model`. Returns false if any are missing.
func setup(model: Node3D) -> bool:
	turret = model.find_child("turret", true, false)
	gun = model.find_child("gun", true, false)
	muzzle = model.find_child("muzzle_0", true, false)
	for n in model.find_children("hit_*", "", true, false):
		if n is Node3D:
			n.visible = false
	return turret != null and gun != null and muzzle != null


func aim_at(world_point: Vector3) -> void:
	target = world_point
	has_target = true


func _process(delta: float) -> void:
	if not has_target or turret == null:
		return
	# Yaw in the hull's frame; forward is -Z, so a yaw of θ points along (-sin θ, 0, -cos θ).
	var hull := turret.get_parent() as Node3D
	var rel := hull.global_transform.affine_inverse() * target - turret.position
	var want_yaw := atan2(-rel.x, -rel.z)
	turret.rotation.y = _approach_angle(turret.rotation.y, want_yaw, deg_to_rad(traverse_rate_deg) * delta)
	# Pitch in the turret's frame; +X rotation lifts the -Z forward axis.
	var tl := turret.global_transform.affine_inverse() * target - gun.position
	var want_pitch := clampf(atan2(tl.y, Vector2(tl.x, tl.z).length()),
		deg_to_rad(min_elevation_deg), deg_to_rad(max_elevation_deg))
	gun.rotation.x = move_toward(gun.rotation.x, want_pitch, deg_to_rad(elevation_rate_deg) * delta)


## Angle in degrees between where the gun points and the target.
func aim_error_deg() -> float:
	if muzzle == null or not has_target:
		return 180.0
	var fwd := -muzzle.global_transform.basis.z.normalized()
	return rad_to_deg(fwd.angle_to((target - muzzle.global_position).normalized()))


func muzzle_transform() -> Transform3D:
	return muzzle.global_transform


static func _approach_angle(from: float, to: float, step: float) -> float:
	var diff := wrapf(to - from, -PI, PI)
	return from + clampf(diff, -step, step)
