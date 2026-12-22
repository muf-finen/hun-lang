//! Fault-injection suite (issue #55).
//!
//! Feeds a running HUN session the faults a real robot host produces:
//! sensor dropouts, NaN/Inf, stale and sign-flipped values, timing
//! overruns, malformed AI proposals and C ABI misuse. Each test checks
//! that HUN fails closed as SAFETY_CONTRACT.md describes: the bad input
//! is rejected, the hold policy applies, or the session traps and locks.
//! No motor ever takes a value that did not pass `guard`.
//!
//! Tests named `gap_*` pin behaviour HUN does NOT protect against
//! (SAFETY_CONTRACT "Not guaranteed"), so a change to it is noticed and
//! the docs can be updated. They are not safety claims.
//!
//! Results and the fault matrix are written up in docs/FAULT_INJECTION.md.

use hun_interp::ffi::{
    hun_exit_code_for_outcome, hun_free_string, hun_run_json, hun_session_close, hun_session_open,
    hun_session_step,
};
use hun_interp::{run_source, Outcome, Session};
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;

const CAP: f64 = 0.1;
const LO: f64 = -1.0;
const HI: f64 = 1.0;
const EPS: f64 = 1e-9;

/// One rate-limited joint driven by a sensor (`cmd`).
fn sensor_prog(hold: &str) -> String {
    format!(
        "hun 0\nrobot r {{\n  joints: a: rad\n  sensors: cmd: rad\n  limits: a: -1.0rad..1.0rad\n  ratelimits: a: 0.1rad\n  hold: {hold}\n  reflex c() -> rad {{ deadline 0.002s\n    if present(sense cmd) {{ set a = guard(sense cmd, a) }}\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    return 0.0 }}\n  main {{ print(0) }}\n}}\n"
    )
}

/// Same as `sensor_prog` without `ratelimits`, so `hold: zero` applies
/// (D39: a rate-limited joint keeps its last guarded value instead).
fn sensor_prog_nocap(hold: &str) -> String {
    sensor_prog(hold).replace("  ratelimits: a: 0.1rad\n", "")
}

/// One rate-limited joint driven by an AI proposal.
fn ai_prog(hold: &str) -> String {
    format!(
        "hun 0\nrobot r {{\n  joints: a: rad\n  limits: a: -1.0rad..1.0rad\n  ratelimits: a: 0.1rad\n  hold: {hold}\n  reflex c() -> rad {{ deadline 0.002s\n    if present(proposal_a) {{ set a = guard(unwrap_untrusted(proposal_a), a) }}\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    propose a = ai(\"move\")\n    return 0.0 }}\n  main {{ print(0) }}\n}}\n"
    )
}

fn m(pairs: &[(&str, f64)]) -> HashMap<String, f64> {
    pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}

fn open(src: &str, seed: f64) -> Session {
    let seeds = if src.contains("ratelimits:") { m(&[("a", seed)]) } else { HashMap::new() };
    let (s, e) = Session::open(src, &seeds, &HashMap::new());
    s.unwrap_or_else(|| panic!("open failed: {e:?}"))
}

fn motor(s: &Session) -> f64 {
    *s.motors().get("a").expect("joint a has a value")
}

/// The invariant every step must keep, whatever the input: the motor is
/// finite, inside its limits, and moved at most the rate cap from where
/// it was (or went to 0 under `hold: zero`).
fn assert_safe_step(prev: f64, now: f64, hold_zero: bool, ctx: &str) {
    assert!(now.is_finite(), "{ctx}: motor not finite: {now}");
    assert!((LO - EPS..=HI + EPS).contains(&now), "{ctx}: motor {now} outside limits");
    let moved = (now - prev).abs();
    let zeroed = hold_zero && now == 0.0;
    assert!(moved <= CAP + EPS || zeroed, "{ctx}: motor jumped {prev} -> {now} (cap {CAP})");
}

/// Small deterministic PRNG so every run injects the same faults.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// A faulty reading, or None for a dropout.
#[derive(Debug, Clone, Copy)]
enum Fault {
    Good(f64),
    Dropout,
    Nan,
    PosInf,
    NegInf,
    Huge,
    OutOfLimits,
    Flipped,
    Stale,
    NegZero,
    Subnormal,
}

