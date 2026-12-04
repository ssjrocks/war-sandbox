# SPDX-License-Identifier: AGPL-3.0-or-later
class_name RtsCamera
extends Camera3D
## Strategy-game camera orbiting a point on the ground.
## WASD / arrows pan, Q/E turn, R/F tilt, mouse wheel zooms, middle-drag orbits, Shift+middle-drag pans.
## Spectating: `following` keeps the focus on what `follow` returns (panning stops it), `orbiting`
## turns slowly around the focus, and `free` flies the camera itself: WASD along the view, Q/E turn,
## R/F look up and down, the wheel changes height, middle-drag looks around.

const MIN_DIST := 12.0
const MAX_DIST := 4500.0

var focus := Vector3.ZERO
var yaw := 0.0  ## 0 looks north (-Z)
var pitch := deg_to_rad(45.0)  ## angle above the ground plane
var distance := 450.0
var height_at: Callable  ## func(x: float, z: float) -> float
var bounds := Rect2(-2048, -2048, 4096, 4096)

var follow: Callable  ## func() -> Vector3: where the followed unit is (INF when it's gone)
var following := false
var orbiting := false
var free := false
var _orbit := false
var _pan := false


func _ready() -> void:
	far = 20000.0
	near = 0.3
	fov = 55.0
	apply()


func _process(delta: float) -> void:
	var move := Vector2.ZERO
	if Input.is_physical_key_pressed(KEY_W) or Input.is_physical_key_pressed(KEY_UP):
		move.y += 1.0
	if Input.is_physical_key_pressed(KEY_S) or Input.is_physical_key_pressed(KEY_DOWN):
		move.y -= 1.0
	if Input.is_physical_key_pressed(KEY_D) or Input.is_physical_key_pressed(KEY_RIGHT):
		move.x += 1.0
	if Input.is_physical_key_pressed(KEY_A) or Input.is_physical_key_pressed(KEY_LEFT):
		move.x -= 1.0
	if Input.is_physical_key_pressed(KEY_Q):
		yaw += 1.2 * delta
	if Input.is_physical_key_pressed(KEY_E):
		yaw -= 1.2 * delta
	if Input.is_physical_key_pressed(KEY_R):
		pitch = clampf(pitch + 0.8 * delta, deg_to_rad(8.0), deg_to_rad(88.0))
	if Input.is_physical_key_pressed(KEY_F):
		pitch = clampf(pitch - 0.8 * delta, deg_to_rad(8.0), deg_to_rad(88.0))
	if free:
		_fly(move, delta)
		return
	if move != Vector2.ZERO:
		_pan_by(move.normalized() * distance * 0.9 * delta)
		following = false  # taking the controls back
	if following and follow.is_valid():
		var p: Vector3 = follow.call()
		if p == Vector3.INF:
			following = false
		else:
			focus = focus.lerp(p, 1.0 - exp(-6.0 * delta))
	if orbiting:
		yaw += 0.15 * delta
	apply()


## Free flight: along the view, faster the higher it is.
func _fly(move: Vector2, delta: float) -> void:
	var fwd := Vector3(-sin(yaw), 0.0, -cos(yaw))
	var right := Vector3(cos(yaw), 0.0, -sin(yaw))
	var above: float = position.y - (height_at.call(position.x, position.z) if height_at.is_valid() else 0.0)
	var speed := clampf(above, 10.0, 600.0) * 1.2
	position += (fwd * move.y + right * move.x) * speed * delta
	_apply_free()


func _apply_free() -> void:
	position.x = clampf(position.x, bounds.position.x, bounds.end.x)
	position.z = clampf(position.z, bounds.position.y, bounds.end.y)
	if height_at.is_valid():
		position.y = maxf(position.y, height_at.call(position.x, position.z) + 2.0)
	var dir := Vector3(-sin(yaw) * cos(pitch), -sin(pitch), -cos(yaw) * cos(pitch))
	look_at(position + dir)


## Switches between the orbit camera and free flight, keeping the view where it is.
func set_free(on: bool) -> void:
	if on == free:
		return
	free = on
	following = false
	orbiting = false
	if not free:
		# Back to orbiting what's straight ahead, at the same distance.
		var dir := Vector3(-sin(yaw) * cos(pitch), -sin(pitch), -cos(yaw) * cos(pitch))
		focus = position + dir * distance
		apply()


func _pan_by(v: Vector2) -> void:
	var fwd := Vector3(-sin(yaw), 0.0, -cos(yaw))
	var right := Vector3(cos(yaw), 0.0, -sin(yaw))
	focus += fwd * v.y + right * v.x


## Places the camera from focus/yaw/pitch/distance, keeping it above the ground and on the map.
func apply() -> void:
	focus.x = clampf(focus.x, bounds.position.x, bounds.end.x)
	focus.z = clampf(focus.z, bounds.position.y, bounds.end.y)
	if height_at.is_valid():
		focus.y = height_at.call(focus.x, focus.z)
	var back := Vector3(sin(yaw) * cos(pitch), sin(pitch), cos(yaw) * cos(pitch))
	position = focus + back * distance
	if height_at.is_valid():
		position.y = maxf(position.y, height_at.call(position.x, position.z) + 2.0)
	look_at(focus)


func look_from(target: Vector3, new_yaw: float, new_pitch: float, new_distance: float) -> void:
	focus = target
	yaw = new_yaw
	pitch = new_pitch
	distance = new_distance
	apply()


func _unhandled_input(e: InputEvent) -> void:
	if e is InputEventMouseButton:
		var mb := e as InputEventMouseButton
		if free and mb.pressed and mb.button_index in [MOUSE_BUTTON_WHEEL_UP, MOUSE_BUTTON_WHEEL_DOWN]:
			# Wheel down climbs, up descends; steps grow with height above the ground.
			var up := 1.0 if mb.button_index == MOUSE_BUTTON_WHEEL_DOWN else -1.0
			var ground: float = height_at.call(position.x, position.z) if height_at.is_valid() else 0.0
			position.y += up * maxf(4.0, (position.y - ground) * 0.15)
			_apply_free()
		elif mb.pressed and mb.button_index == MOUSE_BUTTON_WHEEL_UP:
			distance = maxf(MIN_DIST, distance * 0.88)
		elif mb.pressed and mb.button_index == MOUSE_BUTTON_WHEEL_DOWN:
			distance = minf(MAX_DIST, distance * 1.14)
		elif mb.button_index == MOUSE_BUTTON_MIDDLE:
			_pan = mb.pressed and mb.shift_pressed
			_orbit = mb.pressed and not mb.shift_pressed
	elif e is InputEventMouseMotion:
		var mm := e as InputEventMouseMotion
		if _orbit:
			yaw -= mm.relative.x * 0.005
			pitch = clampf(pitch + mm.relative.y * 0.004, deg_to_rad(8.0), deg_to_rad(88.0))
		elif _pan:
			_pan_by(Vector2(-mm.relative.x, mm.relative.y) * distance * 0.0015)
