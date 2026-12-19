//! D72: `hold: zero` must never command a motor outside its limits.
//!
//! Under `hold: zero` a reject, trap or missing-sensor round sets every
//! joint without `ratelimits` to 0 (D39). When a joint's limits do not
//! contain 0, that 0 is a motor command outside the limits, and the step
//! report tells the host to send it. D72 makes that configuration a
//! compile error. These tests pin both sides: the rejected configurations
//! and the ones that must keep compiling (0 inside or on the edge of the
//! limits, a ratelimited joint, `hold: keep`, no `hold` line).
//!
//! New test file, appended to tests/ (owner approval for append-only new
//! tests, D54/D55). Written before the fix; the first run's failures are
//! kept in _internal/.

use std::collections::HashMap;

use hun_interp::safety::SafetyCore;

/// One joint `grip` (metres) with the given limits and header lines, and a
/// main that first commands a value inside the limits, then one far
/// outside them, so the guard rejects and the hold policy runs.
fn grip_prog(limits: &str, extra_header: &str, inside: &str) -> String {
    format!(
        "hun 0\nrobot r {{\n  joints: grip: m\n  limits: grip: {limits}\n{extra_header}  reflex c() -> m {{ deadline 0.002s\n    return 0.0m }}\n  think p() -> dimensionless {{ deadline 0.1s\n    return 0.0 }}\n  main {{\n    set grip = guard({inside}, grip)\n    set grip = guard(9.5m, grip)\n  }}\n}}\n"
    )
}

fn run(src: &str) -> hun_interp::Outcome {
    hun_interp::run_source(src, 1, &HashMap::new(), &HashMap::new())
}

fn run_cli(args: &[&str]) -> (i32, String) {
    let exe = env!("CARGO_BIN_EXE_hun-interp");
    let out = std::process::Command::new(exe).args(args).output().expect("run hun-interp");
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    (out.status.code().unwrap_or(-1), text)
}

/// The AST checker is kept for differential tests (B23); it must give the
/// same verdict as the HIR gate so the two front ends never disagree.
fn ast_checker_accepts(src: &str) -> bool {
    let prog = hun_interp::parser::parse(src).expect("parses");
    hun_interp::checker::check_program(&prog).is_ok()
}

/// Parse a `motors_exact` string such as `0.05m` or `-0.1rad` to its number.
fn number(s: &str) -> f64 {
    let end = s.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(s.len());
    s[..end].parse::<f64>().unwrap_or_else(|_| panic!("motor value {s:?} is not a number"))
}

fn assert_rejected(src: &str, joint: &str, when: &str) {
    let out = run(src);
    assert_eq!(out.outcome, "compile_error", "{when}: must not compile: {out:?}");
    let err = out.error.clone().unwrap_or_default();
    assert!(err.contains("hold: zero"), "{when}: error must name hold: zero: {err}");
    assert!(err.contains(&format!("'{joint}'")), "{when}: error must name joint {joint}: {err}");
    assert!(err.contains("D72"), "{when}: error must cite D72: {err}");
    assert!(out.motors_exact.is_empty(), "{when}: no motor may be commanded: {out:?}");
    assert!(!ast_checker_accepts(src), "{when}: AST checker must agree with the HIR gate");
    assert!(SafetyCore::load(src).is_err(), "{when}: SafetyCore::load must refuse it");
}

fn assert_accepted_in_limits(src: &str, lo: f64, hi: f64, when: &str) -> hun_interp::Outcome {
    let out = run(src);
    assert_ne!(out.outcome, "compile_error", "{when}: must compile: {:?}", out.error);
    assert!(ast_checker_accepts(src), "{when}: AST checker must agree with the HIR gate");
    assert!(SafetyCore::load(src).is_ok(), "{when}: SafetyCore::load must accept it");
    assert_eq!(out.rejects, 1, "{when}: the 9.5m command must be rejected: {out:?}");
    for (j, v) in &out.motors_exact {
        let x = number(v);
        assert!(lo <= x && x <= hi, "{when}: motor {j}={v} outside limits [{lo}, {hi}]");
    }
    out
}

// ---- rejected configurations ----

#[test]
fn hold_zero_rejected_when_limits_are_above_zero() {
    // The repro from the formal-verification study (PR #89): the gripper
    // was commanded to 0m with limits 0.02m..0.08m.
    let src = grip_prog("0.02m..0.08m", "  hold: zero\n", "0.05m");
    assert_rejected(&src, "grip", "limits above 0");
}

