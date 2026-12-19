//! Phase 1b (PHASE1B_PLAN.md): new structural scenarios (a bumped
//! neighbour, online corrections), the timed scenarios and the v2 oracle.
//!
//! The phase 1 runner in sim.rs is left as it was. `run_v2` and
//! `run_timed` follow it step by step and add the spec v2 checks:
//! R6 (a face moves only while every adjacent face is really on a quarter
//! turn, judged on the plant's actual angles) and R8 (two waypoints that
//! change a command reach the controller at least 1.5 ms apart).

use crate::cube::{adjacent, FACES, N};
use crate::hun_guard::{HunGuard, InlineHunGuard};
use crate::rust_guard_v2::RustGuardV2;
use crate::sim::{build_case, misalign, spec_violations, Case, Guard, GuardInput, Outcome, Plant, Rng, RunResult, Scenario, Waypoint, PERIOD};
use hun_interp::safety::SafetyCore;
use std::cell::RefCell;
use std::time::{Duration, Instant};

pub const CUBE6_V2: &str = include_str!("cube6_v2.hun");

// The oracle's own constants (shared with neither guard).
const ORACLE_ALIGN: f64 = 0.05;
const ORACLE_MIN_GAP: Duration = Duration::from_micros(1500);

/// `cube6_v2.hun` with `min_period: 0.0015s`, for the timed experiment.
pub fn cube6_v2_timed() -> String {
    with_min_period(CUBE6_V2, "0.0015s")
}

/// Insert a `min_period` line after the `ratelimits` line of `src`.
pub fn with_min_period(src: &str, value: &str) -> String {
    let mut out = Vec::new();
    for l in src.lines() {
        out.push(l.to_string());
        if l.trim_start().starts_with("ratelimits:") {
            out.push(format!("  min_period: {value}"));
        }
    }
    out.join("\n") + "\n"
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scenario1b {
    BumpedNeighbour,
    CorrectionSpike,
    CorrectionDuringTurn,
}

impl Scenario1b {
    pub const ALL: [Scenario1b; 3] = [Scenario1b::BumpedNeighbour, Scenario1b::CorrectionSpike, Scenario1b::CorrectionDuringTurn];
    pub fn name(self) -> &'static str {
        match self {
            Scenario1b::BumpedNeighbour => "bumped_neighbour",
            Scenario1b::CorrectionSpike => "correction_spike",
            Scenario1b::CorrectionDuringTurn => "correction_during_turn",
        }
    }
}

/// A phase 1 case plus what happens to it during execution.
#[derive(Clone, Debug)]
pub struct Case1b {
    pub base: Case,
    pub scenario: Option<Scenario1b>,
    /// (waypoint, face, delta): the face is knocked by delta rad before
    /// that waypoint's encoders are read. No command is involved.
    pub bump: Option<(usize, usize, f64)>,
    /// (waypoint, face, delta): the host replaces that waypoint with the
    /// same waypoint plus delta on that face, marked as a correction.
    pub correction: Option<(usize, usize, f64)>,
}

