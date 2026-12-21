//! Cube robot demo, phase 1b (examples/cube_robot/PHASE1B_PLAN.md): the
//! v2 guards, the new structural and timed scenarios and the v2 oracle.
//! New test file, appended under the owner's approval for append-only new
//! tests in tests/.

// The example's modules are shared with this test; not every item is used here.
#![allow(dead_code)]

#[path = "../examples/cube_robot/cube.rs"]
mod cube;
#[path = "../examples/cube_robot/experiment.rs"]
mod experiment;
#[path = "../examples/cube_robot/hun_guard.rs"]
mod hun_guard;
#[path = "../examples/cube_robot/phase1b.rs"]
mod phase1b;
#[path = "../examples/cube_robot/rust_guard.rs"]
mod rust_guard;
#[path = "../examples/cube_robot/rust_guard_v2.rs"]
mod rust_guard_v2;
#[path = "../examples/cube_robot/sim.rs"]
mod sim;

use hun_guard::{HunGuard, CUBE6};
use phase1b::{
    build_case_1b, burst_point, harmed, run_inline, run_timed, run_timed_with, run_v2, with_min_period, Arm1b, RunV2, Scenario1b,
    TimedScenario, CUBE6_V2,
};
use rust_guard::{RustGuard, Variant};
use rust_guard_v2::RustGuardV2;
use sim::{build_case, run, Guard, Outcome, Scenario};

/// `src` with a 10 s reflex deadline instead of 20 ms. A session drops the
/// commands of a late round (D86), so on a busy machine one round that the OS
/// held up for 20 ms ended a scenario early and failed these tests. What a
/// late round does is tested in tests/session_overrun_hold.rs.
fn without_deadline_pressure(src: &str) -> String {
    assert_eq!(src.matches("deadline 0.02s").count(), 1, "the program's reflex deadline changed");
    src.replace("deadline 0.02s", "deadline 10.0s")
}

fn hun_v2() -> HunGuard {
    HunGuard::load_v2("hun_v2", &without_deadline_pressure(CUBE6_V2)).expect("cube6_v2.hun passes the gate")
}

#[test]
fn v2_guards_end_every_phase1_case_like_the_phase1_guards() {
    let cube6 = hun_interp::safety::SafetyCore::load(&without_deadline_pressure(CUBE6)).expect("cube6.hun loads");
    for &s in &Scenario::ALL {
        for seed in 0..2 {
            let case = build_case(s, seed);
            let mut r1 = RustGuard::new(Variant::Correct);
            let mut r2 = RustGuardV2::new(false);
            let a = run(&case, Some(&mut r1 as &mut dyn Guard));
            let b = run(&case, Some(&mut r2 as &mut dyn Guard));
            assert_eq!(a.outcome.label(), b.outcome.label(), "rust {} seed {seed}", s.name());
            assert_eq!(a.sent, b.sent, "rust {} seed {seed}", s.name());
            let mut h1 = HunGuard::new("hun", cube6.clone());
            let mut h2 = hun_v2();
            let c = run(&case, Some(&mut h1 as &mut dyn Guard));
            let d = run(&case, Some(&mut h2 as &mut dyn Guard));
            assert_eq!(c.outcome.label(), d.outcome.label(), "hun {} seed {seed}", s.name());
            assert_eq!(c.sent, d.sent, "hun {} seed {seed}", s.name());
        }
    }
}

#[test]
fn clean_runs_without_a_guard_break_no_v2_rule() {
    for seed in 0..5 {
        let case = build_case_1b(None, seed);
        let r = run_v2(&case, None);
        assert_eq!(r.base.outcome, Outcome::Solved, "seed {seed}");
        assert_eq!(r.base.bad_sent, 0, "seed {seed}");
        assert_eq!(r.r6_violations, 0, "seed {seed}");
    }
}

#[test]
fn each_new_scenario_harms_without_a_guard_and_is_stopped_by_both_guards() {
    for &s in &Scenario1b::ALL {
        for seed in 0..3 {
            let case = build_case_1b(Some(s), seed);
            let none = run_v2(&case, None);
            assert!(harmed(&none), "{} seed {seed}: no guard should harm, got {:?}", s.name(), none.base.outcome);
            for arm in [Arm1b::RustV2, Arm1b::HunV2] {
                let r = arm.run(&case);
                assert!(!harmed(&r), "{} seed {seed} {}: harmed ({:?}, r6 {})", s.name(), arm.name(), r.base.outcome, r.r6_violations);
                assert!(r.base.outcome.guard_acted(), "{} seed {seed} {}: {:?}", s.name(), arm.name(), r.base.outcome);
            }
        }
    }
}