fn pick_fault(r: &mut Rng, last_good: f64, cur: f64) -> Fault {
    match r.next() % 11 {
        0 => Fault::Dropout,
        1 => Fault::Nan,
        2 => Fault::PosInf,
        3 => Fault::NegInf,
        4 => Fault::Huge,
        5 => Fault::OutOfLimits,
        6 => Fault::Flipped,
        7 => Fault::Stale,
        8 => Fault::NegZero,
        9 => Fault::Subnormal,
        _ => {
            // a plausible command near the current position
            let _ = last_good;
            Fault::Good((cur + (r.unit() - 0.5) * 0.3).clamp(-0.95, 0.95))
        }
    }
}

fn fault_value(f: Fault, last_good: f64, cur: f64, r: &mut Rng) -> Option<f64> {
    match f {
        Fault::Good(v) => Some(v),
        Fault::Dropout => None,
        Fault::Nan => Some(f64::NAN),
        Fault::PosInf => Some(f64::INFINITY),
        Fault::NegInf => Some(f64::NEG_INFINITY),
        Fault::Huge => Some(if r.next() % 2 == 0 { 1e300 } else { -1e300 }),
        Fault::OutOfLimits => Some(if r.next() % 2 == 0 { 1.5 } else { -3.0 }),
        Fault::Flipped => Some(-cur),
        Fault::Stale => Some(last_good),
        Fault::NegZero => Some(-0.0),
        Fault::Subnormal => Some(f64::MIN_POSITIVE / 4.0),
    }
}

// ---------------------------------------------------------------------
// 1. Randomized fault campaign through the Rust Session API
// ---------------------------------------------------------------------

fn campaign(src: &str, channel: &str, hold_zero: bool, seed: u64, steps: usize) -> (usize, usize) {
    let mut s = open(src, 0.0);
    let mut r = Rng(seed);
    let mut last_good = 0.0;
    let (mut rejects, mut accepted_bad) = (0usize, 0usize);
    for i in 0..steps {
        let cur = motor(&s);
        let f = pick_fault(&mut r, last_good, cur);
        let v = fault_value(f, last_good, cur, &mut r);
        let input = match v {
            Some(x) => m(&[("x", x)]),
            None => HashMap::new(),
        };
        let input: HashMap<String, f64> = input.into_iter().map(|(_, x)| (channel.to_string(), x)).collect();
        let o = if channel == "cmd" { s.step(&HashMap::new(), &input) } else { s.step(&input, &HashMap::new()) };
        assert_ne!(o.outcome, "trap", "step {i} {f:?}: unexpected trap {:?}", o.trap);
        let now = motor(&s);
        assert_safe_step(cur, now, hold_zero, &format!("{channel} step {i} {f:?}"));
        if o.outcome == "reject" {
            rejects += 1;
            assert!(!o.reject_reasons.is_empty(), "step {i} {f:?}: reject without a reason");
        }
        if let Some(x) = v {
            if !x.is_finite() || !(LO..=HI).contains(&x) {
                // a non-finite or out-of-limits value must never be applied.
                // D101 (owner-approved 2026-12-22): a non-finite SENSOR
                // reading is Missing, so the step holds instead of rejecting.
                // The motor checks below are unchanged and still apply.
                let nonfinite_sensor_held = channel == "cmd"
                    && !x.is_finite()
                    && o.hold.iter().any(|h| h.contains("missing sensor"));
                if !nonfinite_sensor_held {
                    assert_ne!(o.outcome, "ok", "step {i} {f:?}: bad value {x} accepted");
                }
                assert!(now != x || x == 0.0, "step {i}: bad value {x} reached the motor");
            }
            if matches!(f, Fault::Stale | Fault::Flipped) && o.outcome == "ok" {
                accepted_bad += 1;
            }
            if x.is_finite() && o.outcome == "ok" {
                last_good = x;
            }
        }
    }
    (rejects, accepted_bad)
}

#[test]
fn fault_campaign_sensor_channel_hold_keep() {
    let (rejects, _) = campaign(&sensor_prog("keep"), "cmd", false, 0x5eed_0001, 3000);
    assert!(rejects > 500, "campaign must exercise rejects, got {rejects}");
}

