// SPDX-License-Identifier: AGPL-3.0-or-later
//! Triggers: when a condition comes true, actions run (once, or every time it comes true again with
//! `repeat`). Conditions: game time, a side's units in an area, a named force's losses, a named force
//! seen by the other side or having fired, flags, and `all` / `any` / `not` of those. Actions: set a
//! flag (scripts can wait for it with `until: {"flag": ...}`), change a force's rules of engagement or
//! replace its orders, bring in a reserve force, show a message, end the battle.
//!
//! Forces are referred to by their scenario `name`. A fired trigger is reported as `Event::Trigger`.

use super::{Event, RoeSettings, Sim, Task};
use crate::scenario::Force;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A side, in scenario files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Blue,
    Red,
}

impl Trigger {
    /// A trigger from JSON (as in a scenario's `triggers`).
    pub fn from_json(text: &str) -> Result<Trigger, String> {
        let t: Trigger = serde_json::from_str(text).map_err(|e| e.to_string())?;
        for a in &t.actions {
            if let Action::Orders { tasks, .. } = a {
                for task in tasks {
                    task.check()?;
                }
            }
        }
        Ok(t)
    }

    /// Force names it refers to, in its condition and actions.
    pub fn forces(&self) -> Vec<String> {
        let mut out = Vec::new();
        self.when.forces(&mut out);
        for a in &self.actions {
            match a {
                Action::Roe { force, .. } | Action::Orders { force, .. } => out.push(force.clone()),
                Action::Activate(n) => out.push(n.clone()),
                _ => {}
            }
        }
        out
    }

    /// "when → do" in a few words, for lists.
    pub fn describe(&self) -> String {
        let acts: Vec<String> = self.actions.iter().map(Action::describe).collect();
        format!(
            "{} → {}",
            self.when.describe(),
            if acts.is_empty() {
                "nothing".into()
            } else {
                acts.join(", ")
            }
        )
    }
}

impl Action {
    pub fn describe(&self) -> String {
        match self {
            Action::SetFlag(f) => format!("set flag {f}"),
            Action::Roe { force, roe } => match roe.fire {
                Some(f) => format!("{force}: {f:?}").to_lowercase(),
                None => format!("{force}: new rules"),
            },
            Action::Orders { force, tasks } => format!("{force}: {} new orders", tasks.len()),
            Action::Activate(n) => format!("bring in {n}"),
            Action::Message(m) => format!("\"{m}\""),
            Action::End { winner } => match winner {
                Some(Side::Blue) => "Blue wins".into(),
                Some(Side::Red) => "Red wins".into(),
                None => "draw".into(),
            },
        }
    }
}

impl Condition {
    pub fn describe(&self) -> String {
        match self {
            Condition::TimeS(s) => format!("at {s:.0} s"),
            Condition::Area {
                radius_m,
                side,
                count,
                ..
            } => format!("{count} {side:?} in a {radius_m:.0} m area").to_lowercase(),
            Condition::Losses { force, share } => format!("{force} loses {:.0} %", share * 100.0),
            Condition::Detected { force } => format!("{force} seen"),
            Condition::Fired { force } => format!("{force} fires"),
            Condition::Flag(f) => format!("flag {f}"),
            Condition::All(cs) => cs
                .iter()
                .map(Condition::describe)
                .collect::<Vec<_>>()
                .join(" and "),
            Condition::Any(cs) => cs
                .iter()
                .map(Condition::describe)
                .collect::<Vec<_>>()
                .join(" or "),
            Condition::Not(c) => format!("not ({})", c.describe()),
        }
    }

    /// The areas in this condition: (centre, radius, side).
    pub fn areas(&self, out: &mut Vec<([f32; 2], f32, Side)>) {
        match self {
            Condition::Area {
                centre,
                radius_m,
                side,
                ..
            } => out.push((*centre, *radius_m, *side)),
            Condition::All(cs) | Condition::Any(cs) => cs.iter().for_each(|c| c.areas(out)),
            Condition::Not(c) => c.areas(out),
            _ => {}
        }
    }