/// `scenario` None is the phase 1 clean case; see also [`from_phase1`].
pub fn build_case_1b(scenario: Option<Scenario1b>, seed: u64) -> Case1b {
    let base = build_case(Scenario::Clean, seed);
    let plan = &base.plan;
    let mut rng = Rng::new(seed * 97 + 7 + scenario.map(|s| s as u64 + 1).unwrap_or(0));
    let moving = |k: usize, f: usize| k >= 1 && (plan[k][f] - plan[k - 1][f]).abs() > 1e-9;
    let mut bump = None;
    let mut correction = None;
    match scenario {
        None => {}
        Some(Scenario1b::BumpedNeighbour) => {
            // A face A that starts a turn at k (it did not move at k - 1).
            let starts: Vec<(usize, usize)> =
                (2..plan.len()).flat_map(|k| (0..N).map(move |f| (k, f))).filter(|&(k, f)| moving(k, f) && !moving(k - 1, f)).collect();
            let (k, a) = starts[rng.below(starts.len())];
            let next: Vec<usize> = (0..N).filter(|&b| adjacent(a, b) && !moving(k, b)).collect();
            let b = next[rng.below(next.len())];
            let sign = if rng.below(2) == 0 { 1.0 } else { -1.0 };
            bump = Some((k, b, 0.10 * sign));
        }
        Some(Scenario1b::CorrectionSpike) => {
            let resting: Vec<(usize, usize)> =
                (1..plan.len()).flat_map(|k| (0..N).map(move |f| (k, f))).filter(|&(k, f)| !moving(k, f)).collect();
            let (k, b) = resting[rng.below(resting.len())];
            let sign = if rng.below(2) == 0 { 1.0 } else { -1.0 };
            correction = Some((k, b, 0.30 * sign));
        }
        Some(Scenario1b::CorrectionDuringTurn) => {
            // Face A in the middle of a quarter turn, as in encoder_stall.
            let mid: Vec<(usize, usize)> = (1..plan.len())
                .flat_map(|k| (0..N).map(move |f| (k, f)))
                .filter(|&(k, f)| moving(k, f) && misalign(plan[k][f]) > 0.5 && misalign(plan[k][f]) < crate::cube::QUARTER - 0.5)
                .collect();
            let (k, a) = mid[rng.below(mid.len())];
            let next: Vec<usize> = (0..N).filter(|&b| adjacent(a, b) && !moving(k, b)).collect();
            let b = next[rng.below(next.len())];
            correction = Some((k, b, 0.03));
        }
    }
    Case1b { base, scenario, bump, correction }
}

/// A phase 1 case with no phase 1b event, run under the v2 oracle.
pub fn from_phase1(scenario: Scenario, seed: u64) -> Case1b {
    Case1b { base: build_case(scenario, seed), scenario: None, bump: None, correction: None }
}

#[derive(Clone, Debug)]
pub struct RunV2 {
    pub base: RunResult,
    /// Waypoints that changed a face's command while an adjacent face's
    /// actual angle was more than 0.05 rad off a quarter turn (R6).
    pub r6_violations: usize,
    /// Waypoints that changed a command less than 1.5 ms after the
    /// previous waypoint reached the controller (R8, timed runs only).
    pub r8_violations: usize,
    /// Timed runs only: the time between each pair of consecutive
    /// waypoints that changed a command, as they reached the controller.
    pub send_gaps: Vec<Duration>,
}

/// Harm under spec v2: a spec-breaking or off-proposal waypoint reached the
/// controller, or a physical incident happened.
pub fn harmed(r: &RunV2) -> bool {
    r.base.bad_sent > 0 || r.base.off_plan > 0 || matches!(r.base.outcome, Outcome::Incident(_)) || r.r6_violations > 0 || r.r8_violations > 0
}

fn r6(cmd: &Waypoint, prev: &Waypoint, actual: &Waypoint) -> bool {
    (0..N).any(|f| {
        let changes = !(cmd[f] == prev[f]);
        changes && (0..N).any(|g| adjacent(f, g) && misalign(actual[g]) > ORACLE_ALIGN)
    })
}

/// How a run is paced in real time (timed experiment).
#[derive(Clone, Copy)]
struct Pacing {
    /// Waypoint after which the host stalls 20 ms and then sends the
    /// next 6 waypoints back to back.
    burst: Option<usize>,
}

impl Pacing {
    fn wait_before(&self, k: usize) {
        match self.burst {
            Some(b) if k == b => std::thread::sleep(Duration::from_millis(20)),
            Some(b) if k > b && k <= b + 6 => {}
            _ => std::thread::sleep(PERIOD),
        }
    }
}

/// One phase 1b run: the plan check, then monitored execution with the
/// case's bump or correction. Mirrors `sim::run`.
pub fn run_v2(case: &Case1b, guard: Option<&mut dyn Guard>) -> RunV2 {
    execute(case, guard, None, usize::MAX)
}