#[test]
fn hold_zero_rejected_when_limits_are_below_zero() {
    let src = grip_prog("-0.08m..-0.02m", "  hold: zero\n", "-0.05m");
    assert_rejected(&src, "grip", "limits below 0");
}

#[test]
fn hold_zero_rejection_names_only_the_offending_joint() {
    let src = "hun 0\nrobot r {\n  joints: shoulder: rad, grip: m\n  limits: shoulder: -3.0rad..3.0rad, grip: 0.02m..0.08m\n  hold: zero\n  reflex c() -> rad { deadline 0.002s\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    return 0.0 }\n  main { set shoulder = guard(0.1rad, shoulder) }\n}\n";
    assert_rejected(src, "grip", "two joints, one bad");
    let err = run(src).error.unwrap_or_default();
    assert!(!err.contains("'shoulder'"), "shoulder's limits contain 0, so it must not be named: {err}");
}

#[test]
fn hold_zero_rejection_does_not_suggest_widening_the_limits() {
    // Widening the limits to take in 0 is the easiest way to make the
    // error go away, and it loosens the guard. The message points to
    // hold: keep and ratelimits instead.
    let src = grip_prog("0.02m..0.08m", "  hold: zero\n", "0.05m");
    let err = run(&src).error.unwrap_or_default();
    assert!(err.contains("hold: keep"), "error must offer hold: keep: {err}");
    assert!(err.contains("ratelimits"), "error must offer ratelimits: {err}");
    assert!(!err.to_lowercase().contains("widen"), "error must not suggest widening the limits: {err}");
}

