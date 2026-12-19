//! Inline mode: the host's control loop and the HUN rounds share one
//! thread, so a step is a plain function call with no thread hop.
//!
//! `SafetyCore::run_inline` must decide exactly what `SafetyCore::open`
//! decides. These tests drive both with the same inputs and compare the
//! whole `StepReport` after accepted, rejected, missing-sensor, trapped
//! and hold-zero rounds. New test file, appended to tests/ (owner
//! approval for append-only new tests, D54/D55).

use hun_interp::safety::{JointOutcome, SafetyCore, StepInput, StepReport, Verdict};
use std::time::{Duration, Instant};

const ARM3: &str = include_str!("../integrations/ros2/arm3.hun");

const TRAPS_ON_GO: &str = "hun 0\nrobot r {\n  joints: a: rad\n  sensors: cmd0: rad, go: rad\n  limits: a: -3.0rad..3.0rad\n  ratelimits: a: 0.5rad\n  hold: keep\n  fn f(x: rad) -> rad {\n    return f(x)\n  }\n  reflex c() -> rad {\n    deadline 0.002s\n    if present(sense cmd0) { set a = guard(sense cmd0, a) }\n    if present(sense go) { let y = f(0.0rad) }\n    return 0.0rad\n  }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n";

const HOLD_ZERO: &str = "hun 0\nrobot r {\n  joints: a: rad, b: rad\n  sensors: s: rad\n  limits: a: -3.0rad..3.0rad, b: -3.0rad..3.0rad\n  hold: zero\n  reflex c() -> rad {\n    deadline 0.002s\n    if present(sense s) { set a = guard(sense s, a) }\n    print(1)\n    return 0.0rad\n  }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { set b = guard(0.3rad, b) }\n}\n";

fn sensed(input: StepInput) -> StepInput {
    input.sense("q1", 0.0).sense("q2", 0.0).sense("q3", 0.0)
}

/// Run `inputs` through a worker controller and through inline mode and
/// return both report lists.
fn both(src: &str, seeds: &[(&str, f64)], inputs: &[StepInput]) -> (Vec<StepReport>, Vec<StepReport>) {
    let core = SafetyCore::load(src).expect("loads");
    let mut worker = core.open(seeds).expect("open");
    let by_worker: Vec<StepReport> = inputs.iter().map(|i| worker.step(i)).collect();
    let inline = core
        .run_inline(seeds, |ctl| inputs.iter().map(|i| ctl.step(i)).collect::<Vec<_>>())
        .expect("run_inline");
    (by_worker, inline)
}

fn assert_same_reports(src_name: &str, worker: &[StepReport], inline: &[StepReport]) {
    assert_eq!(worker.len(), inline.len());
    for (i, (w, n)) in worker.iter().zip(inline).enumerate() {
        assert_eq!(w, n, "{src_name} step {i}: inline report must equal the worker report");
        for (a, b) in w.commands.iter().zip(&n.commands) {
            assert_eq!(a.value.to_bits(), b.value.to_bits(), "{src_name} step {i}: exact bits");
        }
    }
}

#[test]
fn inline_reports_equal_worker_reports_on_arm3() {
    let inputs = vec![
        sensed(StepInput::new().propose("j1", 0.1).propose("j2", -0.05)),
        sensed(StepInput::new().propose("j1", 0.1 + 1.0 / 3.0 * 0.1)),
        sensed(StepInput::new().propose("j1", 1.4)),
        sensed(StepInput::new().propose("j3", 9.0)),
        sensed(StepInput::new().propose("j2", f64::NAN)),
        StepInput::new().propose("j1", 0.2).sense("q1", 0.0),
        sensed(StepInput::new().propose("nope", 1.0)).sense("q2", f64::INFINITY),
        sensed(StepInput::new()),
    ];
    let (w, n) = both(ARM3, &[("j1", 0.0), ("j2", 0.0), ("j3", 0.0)], &inputs);
    assert_same_reports("arm3", &w, &n);
}

#[test]
fn inline_reports_equal_worker_reports_through_a_trap() {
    let inputs: Vec<StepInput> = (0..8)
        .map(|i| {
            let input = StepInput::new().sense("cmd0", 0.1 * i as f64);
            if i >= 4 { input.sense("go", 0.0) } else { input }
        })
        .collect();
    let (w, n) = both(TRAPS_ON_GO, &[("a", 0.0)], &inputs);
    assert!(n.iter().any(|r| r.trap.is_some()), "the program must trap");
    assert_same_reports("trap", &w, &n);
}