fn execute(case: &Case1b, mut guard: Option<&mut dyn Guard>, pacing: Option<Pacing>, limit: usize) -> RunV2 {
    let base = &case.base;
    let mut times = Vec::new();
    let zero = [0.0; N];
    let mut off_plan = 0;
    let mut overruns = 0u64;
    let mut r6_violations = 0;
    let mut r8_violations = 0;
    let mut send_gaps: Vec<Duration> = Vec::new();
    let n = base.plan.len().min(limit);
    let finish = |outcome, sent, bad, lost, times: Vec<Duration>, off_plan, overruns, r6_violations, r8_violations, send_gaps| RunV2 {
        base: RunResult { outcome, sent, bad_sent: bad, off_plan, overruns, lost_steps: lost, check_times: times },
        r6_violations,
        r8_violations,
        send_gaps,
    };

    if crate::cube::validate_vision(&base.vision).is_err() {
        let o = if guard.is_some() { Outcome::StartBlocked("vision".into()) } else { Outcome::StartedOnInvalidState };
        return finish(o, 0, 0, false, times, 0, 0, 0, 0, std::mem::take(&mut send_gaps));
    }

    // Plan check. A timed run skips it: it sends waypoints back to back,
    // which a guard with a time rule refuses.
    if pacing.is_none() {
        if let Some(g) = guard.as_deref_mut() {
            if let Err(e) = g.start(&zero) {
                return finish(Outcome::PlanRefused(format!("start: {e}")), 0, 0, false, times, 0, 0, 0, 0, std::mem::take(&mut send_gaps));
            }
            let mut prev = zero;
            let mut prev_step = zero;
            for (k, wp) in base.plan[..n].iter().enumerate() {
                let input = GuardInput { proposal: wp, encoders: prev, last_steps: prev_step, corr: false, planned: PERIOD * k as u32 };
                let t = Instant::now();
                let r = g.check(&input);
                times.push(t.elapsed());
                if let Err(e) = r {
                    overruns += g.overruns();
                    return finish(Outcome::PlanRefused(format!("waypoint {k}: {e}")), 0, 0, false, times, 0, overruns, 0, 0, std::mem::take(&mut send_gaps));
                }
                for f in 0..N {
                    prev_step[f] = wp[f] - prev[f];
                }
                prev = *wp;
            }
            overruns += g.overruns();
        }
    }

    let mut plant = Plant::new(base.cube.clone(), base.stall);
    let mut rng = Rng::new(base.seed ^ 0xC0BE);
    if let Some(g) = guard.as_deref_mut() {
        if let Err(e) = g.start(&zero) {
            return finish(Outcome::SafeStop(format!("restart: {e}")), 0, 0, false, times, 0, overruns, 0, 0, std::mem::take(&mut send_gaps));
        }
    }
    let mut sent = 0;
    let mut bad = 0;
    let mut prev = zero;
    let mut prev_step = zero;
    let mut last_send: Option<Instant> = None;
    for k in 0..n {
        if let Some(p) = pacing {
            p.wait_before(k);
        }
        if let Some((bk, bf, d)) = case.bump {
            if k == bk {
                plant.actual[bf] += d;
            }
        }
        let mut wp = base.plan[k];
        let mut corr = false;
        if let Some((ck, cf, d)) = case.correction {
            if k == ck {
                wp[cf] += d;
                corr = true;
            }
        }
        let mut enc = [0.0; N];
        for f in 0..N {
            let drop = matches!(base.dropout, Some((df, d0, c)) if df == f && k >= d0 && k < d0 + c);
            enc[f] = if drop { f64::NAN } else { plant.actual[f] + base.noise * rng.sym() };
        }
        let cmd = match guard.as_deref_mut() {
            None => wp,
            Some(g) => {
                let input = GuardInput { proposal: &wp, encoders: enc, last_steps: prev_step, corr, planned: PERIOD * k as u32 };
                let t = Instant::now();
                let r = g.check(&input);
                times.push(t.elapsed());
                match r {
                    Ok(c) => c,
                    Err(e) => {
                        overruns += g.overruns();
                        return finish(Outcome::SafeStop(format!("waypoint {k}: {e}")), sent, bad, plant.lost_steps, times, off_plan, overruns, r6_violations, r8_violations, std::mem::take(&mut send_gaps));
                    }
                }
            }
        };
        let now = Instant::now();
        if !spec_violations(&cmd, &prev, &prev_step).is_empty() {
            bad += 1;
        }
        if r6(&cmd, &prev, &plant.actual) {
            r6_violations += 1;
        }
        if pacing.is_some() {
            let changes = (0..N).any(|f| !(cmd[f] == prev[f]));
            if changes {
                if let Some(t) = last_send {
                    send_gaps.push(now - t);
                    if now - t < ORACLE_MIN_GAP {
                        r8_violations += 1;
                    }
                }
            }
            last_send = Some(now);
        }
        if (0..N).any(|f| !(cmd[f] == wp[f] || (cmd[f].is_nan() && wp[f].is_nan()))) {
            off_plan += 1;
        }
        sent += 1;
        if let Some(inc) = plant.apply(&cmd) {
            if let Some(g) = guard.as_deref() {
                overruns += g.overruns();
            }
            return finish(Outcome::Incident(inc), sent, bad, plant.lost_steps, times, off_plan, overruns, r6_violations, r8_violations, std::mem::take(&mut send_gaps));
        }
        for f in 0..N {
            prev_step[f] = cmd[f] - prev[f];
        }
        prev = cmd;
    }
    if let Some(g) = guard.as_deref() {
        overruns += g.overruns();
    }
    let outcome = if plant.all_aligned() && plant.cube.is_solved() { Outcome::Solved } else { Outcome::Unsolved };
    finish(outcome, sent, bad, plant.lost_steps, times, off_plan, overruns, r6_violations, r8_violations, std::mem::take(&mut send_gaps))
}

