//! D99: a round that traps releases none of its new commands (audit A-17).
//!
//! Before D99, when a round guarded and set a joint and then trapped, the
//! typed API reported the joint `Held`, but `StepReport::commands` carried
//! the new value from before the trap, and under `hold: keep` that value
//! stood. A host that sent `commands` after a `Held` step sent a target the
//! report said was held. Since D99 a trap first puts every joint back to the
//! value it had when the round started (the last value released), and then
//! applies the robot's `hold`, the same principle as D86 for a late round.
//! `commands`, the motor state and the HOLD line agree on every path: the
//! typed API, `Session`, the C ABI, `run_source`, the CLI and the
//! `--compile` binary. Commands from earlier rounds still stand.
//!
//! New test file, appended to tests/. Written before the fix; the first
//! run's failures are kept in _internal/.

use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::process::Command;

use hun_interp::ffi::{hun_free_string, hun_run_json, hun_session_close, hun_session_open, hun_session_step};
use hun_interp::safety::{JointOutcome, SafetyCore, StepInput, StepReport, Verdict};

/// The audit's case: the reflex guards two AI proposals and then, when the
/// `go` sensor is present, traps on `to_int(1.5)`. `{rates}` may add a
/// `ratelimits` row.
fn audit_prog(hold: &str, rates: &str) -> String {
    format!(
        "hun 0\nrobot r {{\n  joints: a: rad, b: rad\n  sensors: go: dimensionless\n  limits: a: -3.0rad..3.0rad, b: -3.0rad..3.0rad\n{rates}  hold: {hold}\n  reflex c() -> rad {{\n    deadline 0.5s\n    if present(proposal_a) {{ if present(a) {{ set a = guard(unwrap_untrusted(proposal_a), a) }} }}\n    if present(proposal_b) {{ if present(b) {{ set b = guard(unwrap_untrusted(proposal_b), b) }} }}\n    if present(sense go) {{\n      let n = to_int(sense go)\n      print(n)\n    }}\n    return 0.0rad\n  }}\n  think p() -> dimensionless {{\n    deadline 0.5s\n    propose a = ai(\"a\")\n    propose b = ai(\"b\")\n    return 0.0\n  }}\n  main {{\n    set a = guard(0.0rad, a)\n    set b = guard(0.0rad, b)\n  }}\n}}\n"
    )
}

/// A one-shot program: `main` sets `a` to 0.3rad, the reflex sets it to
/// 0.5rad and then traps on `to_int(sense go)` when `go` is not a whole
/// number. Round 1 with `go` = 1.5 traps; with `go` = 1.0 it does not.
fn one_shot_prog(hold: &str) -> String {
    format!(
        "hun 0\nrobot r {{\n  joints: a: rad, b: rad\n  sensors: go: dimensionless\n  limits: a: -3.0rad..3.0rad, b: -3.0rad..3.0rad\n  hold: {hold}\n  reflex c() -> rad {{\n    deadline 0.5s\n    set a = guard(0.5rad, a)\n    if present(sense go) {{\n      let n = to_int(sense go)\n      print(n)\n    }}\n    return 0.0rad\n  }}\n  think p() -> dimensionless {{ deadline 0.5s return 0.0 }}\n  main {{\n    set a = guard(0.3rad, a)\n    set b = guard(0.2rad, b)\n  }}\n}}\n"
    )
}

/// `main` sets `a` and then traps. Nothing was released before `main`.
const MAIN_TRAPS: &str = "hun 0\nrobot r {\n  joints: a: rad\n  limits: a: -3.0rad..3.0rad\n  hold: keep\n  reflex c() -> rad { deadline 0.5s\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.5s return 0.0 }\n  main {\n    set a = guard(0.4rad, a)\n    let n = to_int(1.5)\n    print(n)\n  }\n}\n";

fn value(r: &StepReport, joint: &str) -> Option<f64> {
    r.commands.iter().find(|c| c.joint == joint).map(|c| c.value)
}

fn outcome(r: &StepReport, joint: &str) -> JointOutcome {
    r.outcomes.iter().find(|o| o.joint == joint).map(|o| o.outcome.clone()).expect("joint listed")
}

// ---- typed API ----

