//! D61: the typed Rust library API (`hun_interp::safety`).
//!
//! These tests drive the public API exactly as an outside Rust crate
//! would. They are new tests appended to tests/ (owner approval for
//! append-only new tests, D54/D55); no existing test is changed.

use hun_interp::safety::{HoldPolicy, SafetyCore, StepInput, Verdict};
use std::collections::HashMap;

/// The same three-joint arm the ROS 2 demo uses (integrations/ros2/arm3.hun):
/// joints j1..j3 in rad, position sensors q1..q3, a 0.2 rad per-round cap,
/// and AI proposals applied only while every position sensor is present.
const ARM3: &str = include_str!("../integrations/ros2/arm3.hun");

fn seeds0() -> Vec<(&'static str, f64)> {
    vec![("j1", 0.0), ("j2", 0.0), ("j3", 0.0)]
}

fn all_sensors(input: StepInput) -> StepInput {
    input.sense("q1", 0.0).sense("q2", 0.0).sense("q3", 0.0)
}

fn cmd(report: &hun_interp::safety::StepReport, joint: &str) -> Option<f64> {
    report.commands.iter().find(|c| c.joint == joint).map(|c| c.value)
}

#[test]
fn load_exposes_joints_sensors_limits_and_hold() {
    let core = SafetyCore::load(ARM3).expect("arm3 loads");
    assert_eq!(core.robot_name(), "arm3");
    let names: Vec<&str> = core.joints().iter().map(|j| j.name.as_str()).collect();
    assert_eq!(names, vec!["j1", "j2", "j3"], "declaration order");
    let j2 = core.joint("j2").expect("j2 spec");
    assert_eq!(j2.unit, "rad");
    assert_eq!(j2.limits, (-1.5, 1.5));
    assert_eq!(j2.rate_limit, Some(0.2));
    let sensors: Vec<&str> = core.sensors().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(sensors, vec!["q1", "q2", "q3"]);
    assert_eq!(core.hold_policy(), HoldPolicy::Keep);
}

#[test]
fn load_refuses_a_program_that_fails_the_compile_gate() {
    // AI output straight into guard without present/unwrap is a compile error.
    let bad = include_str!("../examples/bad_direct_ai.hun");
    let err = SafetyCore::load(bad).err().expect("bad program must not load");
    assert!(!err.message.is_empty());
    // Same verdict as the CLI/run_source path: one gate for every entry point.
    let out = hun_interp::run_source(bad, 1, &HashMap::new(), &HashMap::new());
    assert_eq!(out.outcome, "compile_error");
    assert_eq!(Some(err.message.clone()), out.error, "library and CLI must report the same gate error");
}

#[test]
fn open_refuses_missing_unknown_nonfinite_and_out_of_limit_seeds() {
    let core = SafetyCore::load(ARM3).unwrap();
    // capped joint without a seed (D40.3)
    let e = core.open(&[("j1", 0.0), ("j2", 0.0)]).err().expect("missing seed refused");
    assert!(e.message.contains("j3"), "{}", e.message);
    // unknown joint name: a typo must not be ignored silently
    let e = core.open(&[("j1", 0.0), ("j2", 0.0), ("j3", 0.0), ("j4", 0.0)]).err().expect("unknown seed refused");
    assert!(e.message.contains("j4"), "{}", e.message);
    // non-finite and out-of-limit seeds (D42)
    assert!(core.open(&[("j1", f64::NAN), ("j2", 0.0), ("j3", 0.0)]).is_err());
    assert!(core.open(&[("j1", 0.0), ("j2", 9.0), ("j3", 0.0)]).is_err());
    assert!(core.open(&seeds0()).is_ok());
}

