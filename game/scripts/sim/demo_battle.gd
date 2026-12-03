# SPDX-License-Identifier: AGPL-3.0-or-later
class_name DemoBattle
extends RefCounted
## The battle the sandbox starts with: a NATO rifle platoon and two Abrams in the west, a Russian
## motor rifle platoon and two T-90Ms in the east, all advancing. The infantry start at the edge of
## rifle range, so machine guns open first and the rifles join within seconds; the tanks start
## behind them, in range of each other. The site is an open slope west of Sejny where most of each
## line can see the other (found with tools/mapforge/find_battle_site.py; much of the map is
## crests and forest canopy that block sight).

const CENTRE := Vector3(-950, 0, -100)
const INFANTRY_X := 250.0
const TANK_X := 400.0
const TANK_Z := 60.0


static func spawn(s: RefCounted, infantry_x := INFANTRY_X, tank_x := TANK_X, centre := CENTRE) -> PackedInt32Array:
	var ids := PackedInt32Array()
	ids.append_array(s.spawn_orbat("us_rifle_platoon", 0, centre + Vector3(-infantry_x, 0, 0), -PI / 2.0))
	ids.append_array(s.spawn_orbat("us_tank_section", 0, centre + Vector3(-tank_x, 0, TANK_Z), -PI / 2.0))
	ids.append_array(s.spawn_orbat("ru_motor_rifle_platoon", 1, centre + Vector3(infantry_x, 0, 0), PI / 2.0))
	ids.append_array(s.spawn_orbat("ru_tank_section", 1, centre + Vector3(tank_x, 0, -TANK_Z), PI / 2.0))
	s.order_advance(ids)
	return ids
