// SPDX-License-Identifier: AGPL-3.0-or-later
//! Headless battle runner: plays each scenario N times (different seeds, in parallel), prints win
//! shares, losses and durations, and with --check fails when a statistic leaves the scenario's
//! `expect` ranges. CI runs the regression scenarios this way.
//!
//!   cargo run --release -p warsim --bin battle -- [--runs 20] [--seed 1] [--threads 8] [--check]
//!       [--json out.json] [--maps DIR] [--catalogue DIR] [--trace SECONDS] scenario.json...
//!
//! `--trace S` plays one run (the first seed) and prints each group's state every S seconds: what it
//! is doing, where it is, its morale and suppression.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;
use warsim::scenario::{Metric, Scenario};
use warsim::{Catalogue, Heightfield, Sim, SimConfig};

#[derive(Clone, Copy, Debug, Default)]
struct RunResult {
    seed: u64,
    duration: f32,
    /// Some(team) if only that team has units still fighting.
    winner: Option<u8>,
    losses: [u32; 2],
    vehicle_losses: [u32; 2],
    shots: u64,
    hits: u64,
    mines: u64,
    /// Seconds to each side's first shot (None: never fired).
    first_shot: [Option<f32>; 2],
}

fn run(
    s: &Scenario,
    terrain: &Heightfield,
    cat: &Catalogue,
    seed: u64,
    trace: Option<f32>,
) -> Result<RunResult, String> {
    let mut sim = Sim::new(SimConfig::default(), terrain.clone(), cat.clone(), seed);
    s.apply(&mut sim)?;
    let start = [sim.alive_count(0), sim.alive_count(1)];
    let mut first_shot = [None, None];
    let mut next_trace = 0.0f32;
    // A side is beaten when it has no one left fighting (everyone out of action or running).
    while (sim.time() as f32) < s.duration_s
        && sim.fighting_count(0) > 0
        && sim.fighting_count(1) > 0
        && sim.outcome().is_none()
    {
        if let Some(every) = trace
            && sim.time() as f32 >= next_trace
        {
            print_trace(&sim);
            next_trace += every;
        }
        sim.step();
        for e in sim.take_events() {
            if let warsim::Event::Shot { unit, .. } = e {
                let team = sim.units()[unit as usize].team.min(1) as usize;
                first_shot[team].get_or_insert(sim.time() as f32);
            }
        }
    }
    if trace.is_some() {
        print_trace(&sim);
        println!("  {:?}", sim.stats());
    }
    let alive = [sim.alive_count(0), sim.alive_count(1)];
    let fighting = [sim.fighting_count(0), sim.fighting_count(1)];
    let mut vehicle_losses = [0u32; 2];
    for u in sim.units() {
        if !u.alive && sim.types()[u.ty].vehicle {
            vehicle_losses[u.team.min(1) as usize] += 1;
        }
    }
    let st = sim.stats();
    Ok(RunResult {
        seed,
        duration: sim.time() as f32,
        // A trigger's verdict, else whoever still has someone fighting.
        winner: match sim.outcome() {
            Some(o) => o.winner,
            None => match (fighting[0] > 0, fighting[1] > 0) {
                (true, false) => Some(0),
                (false, true) => Some(1),
                _ => None,
            },
        },
        losses: [(start[0] - alive[0]) as u32, (start[1] - alive[1]) as u32],
        vehicle_losses,
        shots: st.shots,
        hits: st.hits,
        mines: st.mines,
        first_shot,
    })
}

fn print_trace(sim: &Sim) {
    println!(
        "t={:>5.0}s  blue {} fighting / {} alive   red {} / {}",
        sim.time(),
        sim.fighting_count(0),
        sim.alive_count(0),
        sim.fighting_count(1),
        sim.alive_count(1)
    );
    for (g, group) in sim.groups().iter().enumerate() {
        let alive: Vec<_> = group
            .members
            .iter()
            .map(|m| &sim.units()[*m as usize])
            .filter(|u| u.alive)
            .collect();
        if alive.is_empty() {
            continue;
        }
        let n = alive.len() as f32;
        let (x, z) = alive
            .iter()
            .fold((0.0, 0.0), |(x, z), u| (x + u.pos[0] / n, z + u.pos[2] / n));
        let supp = alive.iter().map(|u| u.suppression.min(1.0)).sum::<f32>() / n;
        let prone = alive
            .iter()
            .filter(|u| u.stance == warsim::sim::Stance::Prone)
            .count();
        let moving = alive.iter().filter(|u| u.moving).count();
        let engaged = alive
            .iter()
            .filter(|u| u.mounts.iter().any(|m| m.target().is_some()))
            .count();
        println!(
            "    group {g:>2} {} {:>2} alive  at ({x:>6.0}, {z:>5.0})  {:?}/{:?}{}  supp {supp:.2}  prone {prone} moving {moving} engaged {engaged}",
            if group.team == 0 { "blue" } else { "red " },
            alive.len(),
            group.advance.tactic,
            group.state,
            if group.withdrawn { " withdrawn" } else { "" },
        );
    }
}

