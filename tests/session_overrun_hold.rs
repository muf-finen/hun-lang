// D86: in a `Session` (the typed API, `Session::step` and the C ABI
// session), a reflex round that misses its deadline releases none of its
// new commands. Every joint keeps the last value that passed guard
// (HOLD(keep), also under `hold: zero`), except that a joint whose unit is
// a rate (`.../s`, such as rad/s) is set to 0 when 0 is within its limits
// and it has no ratelimit, so a speed is not repeated; when that is not
// possible the step traps. Think and reflex deadline misses are counted
// apart and reported per step. 10 reflex misses in a row still trap.
//
// The one-shot paths (CLI, `run_source`, `hun_run_json`, the `--compile`
// binary) simulate rounds and keep counting only, as they ignore
// `min_period` (SPEC section 5, D67).
//
// Deadlines: a 1 ns deadline overruns on any machine. Where a test needs an
// on-time step first, the reflex runs a 2,000,000-iteration loop only when
// the sensor `heavy` is present, with a 10 ms deadline; the light body
// takes microseconds.

use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;

use hun_interp::ffi::{hun_free_string, hun_session_close, hun_session_open, hun_session_step};
use hun_interp::safety::{JointOutcome, SafetyCore, StepInput};
use hun_interp::{run_source, Session};

fn m(kv: &[(&str, f64)]) -> HashMap<String, f64> {
    kv.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}

fn always_late(hold: &str) -> String {
    format!(
        "hun 0\nrobot r {{\n  joints: a: rad\n  sensors: cmd: rad\n  limits: a: -1.0rad..1.0rad\n  hold: {hold}\n  reflex c() -> rad {{ deadline 0.000000001s\n    if present(sense cmd) {{ set a = guard(sense cmd, a) }}\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 10.0s\n    return 0.0 }}\n  main {{ print(0) }}\n}}\n"
    )
}

/// A rad/s joint `w` driven from sensor `cmd`; `heavy` makes the round late.
fn speed_prog(limits: &str, rate: &str) -> String {
    format!(
        "hun 0\nrobot r {{\n  joints: w: rad/s\n  sensors: cmd: rad/s, heavy: N\n  limits: w: {limits}\n{rate}  reflex c() -> rad {{ deadline 0.01s\n    if present(sense heavy) {{ for i in 0..<2000000 {{ let x = 0.001rad }} }}\n    if present(sense cmd) {{ set w = guard(sense cmd, w) }}\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 10.0s\n    return 0.0 }}\n  main {{ print(0) }}\n}}\n"
    )
}

fn motor(s: &Session, j: &str) -> f64 {
    s.motors()[j]
}

#[test]
fn a_late_reflex_round_releases_none_of_its_commands() {
    let (s, e) = Session::open(&always_late("keep"), &m(&[("a", 0.0)]), &HashMap::new());
    let mut s = s.unwrap_or_else(|| panic!("{e:?}"));
    let o = s.step(&HashMap::new(), &m(&[("cmd", 0.05)]));
    assert_eq!(o.outcome, "ok", "one late round is not a trap: {o:?}");
    assert_eq!(motor(&s, "a"), 0.0, "the late round's command must not reach the motor");
    assert_eq!(o.overruns, 1, "{o:?}");
    assert_eq!(o.reflex_overruns, 1, "{o:?}");
    assert_eq!(o.think_overruns, 0, "{o:?}");
    assert_eq!(o.deadline_miss, vec!["reflex".to_string()], "{o:?}");
    assert!(o.hold.iter().any(|h| h.starts_with("HOLD(keep)") && h.contains("reflex overrun")), "hold: {:?}", o.hold);
}

#[test]
fn hold_zero_robots_keep_too_on_a_late_round() {
    let (s, e) = Session::open(&always_late("zero"), &m(&[("a", 0.3)]), &HashMap::new());
    let mut s = s.unwrap_or_else(|| panic!("{e:?}"));
    let o = s.step(&HashMap::new(), &m(&[("cmd", 0.05)]));
    assert_eq!(o.outcome, "ok", "{o:?}");
    assert_eq!(motor(&s, "a"), 0.3, "one late round keeps the last value, never zeroes (SPEC section 11)");
}

#[test]
fn the_typed_api_reports_each_joint_as_held_for_the_overrun() {
    let core = SafetyCore::load(&always_late("keep")).expect("load");
    let mut sess = core.open(&[("a", 0.0)]).expect("open");
    let r = sess.step(&StepInput::new().sense("cmd", 0.05));
    match &r.outcomes[0].outcome {
        JointOutcome::Held { reason } => assert!(reason.contains("reflex overrun"), "{reason}"),
        other => panic!("joint a must be Held for the overrun, got {other:?}"),
    }
    assert!(r.commands.iter().all(|c| c.value == 0.0), "{:?}", r.commands);
    assert_eq!(r.reflex_overruns_total, 1);
    assert_eq!(r.think_overruns_total, 0);
    assert_eq!(r.deadline_miss, vec!["reflex".to_string()]);
}

