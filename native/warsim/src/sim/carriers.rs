// SPDX-License-Identifier: AGPL-3.0-or-later
//! Troop carriers: soldiers get in (`Order::Board`), ride hidden inside (they can't fire, be seen or
//! be hit, and move with the vehicle), and get out behind it, one every `EXIT_EVERY` seconds once it
//! has stopped. A penetration into the troop compartment can wound riders; a carrier knocked out
//! lets them bail out (some hurt), and one that blows up kills them all. An immobilised carrier
//! unloads.

use super::damage::OUT_CATASTROPHIC;
use super::{Order, Sim, Stance};

/// Seconds between soldiers getting out.
pub const EXIT_EVERY: f32 = 0.5;
/// A carrier this slow counts as stopped (m/s).
const STOPPED: f32 = 1.0;

impl Sim {
    /// Free seats in unit `c` (0 if it isn't a carrier or is out of action).
    pub fn seats_free(&self, c: usize) -> u32 {
        let u = &self.units[c];
        let ty = &self.types[u.ty];
        if !u.alive || !ty.vehicle {
            return 0;
        }
        ty.passengers.saturating_sub(u.riders.len() as u32)
    }

    /// Puts soldier `s` inside carrier `c` at once (scenario set-up, or when it reaches the vehicle).
    /// False if it can't: not a soldier, already riding, or no free seat.
    pub fn board(&mut self, s: u32, c: u32) -> bool {
        let (si, ci) = (s as usize, c as usize);
        if si >= self.units.len() || ci >= self.units.len() || si == ci {
            return false;
        }
        let u = &self.units[si];
        if !u.alive || u.aboard.is_some() || self.types[u.ty].vehicle || self.seats_free(ci) == 0 {
            return false;
        }
        if self.units[ci].team != u.team {
            return false;
        }
        let pos = self.units[ci].pos;
        let u = &mut self.units[si];
        u.aboard = Some(c);
        u.pos = pos;
        u.moving = false;
        u.cover_goal = None;
        u.plan_goal = None;
        u.stance = Stance::Stand;
        for m in u.mounts.iter_mut() {
            m.target = super::NO_TARGET;
        }
        if matches!(u.order, Order::Board { .. }) {
            u.order = Order::Hold;
        }
        self.units[ci].riders.push(s);
        true
    }

    /// Sends soldier `s` to the nearest friendly carrier with a free seat (counting seats already
    /// promised to others walking to it). False if there is none within `radius` metres.
    pub fn send_to_carrier(&mut self, s: u32, radius: f32) -> bool {
        let si = s as usize;
        let Some(u) = self.units.get(si) else {
            return false;
        };
        if !u.alive || u.aboard.is_some() || self.types[u.ty].vehicle {
            return false;
        }
        let (team, p) = (u.team, u.pos);
        let best = (0..self.units.len())
            .filter(|&c| self.units[c].team == team && self.free_for_boarding(c) > 0)
            .map(|c| {
                let q = self.units[c].pos;
                (c, (q[0] - p[0]).powi(2) + (q[2] - p[2]).powi(2))
            })
            .filter(|(_, d2)| *d2 <= radius * radius)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match best {
            Some((c, _)) => {
                self.units[si].order = Order::Board { carrier: c as u32 };
                self.units[si].cover_goal = None;
                true
            }
            None => false,
        }
    }

    /// Seats left in `c` once everyone already walking to it has got in.
    fn free_for_boarding(&self, c: usize) -> u32 {
        let coming = self
            .units
            .iter()
            .filter(|u| u.alive && u.order == Order::Board { carrier: c as u32 })
            .count() as u32;
        self.seats_free(c).saturating_sub(coming)
    }

    /// Tells carrier `c` to stop and let everyone out.
    pub fn unload(&mut self, c: u32) {
        if let Some(u) = self.units.get_mut(c as usize)
            && !u.riders.is_empty()
        {
            u.unloading = true;
            u.unload_in = 0.0;
            if !matches!(u.order, Order::Hold) {
                u.order = Order::Hold;
            }
        }
    }

