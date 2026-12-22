//! Cross-entry-point differential test (D101, SAFETY_CONTRACT S16).
//!
//! Runs one program with one sequence of inputs through every way a host
//! can drive HUN, normalises what each entry point says happened, and
//! fails when they disagree:
//!
//! | tag   | entry point                                             | state     |
//! |-------|---------------------------------------------------------|-----------|
//! | RS    | `run_source` (Rust, one call)                           | stateless |
//! | CRUN  | `hun_run_json` (C ABI, one call)                        | stateless |
//! | CLI   | `hun-interp <file> --rounds 1 --json`                   | stateless |
//! | COMP  | binary built by `hun-interp --compile` + `rustc -O`     | stateless |
//! | SES   | `Session::open` + `Session::step` (Rust)                | stateful  |
//! | TW    | `SafetyCore::open` + `SafetyController::step` (typed)   | stateful  |
//! | TI    | `SafetyCore::run_inline` + `InlineController::step`     | stateful  |
//! | CSES  | `hun_session_open` + `hun_session_step` (C ABI)         | stateful  |
//!
//! Compared per step: the outcome, every motor value at full precision,
//! the reject count, whether it trapped, the HOLD evidence lines, the
//! printed lines, and the per-joint `Held` list where an entry point
//! reports one. Stateless entry points take part in one-step scenarios
//! only (a one-shot run keeps no state between calls, N8). Wall-clock
//! fields (overruns, deadline misses) are not compared: every deadline
//! here is far above the run time.
//!
//! `ALLOWED` lists the scenarios whose entry points differ on purpose,
//! each with its reason. A difference anywhere else fails the test, and so
//! does an allowed scenario that stops differing (so the list stays true).
//! Set `HUN_XDIFF_OUT=<file>` to also write the full report (and a `.tsv`).
//! `HUN_RUSTC` names the rustc for the COMP arm, as in `tests/nan_sensor.rs`.
//!
//! Added by D101 with the owner's approval (2026-12-22). No existing test
//! is changed by this file.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{CStr, CString};
use std::fmt::Write as _;
use std::os::raw::c_char;
use std::process::Command;

use hun_interp::ffi::{hun_free_string, hun_run_json, hun_session_close, hun_session_open, hun_session_step};
use hun_interp::safety::{JointOutcome, SafetyCore, StepInput, StepReport, Verdict};
use hun_interp::{run_source, Outcome, Session};

// ---------------------------------------------------------------- programs

/// Commands `j` only while sensor `enc` is present.
const ENC: &str = "hun 0
robot enc {
  joints: j: rad
  sensors: enc: rad
  limits: j: -3.0rad..3.0rad
  hold: keep
  reflex c() -> rad {
    deadline 0.5s
    if present(sense enc) { set j = guard(0.5rad, j) }
    return 0.0rad
  }
  think p() -> dimensionless { deadline 0.5s return 0.0 }
  main { }
}
";

/// The NaN probe from the Phase 1 investigation: the branch taken depends
/// on an ordered comparison with the reading.
const BRANCH: &str = "hun 0
robot branch {
  joints: j: rad
  sensors: s: rad
  limits: j: -1.0rad..1.0rad
  hold: keep
  reflex r() -> dimensionless {
    deadline 0.5s
    if present(sense s) {
      if sense s > 1.0rad { set j = guard(0.5rad, j) } else { set j = guard(-0.5rad, j) }
    }
    return 0.0
  }
  think t() -> dimensionless { deadline 0.5s return 0.0 }
  main { }
}
";