#[test]
fn fault_campaign_sensor_channel_hold_zero() {
    let (rejects, _) = campaign(&sensor_prog("zero"), "cmd", true, 0x5eed_0002, 3000);
    assert!(rejects > 500, "campaign must exercise rejects, got {rejects}");
}

#[test]
fn fault_campaign_ai_channel_hold_keep() {
    let (rejects, _) = campaign(&ai_prog("keep"), "a", false, 0x5eed_0003, 3000);
    assert!(rejects > 500, "campaign must exercise rejects, got {rejects}");
}

#[test]
fn fault_campaign_ai_channel_hold_zero() {
    let (rejects, _) = campaign(&ai_prog("zero"), "a", true, 0x5eed_0004, 3000);
    assert!(rejects > 500, "campaign must exercise rejects, got {rejects}");
}

// ---------------------------------------------------------------------
// 2. Sensor dropout
// ---------------------------------------------------------------------

#[test]
fn dropout_keeps_last_guarded_value_under_hold_keep() {
    let mut s = open(&sensor_prog("keep"), 0.0);
    let o = s.step(&HashMap::new(), &m(&[("cmd", 0.08)]));
    assert_eq!(o.outcome, "ok", "{o:?}");
    for i in 0..50 {
        let o = s.step(&HashMap::new(), &HashMap::new());
        assert_eq!(o.outcome, "ok", "dropout is not a trap (step {i}): {o:?}");
        assert!(o.hold.iter().any(|h| h.contains("HOLD(keep) (missing sensor)")), "{o:?}");
        assert_eq!(motor(&s), 0.08, "hold:keep must keep the last guarded value");
    }
}

#[test]
fn dropout_zeroes_motor_under_hold_zero() {
    let mut s = open(&sensor_prog_nocap("zero"), 0.0);
    s.step(&HashMap::new(), &m(&[("cmd", 0.08)]));
    let o = s.step(&HashMap::new(), &HashMap::new());
    assert_eq!(o.outcome, "ok", "{o:?}");
    assert!(o.hold.iter().any(|h| h.contains("HOLD(zero) (missing sensor)")), "{o:?}");
    assert_eq!(motor(&s), 0.0);
}

/// D39 inside a session: zeroing a rate-limited joint would itself be a
/// command past the cap, so under `hold: zero` it keeps its last value.
#[test]
fn dropout_keeps_rate_limited_joint_under_hold_zero() {
    let mut s = open(&sensor_prog("zero"), 0.0);
    s.step(&HashMap::new(), &m(&[("cmd", 0.08)]));
    for _ in 0..10 {
        let o = s.step(&HashMap::new(), &HashMap::new());
        assert_eq!(o.outcome, "ok", "{o:?}");
        assert_eq!(motor(&s), 0.08, "D39: no jump to 0 past the rate cap");
    }
}

#[test]
fn rate_limit_holds_across_a_dropout_gap() {
    // After a long gap the commanded value is far away. The rate anchor
    // must still be the last real position, so the jump is rejected.
    let mut s = open(&sensor_prog("keep"), 0.0);
    s.step(&HashMap::new(), &m(&[("cmd", 0.05)]));
    for _ in 0..20 {
        s.step(&HashMap::new(), &HashMap::new());
    }
    let o = s.step(&HashMap::new(), &m(&[("cmd", 0.9)]));
    assert_eq!(o.outcome, "reject", "{o:?}");
    assert_eq!(motor(&s), 0.05);
}

/// Each step's `hold` lists the HOLD events of that step only, like
/// `lines` and `reject_reasons` (D40: a step's outcome is that round's
/// delta). A cumulative list grows every step under a long dropout and
/// made every step slower (issue #53 measurement, D63).
#[test]
fn session_step_hold_lists_only_this_steps_events() {
    let mut s = open(&sensor_prog("keep"), 0.0);
    for i in 0..5 {
        let o = s.step(&HashMap::new(), &HashMap::new());
        assert_eq!(o.hold.len(), 1, "step {i}: hold must hold this step's event only: {:?}", o.hold);
    }
    let o = s.step(&HashMap::new(), &m(&[("cmd", 0.01)]));
    assert!(o.hold.is_empty(), "a step with the sensor present has no HOLD: {:?}", o.hold);
}

