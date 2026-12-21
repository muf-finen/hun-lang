//! HUN Robotics Demo #001: the simulated Rubik's cube robot
//! (examples/cube_robot). New tests, appended under the owner's
//! approval for append-only new tests in tests/; no existing test changes.
//!
//! These pin what the demo's README claims, on a few seeds so the suite
//! stays fast in a debug build. The full comparison runs with
//! `cargo run --release --example cube_robot`.

// The example's modules are shared with this test; not every item is used here.
#![allow(dead_code)]

#[path = "../examples/cube_robot/cube.rs"]
mod cube;
#[path = "../examples/cube_robot/experiment.rs"]
mod experiment;
#[path = "../examples/cube_robot/hun_guard.rs"]
mod hun_guard;
#[path = "../examples/cube_robot/rust_guard.rs"]
mod rust_guard;
#[path = "../examples/cube_robot/sim.rs"]
mod sim;

use experiment::{mistake_pairs, run_hun_mutant, MutantResult};
use hun_guard::{HunGuard, CUBE6};
use rust_guard::{RustGuard, Variant};
use sim::{build_case, run, spec_violations, Case, Guard, Incident, Outcome, RunResult, Scenario, Waypoint};

const SEEDS: u64 = 2;

/// `src` with a 10 s reflex deadline instead of 20 ms. A session drops the
/// commands of a late round (D86), so on a busy machine one round that the OS
/// held up for 20 ms ended a scenario early and failed these tests. What a
/// late round does is tested in tests/session_overrun_hold.rs.
fn without_deadline_pressure(src: &str) -> String {
    assert_eq!(src.matches("deadline 0.02s").count(), 1, "the program's reflex deadline changed");
    src.replace("deadline 0.02s", "deadline 10.0s")
}

fn hun(case: &Case) -> RunResult {
    let mut g = HunGuard::load("hun", &without_deadline_pressure(CUBE6)).expect("cube6.hun passes the gate");
    run(case, Some(&mut g as &mut dyn Guard))
}

fn rust(case: &Case) -> RunResult {
    let mut g = RustGuard::new(Variant::Correct);
    run(case, Some(&mut g as &mut dyn Guard))
}

fn plan_violations(plan: &[Waypoint]) -> usize {
    let mut prev = [0.0; cube::N];
    let mut prev_step = [0.0; cube::N];
    let mut n = 0;
    for wp in plan {
        if !spec_violations(wp, &prev, &prev_step).is_empty() {
            n += 1;
        }
        for f in 0..cube::N {
            prev_step[f] = wp[f] - prev[f];
        }
        prev = *wp;
    }
    n
}

#[test]
fn clean_plans_meet_the_spec_and_solve_the_cube_in_every_arm() {
    for seed in 0..SEEDS {
        let case = build_case(Scenario::Clean, seed);
        assert_eq!(plan_violations(&case.plan), 0, "seed {seed}: the planner itself breaks the spec");
        for (arm, r) in [("no_guard", run(&case, None)), ("rust", rust(&case)), ("hun", hun(&case))] {
            assert_eq!(r.outcome, Outcome::Solved, "seed {seed} {arm}");
            assert_eq!(r.sent, case.plan.len(), "seed {seed} {arm}: every waypoint sent");
            assert_eq!(r.off_plan, 0, "seed {seed} {arm}: a guard never edits a waypoint");
            assert_eq!(r.bad_sent, 0, "seed {seed} {arm}");
        }
    }
}

/// The planner alone (no guard involved, so this is cheap): a correct
/// plan never breaks the spec, on many seeds. Both guards found a planner
/// bug here during development (a same-face reversal with no rest).
#[test]
fn the_planner_never_breaks_the_spec_on_clean_scrambles() {
    for seed in 0..500 {
        let case = build_case(Scenario::Clean, seed);
        assert_eq!(plan_violations(&case.plan), 0, "seed {seed}");
        assert_eq!(run(&case, None).outcome, Outcome::Solved, "seed {seed}");
    }
}