    /// Once per tick: soldiers reaching their carrier get in; stopped carriers let riders out.
    pub(super) fn update_carriers(&mut self) {
        let dt = self.cfg.tick;
        for i in 0..self.units.len() {
            let u = &self.units[i];
            if !u.alive {
                continue;
            }
            if let Order::Board { carrier } = u.order {
                let c = carrier as usize;
                let cu = &self.units[c];
                let reach = self.types[cu.ty].size[2] * 0.5 + 3.0;
                let d2 = (cu.pos[0] - u.pos[0]).powi(2) + (cu.pos[2] - u.pos[2]).powi(2);
                let speed = (cu.vel[0].powi(2) + cu.vel[2].powi(2)).sqrt();
                if self.seats_free(c) == 0 {
                    self.units[i].order = Order::Hold; // full or gone
                } else if d2 <= reach * reach && speed < STOPPED {
                    self.board(i as u32, carrier);
                }
                continue;
            }
            if u.riders.is_empty() {
                continue;
            }
            if u.vehicle.mobility_kill && !u.unloading {
                self.units[i].unloading = true; // stuck: everyone out
            }
            let u = &self.units[i];
            let speed = (u.vel[0].powi(2) + u.vel[2].powi(2)).sqrt();
            if !u.unloading || speed >= STOPPED {
                continue;
            }
            let u = &mut self.units[i];
            u.unload_in -= dt;
            if u.unload_in <= 0.0 {
                u.unload_in = EXIT_EVERY;
                let k = u.riders.len() - 1;
                self.release(i, k, 0.0);
                if self.units[i].riders.is_empty() {
                    self.units[i].unloading = false;
                }
            }
        }
    }

    /// Rider number `k` of carrier `c` gets out behind it, spread across its width.
    fn release(&mut self, c: usize, k: usize, suppression: f32) {
        let s = self.units[c].riders.remove(k) as usize;
        let (pos, heading) = (self.units[c].pos, self.units[c].heading);
        let size = self.types[self.units[c].ty].size;
        // Forward is (-sin θ, -cos θ); the ramp is at the back.
        let (sn, cs) = heading.sin_cos();
        let back = size[2] * 0.5 + 2.0 + (k / 3) as f32 * 1.5;
        let side = ((k % 3) as f32 - 1.0) * 1.5;
        let x = pos[0] + sn * back + cs * side;
        let z = pos[2] + cs * back - sn * side;
        let (x, z) = (
            x.clamp(self.terrain.min_x(), self.terrain.max_x()),
            z.clamp(self.terrain.min_z(), self.terrain.max_z()),
        );
        let y = self.terrain.height_at(x, z);
        let u = &mut self.units[s];
        u.aboard = None;
        u.pos = [x, y, z];
        u.heading = heading;
        u.stance = Stance::Crouch;
        u.suppression = u.suppression.max(suppression);
        u.scan_in = 0.0; // look around at once
    }

    /// Spall in the troop compartment: each rider may be hit.
    pub(super) fn spall_riders(&mut self, c: usize) {
        for r in self.units[c].riders.clone() {
            if self.rng.next_f32() < 0.4 {
                self.wound(r as usize, 100.0);
            }
        }
        // The hit ones stay where they fell, out of the vehicle's seats.
        let riders = std::mem::take(&mut self.units[c].riders);
        for &r in &riders {
            if !self.units[r as usize].alive {
                self.units[r as usize].aboard = None;
            }
        }
        self.units[c].riders = riders
            .into_iter()
            .filter(|r| self.units[*r as usize].alive)
            .collect();
    }

    /// Carrier `c` is out of action: its riders die with it if it blew up, else they bail out.
    pub(super) fn riders_out(&mut self, c: usize, how: u8) {
        let riders = self.units[c].riders.clone();
        for &r in &riders {
            if how == OUT_CATASTROPHIC {
                self.wound(r as usize, 1e4);
            } else if self.rng.next_f32() < 0.25 {
                self.wound(r as usize, 60.0);
            }
        }
        let k = self.units[c].riders.len();
        for j in (0..k).rev() {
            let r = self.units[c].riders[j] as usize;
            if self.units[r].alive {
                self.release(c, j, 0.8);
            } else {
                self.units[c].riders.remove(j);
                self.units[r].aboard = None;
            }
        }
        self.units[c].unloading = false;
    }
}