#[test]
fn inline_reports_equal_worker_reports_with_hold_zero() {
    let inputs = vec![
        StepInput::new().sense("s", 0.7),
        StepInput::new(),
        StepInput::new().sense("s", -0.4),
    ];
    let (w, n) = both(HOLD_ZERO, &[], &inputs);
    assert_same_reports("hold zero", &w, &n);
}

#[test]
fn inline_refuses_the_same_seeds_as_open() {
    let core = SafetyCore::load(ARM3).expect("loads");
    for seeds in [
        vec![("j1", 0.0), ("j2", 0.0)],
        vec![("j1", 0.0), ("j2", 0.0), ("j3", 9.0)],
        vec![("j1", 0.0), ("j1", 0.0), ("j2", 0.0), ("j3", 0.0)],
        vec![("j1", 0.0), ("j2", 0.0), ("j3", 0.0), ("zz", 0.0)],
    ] {
        let by_open = core.open(&seeds).err().expect("open refuses").to_string();
        let mut ran = false;
        let by_inline = core.run_inline(&seeds, |_| ran = true).err().expect("run_inline refuses").to_string();
        assert_eq!(by_open, by_inline, "seeds {seeds:?}");
        assert!(!ran, "the body must not run when opening fails");
    }
}

#[test]
fn inline_body_borrows_caller_state_and_returns_its_value() {
    let core = SafetyCore::load(ARM3).expect("loads");
    let mut log: Vec<usize> = Vec::new();
    let out = core
        .run_inline(&[("j1", 0.0), ("j2", 0.0), ("j3", 0.0)], |ctl| {
            let r = ctl.step(&sensed(StepInput::new().propose("j1", 0.1)));
            log.push(r.commands.len());
            assert_eq!(ctl.commands(), r.commands);
            assert!(!ctl.is_held());
            assert_eq!(ctl.joints().len(), 3);
            "done"
        })
        .expect("run_inline");
    assert_eq!(out, "done");
    assert_eq!(log, vec![3]);
}

#[test]
fn inline_reopen_matches_a_freshly_opened_worker_controller() {
    // An inline host cannot leave its loop to call `open`, so it restarts
    // from real state with `reopen`. After a trap, the reopened controller
    // must decide exactly like a new worker controller opened at that pose.
    let core = SafetyCore::load(TRAPS_ON_GO).expect("loads");
    let after: Vec<StepInput> = (0..3).map(|i| StepInput::new().sense("cmd0", 0.9 + 0.2 * i as f64)).collect();
    let mut fresh = core.open(&[("a", 0.7)]).expect("open");
    let by_worker: Vec<StepReport> = after.iter().map(|i| fresh.step(i)).collect();
    let by_inline = core
        .run_inline(&[("a", 0.0)], |ctl| {
            ctl.step(&StepInput::new().sense("cmd0", 0.3).sense("go", 0.0));
            assert!(ctl.is_held(), "the program must trap first");
            ctl.reopen(&[("a", 0.7)]).expect("reopen");
            assert!(!ctl.is_held(), "a reopened controller is not held");
            after.iter().map(|i| ctl.step(i)).collect::<Vec<_>>()
        })
        .expect("run_inline");
    assert_same_reports("reopen", &by_worker, &by_inline);
}

#[test]
fn inline_reopen_refuses_bad_seeds_and_keeps_the_old_controller() {
    let core = SafetyCore::load(ARM3).expect("loads");
    let bad = [("j1", 0.0), ("j2", 0.0), ("j3", 9.0)];
    let by_open = core.open(&bad).err().expect("open refuses").to_string();
    core.run_inline(&[("j1", 0.0), ("j2", 0.0), ("j3", 0.0)], |ctl| {
        ctl.step(&sensed(StepInput::new().propose("j1", 0.1)));
        let before = ctl.commands();
        let err = ctl.reopen(&bad).err().expect("reopen refuses").to_string();
        assert_eq!(err, by_open);
        assert_eq!(ctl.commands(), before, "a refused reopen leaves the controller as it was");
    })
    .expect("run_inline");
}

