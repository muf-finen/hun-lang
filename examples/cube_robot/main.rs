//! HUN Robotics Demo #001: a simulated Rubik's cube robot.
//!
//!     cargo run --release --example cube_robot            # 20 seeds per scenario
//!     cargo run --release --example cube_robot -- --seeds 50
//!
//! Every fault scenario is run through three arms on identical inputs:
//! no guard, a hand-written Rust guard, and the HUN program cube6.hun.
//! Then each guard is run again with one-line mistakes in it.
//! See README.md in this folder for the design and what the numbers mean.

// The modules are shared with tests/cube_robot_demo.rs; not every item is
// used by both.
#![allow(dead_code)]

mod cube;
mod experiment;
mod hun_guard;
mod phase1b;
// The hand guards are measured baselines (lines of code, latency); their
// code stays as measured, and `!(a <= b)` there also rejects NaN (D92).
#[allow(clippy::manual_range_contains, clippy::neg_cmp_op_on_partial_ord)]
mod rust_guard;
// The hand guards are measured baselines (lines of code, latency); their
// code stays as measured, and `!(a <= b)` there also rejects NaN (D92).
#[allow(clippy::manual_range_contains, clippy::neg_cmp_op_on_partial_ord)]
mod rust_guard_v2;
mod sim;

use experiment::{floor_busy, floor_round_trip, mistake_pairs, percentile, run_all, run_hun_mutant, run_rust_mutant, Arm, MutantResult};
use sim::Scenario;