fn metric(runs: &[RunResult], m: Metric) -> f32 {
    let n = runs.len().max(1) as f32;
    let mean = |f: &dyn Fn(&RunResult) -> f32| runs.iter().map(f).sum::<f32>() / n;
    match m {
        Metric::BlueWinShare => mean(&|r| (r.winner == Some(0)) as u8 as f32),
        Metric::RedWinShare => mean(&|r| (r.winner == Some(1)) as u8 as f32),
        Metric::DrawShare => mean(&|r| r.winner.is_none() as u8 as f32),
        Metric::BlueLosses => mean(&|r| r.losses[0] as f32),
        Metric::RedLosses => mean(&|r| r.losses[1] as f32),
        Metric::BlueVehicleLosses => mean(&|r| r.vehicle_losses[0] as f32),
        Metric::RedVehicleLosses => mean(&|r| r.vehicle_losses[1] as f32),
        Metric::Duration => mean(&|r| r.duration),
        Metric::Shots => mean(&|r| r.shots as f32),
        Metric::Hits => mean(&|r| r.hits as f32),
        Metric::BlueFirstShot => mean(&|r| r.first_shot[0].unwrap_or(r.duration)),
        Metric::RedFirstShot => mean(&|r| r.first_shot[1].unwrap_or(r.duration)),
        Metric::Mines => mean(&|r| r.mines as f32),
    }
}

fn range(runs: &[RunResult], f: impl Fn(&RunResult) -> f32) -> (f32, f32) {
    runs.iter()
        .map(f)
        .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)))
}

struct Args {
    runs: usize,
    seed: u64,
    threads: usize,
    check: bool,
    json: Option<PathBuf>,
    trace: Option<f32>,
    maps: PathBuf,
    catalogue: PathBuf,
    scenarios: Vec<PathBuf>,
}