#[cfg(test)]
mod tests {
    use crate::catalogue::Catalogue;
    use crate::scenario::Scenario;
    use crate::sim::damage::{OUT_ABANDONED, OUT_CATASTROPHIC};
    use crate::sim::{Formation, Order, Task};
    use crate::{Heightfield, Sim, SimConfig};
    use std::path::Path;

    fn cat() -> Catalogue {
        Catalogue::load_dir(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game/data/catalogue"),
        )
        .unwrap()
    }

    fn sim(seed: u64) -> Sim {
        Sim::new(
            SimConfig::default(),
            Heightfield::flat(1001, 1001, 2.0, 0.0),
            cat(),
            seed,
        )
    }

    fn steps(s: &mut Sim, secs: f32) {
        for _ in 0..(secs / 0.05) as usize {
            s.step();
        }
    }

    #[test]
    fn six_ride_in_a_bradley_and_get_out_at_the_back() {
        let mut s = sim(1);
        let c = s.spawn("m2a4_bradley", 0, 0.0, 0.0, 0.0).unwrap();
        let squad: Vec<u32> = (0..7)
            .map(|k| {
                s.spawn("us_rifleman", 0, 10.0 + k as f32, 0.0, 0.0)
                    .unwrap()
            })
            .collect();
        for &r in &squad[..6] {
            assert!(s.board(r, c));
        }
        assert!(!s.board(squad[6], c), "six seats");
        assert_eq!(s.seats_free(c as usize), 0);
        // Drive 100 m north with them inside: they go along, out of sight and reach.
        s.order(c, Order::MoveTo { x: 0.0, z: -100.0 });
        steps(&mut s, 30.0);
        let cp = s.units()[c as usize].pos;
        assert!(cp[2] < -90.0, "drove: {cp:?}");
        for &r in &squad[..6] {
            let u = &s.units()[r as usize];
            assert_eq!(u.aboard, Some(c));
            assert_eq!(u.pos, cp);
        }
        s.unload(c);
        steps(&mut s, 6.0);
        assert!(s.units()[c as usize].riders.is_empty(), "all out");
        let heading = s.units()[c as usize].heading;
        for &r in &squad[..6] {
            let u = &s.units()[r as usize];
            assert_eq!(u.aboard, None);
            let (dx, dz) = (u.pos[0] - cp[0], u.pos[2] - cp[2]);
            // Forward is (-sin θ, -cos θ): behind means a positive dot with (sin θ, cos θ).
            let behind = dx * heading.sin() + dz * heading.cos();
            assert!(
                behind > 3.0 && behind < 12.0,
                "behind the vehicle: {behind:.1} m"
            );
        }
    }

    #[test]
    fn riders_are_out_of_sight_and_fire() {
        let mut s = sim(2);
        let c = s.spawn("m2a4_bradley", 0, 0.0, 0.0, 0.0).unwrap();
        let r = s.spawn("us_rifleman", 0, 5.0, 0.0, 0.0).unwrap();
        assert!(s.board(r, c));
        // A Russian rifleman 150 m away: he can't hurt the Bradley and can't see the rider.
        let e = s.spawn("ru_rifleman", 1, 150.0, 0.0, 0.0).unwrap();
        s.set_unit_roe(
            c,
            crate::sim::RoeSettings {
                fire: Some(crate::sim::Fire::Hold),
                ..Default::default()
            },
        );
        steps(&mut s, 10.0);
        assert!(
            s.units()[e as usize]
                .mounts
                .iter()
                .all(|m| m.target().is_none())
        );
        assert!(
            s.units()[r as usize]
                .mounts
                .iter()
                .all(|m| m.target().is_none())
        );
        assert_eq!(s.stats().shots, 0);
    }