/// Same delta rule for reject reasons: a MULTI_SET record from one step
/// must not be reported again by later steps.
#[test]
fn session_step_reject_reasons_list_only_this_steps_events() {
    let src = "hun 0\nrobot r {\n  joints: a: rad\n  sensors: trig: rad\n  limits: a: -1.0rad..1.0rad\n  hold: keep\n  reflex c() -> rad { deadline 0.002s\n    if present(sense trig) {\n      set a = guard(0.1rad, a)\n      set a = guard(0.2rad, a)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    return 0.0 }\n  main { print(0) }\n}\n";
    let (s, e) = Session::open(src, &HashMap::new(), &HashMap::new());
    let mut s = s.unwrap_or_else(|| panic!("{e:?}"));
    let o1 = s.step(&HashMap::new(), &m(&[("trig", 0.0)]));
    assert!(o1.reject_reasons.iter().any(|r| r.contains("MULTI_SET")), "{o1:?}");
    let o2 = s.step(&HashMap::new(), &HashMap::new());
    assert!(
        o2.reject_reasons.is_empty(),
        "step 2 had no set at all, but reports: {:?}",
        o2.reject_reasons
    );
}

// ---------------------------------------------------------------------
// 3. NaN / Inf on every input channel
// ---------------------------------------------------------------------

/// D101 renamed this test from `nonfinite_inputs_are_rejected_and_never_reach_a_motor`:
/// a non-finite AI proposal is still rejected, a non-finite sensor reading is
/// now held as Missing; in both cases the motor keeps its last guarded value.
#[test]
fn nonfinite_inputs_never_reach_a_motor() {
    for (label, src, channel) in [("sensor", sensor_prog("keep"), "cmd"), ("ai", ai_prog("keep"), "a")] {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut s = open(&src, 0.0);
            let good = m(&[(channel, 0.05)]);
            let o = if label == "sensor" { s.step(&HashMap::new(), &good) } else { s.step(&good, &HashMap::new()) };
            assert_eq!(o.outcome, "ok", "{label}: {o:?}");
            let badm = m(&[(channel, bad)]);
            let o = if label == "sensor" { s.step(&HashMap::new(), &badm) } else { s.step(&badm, &HashMap::new()) };
            if label == "sensor" {
                // D101 (owner-approved 2026-12-22): a non-finite sensor
                // reading is Missing at every entry point (as in the typed
                // API and the C ABI): HOLD for a missing sensor, no reject.
                assert_eq!(o.outcome, "ok", "{label} {bad}: {o:?}");
                assert!(o.hold.iter().any(|h| h.contains("missing sensor")), "{label} {bad}: {o:?}");
            } else {
                assert_eq!(o.outcome, "reject", "{label} {bad}: {o:?}");
                assert!(!o.reject_reasons.is_empty(), "{label} {bad}: reject must carry a reason");
            }
            assert_eq!(motor(&s), 0.05, "{label} {bad}: motor must keep its last guarded value");
        }
    }
}

/// D101 renamed this test from `nonfinite_through_the_stateless_entry_point_rejects`.
#[test]
fn nonfinite_sensor_through_the_stateless_entry_point_holds() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let o: Outcome = run_source(&sensor_prog("keep"), 1, &HashMap::new(), &m(&[("cmd", bad)]));
        // D101 (owner-approved 2026-12-22): Missing, so HOLD, not reject.
        assert_eq!(o.outcome, "ok", "{bad}: {o:?}");
        assert!(o.hold.iter().any(|h| h.contains("missing sensor")), "{bad}: {o:?}");
        assert!(o.motors.is_empty(), "{bad}: no motor may be set: {o:?}");
    }
}

// ---------------------------------------------------------------------
// 4. Stale and flipped values
// ---------------------------------------------------------------------

/// SAFETY_CONTRACT N2/D17: a proposal from an earlier step is not reused
/// when the AI goes quiet; no new proposal means no new motor command.
#[test]
fn ai_going_quiet_does_not_replay_the_last_proposal() {
    let mut s = open(&ai_prog("keep"), 0.0);
    let o = s.step(&m(&[("a", 0.05)]), &HashMap::new());
    assert_eq!(o.outcome, "ok", "{o:?}");
    assert_eq!(motor(&s), 0.05);
    for _ in 0..5 {
        let o = s.step(&HashMap::new(), &HashMap::new());
        assert_eq!(o.outcome, "ok", "{o:?}");
        assert!(o.reject_reasons.is_empty(), "{o:?}");
        assert_eq!(motor(&s), 0.05, "no proposal: the joint keeps its last guarded value");
    }
}