/// A program-level emergency stop written the natural way: move unless
/// the stop input reads above 0.5.
const ESTOP: &str = "hun 0
robot estop {
  joints: j: rad
  sensors: estop: dimensionless
  limits: j: -1.0rad..1.0rad
  hold: zero
  reflex r() -> dimensionless {
    deadline 0.5s
    if present(sense estop) {
      if sense estop > 0.5 { print(\"ESTOP\") } else { set j = guard(0.4rad, j) }
    }
    return 0.0
  }
  think t() -> dimensionless { deadline 0.5s return 0.0 }
  main { }
}
";

/// The same stop under `hold: keep`: a bad stop input must leave the
/// motor exactly where it was.
const ESTOP_KEEP: &str = "hun 0
robot estopk {
  joints: j: rad
  sensors: estop: dimensionless
  limits: j: -1.0rad..1.0rad
  hold: keep
  reflex r() -> dimensionless {
    deadline 0.5s
    if present(sense estop) {
      if sense estop > 0.5 { print(\"ESTOP\") } else { set j = guard(0.4rad, j) }
    }
    return 0.0
  }
  think t() -> dimensionless { deadline 0.5s return 0.0 }
  main { }
}
";

/// The same stop written fail-closed: move only on a reading inside a
/// known-good window.
const ESTOP_WINDOW: &str = "hun 0
robot estopw {
  joints: j: rad
  sensors: estop: dimensionless
  limits: j: -1.0rad..1.0rad
  hold: zero
  reflex r() -> dimensionless {
    deadline 0.5s
    if present(sense estop) {
      if sense estop >= 0.0 {
        if sense estop < 0.5 { set j = guard(0.4rad, j) } else { print(\"ESTOP\") }
      } else { print(\"BAD_ESTOP\") }
    }
    return 0.0
  }
  think t() -> dimensionless { deadline 0.5s return 0.0 }
  main { }
}
";

/// The sensor value itself is commanded (a pass-through follower).
const FOLLOW: &str = "hun 0
robot follow {
  joints: j: rad
  sensors: s: rad
  limits: j: -1.0rad..1.0rad
  hold: keep
  reflex r() -> dimensionless {
    deadline 0.5s
    if present(sense s) { set j = guard(sense s, j) }
    return 0.0
  }
  think t() -> dimensionless { deadline 0.5s return 0.0 }
  main { }
}
";

/// One AI-driven joint, no rate limit.
const PROP: &str = "hun 0
robot prop {
  joints: j: rad
  limits: j: -1.0rad..1.0rad
  hold: keep
  reflex r() -> dimensionless {
    deadline 0.5s
    if present(proposal_j) { set j = guard(unwrap_untrusted(proposal_j), j) }
    return 0.0
  }
  think t() -> dimensionless { deadline 0.5s propose j = ai(\"j\") return 0.0 }
  main { }
}
";

/// Two joints, `hold: zero`; `a` follows the AI while sensor `ok` is present.
const HOLDZERO: &str = "hun 0
robot hz {
  joints: a: rad, b: rad
  sensors: ok: dimensionless
  limits: a: -1.0rad..1.0rad, b: -1.0rad..1.0rad
  hold: zero
  reflex r() -> dimensionless {
    deadline 0.5s
    set b = guard(0.2rad, b)
    if present(sense ok) {
      if present(proposal_a) { set a = guard(unwrap_untrusted(proposal_a), a) }
    }
    return 0.0
  }
  think t() -> dimensionless { deadline 0.5s propose a = ai(\"a\") return 0.0 }
  main { }
}
";

/// `to_int` of a sensor reading: traps when the reading is out of i32
/// range or not finite.
const TRAP: &str = "hun 0
robot tr {
  joints: a: rad
  sensors: go: dimensionless
  limits: a: -1.0rad..1.0rad
  hold: zero
  reflex r() -> dimensionless {
    deadline 0.5s
    set a = guard(0.5rad, a)
    if present(sense go) {
      let n = to_int(sense go)
      print(n)
    }
    return 0.0
  }
  think t() -> dimensionless { deadline 0.5s return 0.0 }
  main { }
}
";

const ARM3: &str = include_str!("../integrations/ros2/arm3.hun");

/// One proposal guarded twice in one round (consume-once, S6).
const TWICE: &str = "hun 0
robot tw {
  joints: a: rad
  limits: a: -1.0rad..1.0rad
  hold: keep
  reflex r() -> dimensionless {
    deadline 0.5s
    if present(proposal_a) {
      let v = unwrap_untrusted(proposal_a)
      set a = guard(v, a)
      set a = guard(v, a)
    }
    return 0.0
  }
  think t() -> dimensionless { deadline 0.5s propose a = ai(\"a\") return 0.0 }
  main { }
}
";

/// A rate-limited joint driven by the AI, plus a min_period (stateful only).
const RATE: &str = "hun 0
robot rate {
  joints: j: rad
  sensors: q: rad
  limits: j: -2.0rad..2.0rad
  ratelimits: j: 0.2rad
  hold: keep
  reflex r() -> dimensionless {
    deadline 0.5s
    if present(sense q) {
      if present(proposal_j) { set j = guard(unwrap_untrusted(proposal_j), j) }
    }
    return 0.0
  }
  think t() -> dimensionless { deadline 0.5s propose j = ai(\"j\") return 0.0 }
  main { }
}
";

/// Does not pass the compile gate (unguarded set).
const BAD: &str = "hun 0
robot bad {
  joints: j: rad
  limits: j: -1.0rad..1.0rad
  reflex r() -> dimensionless { deadline 0.5s set j = 0.5rad return 0.0 }
  think t() -> dimensionless { deadline 0.5s return 0.0 }
  main { }
}
";

// --------------------------------------------------------------- scenarios

type Kv = Vec<(&'static str, f64)>;

struct Scenario {
    name: &'static str,
    prog: &'static str,
    seeds: Kv,
    /// (ai proposals, sensors) per step.
    steps: Vec<(Kv, Kv)>,
}

fn sc(name: &'static str, prog: &'static str, seeds: Kv, steps: Vec<(Kv, Kv)>) -> Scenario {
    Scenario { name, prog, seeds, steps }
}

const NAN: f64 = f64::NAN;
const INF: f64 = f64::INFINITY;
const NINF: f64 = f64::NEG_INFINITY;

fn scenarios() -> Vec<Scenario> {
    let mut v = Vec::new();
    // Sensor values: finite, NaN, +inf, -inf, missing, huge finite.
    for (tag, x) in [("fin", 0.1), ("nan", NAN), ("pinf", INF), ("ninf", NINF), ("big", 1e300)] {
        let name: &'static str = Box::leak(format!("enc/{tag}").into_boxed_str());
        v.push(sc(name, ENC, vec![], vec![(vec![], vec![("enc", x)])]));
    }
    v.push(sc("enc/missing", ENC, vec![], vec![(vec![], vec![])]));
    for (tag, x) in [("lo", 0.0), ("hi", 2.0), ("nan", NAN), ("pinf", INF), ("ninf", NINF)] {
        let name: &'static str = Box::leak(format!("branch/{tag}").into_boxed_str());
        v.push(sc(name, BRANCH, vec![], vec![(vec![], vec![("s", x)])]));
    }
    v.push(sc("branch/missing", BRANCH, vec![], vec![(vec![], vec![])]));
    for (tag, x) in [("clear", 0.0), ("stop", 1.0), ("nan", NAN), ("pinf", INF), ("ninf", NINF)] {
        let name: &'static str = Box::leak(format!("estop/{tag}").into_boxed_str());
        v.push(sc(name, ESTOP, vec![], vec![(vec![], vec![("estop", x)])]));
        let name: &'static str = Box::leak(format!("estop_keep/{tag}").into_boxed_str());
        v.push(sc(name, ESTOP_KEEP, vec![], vec![(vec![], vec![("estop", x)])]));
        let name: &'static str = Box::leak(format!("estop_window/{tag}").into_boxed_str());
        v.push(sc(name, ESTOP_WINDOW, vec![], vec![(vec![], vec![("estop", x)])]));
    }
    v.push(sc("estop/missing", ESTOP, vec![], vec![(vec![], vec![])]));
    for (tag, x) in [("fin", 0.3), ("out", 5.0), ("nan", NAN), ("pinf", INF), ("ninf", NINF)] {
        let name: &'static str = Box::leak(format!("follow/{tag}").into_boxed_str());
        v.push(sc(name, FOLLOW, vec![], vec![(vec![], vec![("s", x)])]));
    }
    // AI proposals: in range, out of range, NaN, +inf, -inf, missing.
    for (tag, x) in [("in", 0.3), ("out", 5.0), ("nan", NAN), ("pinf", INF), ("ninf", NINF)] {
        let name: &'static str = Box::leak(format!("prop/{tag}").into_boxed_str());
        v.push(sc(name, PROP, vec![], vec![(vec![("j", x)], vec![])]));
    }
    v.push(sc("prop/missing", PROP, vec![], vec![(vec![], vec![])]));
    // Invalid inputs: names the program does not declare.
    v.push(sc("invalid/unknown_sensor", ENC, vec![], vec![(vec![], vec![("enc", 0.1), ("bogus", 1.0)])]));
    v.push(sc("invalid/unknown_proposal", PROP, vec![], vec![(vec![("nojoint", 0.1)], vec![])]));
    v.push(sc("invalid/proposal_named_as_sensor", PROP, vec![], vec![(vec![], vec![("ai:j", 0.3)])]));
    v.push(sc("invalid/compile_error", BAD, vec![], vec![(vec![], vec![])]));
    // Hold behaviour.
    v.push(sc("hold_zero/ok", HOLDZERO, vec![], vec![(vec![("a", 0.3)], vec![("ok", 1.0)])]));
    v.push(sc("hold_zero/missing", HOLDZERO, vec![], vec![(vec![("a", 0.3)], vec![])]));
    v.push(sc("hold_zero/nan", HOLDZERO, vec![], vec![(vec![("a", 0.3)], vec![("ok", NAN)])]));
    v.push(sc("hold_zero/reject", HOLDZERO, vec![], vec![(vec![("a", 5.0)], vec![("ok", 1.0)])]));
    // Traps.
    for (tag, x) in [("fine", 3.0), ("overflow", 1e12), ("nan", NAN), ("pinf", INF)] {
        let name: &'static str = Box::leak(format!("trap/{tag}").into_boxed_str());
        v.push(sc(name, TRAP, vec![], vec![(vec![], vec![("go", x)])]));
    }
    // Consume-once in one round.
    v.push(sc("consume/twice_one_round", TWICE, vec![], vec![(vec![("a", 0.3)], vec![])]));

    // ---- multi-step (stateful entry points only)
    let full = |p: Option<f64>, q2: f64| -> (Kv, Kv) {
        let ai = match p { Some(x) => vec![("j1", x)], None => vec![] };
        (ai, vec![("q1", 0.0), ("q2", q2), ("q3", 0.0)])
    };
    let seeds3 = vec![("j1", 0.0), ("j2", 0.0), ("j3", 0.0)];
    v.push(sc("multi/arm3_nan_sensor_mid", ARM3, seeds3.clone(), vec![full(Some(0.1), 0.0), full(Some(0.2), NAN), full(Some(0.3), 0.0)]));
    v.push(sc("multi/arm3_inf_sensor_mid", ARM3, seeds3.clone(), vec![full(Some(0.1), 0.0), full(Some(0.2), INF), full(Some(0.3), 0.0)]));
    v.push(sc("multi/arm3_rate_cap", ARM3, seeds3.clone(), vec![full(Some(0.1), 0.0), full(Some(0.9), 0.0), full(Some(0.25), 0.0)]));
    v.push(sc("multi/arm3_stale_proposal", ARM3, seeds3.clone(), vec![full(Some(0.1), 0.0), full(None, 0.0), full(None, 0.0)]));
    v.push(sc("multi/rate_nan_proposal", RATE, vec![("j", 0.0)], vec![
        (vec![("j", 0.1)], vec![("q", 0.0)]),
        (vec![("j", NAN)], vec![("q", 0.0)]),
        (vec![("j", 0.2)], vec![("q", 0.0)]),
    ]));
    v.push(sc("multi/trap_locks", TRAP, vec![], vec![
        (vec![], vec![("go", 1.0)]),
        (vec![], vec![("go", 1e12)]),
        (vec![], vec![("go", 1.0)]),
    ]));
    v.push(sc("multi/trap_nan_then_fine", TRAP, vec![], vec![
        (vec![], vec![("go", NAN)]),
        (vec![], vec![("go", 1.0)]),
    ]));
    v.push(sc("multi/hold_zero_dropout", HOLDZERO, vec![], vec![
        (vec![("a", 0.3)], vec![("ok", 1.0)]),
        (vec![("a", 0.4)], vec![]),
        (vec![("a", 0.5)], vec![("ok", NAN)]),
        (vec![("a", 0.6)], vec![("ok", 1.0)]),
    ]));
    v
}

/// Open-time input checks (stateful entry points only).
struct OpenCase {
    name: &'static str,
    prog: &'static str,
    seeds: Kv,
    sensors0: Kv,
}

fn open_cases() -> Vec<OpenCase> {
    vec![
        OpenCase { name: "open/ok", prog: RATE, seeds: vec![("j", 0.0)], sensors0: vec![] },
        OpenCase { name: "open/no_seed_for_capped", prog: RATE, seeds: vec![], sensors0: vec![] },
        OpenCase { name: "open/seed_nan", prog: RATE, seeds: vec![("j", NAN)], sensors0: vec![] },
        OpenCase { name: "open/seed_inf", prog: RATE, seeds: vec![("j", INF)], sensors0: vec![] },
        OpenCase { name: "open/seed_out_of_limits", prog: RATE, seeds: vec![("j", 9.0)], sensors0: vec![] },
        OpenCase { name: "open/seed_unknown_joint", prog: RATE, seeds: vec![("j", 0.0), ("zz", 0.0)], sensors0: vec![] },
        OpenCase { name: "open/sensor0_unknown", prog: RATE, seeds: vec![("j", 0.0)], sensors0: vec![("zz", 1.0)] },
        OpenCase { name: "open/sensor0_nan", prog: RATE, seeds: vec![("j", 0.0)], sensors0: vec![("q", NAN)] },
        OpenCase { name: "open/compile_error", prog: BAD, seeds: vec![], sensors0: vec![] },
    ]
}

// ------------------------------------------------------------ observation

#[derive(Debug, Clone, PartialEq)]
struct Obs {
    status: String,
    /// joint -> value (shortest round-trip decimal, no unit)
    motors: BTreeMap<String, String>,
    rejects: usize,
    trap: bool,
    hold_lines: usize,
    hold: Vec<String>,
    lines: Vec<String>,
    /// joints reported Held (only entry points that give per-joint outcomes)
    held: Option<BTreeSet<String>>,
    note: String,
}

impl Obs {
    fn na(note: &str) -> Obs {
        Obs { status: "n/a".into(), motors: BTreeMap::new(), rejects: 0, trap: false, hold_lines: 0, hold: vec![], lines: vec![], held: None, note: note.into() }
    }
    fn key(&self) -> String {
        format!(
            "status={} motors={:?} rejects={} trap={} hold={:?} lines={:?}",
            self.status, self.motors, self.rejects, self.trap, self.hold, self.lines
        )
    }
}

fn strip_unit(s: &str) -> String {
    let end = s
        .char_indices()
        .find(|(_, c)| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E')) )
        .map(|(i, _)| i)
        .unwrap_or(s.len());
    // `e` can start a unit name only after the number, e.g. "1e-5" vs unit;
    // all units used here start with a letter other than e.
    let num: f64 = s[..end].parse().unwrap_or(f64::NAN);
    format!("{num}")
}

fn from_outcome(o: &Outcome, rejects: usize) -> Obs {
    let motors = o.motors_exact.iter().map(|(k, v)| (k.clone(), strip_unit(v))).collect();
    Obs {
        status: o.outcome.clone(),
        motors,
        rejects,
        trap: o.trap.is_some(),
        hold_lines: o.hold.len(),
        hold: o.hold.clone(),
        lines: o.lines.clone(),
        held: None,
        note: o.error.clone().unwrap_or_default(),
    }
}

fn from_report(r: &StepReport) -> Obs {
    let status = match r.verdict {
        Verdict::Accepted => "ok",
        Verdict::Rejected => "reject",
        Verdict::Held => "trap",
    };
    let motors = r.commands.iter().map(|c| (c.joint.clone(), format!("{}", c.value))).collect();
    let held = r
        .outcomes
        .iter()
        .filter(|o| matches!(o.outcome, JointOutcome::Held { .. }))
        .map(|o| o.joint.clone())
        .collect();
    let mut note = String::new();
    if !r.unknown_inputs.is_empty() {
        let _ = write!(note, "unknown_inputs={:?} ", r.unknown_inputs);
    }
    if !r.nonfinite_sensors.is_empty() {
        let _ = write!(note, "nonfinite={:?}", r.nonfinite_sensors);
    }
    Obs {
        status: status.into(),
        motors,
        rejects: r.reject_reasons.len(),
        trap: r.trap.is_some(),
        hold_lines: r.hold_evidence.len(),
        hold: r.hold_evidence.clone(),
        lines: r.lines.clone(),
        held: Some(held),
        note,
    }
}

// ------------------------------------------------------------- tiny JSON

#[derive(Debug, Clone)]
enum J {
    Null,
    Bool,
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    fn get(&self, k: &str) -> Option<&J> {
        match self {
            J::Obj(v) => v.iter().find(|(kk, _)| kk == k).map(|(_, x)| x),
            _ => None,
        }
    }
    fn s(&self) -> Option<&str> {
        if let J::Str(s) = self { Some(s) } else { None }
    }
}

fn parse_json(s: &str) -> J {
    let b: Vec<char> = s.chars().collect();
    let mut i = 0;
    let v = pj(&b, &mut i);
    v
}

fn ws(b: &[char], i: &mut usize) {
    while *i < b.len() && b[*i].is_whitespace() {
        *i += 1;
    }
}

fn pj(b: &[char], i: &mut usize) -> J {
    ws(b, i);
    match b[*i] {
        '{' => {
            *i += 1;
            let mut v = Vec::new();
            loop {
                ws(b, i);
                if b[*i] == '}' { *i += 1; break; }
                let k = match pj(b, i) { J::Str(s) => s, x => panic!("key {x:?}") };
                ws(b, i);
                assert_eq!(b[*i], ':');
                *i += 1;
                let x = pj(b, i);
                v.push((k, x));
                ws(b, i);
                if b[*i] == ',' { *i += 1; }
            }
            J::Obj(v)
        }
        '[' => {
            *i += 1;
            let mut v = Vec::new();
            loop {
                ws(b, i);
                if b[*i] == ']' { *i += 1; break; }
                v.push(pj(b, i));
                ws(b, i);
                if b[*i] == ',' { *i += 1; }
            }
            J::Arr(v)
        }
        '"' => {
            *i += 1;
            let mut s = String::new();
            while b[*i] != '"' {
                if b[*i] == '\\' {
                    *i += 1;
                    match b[*i] {
                        'n' => s.push('\n'),
                        't' => s.push('\t'),
                        'u' => {
                            let h: String = b[*i + 1..*i + 5].iter().collect();
                            s.push(char::from_u32(u32::from_str_radix(&h, 16).unwrap()).unwrap_or('?'));
                            *i += 4;
                        }
                        c => s.push(c),
                    }
                } else {
                    s.push(b[*i]);
                }
                *i += 1;
            }
            *i += 1;
            J::Str(s)
        }
        't' => { *i += 4; J::Bool }
        'f' => { *i += 5; J::Bool }
        'n' => { *i += 4; J::Null }
        _ => {
            let st = *i;
            while *i < b.len() && (b[*i].is_ascii_digit() || matches!(b[*i], '-' | '+' | '.' | 'e' | 'E')) {
                *i += 1;
            }
            let t: String = b[st..*i].iter().collect();
            J::Num(t.parse().unwrap_or(f64::NAN))
        }
    }
}

fn from_json(text: &str) -> Obs {
    let j = parse_json(text);
    let status = j.get("outcome").and_then(J::s).unwrap_or("?").to_string();
    let motors = match j.get("motors_exact") {
        Some(J::Obj(v)) => v.iter().map(|(k, x)| (k.clone(), strip_unit(x.s().unwrap_or("")))).collect(),
        _ => BTreeMap::new(),
    };
    let arr_len = |k: &str| match j.get(k) { Some(J::Arr(v)) => v.len(), _ => 0 };
    let hold = match j.get("hold") {
        Some(J::Arr(v)) => v.iter().filter_map(J::s).map(String::from).collect(),
        _ => vec![],
    };
    let lines = match j.get("lines") {
        Some(J::Arr(v)) => v.iter().map(|x| match x { J::Str(s) => s.clone(), J::Num(n) => format!("{n}"), o => format!("{o:?}") }).collect(),
        _ => vec![],
    };
    let held = match j.get("outcomes") {
        Some(J::Arr(v)) => Some(
            v.iter()
                .filter(|o| o.get("outcome").and_then(J::s) == Some("held"))
                .filter_map(|o| o.get("joint").and_then(J::s).map(String::from))
                .collect(),
        ),
        _ => None,
    };
    let mut note = String::new();
    if let Some(J::Arr(u)) = j.get("unknown_inputs") {
        if !u.is_empty() {
            let _ = write!(note, "unknown_inputs={:?} ", u.iter().filter_map(J::s).collect::<Vec<_>>());
        }
    }
    if let Some(J::Str(e)) = j.get("error") {
        let _ = write!(note, "error={e}");
    }
    Obs {
        status,
        motors,
        rejects: arr_len("reject_reasons"),
        trap: !matches!(j.get("trap"), Some(J::Null) | None),
        hold_lines: arr_len("hold"),
        hold,
        lines,
        held,
        note,
    }
}

// --------------------------------------------------------------- drivers

fn map(kv: &Kv) -> std::collections::HashMap<String, f64> {
    kv.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}

fn num_text(v: f64) -> String {
    if v.is_nan() {
        "nan".into()
    } else if v == f64::INFINITY {
        "inf".into()
    } else if v == f64::NEG_INFINITY {
        "-inf".into()
    } else {
        format!("{v:e}")
    }
}

fn kv_text(kv: &Kv) -> String {
    kv.iter().map(|(k, v)| format!("{k}={}", num_text(*v))).collect::<Vec<_>>().join(",")
}

fn cstr(s: &str) -> CString {
    CString::new(s).unwrap()
}

fn take(p: *mut c_char) -> String {
    if p.is_null() {
        return String::from("NULL");
    }
    let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
    hun_free_string(p);
    s
}

fn drive_rs(s: &Scenario) -> Vec<Obs> {
    let (ai, sens) = &s.steps[0];
    let o = run_source(s.prog, 1, &map(ai), &map(sens));
    vec![from_outcome(&o, o.reject_reasons.len())]
}

fn drive_crun(s: &Scenario) -> Vec<Obs> {
    let (ai, sens) = &s.steps[0];
    let r = take(hun_run_json(cstr(s.prog).as_ptr(), 1, cstr(&kv_text(ai)).as_ptr(), cstr(&kv_text(sens)).as_ptr()));
    vec![from_json(&r)]
}

fn drive_ses(s: &Scenario) -> Vec<Obs> {
    let (sess, err) = Session::open(s.prog, &map(&s.seeds), &std::collections::HashMap::new());
    let Some(mut sess) = sess else {
        let mut o = Obs::na(&err.unwrap_or_default());
        o.status = if o.note.contains("compile") || o.note.contains("guard") { "compile_error".into() } else { "open_refused".into() };
        return vec![o];
    };
    let mut out = Vec::new();
    for (ai, sens) in &s.steps {
        let o = sess.step(&map(ai), &map(sens));
        out.push(from_outcome(&o, o.reject_reasons.len()));
    }
    sess.close();
    out
}

fn seeds_ref(s: &Kv) -> Vec<(&str, f64)> {
    s.iter().map(|(k, v)| (*k, *v)).collect()
}

fn step_input(ai: &Kv, sens: &Kv) -> StepInput {
    let mut i = StepInput::new();
    for (k, v) in ai {
        i = i.propose(k, *v);
    }
    for (k, v) in sens {
        i = i.sense(k, *v);
    }
    i
}

fn drive_tw(s: &Scenario) -> Vec<Obs> {
    let core = match SafetyCore::load(s.prog) {
        Ok(c) => c,
        Err(e) => {
            let mut o = Obs::na(&e.to_string());
            o.status = "compile_error".into();
            return vec![o];
        }
    };
    let mut ctl = match core.open(&seeds_ref(&s.seeds)) {
        Ok(c) => c,
        Err(e) => {
            let mut o = Obs::na(&e.to_string());
            o.status = "open_refused".into();
            return vec![o];
        }
    };
    let out = s.steps.iter().map(|(ai, sens)| from_report(&ctl.step(&step_input(ai, sens)))).collect();
    ctl.close();
    out
}

fn drive_ti(s: &Scenario) -> Vec<Obs> {
    let core = match SafetyCore::load(s.prog) {
        Ok(c) => c,
        Err(e) => {
            let mut o = Obs::na(&e.to_string());
            o.status = "compile_error".into();
            return vec![o];
        }
    };
    let steps: Vec<(Kv, Kv)> = s.steps.clone();
    match core.run_inline(&seeds_ref(&s.seeds), move |ctl| {
        steps.iter().map(|(ai, sens)| from_report(&ctl.step(&step_input(ai, sens)))).collect::<Vec<_>>()
    }) {
        Ok(v) => v,
        Err(e) => {
            let mut o = Obs::na(&e.to_string());
            o.status = "open_refused".into();
            vec![o]
        }
    }
}

fn drive_cses(s: &Scenario) -> Vec<Obs> {
    let h = hun_session_open(cstr(s.prog).as_ptr(), cstr(&kv_text(&s.seeds)).as_ptr(), std::ptr::null());
    if h.is_null() {
        let mut o = Obs::na("hun_session_open returned NULL (compile error and refused open look the same)");
        o.status = "open_refused".into();
        return vec![o];
    }
    let out = s
        .steps
        .iter()
        .map(|(ai, sens)| from_json(&take(hun_session_step(h, cstr(&kv_text(ai)).as_ptr(), cstr(&kv_text(sens)).as_ptr()))))
        .collect();
    hun_session_close(h);
    out
}

struct Bins {
    dir: std::path::PathBuf,
    rustc: Option<String>,
}

impl Bins {
    fn new() -> Bins {
        // One directory per call: the tests in this file run in parallel.
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("xdiff-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty()).or_else(|| Some("rustc".into()));
        let rustc = if std::env::var("HUN_XDIFF_NO_COMPILE").is_ok() { None } else { rustc };
        Bins { dir, rustc }
    }
    fn src_file(&self, prog: &str) -> std::path::PathBuf {
        let h = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            prog.hash(&mut h);
            h.finish()
        };
        let p = self.dir.join(format!("p{h:016x}.hun"));
        if !p.exists() {
            std::fs::write(&p, prog).unwrap();
        }
        p
    }
    fn compiled(&self, prog: &str) -> Option<std::path::PathBuf> {
        let rustc = self.rustc.as_ref()?;
        let f = self.src_file(prog);
        let bin = f.with_extension("bin");
        if bin.exists() {
            return Some(bin);
        }
        let rs = f.with_extension("rs");
        let st = Command::new(env!("CARGO_BIN_EXE_hun-interp")).arg(&f).arg("--compile").arg(&rs).output().ok()?;
        if !st.status.success() {
            return None;
        }
        let r = Command::new(rustc).arg("-O").arg(&rs).arg("-o").arg(&bin).output().ok()?;
        if !r.status.success() {
            return None;
        }
        Some(bin)
    }
}

fn cli_args(s: &Scenario) -> Vec<String> {
    let (ai, sens) = &s.steps[0];
    let mut a = vec!["--rounds".to_string(), "1".into(), "--json".into()];
    for (k, v) in sens {
        a.push("--sensor".into());
        a.push(format!("{k}={}", num_text(*v)));
    }
    for (k, v) in ai {
        a.push("--ai".into());
        a.push(format!("{k}={}", num_text(*v)));
    }
    a
}

fn run_bin(exe: &std::path::Path, first: Option<&std::path::Path>, args: &[String]) -> Obs {
    let mut c = Command::new(exe);
    if let Some(f) = first {
        c.arg(f);
    }
    let out = c.args(args).output().expect("run binary");
    let rc = out.status.code().unwrap_or(-1);
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    if text.trim_start().starts_with('{') {
        let mut o = from_json(text.trim());
        o.note = format!("rc={rc} {}", o.note);
        o
    } else {
        let mut o = Obs::na(&format!("rc={rc} stdout={} stderr={}", text.trim(), String::from_utf8_lossy(&out.stderr).trim()));
        o.status = if rc == 64 { "input_error".into() } else { format!("rc{rc}") };
        o
    }
}

fn drive_cli(s: &Scenario, bins: &Bins) -> Vec<Obs> {
    let f = bins.src_file(s.prog);
    vec![run_bin(std::path::Path::new(env!("CARGO_BIN_EXE_hun-interp")), Some(&f), &cli_args(s))]
}

fn drive_comp(s: &Scenario, bins: &Bins) -> Vec<Obs> {
    match bins.compiled(s.prog) {
        // The generated binary takes the same command line as the CLI,
        // program path first (it ignores the path).
        Some(bin) => vec![run_bin(&bin, Some(&bins.src_file(s.prog)), &cli_args(s))],
        None => vec![Obs::na("no compiled binary (compile refused, or rustc missing/disabled)")],
    }
}

// ---------------------------------------------------------------- report

/// Scenarios whose entry points differ on purpose (SAFETY_CONTRACT S16 and
/// the documented gaps it names). Each must still differ: if one starts to
/// agree, remove it from this list.
const ALLOWED: &[(&str, &str)] = &[
    (
        "invalid/proposal_named_as_sensor",
        "legacy D17 channel: a sensor key `ai:<joint>` is that joint's proposal for run_source, Session, the C ABI and the CLI; the typed API lists it in unknown_inputs. Guarded either way (KNOWN_ISSUES)",
    ),
    (
        "invalid/compile_error",
        "hun_session_open returns NULL with no message, so a compile error cannot be told apart from a refused open",
    ),
    (
        "open/sensor0_unknown",
        "hun_session_open refuses an undeclared initial sensor name (D85); Rust Session::open ignores it; only `main` sees initial sensors and it cannot `sense`",
    ),
];

fn allowed(name: &str) -> bool {
    ALLOWED.iter().any(|(n, _)| *n == name)
}

/// Runs a scenario on every entry point that can take it.
fn run_all(s: &Scenario, bins: &Bins) -> Vec<(&'static str, Vec<Obs>)> {
    let mut res: Vec<(&'static str, Vec<Obs>)> = vec![
        ("SES", drive_ses(s)),
        ("TW", drive_tw(s)),
        ("TI", drive_ti(s)),
        ("CSES", drive_cses(s)),
    ];
    if s.steps.len() == 1 {
        res.push(("RS", drive_rs(s)));
        res.push(("CRUN", drive_crun(s)));
        res.push(("CLI", drive_cli(s, bins)));
        res.push(("COMP", drive_comp(s, bins)));
    }
    res
}

#[test]
fn every_entry_point_agrees() {
    let bins = Bins::new();
    let mut rep = String::new();
    let mut tsv = String::from("scenario\tstep\tentry\tstatus\tmotors\trejects\ttrap\thold_lines\theld\tlines\tnote\n");
    let mut failures: Vec<String> = Vec::new();
    let mut n_diff = 0usize;
    let mut n_total = 0usize;
    for s in scenarios() {
        let res = run_all(&s, &bins);
        let mut differed = false;
        for step in 0..s.steps.len() {
            n_total += 1;
            let mut groups: BTreeMap<String, Vec<&str>> = BTreeMap::new();
            for (tag, obs) in &res {
                let o = obs.get(step).or(obs.first()).unwrap();
                if o.status == "n/a" {
                    // COMP when the program does not compile (then every
                    // other entry point says compile_error) or when
                    // HUN_XDIFF_NO_COMPILE is set: reported, not compared.
                    let _ = writeln!(rep, "  skipped {tag} on {} step {step}: {}", s.name, o.note);
                    if bins.rustc.is_some() && s.prog != BAD {
                        failures.push(format!("{} step {step}: {tag} did not run: {}", s.name, o.note));
                    }
                    continue;
                }
                groups.entry(o.key()).or_default().push(tag);
                let _ = writeln!(
                    tsv,
                    "{}\t{}\t{}\t{}\t{:?}\t{}\t{}\t{}\t{:?}\t{:?}\t{}",
                    s.name, step, tag, o.status, o.motors, o.rejects, o.trap, o.hold_lines, o.held, o.lines, o.note
                );
            }
            let helds: BTreeSet<String> = res
                .iter()
                .filter_map(|(t, obs)| obs.get(step).and_then(|o| o.held.as_ref()).map(|h| format!("{t}:{h:?}")))
                .collect();
            let held_vals: BTreeSet<String> = helds.iter().map(|x| x.split_once(':').unwrap().1.to_string()).collect();
            let agree = groups.len() <= 1 && held_vals.len() <= 1;
            if !agree {
                n_diff += 1;
                differed = true;
            }
            let _ = writeln!(rep, "## {} step {} {}", s.name, step, if agree { "AGREE" } else { "DIFFER" });
            for (k, tags) in &groups {
                let _ = writeln!(rep, "  [{}] {}", tags.join(","), k);
            }
            if held_vals.len() > 1 {
                let _ = writeln!(rep, "  held: {}", helds.iter().cloned().collect::<Vec<_>>().join("  "));
            }
            if !agree && !allowed(s.name) {
                failures.push(format!("{} step {step}: entry points disagree", s.name));
            }
        }
        if allowed(s.name) && !differed {
            failures.push(format!("{}: listed in ALLOWED but every entry point agrees now; remove it from the list", s.name));
        }
    }
    for c in open_cases() {
        n_total += 1;
        let ses = Session::open(c.prog, &map(&c.seeds), &map(&c.sensors0));
        let ses_s = match &ses { (Some(_), _) => "opened".to_string(), (None, e) => format!("refused: {}", e.clone().unwrap_or_default()) };
        drop(ses);
        let tw = match SafetyCore::load(c.prog) {
            Ok(core) => match core.open(&seeds_ref(&c.seeds)) {
                Ok(ctl) => { ctl.close(); "opened".to_string() }
                Err(e) => format!("refused: {e}"),
            },
            Err(e) => format!("load error: {e}"),
        };
        let ti = match SafetyCore::load(c.prog) {
            Ok(core) => match core.run_inline(&seeds_ref(&c.seeds), |_| ()) {
                Ok(()) => "opened".to_string(),
                Err(e) => format!("refused: {e}"),
            },
            Err(e) => format!("load error: {e}"),
        };
        let h = hun_session_open(cstr(c.prog).as_ptr(), cstr(&kv_text(&c.seeds)).as_ptr(), cstr(&kv_text(&c.sensors0)).as_ptr());
        let cs = if h.is_null() { "NULL".to_string() } else { hun_session_close(h); "opened".to_string() };
        let short = |s: &str| -> String { if s.starts_with("refused") || s.starts_with("load error") || s == "NULL" { "refused".into() } else { s.into() } };
        let kinds: BTreeSet<String> = [&ses_s, &tw, &ti, &cs].iter().map(|s| short(s)).collect();
        let agree = kinds.len() == 1;
        if !agree {
            n_diff += 1;
            if !allowed(c.name) {
                failures.push(format!("{}: entry points disagree on the open", c.name));
            }
        } else if allowed(c.name) {
            failures.push(format!("{}: listed in ALLOWED but every entry point agrees now; remove it from the list", c.name));
        }
        let _ = writeln!(rep, "## {} {}\n  SES: {ses_s}\n  TW: {tw}\n  TI: {ti}\n  CSES: {cs}", c.name, if agree { "AGREE" } else { "DIFFER" });
        for (tag, v) in [("SES", &ses_s), ("TW", &tw), ("TI", &ti), ("CSES", &cs)] {
            let _ = writeln!(tsv, "{}\t0\t{tag}\t{v}\t\t\t\t\t\t\t", c.name);
        }
    }
    let _ = writeln!(rep, "\nSUMMARY: {n_diff} of {n_total} scenario-steps differ across entry points; {} allowed scenarios; {} failures", ALLOWED.len(), failures.len());
    if let Ok(p) = std::env::var("HUN_XDIFF_OUT") {
        std::fs::write(&p, &rep).unwrap();
        std::fs::write(format!("{p}.tsv"), &tsv).unwrap();
    }
    let _ = std::fs::remove_dir_all(&bins.dir);
    assert!(failures.is_empty(), "{}\n\nREPORT\n{rep}", failures.join("\n"));
}

/// D101: a NaN, +inf or -inf emergency-stop input never lets a movement
/// command out, on any of the eight entry points, and the HOLD evidence
/// says why. "Movement command" means any motor value other than the one
/// the hold rule gives: under `hold: keep` the joint keeps the value it had
/// (none in a one-shot run, 0.4 after a clear step in a session), under
/// `hold: zero` it is 0. The program moves the joint to 0.4 whenever the
/// stop input is present and not above 0.5, so before D101 a NaN or -inf
/// input moved it through `run_source` and `Session`.
#[test]
fn nonfinite_estop_input_never_moves_on_any_entry_point() {
    let bins = Bins::new();
    let mut failures: Vec<String> = Vec::new();
    for (prog, hold_zero) in [(ESTOP_KEEP, false), (ESTOP, true)] {
        for bad in [NAN, INF, NINF] {
            // One step from a fresh start: all eight entry points.
            let one = sc("estop/one_step", prog, vec![], vec![(vec![], vec![("estop", bad)])]);
            for (tag, obs) in run_all(&one, &bins) {
                let o = &obs[0];
                if o.status == "n/a" {
                    if bins.rustc.is_some() {
                        failures.push(format!("{tag} estop={bad}: did not run: {}", o.note));
                    }
                    continue;
                }
                let expect: BTreeMap<String, String> =
                    if hold_zero { [("j".to_string(), "0".to_string())].into() } else { BTreeMap::new() };
                if o.motors != expect {
                    failures.push(format!("{tag} hold_zero={hold_zero} estop={bad}: motors {:?}, expected {expect:?}", o.motors));
                }
                check_hold(&mut failures, tag, hold_zero, bad, o);
            }
            // A clear step (the joint moves to 0.4), then the bad input:
            // the four stateful entry points.
            let two = sc("estop/after_clear", prog, vec![], vec![(vec![], vec![("estop", 0.0)]), (vec![], vec![("estop", bad)])]);
            for (tag, obs) in run_all(&two, &bins) {
                let first = &obs[0];
                if first.motors.get("j").map(String::as_str) != Some("0.4") {
                    failures.push(format!("{tag}: sanity: a clear stop input must move j to 0.4, got {:?}", first.motors));
                }
                let o = &obs[1];
                let want = if hold_zero { "0" } else { "0.4" };
                if o.motors.get("j").map(String::as_str) != Some(want) || o.motors.len() != 1 {
                    failures.push(format!("{tag} hold_zero={hold_zero} estop={bad} after a clear step: motors {:?}, expected j={want}", o.motors));
                }
                check_hold(&mut failures, tag, hold_zero, bad, o);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&bins.dir);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The step is a hold for a missing sensor: outcome `ok`, no trap, no
/// reject, a HOLD line naming the missing sensor, and `j` listed as held
/// where the entry point reports per-joint outcomes.
fn check_hold(failures: &mut Vec<String>, tag: &str, hold_zero: bool, bad: f64, o: &Obs) {
    let what = format!("{tag} hold_zero={hold_zero} estop={bad}");
    if o.status != "ok" || o.trap || o.rejects != 0 {
        failures.push(format!("{what}: status {} trap {} rejects {}", o.status, o.trap, o.rejects));
    }
    if !o.hold.iter().any(|h| h.contains("missing sensor")) {
        failures.push(format!("{what}: no HOLD line naming the missing sensor: {:?}", o.hold));
    }
    if let Some(h) = &o.held {
        if !h.contains("j") {
            failures.push(format!("{what}: j not reported held: {h:?}"));
        }
    }
    if o.lines.iter().any(|l| l.contains("ESTOP")) {
        failures.push(format!("{what}: the program saw the bad input as a reading: {:?}", o.lines));
    }
}