// D67 in inline mode: the step clock lives in the shared session state, so a
// step that comes too early is rejected the same way in both modes.
#[test]
fn inline_mode_enforces_min_period_like_the_worker() {
    let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  min_period: 0.2s\n  hold: keep\n  reflex c() -> rad { deadline 0.5s\n    if present(proposal_shoulder) {\n      set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.5s\n    propose shoulder = ai(\"x\")\n    return 0.0 }\n  main { print(1) }\n}\n";
    let inputs = [StepInput::new().propose("shoulder", 0.5), StepInput::new().propose("shoulder", 0.6)];
    let (worker, inline) = both(src, &[], &inputs);
    assert_eq!(worker[1].verdict, Verdict::Rejected, "worker: {:?}", worker[1].reject_reasons);
    assert_same_reports_except_timing(&worker, &inline);
}

/// The too-early reason quotes the measured gap, which differs between
/// runs, so compare everything but the text of that reason.
fn assert_same_reports_except_timing(worker: &[StepReport], inline: &[StepReport]) {
    assert_eq!(worker.len(), inline.len());
    for (w, n) in worker.iter().zip(inline) {
        assert_eq!(w.verdict, n.verdict);
        assert_eq!(w.commands, n.commands);
        assert_eq!(w.reject_reasons.len(), n.reject_reasons.len());
        assert_eq!(w.outcomes.len(), n.outcomes.len());
        for (a, b) in w.outcomes.iter().zip(&n.outcomes) {
            assert_eq!(a.joint, b.joint);
            match (&a.outcome, &b.outcome) {
                (JointOutcome::Rejected { reason: x }, JointOutcome::Rejected { reason: y }) => {
                    assert!(x.contains("too early") && y.contains("too early"), "{x} / {y}")
                }
                (x, y) => assert_eq!(x, y),
            }
        }
    }
}

// The phase 1b gap (PHASE1B_RESULTS.md section 5; this was
// `gap_min_period_counts_from_step_start_so_a_slow_step_lets_the_next_out_at_once`,
// which pinned the gap), kept as a regression test with wider timings so
// a slow runner cannot flip it: a step that takes longer than `min_period` used to let the next
// step out at once, because the clock ran from the start of each step.
// Step 1 spins for about 50 ms in a release build (about 330 ms in a
// debug build) on the machine this was written on; `min_period` is 10 ms
// and step 2 is sent the moment step 1 returns. Before D75 step 2 was accepted; now it is refused.
#[test]
fn a_step_slower_than_min_period_no_longer_lets_the_next_step_out_at_once() {
    let src = "hun 0\nrobot r {\n  joints: a: rad\n  sensors: slow: dimensionless\n  limits: a: -1.0rad..1.0rad\n  ratelimits: a: 0.5rad\n  min_period: 0.01s\n  hold: keep\n  reflex c() -> rad {\n    deadline 10.0s\n    if present(sense slow) {\n      if sense slow > 0.5 {\n        let x = 0.0\n        for i in 0..<500000 { x = x + 1.0 }\n      }\n      if present(proposal_a) {\n        if present(a) {\n          set a = guard(unwrap_untrusted(proposal_a), a)\n        }\n      }\n    }\n    return 0.0rad\n  }\n  think p() -> dimensionless {\n    deadline 0.5s\n    propose a = ai(\"a\")\n    return 0.0\n  }\n  main { print(\"ok\") }\n}\n";
    let core = SafetyCore::load(src).expect("loads");
    let slow = StepInput::new().propose("a", 0.1).sense("slow", 1.0);
    let next = StepInput::new().propose("a", 0.2).sense("slow", 0.0);
    let check = |mode: &str, step: &mut dyn FnMut(&StepInput) -> StepReport| {
        let t = Instant::now();
        let first = step(&slow);
        let took = t.elapsed();
        assert!(took > Duration::from_millis(10), "{mode}: step 1 took {took:?}; the test needs it slower than min_period");
        assert_eq!(first.trap, None, "{mode}: step 1 must finish its loop");
        assert_eq!(first.verdict, Verdict::Accepted, "{mode}: {:?}", first.reject_reasons);
        let second = step(&next);
        assert!(second.verdict == Verdict::Rejected && second.reject_reasons.iter().any(|x| x.contains("step too early")), "{mode}: step 2 right after a slow step must be refused: {:?}", second.reject_reasons);
        assert_eq!(second.commands[0].value, 0.1, "{mode}: the motor keeps step 1's command");
    };
    let mut worker = core.open(&[("a", 0.0)]).expect("open");
    check("worker", &mut |i| worker.step(i));
    core.run_inline(&[("a", 0.0)], |ctl| check("inline", &mut |i| ctl.step(i))).expect("inline");
}