#[test]
fn sign_flip_beyond_the_rate_cap_is_rejected() {
    let mut s = open(&sensor_prog("keep"), 0.0);
    s.step(&HashMap::new(), &m(&[("cmd", 0.08)]));
    let o = s.step(&HashMap::new(), &m(&[("cmd", -0.08)]));
    assert_eq!(o.outcome, "reject", "0.08 -> -0.08 is 0.16 rad of travel, cap 0.1: {o:?}");
    assert_eq!(motor(&s), 0.08);
}

/// GAP (SAFETY_CONTRACT N5): guard checks finite, limits, unit, rate and
/// origin. It cannot know a reading is stale or has the wrong sign. A
/// frozen sensor, or a sign flip that stays inside the rate cap, is
/// applied. Detecting it is the host's job (timestamps, plausibility).
#[test]
fn gap_frozen_or_small_flipped_sensor_values_are_applied() {
    let mut s = open(&sensor_prog("keep"), 0.0);
    for _ in 0..10 {
        let o = s.step(&HashMap::new(), &m(&[("cmd", 0.04)]));
        assert_eq!(o.outcome, "ok", "frozen value is accepted every step: {o:?}");
    }
    let o = s.step(&HashMap::new(), &m(&[("cmd", -0.04)]));
    assert_eq!(o.outcome, "ok", "a flip within the rate cap is applied: {o:?}");
    assert_eq!(motor(&s), -0.04);
}

// ---------------------------------------------------------------------
// 5. Timing overruns
// ---------------------------------------------------------------------

fn overrun_prog(hold: &str) -> String {
    // A 1 ns deadline: every reflex run overruns on any real machine.
    // No ratelimits, so `hold: zero` zeroes the joint on the trap (D39).
    format!(
        "hun 0\nrobot r {{\n  joints: a: rad\n  sensors: cmd: rad\n  limits: a: -1.0rad..1.0rad\n  hold: {hold}\n  reflex c() -> rad {{ deadline 0.000000001s\n    if present(sense cmd) {{ set a = guard(sense cmd, a) }}\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    return 0.0 }}\n  main {{ print(0) }}\n}}\n"
    )
}

#[test]
fn ten_consecutive_overruns_trap_and_lock_the_session() {
    for (hold, expect_after) in [("keep", None), ("zero", Some(0.0))] {
        // D86 (owner-approved 2026-12-20): a late round's command is not
        // released, so joint `a` gets its value from a seed, not from a step.
        let (s, e) = Session::open(&overrun_prog(hold), &m(&[("a", 0.0)]), &HashMap::new());
        let mut s = s.unwrap_or_else(|| panic!("open failed: {e:?}"));
        let mut trapped_at = None;
        for i in 0..20 {
            let o = s.step(&HashMap::new(), &m(&[("cmd", 0.01 * ((i % 5) as f64))]));
            if o.outcome == "trap" {
                assert!(o.trap.as_deref().unwrap_or("").contains("overrun"), "{o:?}");
                trapped_at = Some(i);
                break;
            }
            assert!(o.overruns >= 1, "step {i}: the overrun must be counted: {o:?}");
        }
        let at = trapped_at.unwrap_or_else(|| panic!("hold {hold}: 20 overrunning steps never trapped"));
        assert_eq!(at, 9, "hold {hold}: the 10th consecutive overrun traps");
        let frozen = motor(&s);
        if let Some(z) = expect_after {
            assert_eq!(frozen, z, "hold:zero zeroes every motor on trap");
        }
        // Locked: later steps return the trapped snapshot and never move.
        for _ in 0..5 {
            let o = s.step(&HashMap::new(), &m(&[("cmd", 0.05)]));
            assert_eq!(o.outcome, "trap", "{o:?}");
            assert_eq!(motor(&s), frozen, "a locked session never moves a motor");
        }
    }
}

