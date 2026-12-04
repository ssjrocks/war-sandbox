# SPDX-License-Identifier: AGPL-3.0-or-later
class_name BattleAudio
extends Node3D
## Battle sounds from the simulation's events: gunshots, tank guns, armour hits and vehicle
## explosions, each played where it happened and heard after the time sound takes to reach the
## camera (343 m/s, in game time, so slow motion stretches it too). A pool of 3D players with air
## absorption over distance; when many sounds are due at once the nearest win.

const SPEED_OF_SOUND := 343.0
const VOICES := 40
const MAX_NEW_PER_FRAME := 8
const MAX_QUEUE := 600
## name -> [stream path, unit_size (metres at full volume), volume dB]
const SOUNDS := {
	"rifle": ["res://assets/sounds/rifle_shot.wav", 30.0, 0.0],
	"mg": ["res://assets/sounds/mg_shot.wav", 40.0, 0.0],
	"tank": ["res://assets/sounds/tank_gun.wav", 220.0, 4.0],
	"armour": ["res://assets/sounds/armour_hit.wav", 60.0, -2.0],
	"explosion": ["res://assets/sounds/vehicle_explosion.wav", 260.0, 6.0],
}

var sound_for_shot: Callable  ## func(unit: int, ammo: int) -> String (a SOUNDS key)
var is_vehicle_unit: Callable  ## func(unit: int) -> bool
var _streams := {}
var _players: Array[AudioStreamPlayer3D] = []
var _queue: Array[Dictionary] = []  ## {due, pos, name}
var _listener := Vector3.ZERO


func setup(p_sound_for_shot: Callable, p_is_vehicle_unit: Callable) -> void:
	sound_for_shot = p_sound_for_shot
	is_vehicle_unit = p_is_vehicle_unit
	for k in SOUNDS:
		_streams[k] = load(SOUNDS[k][0])
	for v in VOICES:
		var p := AudioStreamPlayer3D.new()
		p.attenuation_model = AudioStreamPlayer3D.ATTENUATION_INVERSE_DISTANCE
		p.max_distance = 5000.0
		p.max_db = 6.0
		p.attenuation_filter_cutoff_hz = 2500.0
		p.attenuation_filter_db = -30.0
		p.doppler_tracking = AudioStreamPlayer3D.DOPPLER_TRACKING_DISABLED
		add_child(p)
		_players.append(p)


## Queues the sounds for a packed event list (WarSim.take_events()); `now` is game time.
func handle(events: PackedFloat32Array, now: float, listener: Vector3) -> void:
	_listener = listener
	var i := 0
	while i + 8 < events.size():
		var kind := int(events[i])
		var unit := int(events[i + 1])
		var pos := Vector3(events[i + 2], events[i + 3], events[i + 4])
		var name := ""
		match kind:
			0:
				name = sound_for_shot.call(unit, int(events[i + 8]))
			1:
				if int(events[i + 8]) >= 2:  # penetration or ricochet off armour
					name = "armour"
			2:
				if is_vehicle_unit.call(unit) and int(events[i + 8]) >= 2:
					name = "explosion"  # burning or blown up; an abandoned tank goes quietly
			3, 5:  # a shell's burst, a mine
				name = "explosion"
		if not name.is_empty() and _queue.size() < MAX_QUEUE:
			_queue.append({"due": now + pos.distance_to(listener) / SPEED_OF_SOUND, "pos": pos, "name": name})
		i += 9


## Starts the sounds that have reached the listener by game time `now`.
func update(now: float, listener: Vector3) -> void:
	_listener = listener
	var due: Array[Dictionary] = []
	var later: Array[Dictionary] = []
	for q in _queue:
		(due if q["due"] <= now else later).append(q)
	_queue = later
	if due.is_empty():
		return
	if due.size() > MAX_NEW_PER_FRAME:
		due.sort_custom(func(a: Dictionary, b: Dictionary) -> bool:
			return (a["pos"] as Vector3).distance_squared_to(listener) < (b["pos"] as Vector3).distance_squared_to(listener))
		due.resize(MAX_NEW_PER_FRAME)
	for q in due:
		var p := _voice(q["pos"])
		if p == null:
			continue
		var s: Array = SOUNDS[q["name"]]
		p.stream = _streams[q["name"]]
		p.unit_size = s[1]
		p.volume_db = s[2] + randf_range(-1.5, 1.5)
		p.pitch_scale = randf_range(0.94, 1.06)
		p.global_position = q["pos"]
		p.play()


## A free player, or the busy one farthest from the listener if it's farther than `pos`.
func _voice(pos: Vector3) -> AudioStreamPlayer3D:
	var far: AudioStreamPlayer3D = null
	var far_d := pos.distance_squared_to(_listener)
	for p in _players:
		if not p.playing:
			return p
		var d := p.global_position.distance_squared_to(_listener)
		if d > far_d:
			far_d = d
			far = p
	return far