#[test]
fn the_audit_case_sends_the_values_from_before_the_trapping_round() {
    let core = SafetyCore::load(&audit_prog("keep", "")).expect("loads");
    let mut ctl = core.open(&[]).expect("opens");
    let r = ctl.step(&StepInput::new().propose("a", 0.1).propose("b", 0.2));
    assert_eq!(r.verdict, Verdict::Accepted, "{:?}", r.trap);
    assert_eq!((value(&r, "a"), value(&r, "b")), (Some(0.1), Some(0.2)));

    let r = ctl.step(&StepInput::new().propose("a", 0.5).propose("b", 0.6).sense("go", 1.5));
    assert_eq!(r.verdict, Verdict::Held, "to_int(1.5) must trap");
    for j in ["a", "b"] {
        assert!(matches!(outcome(&r, j), JointOutcome::Held { .. }), "{j}: {:?}", outcome(&r, j));
    }
    // Before D99: a = 0.5 and b = 0.6, the targets of the round that trapped.
    assert_eq!((value(&r, "a"), value(&r, "b")), (Some(0.1), Some(0.2)), "commands must be the last released values: {:?}", r.commands);
    assert_eq!(r.commands, ctl.commands(), "commands must equal the controller's motor state");
    assert!(r.hold_evidence.iter().any(|h| h == "HOLD(keep) a=0.10rad b=0.20rad"), "HOLD line must match: {:?}", r.hold_evidence);

    // Locked: every later step reports the same snapshot.
    let again = ctl.step(&StepInput::new().propose("a", 0.9));
    assert_eq!(again.commands, r.commands);
}

#[test]
fn hold_zero_starts_from_the_released_values_too() {
    // Without ratelimits both joints go to 0, as before.
    let mut ctl = SafetyCore::load(&audit_prog("zero", "")).unwrap().open(&[]).unwrap();
    ctl.step(&StepInput::new().propose("a", 0.1).propose("b", 0.2));
    let r = ctl.step(&StepInput::new().propose("a", 0.5).propose("b", 0.6).sense("go", 1.5));
    assert_eq!(r.verdict, Verdict::Held);
    assert_eq!((value(&r, "a"), value(&r, "b")), (Some(0.0), Some(0.0)), "{:?}", r.commands);

    // A ratelimited joint keeps its value under `hold: zero` (D39): that is
    // the released value, not the trapping round's new target.
    let mut ctl = SafetyCore::load(&audit_prog("zero", "  ratelimits: a: 1.0rad\n")).unwrap().open(&[("a", 0.0)]).unwrap();
    let r = ctl.step(&StepInput::new().propose("a", 0.1).propose("b", 0.2));
    assert_eq!(r.verdict, Verdict::Accepted, "{:?}", r.trap);
    let r = ctl.step(&StepInput::new().propose("a", 0.5).propose("b", 0.6).sense("go", 1.5));
    assert_eq!(r.verdict, Verdict::Held);
    assert_eq!(value(&r, "a"), Some(0.1), "ratelimited joint keeps the released value: {:?}", r.commands);
    assert_eq!(value(&r, "b"), Some(0.0), "{:?}", r.commands);
    assert_eq!(r.commands, ctl.commands());
}

#[test]
fn a_round_that_does_not_trap_still_releases_its_commands() {
    let mut ctl = SafetyCore::load(&audit_prog("keep", "")).unwrap().open(&[]).unwrap();
    ctl.step(&StepInput::new().propose("a", 0.1).propose("b", 0.2));
    let r = ctl.step(&StepInput::new().propose("a", 0.5).propose("b", 0.6).sense("go", 1.0));
    assert_eq!(r.verdict, Verdict::Accepted, "{:?}", r.trap);
    assert_eq!((value(&r, "a"), value(&r, "b")), (Some(0.5), Some(0.6)));
}

#[test]
fn a_trap_in_the_first_step_after_open_keeps_the_seeds() {
    let mut ctl = SafetyCore::load(&audit_prog("keep", "  ratelimits: a: 1.0rad\n")).unwrap().open(&[("a", 0.25)]).unwrap();
    let r = ctl.step(&StepInput::new().propose("a", 0.5).propose("b", 0.6).sense("go", 1.5));
    assert_eq!(r.verdict, Verdict::Held);
    // `main` set both joints to 0 at open; that was released. The trapping
    // round's 0.5 and 0.6 were not.
    assert_eq!((value(&r, "a"), value(&r, "b")), (Some(0.0), Some(0.0)), "{:?}", r.commands);
}