    #[test]
    fn a_mount_task_fills_the_named_carriers() {
        let mut s = sim(3);
        let carriers = s
            .spawn_orbat("us_mech_platoon_vehicles", 0, 0.0, 0.0, 0.0)
            .unwrap();
        let cg = s.units()[carriers[0] as usize].group;
        s.set_group_name(cg, "bradleys");
        let squad = s
            .spawn_orbat("us_mech_platoon_dismounts", 0, 0.0, 80.0, 0.0)
            .unwrap();
        let g = s.units()[squad[0] as usize].group;
        s.set_group_script(
            g,
            vec![
                Task::Mount {
                    into: "bradleys".into(),
                    until: None,
                },
                Task::Hold { until: None },
            ],
        )
        .unwrap();
        steps(&mut s, 90.0);
        let aboard = squad
            .iter()
            .filter(|i| s.units()[**i as usize].aboard.is_some())
            .count();
        assert_eq!(aboard, 24, "everyone in");
        assert!(
            carriers
                .iter()
                .all(|c| s.units()[*c as usize].riders.len() == 6)
        );
        assert_eq!(
            s.groups()[g as usize].script.tasks.len(),
            1,
            "mount done, hold next"
        );
    }

    #[test]
    fn knocked_out_carriers_spill_or_kill_their_riders() {
        let mut s = sim(4);
        let a = s.spawn("btr_82a", 1, 0.0, 0.0, 0.0).unwrap();
        let b = s.spawn("btr_82a", 1, 50.0, 0.0, 0.0).unwrap();
        let mut in_a = Vec::new();
        let mut in_b = Vec::new();
        for k in 0..7 {
            let x = s.spawn("ru_rifleman", 1, k as f32, 20.0, 0.0).unwrap();
            assert!(s.board(x, a));
            in_a.push(x);
            let y = s
                .spawn("ru_rifleman", 1, 50.0 + k as f32, 20.0, 0.0)
                .unwrap();
            assert!(s.board(y, b));
            in_b.push(y);
        }
        s.knock_out(a as usize, OUT_ABANDONED);
        s.knock_out(b as usize, OUT_CATASTROPHIC);
        assert!(in_a.iter().all(|i| s.units()[*i as usize].aboard.is_none()));
        let alive_a = in_a
            .iter()
            .filter(|i| s.units()[**i as usize].alive)
            .count();
        assert!(alive_a >= 3, "most bail out alive: {alive_a} of 7");
        assert!(
            in_b.iter().all(|i| !s.units()[*i as usize].alive),
            "blown up with it"
        );
        assert!(in_b.iter().all(|i| s.units()[*i as usize].aboard.is_none()));
    }

    #[test]
    fn a_scenario_drives_its_riders_in_and_drops_them() {
        let json = r#"{"id":"x","name":"X","map":{"kind":"flat","size_m":2000},"centre":[0,0],"duration_s":600,
          "forces":[
            {"orbat":"ru_btr_platoon_vehicles","name":"btrs","team":1,"at":[0,-400],"facing_deg":180,
             "orders":[{"move":{"route":[[0,0]],"formation":"column"}},{"dismount":{}},{"hold":{}}]},
            {"orbat":"ru_btr_platoon_dismounts","team":1,"at":[0,-450],"facing_deg":180,"mounted_in":"btrs",
             "orders":[{"move":{"route":[[0,150]],"formation":"line"}}]}
          ]}"#;
        let sc = Scenario::from_json(json).unwrap();
        let mut s = sim(5);
        let ids = sc.apply(&mut s).unwrap();
        let (btrs, men) = ids.split_at(3);
        assert!(men.iter().all(|i| s.units()[*i as usize].aboard.is_some()));
        steps(&mut s, 300.0);
        // The carriers drove 400 m south and let everyone out; the riders then went on south.
        assert!(
            btrs.iter()
                .all(|c| s.units()[*c as usize].riders.is_empty())
        );
        assert!(men.iter().all(|i| s.units()[*i as usize].aboard.is_none()));
        let mean_z = men
            .iter()
            .map(|i| s.units()[*i as usize].pos[2])
            .sum::<f32>()
            / men.len() as f32;
        assert!(
            mean_z > 30.0,
            "the dismounts moved on past the drop-off: {mean_z:.0}"
        );
        let bad = Scenario::from_json(
            &json.replace("\"mounted_in\":\"btrs\"", "\"mounted_in\":\"trucks\""),
        );
        assert!(bad.is_err());
        let _ = Formation::Line;
    }
}