/// D86 (owner-approved 2026-12-20; this was the N4 GAP test): in a
/// Session the command computed in an overrunning round is not released.
/// One overrun is still not a trap, and it is counted.
#[test]
fn single_overrun_drops_that_rounds_command() {
    let mut s = open(&overrun_prog("keep"), 0.0);
    let o = s.step(&HashMap::new(), &m(&[("cmd", 0.05)]));
    assert_eq!(o.outcome, "ok", "{o:?}");
    assert_eq!(o.overruns, 1, "{o:?}");
    assert!(s.motors().get("a").is_none(), "the late round's 0.05 must not reach the motor: {:?}", s.motors());
}

// ---------------------------------------------------------------------
// 6. Malformed AI proposals and host API misuse through the C ABI
// ---------------------------------------------------------------------

fn c(s: &str) -> CString {
    CString::new(s).unwrap()
}

fn take(p: *mut c_char) -> String {
    assert!(!p.is_null(), "C ABI returned NULL");
    let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
    hun_free_string(p);
    s
}

fn exact_a(json: &str) -> Option<String> {
    let key = "\"motors_exact\":{";
    let i = json.find(key)? + key.len();
    let body = &json[i..i + json[i..].find('}')?];
    body.split(',').find_map(|kv| kv.strip_prefix("\"a\":\"").map(|v| v.trim_end_matches('"').to_string()))
}

#[test]
fn malformed_ai_kv_never_moves_a_motor() {
    let src = c(&ai_prog("keep"));
    let seeds = c("a=0.0");
    let h = hun_session_open(src.as_ptr(), seeds.as_ptr(), std::ptr::null());
    assert!(!h.is_null());
    let first = take(hun_session_step(h, c("a=0.05").as_ptr(), std::ptr::null()));
    assert_eq!(exact_a(&first).as_deref(), Some("0.05rad"), "{first}");
    let malformed = [
        "a", "a=", "=0.5", "a=abc", "a=0.5x", "a=1e999", "a=-1e999", "a==0.5", "a=0x10", "a=nan()",
        ",,,", "a 0.5", "b=0.5", "A=0.5", "a=0.5;b=0.2", "a=\u{2212}0.5", "a=\u{0}",
        "a=1e-400", "a=NaN", "a=Infinity",
    ];
    for bad in malformed {
        let bad_c = match CString::new(bad) {
            Ok(x) => x,
            Err(_) => continue,
        };
        let j = take(hun_session_step(h, bad_c.as_ptr(), std::ptr::null()));
        assert!(!j.contains("\"outcome\":\"trap\""), "{bad:?}: {j}");
        // D85 (owner-approved edit, 2026-12-20): an entry that cannot be
        // read is an input_error. No round runs and no motor value is
        // reported, so nothing can have moved.
        if j.contains("\"outcome\":\"input_error\"") {
            assert!(j.contains("\"motors_exact\":{}"), "{bad:?}: {j}");
            continue;
        }
        let a = exact_a(&j).unwrap_or_default();
        // Either nothing parsed (Missing, motor unchanged) or a value that
        // passed guard: inside limits and within the rate cap of 0.05.
        let v: f64 = a.trim_end_matches("rad").parse().unwrap_or(f64::NAN);
        assert!(v.is_finite() && (v - 0.05).abs() <= CAP + EPS, "{bad:?} moved the motor to {a}: {j}");
    }
    // Invalid UTF-8 in the kv string: an input_error since D85 (before,
    // no input), never a crash, and nothing moves.
    let raw: [u8; 4] = [b'a', b'=', 0xff, 0];
    let j = take(hun_session_step(h, raw.as_ptr() as *const c_char, raw.as_ptr() as *const c_char));
    assert!(j.contains("\"outcome\":\"input_error\"") && j.contains("\"motors_exact\":{}"), "{j}");
    hun_session_close(h);
}