// ---- Rust Session ----

#[test]
fn the_rust_session_reports_the_released_values() {
    let m = |kv: &[(&str, f64)]| kv.iter().map(|(k, v)| (k.to_string(), *v)).collect::<HashMap<_, _>>();
    let (s, e) = hun_interp::Session::open(&audit_prog("keep", ""), &HashMap::new(), &HashMap::new());
    let mut s = s.unwrap_or_else(|| panic!("open: {e:?}"));
    let out = s.step(&m(&[("a", 0.1), ("b", 0.2)]), &HashMap::new());
    assert_eq!(out.outcome, "ok", "{out:?}");
    let out = s.step(&m(&[("a", 0.5), ("b", 0.6)]), &m(&[("go", 1.5)]));
    assert_eq!(out.outcome, "trap", "{out:?}");
    assert_eq!(out.motors_exact.get("a").map(String::as_str), Some("0.1rad"), "{out:?}");
    assert_eq!(out.motors_exact.get("b").map(String::as_str), Some("0.2rad"), "{out:?}");
}

// ---- C ABI ----

fn c(s: &str) -> CString {
    CString::new(s).unwrap()
}

fn take(p: *mut c_char) -> String {
    assert!(!p.is_null(), "C ABI returned NULL");
    let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
    hun_free_string(p);
    s
}

#[test]
fn the_c_abi_session_reports_the_released_values() {
    let src = c(&audit_prog("keep", ""));
    let h = hun_session_open(src.as_ptr(), std::ptr::null(), std::ptr::null());
    assert!(!h.is_null(), "open");
    let j = take(hun_session_step(h, c("a=0.1,b=0.2").as_ptr(), c("").as_ptr()));
    assert!(j.contains("\"outcome\":\"ok\""), "{j}");
    let j = take(hun_session_step(h, c("a=0.5,b=0.6").as_ptr(), c("go=1.5").as_ptr()));
    assert!(j.contains("\"outcome\":\"trap\""), "{j}");
    assert!(j.contains("\"motors_exact\":{\"a\":\"0.1rad\",\"b\":\"0.2rad\"}"), "{j}");
    hun_session_close(h);
}

// ---- one-shot paths ----

fn run(src: &str, sensors: &[(&str, f64)]) -> hun_interp::Outcome {
    let s: HashMap<String, f64> = sensors.iter().map(|(k, v)| (k.to_string(), *v)).collect();
    hun_interp::run_source(src, 1, &HashMap::new(), &s)
}

#[test]
fn run_source_drops_the_trapping_rounds_commands() {
    let out = run(&one_shot_prog("keep"), &[("go", 1.5)]);
    assert_eq!(out.outcome, "trap", "{out:?}");
    // Before D99: a = 0.5rad, set by the round that trapped.
    assert_eq!(out.motors_exact.get("a").map(String::as_str), Some("0.3rad"), "{out:?}");
    assert_eq!(out.motors_exact.get("b").map(String::as_str), Some("0.2rad"), "{out:?}");
    assert!(out.hold.iter().any(|h| h == "HOLD(keep) a=0.30rad b=0.20rad"), "{:?}", out.hold);

    let out = run(&one_shot_prog("keep"), &[("go", 1.0)]);
    assert_eq!(out.outcome, "ok", "{out:?}");
    assert_eq!(out.motors_exact.get("a").map(String::as_str), Some("0.5rad"), "{out:?}");
}

#[test]
fn a_trap_in_main_releases_nothing_from_main() {
    let out = run(MAIN_TRAPS, &[]);
    assert_eq!(out.outcome, "trap", "{out:?}");
    assert!(out.motors_exact.is_empty(), "main's set must not stand: {out:?}");
    assert!(out.hold.iter().any(|h| h == "HOLD(keep) a=<unset>"), "{:?}", out.hold);
    let j = take(hun_run_json(c(MAIN_TRAPS).as_ptr(), 1, std::ptr::null(), std::ptr::null()));
    assert!(j.contains("\"outcome\":\"trap\"") && j.contains("\"motors_exact\":{}"), "{j}");
}