    /// Names of the forces this condition refers to (added to `out`).
    pub fn forces(&self, out: &mut Vec<String>) {
        match self {
            Condition::Losses { force, .. }
            | Condition::Detected { force }
            | Condition::Fired { force } => out.push(force.clone()),
            Condition::All(cs) | Condition::Any(cs) => cs.iter().for_each(|c| c.forces(out)),
            Condition::Not(c) => c.forces(out),
            Condition::TimeS(_) | Condition::Area { .. } | Condition::Flag(_) => {}
        }
    }
}

impl Side {
    pub fn team(self) -> u8 {
        match self {
            Side::Blue => 0,
            Side::Red => 1,
        }
    }
}

fn one() -> u32 {
    1
}

/// What a trigger waits for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Condition {
    /// The battle has run this many seconds.
    TimeS(f32),
    /// At least `count` units of `side` in action inside the circle (map metres).
    Area {
        centre: [f32; 2],
        radius_m: f32,
        side: Side,
        #[serde(default = "one")]
        count: u32,
    },
    /// The named force has this share (0-1) of its strength out of action.
    Losses {
        force: String,
        share: f32,
    },
    /// The other side has seen a unit of the named force in the last 10 s.
    Detected {
        force: String,
    },
    /// A unit of the named force has fired.
    Fired {
        force: String,
    },
    /// The flag is set.
    Flag(String),
    All(Vec<Condition>),
    Any(Vec<Condition>),
    Not(Box<Condition>),
}

/// What a trigger does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    /// Set a flag (scripts waiting with `until: {"flag": ...}` move on).
    SetFlag(String),
    /// Change a force's rules of engagement (fields left out stay as they are).
    Roe { force: String, roe: RoeSettings },
    /// Replace a force's orders with these tasks.
    Orders { force: String, tasks: Vec<Task> },
    /// Bring in a reserve force (one with `"reserve": true`), by name.
    Activate(String),
    /// Show a message on screen.
    Message(String),
    /// End the battle: `winner` blue or red, or leave it out for a draw.
    End {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        winner: Option<Side>,
    },
}

/// A condition and what happens when it comes true.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Trigger {
    /// For the timeline and messages.
    #[serde(default)]
    pub name: String,
    pub when: Condition,
    #[serde(rename = "do")]
    pub actions: Vec<Action>,
    /// Fire again each time the condition comes true after being false (default: once).
    #[serde(default)]
    pub repeat: bool,
}

/// A trigger in play.
#[derive(Clone, Debug)]
pub struct TriggerState {
    pub trigger: Trigger,
    /// Game time it last fired.
    pub fired_at: Option<f64>,
    /// The condition held last check (for `repeat`: fire on false -> true).
    was_true: bool,
}

/// How a battle ended by trigger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// 0 blue, 1 red, None draw.
    pub winner: Option<u8>,
}

impl Sim {
    /// Adds triggers (from a scenario).
    pub fn add_triggers(&mut self, triggers: Vec<Trigger>) {
        self.triggers
            .extend(triggers.into_iter().map(|trigger| TriggerState {
                trigger,
                fired_at: None,
                was_true: false,
            }));
    }

    pub fn triggers(&self) -> &[TriggerState] {
        &self.triggers
    }

    /// Adds one trigger (the editor), refusing names of forces that aren't in the battle (reserves
    /// count for `activate`).
    pub fn add_trigger(&mut self, t: Trigger) -> Result<(), String> {
        for n in t.forces() {
            let known = !self.named_groups(&n).is_empty()
                || self
                    .reserves
                    .iter()
                    .any(|f| f.name.as_deref() == Some(n.as_str()));
            if !known {
                return Err(format!("no force named '{n}'"));
            }
        }
        self.add_triggers(vec![t]);
        Ok(())
    }