#[test]
fn hold_zero_rejected_by_cli_check_and_compile() {
    let dir = TestTmp::new("hun-d72");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("grip.hun");
    std::fs::write(&file, grip_prog("0.02m..0.08m", "  hold: zero\n", "0.05m")).unwrap();
    let path = file.to_str().unwrap();

    let (code, text) = run_cli(&[path, "--check"]);
    assert_eq!(code, 2, "--check must fail with exit 2: {text}");
    assert!(text.contains("COMPILE_ERROR") && text.contains("D72"), "--check output: {text}");

    let rs = dir.join("grip.rs");
    let (code, text) = run_cli(&[path, "--compile", rs.to_str().unwrap()]);
    assert_eq!(code, 2, "--compile must fail with exit 2: {text}");
    assert!(!rs.exists(), "--compile must not write a transpiled program");

    let (code, text) = run_cli(&[path, "--json"]);
    assert_eq!(code, 2, "running must fail with exit 2: {text}");
    assert!(text.contains("\"compile_error\""), "--json outcome: {text}");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- accepted configurations ----

#[test]
fn hold_zero_accepted_when_zero_is_inside_the_limits() {
    let src = grip_prog("-0.08m..0.08m", "  hold: zero\n", "0.05m");
    let out = assert_accepted_in_limits(&src, -0.08, 0.08, "0 inside");
    // Existing behaviour is kept: the reject zeroes the unratelimited joint.
    assert_eq!(out.motors_exact.get("grip").map(|s| number(s)), Some(0.0), "{out:?}");
}

#[test]
fn hold_zero_accepted_when_zero_is_on_the_lower_edge() {
    let src = grip_prog("0.0m..0.08m", "  hold: zero\n", "0.05m");
    let out = assert_accepted_in_limits(&src, 0.0, 0.08, "lo = 0");
    assert_eq!(out.motors_exact.get("grip").map(|s| number(s)), Some(0.0), "{out:?}");
}

#[test]
fn hold_zero_accepted_when_zero_is_on_the_upper_edge() {
    let src = grip_prog("-0.08m..0.0m", "  hold: zero\n", "-0.05m");
    let out = assert_accepted_in_limits(&src, -0.08, 0.0, "hi = 0");
    assert_eq!(out.motors_exact.get("grip").map(|s| number(s)), Some(0.0), "{out:?}");
}

#[test]
fn hold_zero_accepted_on_a_ratelimited_joint_whose_limits_exclude_zero() {
    // D39: hold: zero never zeroes a ratelimited joint, it keeps the last
    // guarded value. So 0 outside the limits is never commanded there.
    let src = grip_prog("0.02m..0.08m", "  ratelimits: grip: 0.1m\n  hold: zero\n", "0.05m");
    let out = assert_accepted_in_limits(&src, 0.02, 0.08, "ratelimited");
    assert_eq!(out.motors_exact.get("grip").map(|s| number(s)), Some(0.05), "keeps last value: {out:?}");
}

#[test]
fn hold_keep_unchanged_when_zero_is_outside_the_limits() {
    let src = grip_prog("0.02m..0.08m", "  hold: keep\n", "0.05m");
    let out = assert_accepted_in_limits(&src, 0.02, 0.08, "hold: keep");
    assert_eq!(out.motors_exact.get("grip").map(|s| number(s)), Some(0.05), "keeps last value: {out:?}");
}

#[test]
fn default_hold_unchanged_when_zero_is_outside_the_limits() {
    // No hold line means hold: keep (SPEC §11).
    let src = grip_prog("0.02m..0.08m", "", "0.05m");
    let out = assert_accepted_in_limits(&src, 0.02, 0.08, "default hold");
    assert_eq!(out.motors_exact.get("grip").map(|s| number(s)), Some(0.05), "keeps last value: {out:?}");
}

// ---- the property, over a sweep of limits ----

#[test]
fn every_accepted_hold_zero_program_keeps_motors_inside_limits() {
    // For each pair of limits, with and without ratelimits, under each
    // hold policy: either the program does not compile, or every motor
    // value after the reject is inside the limits. Before D72 the
    // unratelimited hold: zero cases with 0 outside reported 0m.
    let edges = [-0.08, -0.02, 0.0, 0.02, 0.08];
    let mut accepted = 0;
    let mut rejected = 0;
    for (i, lo) in edges.iter().enumerate() {
        for hi in &edges[i + 1..] {
            let inside = (lo + hi) / 2.0;
            for rl in ["", "  ratelimits: grip: 0.1m\n"] {
                for hold in ["", "  hold: keep\n", "  hold: zero\n"] {
                    let src = grip_prog(&format!("{lo:?}m..{hi:?}m"), &format!("{rl}{hold}"), &format!("{inside:?}m"));
                    let when = format!("limits {lo}..{hi}, ratelimit {}, {}", !rl.is_empty(), hold.trim());
                    let zero_outside = !(*lo <= 0.0 && 0.0 <= *hi);
                    if hold.contains("zero") && rl.is_empty() && zero_outside {
                        assert_rejected(&src, "grip", &when);
                        rejected += 1;
                    } else {
                        assert_accepted_in_limits(&src, *lo, *hi, &when);
                        accepted += 1;
                    }
                }
            }
        }
    }
    // 10 limit pairs x 2 x 3 = 60 programs; the unratelimited hold: zero
    // ones whose limits miss 0 are -0.08..-0.02, 0.02..0.08 (2 of 10).
    assert_eq!((accepted, rejected), (58, 2));
}


// ---- temporary files --------------------------------------------------
// Temporary files for these tests live in a fresh directory under
// CARGO_TARGET_TMPDIR (`<target>/tmp`), never in the system temp dir: some
// antivirus tools block executables that are run from %TEMP%. Each
// directory is unique per process and per call, so parallel test runs do
// not collide, and it is removed on drop, also when a test panics and
// unwinds. There is no fallback to the system temp dir.
struct TestTmp {
    root: std::path::PathBuf,
    path: std::path::PathBuf,
}

#[allow(dead_code)]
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
                Ok(()) => return TestTmp { path: root.clone(), root },
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("cannot create {}: {e}", root.display()),
            }
        }
    }

    /// The same directory, standing for the file `name` inside it.
    fn file(mut self, name: &str) -> TestTmp {
        self.path = self.root.join(name);
        self
    }
}

impl std::ops::Deref for TestTmp {
    type Target = std::path::Path;
    fn deref(&self) -> &std::path::Path {
        &self.path
    }
}

impl AsRef<std::path::Path> for TestTmp {
    fn as_ref(&self) -> &std::path::Path {
        &self.path
    }
}

impl AsRef<std::ffi::OsStr> for TestTmp {
    fn as_ref(&self) -> &std::ffi::OsStr {
        self.path.as_os_str()
    }
}

impl Drop for TestTmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