/// `run_timed` for seed 0 and 60 waypoints, with the HUN arms' reflex
/// deadline relaxed. `min_period`, the clock rule under test, is unchanged.
fn run_timed_60(arm: Arm1b, scenario: TimedScenario) -> RunV2 {
    let core = || {
        let src = with_min_period(&without_deadline_pressure(CUBE6_V2), "0.0015s");
        hun_interp::safety::SafetyCore::load(&src).expect("cube6_v2.hun with min_period passes the gate")
    };
    match arm {
        Arm1b::NoGuard | Arm1b::RustV2 => run_timed(arm, scenario, 0, 60),
        Arm1b::HunV2 => {
            let mut g = HunGuard::new_v2("hun_v2", core());
            run_timed_with(arm, scenario, 0, 60, Some(&mut g as &mut dyn Guard))
        }
        Arm1b::HunV2Inline => {
            let case = build_case_1b(None, 0);
            let burst = match scenario {
                TimedScenario::CleanTimed => usize::MAX,
                TimedScenario::BurstAfterPause => burst_point(0, case.base.plan.len().min(60)),
            };
            run_inline(&core(), &case, Some(burst), 60)
        }
    }
}

#[test]
fn timed_burst_is_stopped_by_both_clocks_and_clean_timed_runs_are_not() {
    for (arm, ok) in [(Arm1b::NoGuard, false), (Arm1b::RustV2, true), (Arm1b::HunV2, true), (Arm1b::HunV2Inline, true)] {
        let clean = run_timed_60(arm, TimedScenario::CleanTimed);
        assert_eq!(clean.base.outcome, Outcome::Unsolved, "{}: clean_timed ran its 60 waypoints", arm.name());
        assert_eq!(clean.r8_violations, 0, "{}", arm.name());
        let burst = run_timed_60(arm, TimedScenario::BurstAfterPause);
        if ok {
            assert_eq!(burst.r8_violations, 0, "{}", arm.name());
            assert!(burst.base.outcome.guard_acted(), "{}: {:?}", arm.name(), burst.base.outcome);
        } else {
            assert!(burst.r8_violations > 0, "no guard sends the burst");
        }
    }
}

/// Wraps the block that opens on the first line equal to `opener` (after
/// trimming) in `if present(<joint>) { ... }`, keeping the indentation.
fn wrap_in_present(src: &str, opener: &str, joint: &str) -> String {
    let mut lines: Vec<String> = src.lines().map(str::to_string).collect();
    let i = lines.iter().position(|l| l.trim() == opener).expect("opener line");
    let indent = lines[i].len() - lines[i].trim_start().len();
    let close = (i + 1..lines.len())
        .find(|&j| lines[j].trim() == "}" && lines[j].len() - lines[j].trim_start().len() == indent)
        .expect("closing brace");
    lines[close].push_str(" }");
    lines[i] = format!("{}if present({joint}) {{ {}", " ".repeat(indent), lines[i].trim());
    lines.join("\n") + "\n"
}

// Hand mutant H1 (S5): the up face checks its neighbour `left` through the
// joint's read-back (the last command) instead of the encoder. Once the
// author adds the presence check the first refusal asks for, D53 refuses
// the program, because a read-back of `left` carries left's AI origin.
#[test]
fn reading_a_neighbours_command_instead_of_its_encoder_is_refused_at_load() {
    let mutant = CUBE6_V2.replacen(
        "neighbours_ok(sense e_left, sense e_right, sense e_front, sense e_back)",
        "neighbours_ok(left, sense e_right, sense e_front, sense e_back)",
        1,
    );
    let first = hun_interp::safety::SafetyCore::load(&mutant).err().expect("refused");
    assert!(first.message.contains("got Missing"), "{}", first.message);
    let fixed = wrap_in_present(&mutant, "if present(proposal_up) {", "left");
    let second = hun_interp::safety::SafetyCore::load(&fixed).err().expect("still refused");
    assert!(second.message.contains("D53") && second.message.contains("'left'"), "{}", second.message);
}

// The cost of the same rule: rust_guard_v2 also refuses to move a face while
// an adjacent face's proposal moves it in the same step. HUN cannot express
// that second check, because it makes up's command depend on left's AI
// proposal. hun_v2 relies on the encoders alone (mutant H4b in the results).
#[test]
fn hun_refuses_a_check_that_two_adjacent_faces_are_not_commanded_together() {
    let anchor = "if neighbours_ok(sense e_left, sense e_right, sense e_front, sense e_back) {\n                                        set up = guard(r_up, up)";
    // A Windows checkout may give the file CRLF line ends; the anchor uses LF.
    let src = CUBE6_V2.replace("\r\n", "\n");
    assert!(src.contains(anchor));
    let together = src.replacen(
        anchor,
        "if neighbours_ok(sense e_left, sense e_right, sense e_front, sense e_back) {\n                                        if present(proposal_left) { if present(left) {\n                                          if unwrap_untrusted(proposal_left) - left < 0.000001rad { set up = guard(r_up, up) }\n                                        } }",
        1,
    );
    let e = hun_interp::safety::SafetyCore::load(&together).err().expect("refused");
    assert!(e.message.contains("D53") && e.message.contains("'left'"), "{}", e.message);
}