    pub fn remove_trigger(&mut self, index: usize) {
        if index < self.triggers.len() {
            self.triggers.remove(index);
        }
    }

    /// Holds forces back until a trigger activates them.
    pub fn add_reserves(&mut self, forces: Vec<Force>) {
        self.reserves.extend(forces);
    }

    pub fn set_flag(&mut self, flag: &str) {
        self.flags.insert(flag.to_string());
    }

    pub fn flag(&self, flag: &str) -> bool {
        self.flags.contains(flag)
    }

    /// Flags set so far, sorted.
    pub fn flags(&self) -> Vec<String> {
        let mut f: Vec<String> = self.flags.iter().cloned().collect();
        f.sort();
        f
    }

    /// Forces still held back.
    pub fn reserves(&self) -> &[Force] {
        &self.reserves
    }

    /// Set when a trigger ended the battle.
    pub fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    /// The groups of the force named `name` (a company is several).
    fn named_groups(&self, name: &str) -> Vec<usize> {
        (0..self.groups.len())
            .filter(|g| !name.is_empty() && self.groups[*g].name == name)
            .collect()
    }

    fn holds(&self, c: &Condition) -> bool {
        match c {
            Condition::TimeS(s) => self.time >= *s as f64,
            Condition::Area {
                centre,
                radius_m,
                side,
                count,
            } => {
                let r2 = radius_m * radius_m;
                let team = side.team();
                self.units
                    .iter()
                    .filter(|u| {
                        u.alive
                            && u.team == team
                            && (u.pos[0] - centre[0]).powi(2) + (u.pos[2] - centre[1]).powi(2) <= r2
                    })
                    .count() as u32
                    >= *count
            }
            Condition::Losses { force, share } => {
                let gs = self.named_groups(force);
                let lost: u32 = gs.iter().map(|g| self.groups[*g].casualties).sum();
                let strength: u32 = gs.iter().map(|g| self.groups[*g].start_strength).sum();
                !gs.is_empty() && lost as f32 >= share * strength.max(1) as f32
            }
            Condition::Detected { force } => self.named_groups(force).iter().any(|&g| {
                let other = (1 - self.groups[g].team.min(1)) as usize;
                self.groups[g].members.iter().any(|m| {
                    self.spotted[other]
                        .get(*m as usize)
                        .is_some_and(|t| self.time - t < 10.0)
                })
            }),
            Condition::Fired { force } => self.named_groups(force).iter().any(|&g| {
                self.groups[g]
                    .members
                    .iter()
                    .any(|m| self.units[*m as usize].last_fired > f64::NEG_INFINITY)
            }),
            Condition::Flag(f) => self.flags.contains(f),
            Condition::All(cs) => cs.iter().all(|c| self.holds(c)),
            Condition::Any(cs) => cs.iter().any(|c| self.holds(c)),
            Condition::Not(c) => !self.holds(c),
        }
    }

    /// Once per tick: checks the triggers and runs the ones that came true.
    pub(super) fn update_triggers(&mut self) {
        for k in 0..self.triggers.len() {
            let t = &self.triggers[k];
            if t.fired_at.is_some() && !t.trigger.repeat {
                continue;
            }
            let now_true = self.holds(&t.trigger.when);
            let fire = now_true && !self.triggers[k].was_true;
            self.triggers[k].was_true = now_true;
            if !fire {
                continue;
            }
            self.triggers[k].fired_at = Some(self.time);
            self.events.push(Event::Trigger { index: k as u32 });
            for a in self.triggers[k].trigger.actions.clone() {
                if let Err(e) = self.act(&a) {
                    // A broken action is reported, not fatal: the scenario carries on.
                    self.trigger_errors.push(format!("trigger {k}: {e}"));
                }
            }
        }
    }