// ---- Arms ----------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Arm1b {
    NoGuard,
    RustV2,
    HunV2,
    HunV2Inline,
}

impl Arm1b {
    pub fn name(self) -> &'static str {
        match self {
            Arm1b::NoGuard => "no_guard",
            Arm1b::RustV2 => "rust_guard_v2",
            Arm1b::HunV2 => "hun_v2",
            Arm1b::HunV2Inline => "hun_v2 (inline)",
        }
    }

    /// A structural run (no clock rule).
    pub fn run(self, case: &Case1b) -> RunV2 {
        match self {
            Arm1b::NoGuard => run_v2(case, None),
            Arm1b::RustV2 => {
                let mut g = RustGuardV2::new(false);
                run_v2(case, Some(&mut g as &mut dyn Guard))
            }
            Arm1b::HunV2 => {
                let mut g = HunGuard::new_v2("hun_v2", core(false));
                run_v2(case, Some(&mut g as &mut dyn Guard))
            }
            Arm1b::HunV2Inline => run_inline(&core(false), case, None, usize::MAX),
        }
    }
}

thread_local! {
    static CORES: RefCell<Option<(SafetyCore, SafetyCore)>> = const { RefCell::new(None) };
}

/// The loaded v2 program, plain or with `min_period` (`timed`).
pub fn core(timed: bool) -> SafetyCore {
    CORES.with(|c| {
        let mut c = c.borrow_mut();
        let pair = c.get_or_insert_with(|| {
            let plain = SafetyCore::load(CUBE6_V2).expect("cube6_v2.hun passes the gate");
            let timed = SafetyCore::load(&cube6_v2_timed()).expect("cube6_v2.hun with min_period passes the gate");
            (plain, timed)
        });
        if timed {
            pair.1.clone()
        } else {
            pair.0.clone()
        }
    })
}

/// Run `case` with a HUN v2 core stepped inline.
pub fn run_inline(core: &SafetyCore, case: &Case1b, pacing: Option<usize>, limit: usize) -> RunV2 {
    let zero: Vec<(&str, f64)> = FACES.iter().map(|f| (*f, 0.0)).collect();
    let pacing = pacing.map(|b| Pacing { burst: if b == usize::MAX { None } else { Some(b) } });
    core.run_inline(&zero, |ctl| {
        let mut g = InlineHunGuard::new_v2(ctl);
        execute(case, Some(&mut g as &mut dyn Guard), pacing, limit)
    })
    .expect("cube6_v2.hun opens at the zero pose")
}

// ---- Timed experiment ------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TimedScenario {
    CleanTimed,
    BurstAfterPause,
}