#[test]
fn proposal_inside_limits_and_cap_becomes_a_command() {
    let core = SafetyCore::load(ARM3).unwrap();
    let mut ctl = core.open(&seeds0()).unwrap();
    let r = ctl.step(&all_sensors(StepInput::new()).propose("j1", 0.1).propose("j2", -0.15).propose("j3", 0.05));
    assert_eq!(r.verdict, Verdict::Accepted, "{r:?}");
    assert_eq!(cmd(&r, "j1"), Some(0.1));
    assert_eq!(cmd(&r, "j2"), Some(-0.15));
    assert_eq!(cmd(&r, "j3"), Some(0.05));
    let order: Vec<&str> = r.commands.iter().map(|c| c.joint.as_str()).collect();
    assert_eq!(order, vec!["j1", "j2", "j3"], "commands come in declaration order");
    assert!(r.commands.iter().all(|c| c.unit == "rad"));
}

#[test]
fn nan_and_out_of_range_proposals_are_rejected_and_the_joint_keeps_its_value() {
    let core = SafetyCore::load(ARM3).unwrap();
    let mut ctl = core.open(&seeds0()).unwrap();
    ctl.step(&all_sensors(StepInput::new()).propose("j1", 0.1));
    // NaN from the AI
    let r = ctl.step(&all_sensors(StepInput::new()).propose("j1", f64::NAN));
    assert_eq!(r.verdict, Verdict::Rejected, "{r:?}");
    assert_eq!(cmd(&r, "j1"), Some(0.1), "rejected joint keeps its last guarded value");
    assert!(!r.reject_reasons.is_empty());
    // far outside the joint's limits
    let r = ctl.step(&all_sensors(StepInput::new()).propose("j2", 7.0));
    assert_eq!(r.verdict, Verdict::Rejected, "{r:?}");
    assert_eq!(cmd(&r, "j2"), Some(0.0), "j2 stays at its seed");
    // a jump larger than the 0.2 rad cap, inside limits
    let r = ctl.step(&all_sensors(StepInput::new()).propose("j3", 1.0));
    assert_eq!(r.verdict, Verdict::Rejected, "{r:?}");
    assert_eq!(cmd(&r, "j3"), Some(0.0));
    // the controller is not locked by rejects
    let r = ctl.step(&all_sensors(StepInput::new()).propose("j3", 0.2));
    assert_eq!(r.verdict, Verdict::Accepted, "{r:?}");
    assert_eq!(cmd(&r, "j3"), Some(0.2));
}

#[test]
fn rate_cap_holds_across_steps() {
    let core = SafetyCore::load(ARM3).unwrap();
    let mut ctl = core.open(&seeds0()).unwrap();
    let mut accepted = 0;
    for k in 1..=5 {
        let r = ctl.step(&all_sensors(StepInput::new()).propose("j1", 0.2 * k as f64));
        assert_eq!(r.verdict, Verdict::Accepted, "step {k}: {r:?}");
        accepted += 1;
    }
    assert_eq!(accepted, 5);
    assert!((ctl.commands()[0].value - 1.0).abs() < 1e-9);
    // going back down by more than the cap in one round is refused
    let r = ctl.step(&all_sensors(StepInput::new()).propose("j1", 0.5));
    assert_eq!(r.verdict, Verdict::Rejected, "{r:?}");
}

#[test]
fn missing_sensor_moves_nothing_and_is_reported() {
    let core = SafetyCore::load(ARM3).unwrap();
    let mut ctl = core.open(&seeds0()).unwrap();
    ctl.step(&all_sensors(StepInput::new()).propose("j1", 0.1));
    let r = ctl.step(&StepInput::new().sense("q1", 0.1).sense("q3", 0.0).propose("j1", 0.2));
    assert_eq!(cmd(&r, "j1"), Some(0.1), "no position feedback: the proposal is not applied");
    assert_eq!(r.missing_sensors, vec!["q2".to_string()]);
    assert_ne!(r.verdict, Verdict::Held, "a missing sensor is a hold for the round, not a trap");
}

#[test]
fn nonfinite_sensor_reading_counts_as_missing() {
    let core = SafetyCore::load(ARM3).unwrap();
    let mut ctl = core.open(&seeds0()).unwrap();
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let r = ctl.step(&StepInput::new().sense("q1", 0.0).sense("q2", bad).sense("q3", 0.0).propose("j1", 0.1));
        assert_eq!(cmd(&r, "j1"), Some(0.0), "{bad}: proposal must not apply without a finite q2");
        assert_eq!(r.missing_sensors, vec!["q2".to_string()], "{bad}");
        assert_eq!(r.nonfinite_sensors, vec!["q2".to_string()], "{bad}");
    }
}