    fn act(&mut self, a: &Action) -> Result<(), String> {
        let groups = |sim: &Sim, name: &str| {
            let gs = sim.named_groups(name);
            if gs.is_empty() {
                Err(format!("no force named '{name}'"))
            } else {
                Ok(gs)
            }
        };
        match a {
            Action::SetFlag(f) => self.set_flag(f),
            Action::Roe { force, roe } => {
                for g in groups(self, force)? {
                    let cur = self.groups[g].roe;
                    self.groups[g].roe = RoeSettings {
                        fire: roe.fire.or(cur.fire),
                        max_range_m: roe.max_range_m.or(cur.max_range_m),
                        retreat_at: roe.retreat_at.or(cur.retreat_at),
                    };
                }
            }
            Action::Orders { force, tasks } => {
                for g in groups(self, force)? {
                    self.set_group_script(g as u32, tasks.clone())?;
                }
            }
            Action::Activate(name) => {
                let k = self
                    .reserves
                    .iter()
                    .position(|f| f.name.as_deref() == Some(name))
                    .ok_or_else(|| format!("no reserve force named '{name}'"))?;
                let f = self.reserves.remove(k);
                crate::scenario::spawn_force(self, &f)?;
            }
            Action::Message(_) => {} // the game shows it from the trigger event
            Action::End { winner } => {
                self.outcome = Some(Outcome {
                    winner: winner.map(|w| w.team()),
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::catalogue::Catalogue;
    use crate::scenario::Scenario;
    use crate::sim::Order;
    use crate::{Event, Heightfield, Sim, SimConfig};
    use std::path::Path;

    fn run(json: &str, secs: f32) -> (Sim, Vec<u32>, Vec<(f64, u32)>) {
        let cat = Catalogue::load_dir(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../game/data/catalogue"),
        )
        .unwrap();
        let sc = Scenario::from_json(json).unwrap();
        let mut s = Sim::new(
            SimConfig::default(),
            Heightfield::flat(1001, 1001, 2.0, 0.0),
            cat,
            1,
        );
        let ids = sc.apply(&mut s).unwrap();
        let mut fired = Vec::new();
        for _ in 0..(secs / 0.05) as usize {
            s.step();
            for e in s.take_events() {
                if let Event::Trigger { index } = e {
                    fired.push((s.time(), index));
                }
            }
            if s.outcome().is_some() {
                break;
            }
        }
        (s, ids, fired)
    }

    fn scenario(forces: &str, triggers: &str) -> String {
        format!(
            r#"{{"id":"t","name":"T","map":{{"kind":"flat","size_m":2000}},"centre":[0,0],"duration_s":600,
              "forces":[{forces}],"triggers":[{triggers}]}}"#
        )
    }

    #[test]
    fn a_timed_flag_releases_a_waiting_group() {
        let json = scenario(
            r#"{"unit":"us_rifleman","team":0,"at":[0,0],"facing_deg":0,
                "orders":[{"hold":{"until":{"flag":"go"}}},{"move":{"route":[[0,-50]]}}]},
               {"unit":"t_90m","team":1,"at":[900,900],"facing_deg":0,"roe":{"fire":"hold"}}"#,
            r#"{"name":"H-hour","when":{"time_s":10},"do":[{"set_flag":"go"}]}"#,
        );
        let (s, ids, fired) = run(&json, 8.0);
        assert!(fired.is_empty());
        assert_eq!(s.units()[ids[0] as usize].order, Order::Hold);
        let (s, ids, fired) = run(&json, 60.0);
        assert_eq!(fired.len(), 1, "once");
        assert!((fired[0].0 - 10.0).abs() < 0.1, "at 10 s: {}", fired[0].0);
        assert!(s.flag("go"));
        assert!(
            s.units()[ids[0] as usize].pos[2] < -40.0,
            "moved off after the flag"
        );
    }

    #[test]
    fn reaching_an_area_ends_the_battle() {
        let json = scenario(
            r#"{"name":"raiders","unit":"ru_rifleman","team":1,"at":[0,-200],"facing_deg":180,"order":{"move_to":{"to":[0,0]}}},
               {"unit":"m1a2_sepv3","team":0,"at":[900,900],"facing_deg":0,"roe":{"fire":"hold"}}"#,
            r#"{"name":"objective taken","when":{"area":{"centre":[0,0],"radius_m":20,"side":"red"}},
                "do":[{"message":"Red is on the objective"},{"end":{"winner":"red"}}]}"#,
        );
        let (s, _, fired) = run(&json, 400.0);
        assert_eq!(fired.len(), 1);
        assert_eq!(s.outcome().unwrap().winner, Some(1));
        assert!(
            s.time() > 100.0 && s.time() < 200.0,
            "a 180 m walk: {}",
            s.time()
        );
    }

    #[test]
    fn losses_bring_in_the_reserve() {
        let json = scenario(
            r#"{"name":"screen","orbat":"us_rifle_platoon","team":0,"at":[0,0],"facing_deg":90},
               {"name":"qrf","orbat":"us_tank_section","team":0,"at":[-600,0],"facing_deg":90,"reserve":true,"order":"advance"},
               {"orbat":"ru_motor_rifle_platoon","team":1,"at":[400,0],"facing_deg":270,"order":"advance"}"#,
            r#"{"when":{"losses":{"force":"screen","share":0.05}},"do":[{"activate":"qrf"},{"message":"Screen hurt: tanks moving up"}]}"#,
        );
        let (s, ids, fired) = run(&json, 300.0);
        let tanks = s
            .units()
            .iter()
            .filter(|u| s.types()[u.ty].id == "m1a2_sepv3")
            .count();
        assert_eq!(ids.len(), 36 + 27, "the reserve wasn't there at the start");
        assert_eq!(fired.len(), 1, "{:?}", s.trigger_errors);
        assert_eq!(tanks, 2, "and arrived when the screen was hurt");
        assert!(s.trigger_errors.is_empty(), "{:?}", s.trigger_errors);
    }

    #[test]
    fn repeat_fires_each_time_the_condition_comes_back() {
        let forces = r#"{"name":"runner","unit":"us_rifleman","team":0,"at":[-60,0],"facing_deg":90,
                "orders":[{"move":{"route":[[60,0],[-60,0],[60,0]]}}]},
               {"unit":"t_90m","team":1,"at":[900,900],"facing_deg":0,"roe":{"fire":"hold"}}"#;
        let trig = |repeat: bool| {
            format!(
                r#"{{"when":{{"area":{{"centre":[0,0],"radius_m":10,"side":"blue"}}}},"do":[],"repeat":{repeat}}}"#
            )
        };
        let (_, _, once) = run(&scenario(forces, &trig(false)), 300.0);
        let (_, _, every) = run(&scenario(forces, &trig(true)), 300.0);
        assert_eq!(once.len(), 1);
        assert_eq!(every.len(), 3, "three passes through the area");
    }

    #[test]
    fn triggers_must_name_real_forces() {
        let forces = r#"{"name":"a","unit":"us_rifleman","team":0,"at":[0,0],"facing_deg":0}"#;
        for bad in [
            r#"{"when":{"losses":{"force":"b","share":0.5}},"do":[]}"#,
            r#"{"when":{"time_s":5},"do":[{"roe":{"force":"b","roe":{"fire":"hold"}}}]}"#,
            r#"{"when":{"time_s":5},"do":[{"activate":"a"}]}"#,
            r#"{"when":{"time_s":5},"do":[{"orders":{"force":"a","tasks":[{"move":{"route":[]}}]}}]}"#,
        ] {
            assert!(
                Scenario::from_json(&scenario(forces, bad)).is_err(),
                "{bad}"
            );
        }
        let unnamed_reserve =
            r#"{"unit":"us_rifleman","team":0,"at":[0,0],"facing_deg":0,"reserve":true}"#;
        assert!(Scenario::from_json(&scenario(unnamed_reserve, "")).is_err());
    }
}
