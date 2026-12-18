//! The commands a step reports are the controller's motor state.
//!
//! `SafetyController::step` returns the motor state with the step's own
//! reply instead of asking the session worker a second time. These tests
//! pin that the two agree after every kind of round: accepted, rejected,
//! a missing-sensor hold, a hold-zero program and a trap. New test file,
//! appended to tests/ (owner approval for append-only new tests, D54/D55).

use hun_interp::safety::{SafetyCore, StepInput, Verdict};

const ARM3: &str = include_str!("../integrations/ros2/arm3.hun");

fn sensed(input: StepInput) -> StepInput {
    input.sense("q1", 0.0).sense("q2", 0.0).sense("q3", 0.0)
}

fn assert_same(ctl: &hun_interp::safety::SafetyController, report: &hun_interp::safety::StepReport, when: &str) {
    let fresh = ctl.commands();
    assert_eq!(report.commands, fresh, "{when}: step commands must equal the controller's motor state");
    for c in &report.commands {
        assert_eq!(c.value.to_bits(), fresh.iter().find(|f| f.joint == c.joint).unwrap().value.to_bits(), "{when}: exact bits");
    }
}

#[test]
fn step_commands_match_motor_state_through_accept_reject_and_hold() {
    let core = SafetyCore::load(ARM3).expect("arm3 loads");
    let mut ctl = core.open(&[("j1", 0.0), ("j2", 0.0), ("j3", 0.0)]).expect("open");
    let steps: Vec<(&str, StepInput)> = vec![
        ("accepted", sensed(StepInput::new().propose("j1", 0.1).propose("j2", -0.05))),
        ("accepted, a value that does not round to two places", sensed(StepInput::new().propose("j1", 0.1 + 1.0 / 3.0 * 0.1))),
        ("rejected over the rate limit", sensed(StepInput::new().propose("j1", 1.4))),
        ("rejected over the joint limit", sensed(StepInput::new().propose("j3", 9.0))),
        ("missing sensor hold", StepInput::new().propose("j1", 0.2).sense("q1", 0.0)),
        ("nothing proposed", sensed(StepInput::new())),
    ];
    let mut rejected = 0;
    for (when, input) in &steps {
        let r = ctl.step(input);
        assert_ne!(r.verdict, Verdict::Held, "{when}: arm3 must not trap here");
        rejected += (r.verdict == Verdict::Rejected) as u32;
        assert_same(&ctl, &r, when);
    }
    assert!(rejected >= 2, "the two over-limit steps must be rejected");
}

#[test]
fn step_commands_match_motor_state_after_a_trap() {
    // The reflex recurses without end once `go` is present, which traps on
    // the call-depth limit (deterministic, unlike a deadline overrun).
    // Every later step returns the locked snapshot.
    let src = "hun 0\nrobot r {\n  joints: a: rad\n  sensors: cmd0: rad, go: rad\n  limits: a: -3.0rad..3.0rad\n  ratelimits: a: 0.5rad\n  hold: keep\n  fn f(x: rad) -> rad {\n    return f(x)\n  }\n  reflex c() -> rad {\n    deadline 0.002s\n    if present(sense cmd0) { set a = guard(sense cmd0, a) }\n    if present(sense go) { let y = f(0.0rad) }\n    return 0.0rad\n  }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n";
    let core = SafetyCore::load(src).expect("loads");
    let mut ctl = core.open(&[("a", 0.0)]).expect("open");
    let mut held_seen = false;
    for i in 0..8 {
        let mut input = StepInput::new().sense("cmd0", 0.1 * i as f64);
        if i >= 4 { input = input.sense("go", 0.0); }
        let r = ctl.step(&input);
        assert_same(&ctl, &r, &format!("round {i}"));
        held_seen |= r.verdict == Verdict::Held;
    }
    assert!(held_seen, "the program must trap on the call-depth limit");
}

#[test]
fn step_commands_match_motor_state_with_hold_zero() {
    let src = "hun 0\nrobot r {\n  joints: a: rad, b: rad\n  sensors: s: rad\n  limits: a: -3.0rad..3.0rad, b: -3.0rad..3.0rad\n  hold: zero\n  reflex c() -> rad {\n    deadline 0.002s\n    if present(sense s) { set a = guard(sense s, a) }\n    return 0.0rad\n  }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { set b = guard(0.3rad, b) }\n}\n";
    let core = SafetyCore::load(src).expect("loads");
    let mut ctl = core.open(&[]).expect("open");
    for (when, input) in [
        ("sensor present", StepInput::new().sense("s", 0.7)),
        ("sensor missing, hold zero", StepInput::new()),
        ("sensor back", StepInput::new().sense("s", -0.4)),
    ] {
        let r = ctl.step(&input);
        assert_same(&ctl, &r, when);
    }
}