fn sh(exe: &str, args: &[&str]) -> (i32, String) {
    let o = Command::new(exe).args(args).output().expect("spawn");
    let mut s = String::from_utf8_lossy(&o.stdout).into_owned();
    s.push_str(&String::from_utf8_lossy(&o.stderr));
    (o.status.code().unwrap_or(-1), s)
}

/// The text of `"key":{...}` in a one-line JSON outcome.
fn field<'a>(json: &'a str, key: &str) -> &'a str {
    let tag = format!("\"{key}\":");
    let start = json.find(&tag).unwrap_or_else(|| panic!("no {key} in {json}")) + tag.len();
    let end = json[start..].find('}').map(|i| start + i + 1).unwrap_or_else(|| panic!("unterminated {key} in {json}"));
    &json[start..end]
}

/// The `--compile` binary is a hand-written mirror of the interpreter
/// (codegen.rs); it must drop the trapping round's commands the same way.
#[test]
fn the_cli_and_the_compiled_binary_drop_the_trapping_rounds_commands() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "rustc".to_string());
    let exe = env!("CARGO_BIN_EXE_hun-interp");
    let dir = TestTmp::new("hun-d99");
    for (name, src, sensors, want) in [
        ("keep", one_shot_prog("keep"), "go=1.5", "{\"a\":\"0.3rad\",\"b\":\"0.2rad\"}"),
        ("zero", one_shot_prog("zero"), "go=1.5", "{\"a\":\"0rad\",\"b\":\"0rad\"}"),
        ("main", MAIN_TRAPS.to_string(), "go=1.5", "{}"),
    ] {
        let f = dir.join(format!("{name}.hun"));
        std::fs::write(&f, &src).unwrap();
        let rs = f.with_extension("rs");
        let bin = f.with_extension("bin");
        let (crc, ctext) = sh(exe, &[f.to_str().unwrap(), "--compile", rs.to_str().unwrap()]);
        assert_eq!(crc, 0, "{name}: --compile: {ctext}");
        let r = Command::new(&rustc).args(["-O", rs.to_str().unwrap(), "-o", bin.to_str().unwrap()]).output().expect("rustc");
        assert!(r.status.success(), "{name}: rustc failed: {}", String::from_utf8_lossy(&r.stderr));
        let sv = sensors.to_string();
        let mut args = vec![f.to_str().unwrap(), "--rounds", "1", "--json"];
        if name != "main" {
            args.extend(["--sensor", sv.as_str()]);
        }
        let (irc, iout) = sh(exe, &args);
        let (grc, gout) = sh(bin.to_str().unwrap(), &args);
        assert_eq!(irc, 4, "{name}: interpreter must trap: {iout}");
        assert_eq!(grc, 4, "{name}: compiled binary must trap: {gout}");
        assert_eq!(field(&iout, "motors_exact"), want, "{name}: interpreter: {iout}");
        assert_eq!(field(&gout, "motors_exact"), want, "{name}: compiled: {gout}");
        assert_eq!(field(&iout, "motors"), field(&gout, "motors"), "{name}: motors differ: {iout} / {gout}");
    }
}

// ---- temporary files --------------------------------------------------
// Same layout as tests/finite_limits.rs: a fresh directory under
// CARGO_TARGET_TMPDIR, removed on drop.
struct TestTmp {
    root: std::path::PathBuf,
}

impl TestTmp {
    fn new(tag: &str) -> TestTmp {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let base = std::path::Path::new(env!(
            "CARGO_TARGET_TMPDIR",
            "CARGO_TARGET_TMPDIR is not set: run these tests with `cargo test` (Cargo 1.54 or later)"
        ));
        std::fs::create_dir_all(base).unwrap_or_else(|e| panic!("cannot create {}: {e}", base.display()));
        loop {
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let root = base.join(format!("{tag}-{}-{n}", std::process::id()));
            match std::fs::create_dir(&root) {
                Ok(()) => return TestTmp { root },
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("cannot create {}: {e}", root.display()),
            }
        }
    }
}

impl std::ops::Deref for TestTmp {
    type Target = std::path::Path;
    fn deref(&self) -> &std::path::Path {
        &self.root
    }
}

impl Drop for TestTmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