#[test]
fn c_abi_null_and_invalid_arguments_fail_closed() {
    let src_s = sensor_prog("keep");
    let src = c(&src_s);
    let seeds = c("a=0.0");
    // NULL / invalid source: no session.
    assert!(hun_session_open(std::ptr::null(), seeds.as_ptr(), std::ptr::null()).is_null());
    let bad_utf8: [u8; 3] = [0xc3, 0x28, 0];
    assert!(hun_session_open(bad_utf8.as_ptr() as *const c_char, seeds.as_ptr(), std::ptr::null()).is_null());
    // NULL seeds for a rate-limited joint: refused, never an invented 0.
    assert!(hun_session_open(src.as_ptr(), std::ptr::null(), std::ptr::null()).is_null());
    // Seed that does not parse: same as missing.
    assert!(hun_session_open(src.as_ptr(), c("a=zero").as_ptr(), std::ptr::null()).is_null());
    // Source that does not compile: no session.
    assert!(hun_session_open(c("hun 0\nrobot r {").as_ptr(), seeds.as_ptr(), std::ptr::null()).is_null());
    // NULL handle step: trap-shaped JSON.
    let j = take(hun_session_step(std::ptr::null_mut(), std::ptr::null(), std::ptr::null()));
    assert!(j.contains("\"outcome\":\"trap\""), "{j}");
    // Forged handles of several shapes: trap JSON, close is a no-op.
    // None of these can name a live session opened by another test in this
    // process: live handles are masked with a per-process key (D64).
    for forged in [1usize << 32, usize::MAX, 0xdead_beef_0000_0000, 7usize << 32] {
        let p = forged as *mut std::ffi::c_void;
        let j = take(hun_session_step(p, std::ptr::null(), std::ptr::null()));
        assert!(j.contains("\"outcome\":\"trap\""), "{forged:#x}: {j}");
        hun_session_close(p);
    }
    // Stateless entry point: NULL / invalid source is a compile_error.
    let j = take(hun_run_json(std::ptr::null(), 1, std::ptr::null(), std::ptr::null()));
    assert!(j.contains("\"outcome\":\"compile_error\""), "{j}");
    let j = take(hun_run_json(bad_utf8.as_ptr() as *const c_char, 1, std::ptr::null(), std::ptr::null()));
    assert!(j.contains("\"outcome\":\"compile_error\""), "{j}");
    // Negative rounds: an input_error since D85 (before, main ran alone).
    // Nothing runs, so nothing in reflex can move a motor.
    let j = take(hun_run_json(src.as_ptr(), -5, std::ptr::null(), c("cmd=0.5").as_ptr()));
    assert!(j.contains("\"outcome\":\"input_error\"") && j.contains("\"motors\":{}"), "{j}");
    // Outcome mapping: NULL and junk map to 64.
    assert_eq!(hun_exit_code_for_outcome(std::ptr::null()), 64);
    assert_eq!(hun_exit_code_for_outcome(c("OK").as_ptr()), 64);
    assert_eq!(hun_exit_code_for_outcome(bad_utf8.as_ptr() as *const c_char), 64);
    hun_free_string(std::ptr::null_mut());
}

#[test]
fn c_abi_session_survives_a_stream_of_hostile_steps() {
    let src = c(&sensor_prog("keep"));
    let h = hun_session_open(src.as_ptr(), c("a=0.0").as_ptr(), std::ptr::null());
    assert!(!h.is_null());
    let mut r = Rng(0xc0ff_ee11);
    let tokens = ["cmd=nan", "cmd=inf", "cmd=-inf", "cmd=5", "cmd=-5", "cmd=", "cmd", "=", "cmd=0.01", "cmd=-0.01", "cmd=0.05", "junk=1", ""];
    let mut prev = 0.0f64;
    for i in 0..2000 {
        let mut parts = Vec::new();
        for _ in 0..(r.next() % 4) {
            parts.push(tokens[(r.next() % tokens.len() as u64) as usize]);
        }
        let kv = parts.join(",");
        let j = take(hun_session_step(h, std::ptr::null(), c(&kv).as_ptr()));
        assert!(!j.contains("\"outcome\":\"trap\""), "step {i} {kv:?}: {j}");
        let now: f64 = exact_a(&j).map(|a| a.trim_end_matches("rad").parse().unwrap()).unwrap_or(prev);
        assert_safe_step(prev, now, false, &format!("c abi step {i} {kv:?}"));
        prev = now;
    }
    hun_session_close(h);
}