#[test]
fn unknown_input_names_are_reported_not_used() {
    let core = SafetyCore::load(ARM3).unwrap();
    let mut ctl = core.open(&seeds0()).unwrap();
    let r = ctl.step(&all_sensors(StepInput::new()).propose("j9", 0.1).sense("q7", 1.0));
    assert_eq!(r.verdict, Verdict::Accepted);
    assert_eq!(r.unknown_inputs, vec!["proposal:j9".to_string(), "sensor:q7".to_string()]);
    assert!(r.commands.iter().all(|c| c.value == 0.0));
}

#[test]
fn trap_from_runtime_check() {
    // A user fn that recurses without bound exhausts the call depth: a
    // runtime trap. The controller must lock and keep reporting Held.
    let src = "hun 0\nrobot r {\n  joints: a: rad\n  limits: a: -1.0rad..1.0rad\n  hold: keep\n  fn f(x: rad) -> rad {\n    return f(x)\n  }\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_a) { set a = guard(unwrap_untrusted(proposal_a), a) }\n    let y = f(0.0rad)\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose a = ai(\"a\")\n    return 0.0 }\n  main { print(1) }\n}\n";
    let core = SafetyCore::load(src).expect("recursion is legal to load");
    let mut ctl = core.open(&[]).unwrap();
    let r = ctl.step(&StepInput::new().propose("a", 0.5));
    assert_eq!(r.verdict, Verdict::Held, "{r:?}");
    assert!(r.trap.is_some());
    assert!(ctl.is_held());
    let before = r.commands.clone();
    let again = ctl.step(&StepInput::new().propose("a", 0.9));
    assert_eq!(again.verdict, Verdict::Held);
    assert_eq!(again.commands, before, "no motor moves after a trap");
}

#[test]
fn load_and_open_are_safe_on_a_small_host_stack() {
    // The documented expression limit (511 operands) must not overflow a
    // 512 KiB host thread through the library API either (D14 parity).
    let expr = "1+".repeat(510) + "1";
    let src = format!(
        "hun 0\nrobot r {{\n  joints: a: rad\n  limits: a: -1.0rad..1.0rad\n  reflex c() -> rad {{ deadline 0.002s\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    return 0.0 }}\n  main {{ print({expr}) }}\n}}\n"
    );
    let ok = std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(move || {
            let core = SafetyCore::load(&src).expect("loads");
            let ctl = core.open(&[]).expect("opens");
            let raw = hun_interp::Session::open(&src, &HashMap::new(), &HashMap::new());
            raw.0.is_some() && ctl.commands().is_empty()
        })
        .unwrap()
        .join()
        .expect("small-stack thread must not overflow");
    assert!(ok);
}

#[test]
fn raw_session_refuses_out_of_limit_seed_for_an_uncapped_joint() {
    // Gap found while writing D61: D42 refused out-of-limit seeds only for
    // ratelimited joints. An uncapped joint seeded at 100 rad was accepted
    // and then reported as a motor value the host would send, without any
    // guard. Every seed must be finite, for a declared joint, and inside
    // that joint's limits.
    let src = "hun 0\nrobot r {\n  joints: a: rad\n  limits: a: -1.0rad..1.0rad\n  reflex c() -> rad { deadline 0.002s\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    return 0.0 }\n  main { print(1) }\n}\n";
    for (k, v) in [("a", 100.0), ("a", f64::NAN), ("zz", 0.0)] {
        let mut seeds = HashMap::new();
        seeds.insert(k.to_string(), v);
        let (sess, err) = hun_interp::Session::open(src, &seeds, &HashMap::new());
        assert!(sess.is_none(), "seed {k}={v} must be refused");
        assert!(err.is_some());
    }
    let mut seeds = HashMap::new();
    seeds.insert("a".to_string(), 1.0);
    let (sess, err) = hun_interp::Session::open(src, &seeds, &HashMap::new());
    assert!(sess.is_some(), "a seed at the limit edge opens: {err:?}");
}