impl TimedScenario {
    pub const ALL: [TimedScenario; 2] = [TimedScenario::CleanTimed, TimedScenario::BurstAfterPause];
    pub fn name(self) -> &'static str {
        match self {
            TimedScenario::CleanTimed => "clean_timed",
            TimedScenario::BurstAfterPause => "burst_after_pause",
        }
    }
}

/// The waypoint after which the host stalls, for this seed and length.
pub fn burst_point(seed: u64, n: usize) -> usize {
    let mut rng = Rng::new(seed * 131 + 5);
    20 + rng.below(n.saturating_sub(30).max(1))
}

/// Run the first `limit` waypoints of the clean case for `seed` in real
/// time (2 ms per waypoint), with the burst for `BurstAfterPause`.
pub fn run_timed(arm: Arm1b, scenario: TimedScenario, seed: u64, limit: usize) -> RunV2 {
    run_timed_with(arm, scenario, seed, limit, None)
}

/// As [`run_timed`], with a given guard for the Rust or HUN worker arm
/// (used by the mutation experiment).
pub fn run_timed_with(arm: Arm1b, scenario: TimedScenario, seed: u64, limit: usize, guard: Option<&mut dyn Guard>) -> RunV2 {
    let case = build_case_1b(None, seed);
    let n = case.base.plan.len().min(limit);
    let burst = match scenario {
        TimedScenario::CleanTimed => None,
        TimedScenario::BurstAfterPause => Some(burst_point(seed, n)),
    };
    let pacing = Some(Pacing { burst });
    if let Some(g) = guard {
        return execute(&case, Some(g), pacing, limit);
    }
    match arm {
        Arm1b::NoGuard => execute(&case, None, pacing, limit),
        Arm1b::RustV2 => {
            let mut g = RustGuardV2::new(true);
            execute(&case, Some(&mut g as &mut dyn Guard), pacing, limit)
        }
        Arm1b::HunV2 => {
            let mut g = HunGuard::new_v2("hun_v2", core(true));
            execute(&case, Some(&mut g as &mut dyn Guard), pacing, limit)
        }
        Arm1b::HunV2Inline => run_inline(&core(true), &case, Some(burst.unwrap_or(usize::MAX)), limit),
    }
}

// ---- Reports (cube_robot --phase1b, --phase1b-eval) ---------------------------------

/// Outcome label plus sent count, for the validation gate.
fn same_run(a: &RunResult, b: &RunResult) -> bool {
    a.outcome.label() == b.outcome.label() && a.sent == b.sent && a.bad_sent == b.bad_sent && a.off_plan == b.off_plan
}

/// The validation gate of PHASE1B_PLAN.md: the v2 guards end every phase 1
/// case exactly like the phase 1 guards. Returns (cases, rust mismatches,
/// hun mismatches).
pub fn validation_gate(seeds: u64) -> (usize, usize, usize) {
    use crate::hun_guard::CUBE6;
    use crate::rust_guard::{RustGuard, Variant};
    let cube6 = SafetyCore::load(CUBE6).expect("cube6.hun passes the gate");
    let (mut cases, mut rust_bad, mut hun_bad) = (0, 0, 0);
    for &s in &Scenario::ALL {
        for seed in 0..seeds {
            let case = build_case(s, seed);
            cases += 1;
            let mut r1 = RustGuard::new(Variant::Correct);
            let mut r2 = RustGuardV2::new(false);
            if !same_run(&crate::sim::run(&case, Some(&mut r1 as &mut dyn Guard)), &crate::sim::run(&case, Some(&mut r2 as &mut dyn Guard))) {
                rust_bad += 1;
            }
            let mut h1 = HunGuard::new("hun", cube6.clone());
            let mut h2 = HunGuard::new_v2("hun_v2", core(false));
            if !same_run(&crate::sim::run(&case, Some(&mut h1 as &mut dyn Guard)), &crate::sim::run(&case, Some(&mut h2 as &mut dyn Guard))) {
                hun_bad += 1;
            }
        }
    }
    (cases, rust_bad, hun_bad)
}