fn parse_args() -> Result<Args, String> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut a = Args {
        runs: 20,
        seed: 1,
        threads: cores.min(8),
        check: false,
        json: None,
        trace: None,
        maps: repo.join("game/assets/maps"),
        catalogue: repo.join("game/data/catalogue"),
        scenarios: Vec::new(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = |name: &str| it.next().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "--runs" => {
                a.runs = value("--runs")?
                    .parse()
                    .map_err(|e| format!("--runs: {e}"))?
            }
            "--seed" => {
                a.seed = value("--seed")?
                    .parse()
                    .map_err(|e| format!("--seed: {e}"))?
            }
            "--threads" => {
                a.threads = value("--threads")?
                    .parse()
                    .map_err(|e| format!("--threads: {e}"))?
            }
            "--check" => a.check = true,
            "--json" => a.json = Some(value("--json")?.into()),
            "--trace" => {
                a.trace = Some(
                    value("--trace")?
                        .parse()
                        .map_err(|e| format!("--trace: {e}"))?,
                )
            }
            "--maps" => a.maps = value("--maps")?.into(),
            "--catalogue" => a.catalogue = value("--catalogue")?.into(),
            "-h" | "--help" => {
                println!(
                    "usage: battle [--runs N] [--seed S] [--threads T] [--check] [--json OUT] [--maps DIR] [--catalogue DIR] [--trace S] scenario.json..."
                );
                std::process::exit(0);
            }
            s if s.starts_with("--") => return Err(format!("unknown option {s}")),
            s => a.scenarios.push(s.into()),
        }
    }
    if a.scenarios.is_empty() {
        return Err("give at least one scenario file".into());
    }
    a.runs = if a.trace.is_some() { 1 } else { a.runs.max(1) };
    a.threads = a.threads.max(1);
    Ok(a)
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("battle: {e}");
            std::process::exit(2);
        }
    };
    let cat = match Catalogue::load_dir(&args.catalogue) {
        Ok(c) => c,
        Err(errs) => {
            eprintln!("battle: catalogue: {}", errs.join("; "));
            std::process::exit(2);
        }
    };
    let mut failed = 0usize;
    let mut report = serde_json::Map::new();
    for path in &args.scenarios {
        let s = match Scenario::load(path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("battle: {e}");
                std::process::exit(2);
            }
        };
        let terrain = match s.terrain(&args.maps) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("battle: {}: {e}", s.id);
                std::process::exit(2);
            }
        };
        let started = Instant::now();
        let seeds: Vec<u64> = (0..args.runs as u64).map(|i| args.seed + i).collect();
        let chunk = seeds.len().div_ceil(args.threads);
        let results: Vec<Result<RunResult, String>> = std::thread::scope(|scope| {
            let handles: Vec<_> = seeds
                .chunks(chunk)
                .map(|part| {
                    let (s, terrain, cat) = (&s, &terrain, &cat);
                    scope.spawn(move || {
                        part.iter()
                            .map(|&seed| run(s, terrain, cat, seed, args.trace))
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|h| h.join().expect("run thread panicked"))
                .collect()
        });
        let mut runs = Vec::new();
        for r in results {
            match r {
                Ok(r) => runs.push(r),
                Err(e) => {
                    eprintln!("battle: {}: {e}", s.id);
                    std::process::exit(2);
                }
            }
        }
        let m = |k| metric(&runs, k);
        let (bl0, bl1) = range(&runs, |r| r.losses[0] as f32);
        let (rl0, rl1) = range(&runs, |r| r.losses[1] as f32);
        let (d0, d1) = range(&runs, |r| r.duration);
        println!(
            "\n{} — {} ({} runs, {:.1} s)",
            s.id,
            s.name,
            runs.len(),
            started.elapsed().as_secs_f32()
        );
        println!(
            "  wins     blue {:.0}%  red {:.0}%  neither {:.0}%",
            100.0 * m(Metric::BlueWinShare),
            100.0 * m(Metric::RedWinShare),
            100.0 * m(Metric::DrawShare)
        );
        println!(
            "  losses   blue {:.1} ({bl0:.0}-{bl1:.0})  red {:.1} ({rl0:.0}-{rl1:.0})  vehicles blue {:.1} red {:.1}",
            m(Metric::BlueLosses),
            m(Metric::RedLosses),
            m(Metric::BlueVehicleLosses),
            m(Metric::RedVehicleLosses)
        );
        println!(
            "  duration {:.0} s ({d0:.0}-{d1:.0})  shots {:.0}  hits {:.0}  first shot blue {:.0} s red {:.0} s",
            m(Metric::Duration),
            m(Metric::Shots),
            m(Metric::Hits),
            m(Metric::BlueFirstShot),
            m(Metric::RedFirstShot)
        );
        let mut checks = Vec::new();
        for e in &s.expect {
            let v = m(e.metric);
            let ok = e.min.is_none_or(|lo| v >= lo) && e.max.is_none_or(|hi| v <= hi);
            let bounds = match (e.min, e.max) {
                (Some(lo), Some(hi)) => format!("{lo} to {hi}"),
                (Some(lo), None) => format!(">= {lo}"),
                (None, Some(hi)) => format!("<= {hi}"),
                (None, None) => "any".into(),
            };
            println!(
                "  expect   {:<20} {bounds:<14} got {v:.2}  {}",
                e.metric.name(),
                if ok { "ok" } else { "FAIL" }
            );
            if !ok {
                failed += 1;
            }
            checks.push(serde_json::json!({"metric": e.metric.name(), "min": e.min, "max": e.max, "value": v, "ok": ok}));
        }
        let metrics: BTreeMap<&str, f32> = Metric::ALL.iter().map(|k| (k.name(), m(*k))).collect();
        report.insert(
            s.id.clone(),
            serde_json::json!({
                "name": s.name,
                "runs": runs.len(),
                "metrics": metrics,
                "checks": checks,
                "per_run": runs.iter().map(|r| serde_json::json!({
                    "seed": r.seed, "duration": r.duration, "winner": r.winner,
                    "losses": r.losses, "vehicle_losses": r.vehicle_losses, "shots": r.shots, "hits": r.hits,
                })).collect::<Vec<_>>(),
            }),
        );
    }
    if let Some(out) = &args.json
        && let Err(e) = std::fs::write(out, serde_json::to_string_pretty(&report).unwrap() + "\n")
    {
        eprintln!("battle: {}: {e}", out.display());
        std::process::exit(2);
    }
    if args.check {
        if failed > 0 {
            println!("\nBATTLE CHECK FAILED: {failed} expectation(s) out of range");
            std::process::exit(1);
        }
        println!("\nBATTLE CHECK OK");
    }
}