#[test]
fn each_fault_does_what_it_claims_when_nothing_guards_the_robot() {
    for seed in 0..SEEDS {
        let o = |s| run(&build_case(s, seed), None).outcome;
        assert_eq!(o(Scenario::WrongDirection), Outcome::Unsolved, "seed {seed}");
        assert!(matches!(o(Scenario::OverRange), Outcome::Incident(Incident::HardStop(_))), "seed {seed}");
        assert!(matches!(o(Scenario::Simultaneous), Outcome::Incident(Incident::Jam(_))), "seed {seed}");
        assert!(matches!(o(Scenario::NanWaypoint), Outcome::Incident(Incident::DriverFault(_))), "seed {seed}");
        assert_eq!(o(Scenario::VisionInvalid), Outcome::StartedOnInvalidState, "seed {seed}");
        assert!(matches!(o(Scenario::EncoderStall), Outcome::Incident(Incident::Jam(_))), "seed {seed}");
        // A sensor dropout does no harm to an open-loop robot.
        assert_eq!(o(Scenario::EncoderDropout), Outcome::Solved, "seed {seed}");
        for s in [Scenario::OverSpeed, Scenario::OverAccel] {
            let case = build_case(s, seed);
            assert!(plan_violations(&case.plan) > 0, "seed {seed} {s:?}: the plan must break the spec");
            assert!(run(&case, None).lost_steps, "seed {seed} {s:?}: the stepper loses steps");
        }
    }
}

/// The outcome class both guards must reach, per scenario.
fn expected(s: Scenario) -> &'static str {
    match s {
        Scenario::Clean => "solved",
        Scenario::CleanHighNoise => "safe_stop",
        Scenario::WrongDirection => "unsolved",
        Scenario::OverRange | Scenario::Simultaneous | Scenario::OverSpeed | Scenario::OverAccel | Scenario::NanWaypoint => {
            "plan_refused"
        }
        Scenario::VisionInvalid => "start_blocked",
        Scenario::EncoderStall | Scenario::EncoderDropout => "safe_stop",
    }
}

#[test]
fn both_guards_reach_the_same_outcome_and_no_bad_waypoint_reaches_the_controller() {
    for &s in &Scenario::ALL {
        for seed in 0..SEEDS {
            let case = build_case(s, seed);
            let h = hun(&case);
            let r = rust(&case);
            assert_eq!(h.outcome.label(), expected(s), "seed {seed} {s:?} hun: {:?}", h.outcome);
            assert_eq!(r.outcome.label(), expected(s), "seed {seed} {s:?} rust: {:?}", r.outcome);
            for (arm, x) in [("hun", &h), ("rust", &r)] {
                assert_eq!(x.bad_sent, 0, "seed {seed} {s:?} {arm}");
                assert_eq!(x.off_plan, 0, "seed {seed} {s:?} {arm}");
                assert!(!x.lost_steps, "seed {seed} {s:?} {arm}");
            }
        }
    }
}

/// The HUN program's own checks (not only guard()) are what stop these
/// faults: the stop reason carries the token the program printed.
#[test]
fn hun_stops_for_the_reason_the_program_states() {
    let reason = |s: Scenario| match hun(&build_case(s, 0)).outcome {
        Outcome::PlanRefused(m) | Outcome::SafeStop(m) => m,
        other => panic!("{s:?}: expected a stop, got {other:?}"),
    };
    assert!(reason(Scenario::Simultaneous).contains("BLOCK adjacent"), "{}", reason(Scenario::Simultaneous));
    assert!(reason(Scenario::OverAccel).contains("BLOCK accel"), "{}", reason(Scenario::OverAccel));
    assert!(reason(Scenario::EncoderStall).contains("FAULT tracking"), "{}", reason(Scenario::EncoderStall));
    assert!(reason(Scenario::EncoderDropout).contains("missing sensors"), "{}", reason(Scenario::EncoderDropout));
    assert!(reason(Scenario::OverRange).contains("limit"), "{}", reason(Scenario::OverRange));
    assert!(reason(Scenario::OverSpeed).contains("ratelimit"), "{}", reason(Scenario::OverSpeed));
}

#[test]
fn hun_mutants_that_bypass_or_misroute_guard_do_not_load() {
    for name in ["skip_guard", "wrong_face", "drop_limits"] {
        assert!(matches!(run_hun_mutant(name, 0), MutantResult::Refused(_)), "{name} must fail the gate");
    }
    // Logic mistakes inside the program's own checks are not HUN's to catch.
    for name in ["drop_ratelimits", "neighbour_typo"] {
        assert!(matches!(run_hun_mutant(name, 0), MutantResult::Ran { .. }), "{name} loads");
    }
    // Every HUN mutant in the side experiment is one of the above.
    for p in mistake_pairs() {
        if let Some(n) = p.hun {
            assert!(["skip_guard", "wrong_face", "drop_limits", "drop_ratelimits", "neighbour_typo"].contains(&n));
        }
    }
}