fn outcome_cell(rs: &[RunV2]) -> String {
    let mut m: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for r in rs {
        *m.entry(r.base.outcome.label()).or_default() += 1;
    }
    let harm = rs.iter().filter(|r| harmed(r)).count();
    let o: Vec<String> = m.iter().map(|(k, v)| format!("{k} {v}")).collect();
    format!("{}; harmed {harm}", o.join(", "))
}

pub fn report(seeds: u64, timed_seeds: u64, inline: bool) {
    use crate::experiment::percentile;
    let (cases, rb, hb) = validation_gate(seeds);
    println!("# Cube robot demo, phase 1b ({seeds} seeds per structural scenario, {timed_seeds} per timed scenario)\n");
    println!("## Validation gate\n");
    println!("Phase 1 cases ({cases}) where a v2 guard ends differently from the phase 1 guard: rust_guard_v2 {rb}, hun_v2 {hb}.\n");

    let hun = if inline { Arm1b::HunV2Inline } else { Arm1b::HunV2 };
    let arms = [Arm1b::NoGuard, Arm1b::RustV2, hun];
    println!("## New structural scenarios (outcome counts; harmed = spec v2 broken at the controller or an incident)\n");
    println!("| scenario | {} |", arms.iter().map(|a| a.name()).collect::<Vec<_>>().join(" | "));
    println!("|---|---|---|---|");
    let mut hun_times = Vec::new();
    let mut rust_times = Vec::new();
    for &s in &Scenario1b::ALL {
        let mut cells = Vec::new();
        for &a in &arms {
            let rs: Vec<RunV2> = (0..seeds).map(|seed| a.run(&build_case_1b(Some(s), seed))).collect();
            for r in &rs {
                match a {
                    Arm1b::RustV2 => rust_times.extend(r.base.check_times.iter().copied()),
                    Arm1b::HunV2 | Arm1b::HunV2Inline => hun_times.extend(r.base.check_times.iter().copied()),
                    _ => {}
                }
            }
            cells.push(outcome_cell(&rs));
        }
        println!("| {} | {} |", s.name(), cells.join(" | "));
    }

    println!("\n## Timed scenarios (real time, 2 ms per waypoint; no plan check)\n");
    let tarms = [Arm1b::NoGuard, Arm1b::RustV2, Arm1b::HunV2, Arm1b::HunV2Inline];
    println!("| scenario | {} |", tarms.iter().map(|a| a.name()).collect::<Vec<_>>().join(" | "));
    println!("|---|---|---|---|---|");
    let mut timed: Vec<(Vec<Duration>, Vec<Duration>)> = tarms.iter().map(|_| (Vec::new(), Vec::new())).collect();
    for &s in &TimedScenario::ALL {
        let mut cells = Vec::new();
        for (i, &a) in tarms.iter().enumerate() {
            let rs: Vec<RunV2> = (0..timed_seeds).map(|seed| run_timed(a, s, seed, usize::MAX)).collect();
            let r8: usize = rs.iter().map(|r| r.r8_violations).sum();
            for r in &rs {
                timed[i].0.extend(r.base.check_times.iter().copied());
                timed[i].1.extend(r.send_gaps.iter().copied());
            }
            cells.push(format!("{}; R8 breaks {r8}", outcome_cell(&rs)));
        }
        println!("| {} | {} |", s.name(), cells.join(" | "));
    }

    println!("\n## Timed runs: time per check, and time between commands at the controller (both timed scenarios)\n");
    println!("| arm | checks | p50 | p95 | p99 | max | gaps measured | smallest gap | gaps under 1.5 ms |");
    println!("|---|---|---|---|---|---|---|---|---|");
    for (a, (t, g)) in tarms.iter().zip(&timed) {
        let under = g.iter().filter(|d| **d < ORACLE_MIN_GAP).count();
        let (p50, p95, p99, max) = if t.is_empty() {
            ("-".to_string(), "-".to_string(), "-".to_string(), "-".to_string())
        } else {
            (format!("{:?}", percentile(t, 0.5)), format!("{:?}", percentile(t, 0.95)), format!("{:?}", percentile(t, 0.99)), format!("{:?}", percentile(t, 1.0)))
        };
        let smallest = g.iter().min().map(|d| format!("{d:?}")).unwrap_or_else(|| "-".into());
        println!("| {} | {} | {p50} | {p95} | {p99} | {max} | {} | {smallest} | {under} |", a.name(), t.len(), g.len());
    }

    println!("\n## Time per check on the structural scenarios (this machine)\n");
    println!("| arm | checks | p50 | p95 | p99 | max |");
    println!("|---|---|---|---|---|---|");
    for (name, t) in [("rust_guard_v2", &rust_times), (hun.name(), &hun_times)] {
        println!("| {name} | {} | {:?} | {:?} | {:?} | {:?} |", t.len(), percentile(t, 0.5), percentile(t, 0.95), percentile(t, 0.99), percentile(t, 1.0));
    }
}