#[test]
fn a_speed_joint_is_stopped_on_a_late_round() {
    let (s, e) = Session::open(&speed_prog("-2.0rad/s..2.0rad/s", ""), &m(&[("w", 0.0)]), &HashMap::new());
    let mut s = s.unwrap_or_else(|| panic!("{e:?}"));
    let o = s.step(&HashMap::new(), &m(&[("cmd", 0.5)]));
    assert_eq!(o.outcome, "ok", "{o:?}");
    assert_eq!(motor(&s, "w"), 0.5, "the on-time step commands the speed");
    let o = s.step(&HashMap::new(), &m(&[("cmd", 0.7), ("heavy", 1.0)]));
    assert_eq!(o.outcome, "ok", "{o:?}");
    assert_eq!(o.deadline_miss, vec!["reflex".to_string()], "the heavy step must be late: {o:?}");
    assert_eq!(motor(&s, "w"), 0.0, "a speed must not be repeated after a late round");
    assert!(o.hold.iter().any(|h| h.contains("reflex overrun") && h.contains("w")), "hold must name the stopped joint: {:?}", o.hold);
}

#[test]
fn a_speed_joint_that_cannot_be_stopped_traps() {
    // 0 is outside the limits.
    let (s, e) = Session::open(&speed_prog("0.1rad/s..2.0rad/s", ""), &m(&[("w", 0.5)]), &HashMap::new());
    let mut s = s.unwrap_or_else(|| panic!("{e:?}"));
    let o = s.step(&HashMap::new(), &m(&[("cmd", 0.7), ("heavy", 1.0)]));
    assert_eq!(o.outcome, "trap", "{o:?}");
    assert!(o.trap.as_deref().unwrap_or("").contains("D86"), "{:?}", o.trap);
    // A ratelimit: setting 0 would be a command past the rate cap (D39).
    let (s, e) = Session::open(&speed_prog("-2.0rad/s..2.0rad/s", "  ratelimits: w: 0.1rad/s\n"), &m(&[("w", 0.5)]), &HashMap::new());
    let mut s = s.unwrap_or_else(|| panic!("{e:?}"));
    let o = s.step(&HashMap::new(), &m(&[("cmd", 0.55), ("heavy", 1.0)]));
    assert_eq!(o.outcome, "trap", "{o:?}");
    assert!(o.trap.as_deref().unwrap_or("").contains("D86"), "{:?}", o.trap);
}

#[test]
fn a_late_think_is_counted_on_its_own_and_moves_nothing() {
    let src = "hun 0\nrobot r {\n  joints: a: rad\n  sensors: cmd: rad\n  limits: a: -1.0rad..1.0rad\n  reflex c() -> rad { deadline 10.0s\n    if present(sense cmd) { set a = guard(sense cmd, a) }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.000000001s\n    return 0.0 }\n  main { print(0) }\n}\n";
    let (s, e) = Session::open(src, &m(&[("a", 0.0)]), &HashMap::new());
    let mut s = s.unwrap_or_else(|| panic!("{e:?}"));
    let o = s.step(&HashMap::new(), &m(&[("cmd", 0.05)]));
    assert_eq!(o.outcome, "ok", "{o:?}");
    assert_eq!(motor(&s, "a"), 0.05, "a late think does not hold the reflex (D16)");
    assert_eq!((o.think_overruns, o.reflex_overruns), (1, 0), "{o:?}");
    assert_eq!(o.deadline_miss, vec!["think".to_string()], "{o:?}");
    assert!(o.hold.is_empty(), "{:?}", o.hold);
}

#[test]
fn one_shot_runs_count_but_do_not_hold() {
    let out = run_source(&always_late("keep"), 1, &HashMap::new(), &m(&[("cmd", 0.05)]));
    assert_eq!(out.outcome, "ok", "{out:?}");
    assert_eq!(out.motors_exact.get("a").map(String::as_str), Some("0.05rad"), "run_source simulates rounds: unchanged");
    assert_eq!(out.reflex_overruns, 1, "{out:?}");
    assert_eq!(out.deadline_miss, vec!["reflex".to_string()], "{out:?}");
}

fn take(p: *mut c_char) -> String {
    assert!(!p.is_null());
    let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
    hun_free_string(p);
    s
}

#[test]
fn the_c_abi_session_reports_the_overrun_side() {
    let src = CString::new(always_late("keep")).unwrap();
    let seeds = CString::new("a=0.0").unwrap();
    let sensors = CString::new("cmd=0.05").unwrap();
    let h = hun_session_open(src.as_ptr(), seeds.as_ptr(), std::ptr::null());
    assert!(!h.is_null());
    let j = take(hun_session_step(h, std::ptr::null(), sensors.as_ptr()));
    assert!(j.contains("\"think_overruns\":0"), "{j}");
    assert!(j.contains("\"reflex_overruns\":1"), "{j}");
    assert!(j.contains("\"deadline_miss\":[\"reflex\"]"), "{j}");
    assert!(j.contains("\"motors_exact\":{\"a\":\"0rad\"}"), "the late command is not released: {j}");
    hun_session_close(h);
}