fn main() {
    let mut seeds: u64 = 20;
    let mut inline = false;
    let mut phase1b = false;
    let mut timed_seeds: u64 = 10;
    let mut eval: Option<String> = None;
    let mut hun_src: Option<String> = None;
    let mut timed = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--seeds" => seeds = args.next().and_then(|v| v.parse().ok()).expect("--seeds N"),
            "--inline" => inline = true,
            "--phase1b" => phase1b = true,
            "--timed-seeds" => timed_seeds = args.next().and_then(|v| v.parse().ok()).expect("--timed-seeds N"),
            "--phase1b-eval" => eval = Some(args.next().expect("--phase1b-eval rust|hun")),
            "--hun-src" => hun_src = Some(args.next().expect("--hun-src FILE")),
            "--timed" => timed = true,
            other => {
                eprintln!(
                    "unknown argument {other}; usage: cube_robot [--seeds N] [--inline] | --phase1b [--seeds N] [--timed-seeds N] [--inline] | --phase1b-eval rust|hun [--hun-src FILE] [--timed] [--seeds N]"
                );
                std::process::exit(64);
            }
        }
    }
    if let Some(which) = eval {
        let g = match which.as_str() {
            "rust" => phase1b::EvalGuard::Rust,
            "hun" => {
                let path = hun_src.expect("--phase1b-eval hun needs --hun-src FILE");
                phase1b::EvalGuard::Hun(std::fs::read_to_string(&path).expect("readable --hun-src"))
            }
            other => panic!("--phase1b-eval {other}: expected rust or hun"),
        };
        phase1b::eval(g, seeds, timed);
        return;
    }
    if phase1b {
        phase1b::report(seeds, timed_seeds, inline);
        return;
    }

    let res = run_all(seeds, inline);
    println!("# Cube robot demo: {} scenarios x {seeds} seeds x 3 arms\n", Scenario::ALL.len());
    println!("## Outcome per scenario (count of runs)\n");
    println!("| scenario | no_guard | rust_guard | hun |");
    println!("|---|---|---|---|");
    for &s in &Scenario::ALL {
        let cells: Vec<String> = Arm::ALL
            .iter()
            .map(|&a| {
                let c = &res[&(a, s)];
                c.outcomes.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", ")
            })
            .collect();
        println!("| {} | {} |", s.name(), cells.join(" | "));
    }

    println!("\n## Totals\n");
    println!("| | no_guard | rust_guard | hun |");
    println!("|---|---|---|---|");
    let row = |label: &str, f: &dyn Fn(Arm) -> String| {
        let v: Vec<String> = Arm::ALL.iter().map(|&a| f(a)).collect();
        println!("| {label} | {} |", v.join(" | "));
    };
    let sum = |a: Arm, faults: bool, g: &dyn Fn(&experiment::Cell) -> usize| -> usize {
        Scenario::ALL.iter().filter(|s| s.is_fault() == faults).map(|s| g(&res[&(a, *s)])).sum()
    };
    let fault_runs = sum(Arm::NoGuard, true, &|c| c.runs);
    let clean_runs = sum(Arm::NoGuard, false, &|c| c.runs);
    row(&format!("fault runs stopped by the guard (of {fault_runs})"), &|a| sum(a, true, &|c| c.guard_acted()).to_string());
    row(&format!("fault runs ending in a physical incident (of {fault_runs})"), &|a| sum(a, true, &|c| c.incidents()).to_string());
    row("fault runs with lost stepper steps", &|a| sum(a, true, &|c| c.lost_steps).to_string());
    row("waypoints that broke the spec and reached the controller", &|a| {
        Scenario::ALL.iter().map(|s| res[&(a, *s)].bad_sent).sum::<usize>().to_string()
    });
    row("waypoints sent that differ from the plan", &|a| {
        Scenario::ALL.iter().map(|s| res[&(a, *s)].off_plan).sum::<usize>().to_string()
    });
    row(&format!("fault runs ending unsolved with no stop and no incident (of {fault_runs})"), &|a| {
        sum(a, true, &|c| c.count("unsolved")).to_string()
    });
    for (s, label) in [(Scenario::Clean, "nominal"), (Scenario::CleanHighNoise, "high")] {
        let n = res[&(Arm::NoGuard, s)].runs;
        row(&format!("clean runs with {label} encoder noise stopped by the guard (false stops, of {n})"), &|a| {
            res[&(a, s)].guard_acted().to_string()
        });
    }
    let _ = clean_runs;

    println!("\n## Time inside the guard per waypoint check (this machine, wall clock)\n");
    println!("| arm | checks | p50 | p99 | p99.9 | max | over 2 ms |");
    println!("|---|---|---|---|---|---|---|");
    let time_row = |name: &str, t: &[std::time::Duration]| {
        let over = t.iter().filter(|d| **d > std::time::Duration::from_millis(2)).count();
        println!(
            "| {name} | {} | {:?} | {:?} | {:?} | {:?} | {over} |",
            t.len(),
            percentile(t, 0.5),
            percentile(t, 0.99),
            percentile(t, 0.999),
            percentile(t, 1.0)
        );
    };
    let mut hun_checks = 0;
    for &a in &[Arm::RustGuard, Arm::Hun] {
        let t: Vec<_> = Scenario::ALL.iter().flat_map(|s| res[&(a, *s)].times.iter().copied()).collect();
        let name = if a == Arm::Hun && inline { "hun (inline)".to_string() } else { a.name().to_string() };
        time_row(&name, &t);
        if a == Arm::Hun {
            hun_checks = t.len();
        }
    }
    // The same number of samples with no HUN work, measured right after,
    // so the table separates this machine's jitter from the guard's cost.
    time_row("floor: thread round trip, no work", &floor_round_trip(hun_checks));
    time_row("floor: fixed busy loop, one thread", &floor_busy(hun_checks));
    let waypoints: usize = Scenario::ALL.iter().map(|s| res[&(Arm::Hun, *s)].plan_len).sum();
    let plans: usize = Scenario::ALL.iter().map(|s| res[&(Arm::Hun, *s)].runs).sum();
    let hun_overruns: u64 = Scenario::ALL.iter().map(|s| res[&(Arm::Hun, *s)].overruns).sum();
    println!(
        "\nWaypoint period: 2 ms. Mean plan length: {:.0} waypoints. The guard checks each waypoint once in the plan check (before anything moves) and once while monitoring.",
        waypoints as f64 / plans.max(1) as f64
    );
    println!("HUN reflex deadline overruns counted over all runs (deadline 2 ms, trap after 10 in a row): {hun_overruns}");

    println!("\n## Side experiment: the same one-line mistake in each guard ({seeds} seeds x all {} scenarios)\n", Scenario::ALL.len());
    println!("Harmed = runs where a spec-breaking or off-plan waypoint reached the controller, or a physical incident happened.\n");
    println!("| mistake | rust_guard | hun |");
    println!("|---|---|---|");
    let show = |r: &MutantResult| match r {
        MutantResult::Refused(e) => format!("refused at load: {}", short(e)),
        MutantResult::Ran { harmed, runs, by_scenario } => {
            if *harmed == 0 {
                format!("runs; harmed 0/{runs}")
            } else {
                let parts: Vec<String> = by_scenario.iter().map(|(s, n)| format!("{} {n}", s.name())).collect();
                format!("runs; harmed {harmed}/{runs} ({})", parts.join(", "))
            }
        }
    };
    for p in mistake_pairs() {
        let rust = show(&run_rust_mutant(p.rust, seeds));
        let hun = match p.hun {
            Some(name) => show(&run_hun_mutant(name, seeds)),
            None => p.note.to_string(),
        };
        println!("| {} | {} | {} |", p.mistake, rust, hun);
    }
}

/// First clause of a gate message, without the hint, for a table cell.
fn short(msg: &str) -> String {
    let first = msg.lines().next().unwrap_or("");
    let cut = first.split(" [hint").next().unwrap_or(first);
    cut.replace('|', "/")
}