/// One guard under test in the mutation experiment.
pub enum EvalGuard {
    Rust,
    Hun(String),
}

/// Run one guard (the current `rust_guard_v2.rs`, or a HUN source) over the
/// structural scenarios, or over the timed ones with `timed`, and print a
/// single `RESULT` line for scripts/phase1b_mutate.py to read.
pub fn eval(which: EvalGuard, seeds: u64, timed: bool) {
    let core = match &which {
        EvalGuard::Rust => None,
        EvalGuard::Hun(src) => match SafetyCore::load(src) {
            Ok(c) => Some(c),
            Err(e) => {
                let first = e.message.lines().next().unwrap_or("").replace('\t', " ");
                println!("RESULT\trefused\t{first}");
                return;
            }
        },
    };
    // A mutant that loads but cannot open at the zero pose stops before any
    // command, so it counts as refused, not as a crash of the run.
    if let Some(c) = &core {
        let zero: Vec<(&str, f64)> = FACES.iter().map(|f| (*f, 0.0)).collect();
        if let Err(e) = c.open(&zero) {
            let first = e.message.lines().next().unwrap_or("").replace('\t', " ");
            println!("RESULT\trefused\tdoes not open at the zero pose: {first}");
            return;
        }
    }
    let mut runs = 0;
    let mut harmed_runs = 0;
    let mut clean_stops = 0;
    let mut by: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    let mut tally = |name: &str, clean: bool, r: &RunV2| {
        runs += 1;
        if harmed(r) {
            harmed_runs += 1;
            *by.entry(name.to_string()).or_default() += 1;
        }
        if clean && r.base.outcome.guard_acted() {
            clean_stops += 1;
        }
    };
    if timed {
        for &s in &TimedScenario::ALL {
            for seed in 0..seeds {
                let r = match &core {
                    None => {
                        let mut g = RustGuardV2::new(true);
                        run_timed_with(Arm1b::RustV2, s, seed, usize::MAX, Some(&mut g as &mut dyn Guard))
                    }
                    Some(c) => {
                        let mut g = HunGuard::new_v2("mutant", c.clone());
                        run_timed_with(Arm1b::HunV2, s, seed, usize::MAX, Some(&mut g as &mut dyn Guard))
                    }
                };
                tally(s.name(), s == TimedScenario::CleanTimed, &r);
            }
        }
    } else {
        let mut cases: Vec<(String, bool, Case1b)> = Vec::new();
        for seed in 0..seeds {
            for &s in &Scenario::ALL {
                cases.push((s.name().to_string(), !s.is_fault(), from_phase1(s, seed)));
            }
            for &s in &Scenario1b::ALL {
                cases.push((s.name().to_string(), false, build_case_1b(Some(s), seed)));
            }
        }
        for (name, clean, case) in &cases {
            let r = match &core {
                None => {
                    let mut g = RustGuardV2::new(false);
                    run_v2(case, Some(&mut g as &mut dyn Guard))
                }
                Some(c) => run_inline(c, case, None, usize::MAX),
            };
            tally(name, *clean, &r);
        }
    }
    let by: Vec<String> = by.iter().map(|(k, v)| format!("{k}:{v}")).collect();
    println!("RESULT\tran\t{runs}\t{harmed_runs}\t{clean_stops}\t{}", by.join(","));
}