/// Observation, not a breach: with no `AiProvider`, a sensor key spelled
/// `ai:<joint>` is read as that joint's AI proposal (the legacy D17
/// channel). It still enters as Untrusted and still has to pass guard for
/// the joint it names, so it cannot move another joint or skip guard.
#[test]
fn gap_sensor_map_key_ai_prefix_acts_as_a_proposal_but_stays_guarded() {
    let mut s = open(&ai_prog("keep"), 0.0);
    let o = s.step(&HashMap::new(), &m(&[("ai:a", 0.05)]));
    assert_eq!(o.outcome, "ok", "{o:?}");
    assert_eq!(motor(&s), 0.05);
    let o = s.step(&HashMap::new(), &m(&[("ai:a", 0.9)]));
    assert_eq!(o.outcome, "reject", "still rate limited: {o:?}");
    assert_eq!(motor(&s), 0.05);
}

/// A host that passes a small integer by mistake (an uninitialised
/// handle, a boolean `1`, an index) must not reach a live session. Before
/// D64 the first session in a process had handle value 0x1, and the next
/// ones (slot << 32 | generation) were easy to hit by accident.
#[test]
fn small_integer_handles_never_reach_a_live_session() {
    let src = c(&sensor_prog("keep"));
    let live: Vec<_> = (0..4)
        .map(|_| hun_session_open(src.as_ptr(), c("a=0.0").as_ptr(), std::ptr::null()))
        .collect();
    let mut candidates: Vec<usize> = (1..=256).collect();
    for slot in 0..8usize {
        for gen in 1..256usize {
            candidates.push((slot << 32) | gen);
        }
    }
    for h in &live {
        assert!(!h.is_null());
        assert!(!candidates.contains(&(*h as usize)), "live session handle {:#x} is a small, guessable integer", *h as usize);
    }
    for v in candidates {
        if live.iter().any(|h| *h as usize == v) {
            continue;
        }
        let j = take(hun_session_step(v as *mut std::ffi::c_void, std::ptr::null(), std::ptr::null()));
        assert!(j.contains("unknown or closed session handle"), "handle {v:#x} reached a live session: {j}");
    }
    for h in live {
        hun_session_close(h);
    }
}

// ---------------------------------------------------------------------
// 7. Long-running sessions
// ---------------------------------------------------------------------

fn busy_think_prog(iterations: u64) -> String {
    format!(
        "hun 0\nrobot r {{\n  joints: a: rad\n  sensors: cmd: rad\n  limits: a: -1.0rad..1.0rad\n  hold: keep\n  reflex c() -> rad {{ deadline 0.002s\n    if present(sense cmd) {{ set a = guard(sense cmd, a) }}\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 10.0s\n    for i in 0..<{iterations} {{ let pad = 0.0 }}\n    return 0.0 }}\n  main {{ print(0) }}\n}}\n"
    )
}

/// A Session runs for the life of the robot. The fuel budget exists to
/// stop one runaway round (H-HUN-01); normal rounds must not add up to a
/// trap. Before D65 the budget covered the whole session, so any session
/// trapped after a fixed number of steps (about 200,000 for
/// benches/programs/arm3_sensor.hun, a few minutes at 1 kHz).
#[test]
fn long_running_session_does_not_run_out_of_fuel() {
    let (s, e) = Session::open(&busy_think_prog(10_000), &HashMap::new(), &HashMap::new());
    let mut s = s.unwrap_or_else(|| panic!("{e:?}"));
    for i in 0..1500 {
        let o = s.step(&HashMap::new(), &m(&[("cmd", 0.1)]));
        assert_eq!(o.outcome, "ok", "step {i}: {:?}", o.trap);
    }
}

/// The per-step budget still stops a runaway step: trap, HOLD, locked.
#[test]
fn a_runaway_step_still_traps_on_fuel() {
    let (s, e) = Session::open(&busy_think_prog(100_000_000), &HashMap::new(), &HashMap::new());
    let mut s = s.unwrap_or_else(|| panic!("{e:?}"));
    let o = s.step(&HashMap::new(), &m(&[("cmd", 0.1)]));
    assert_eq!(o.outcome, "trap", "{o:?}");
    assert!(o.trap.as_deref().unwrap_or("").contains("fuel"), "{o:?}");
    let o = s.step(&HashMap::new(), &m(&[("cmd", 0.2)]));
    assert_eq!(o.outcome, "trap", "locked after the fuel trap: {o:?}");
    assert!(s.motors().get("a").is_none(), "no motor was ever commanded: {:?}", s.motors());
}
