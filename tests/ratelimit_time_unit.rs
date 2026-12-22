//! D98: a `ratelimits` row may not carry a time unit (audit A-15).
//!
//! A `ratelimits` cap is the most a joint may move in one control round,
//! in the joint's own unit (SPEC section 6). The checker also accepted the
//! joint's unit with `/s` after it, so `ratelimits: a: 2.0rad/s` compiled
//! and meant 2.0 rad per round, not per second. Someone who wrote it could
//! believe the joint was capped per second when it was not. Since D98 the
//! row is a compile error on every entry point, and the error says the cap
//! is per round and how to bound how often rounds run (`min_period:`).
//!
//! New test file, appended to tests/. Written before the fix; the first
//! run's failures are kept in _internal/.

use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;

use hun_interp::ffi::{hun_free_string, hun_run_json, hun_session_close, hun_session_open};
use hun_interp::safety::SafetyCore;

/// The audit's case: joint `a` (radians) with the given `ratelimits` row.
/// `main` sets `a` to 0, then the reflex commands 2.0rad.
fn prog(rate: &str) -> String {
    format!(
        "hun 0\nrobot r {{\n  joints: a: rad\n  limits: a: -3.0rad..3.0rad\n  ratelimits: a: {rate}\n  hold: keep\n  reflex c() -> rad {{ deadline 0.002s\n    set a = guard(2.0rad, a)\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    return 0.0 }}\n  main {{ set a = guard(0.0rad, a) }}\n}}\n"
    )
}

/// A joint whose own unit is a speed (`rad/s`). Its cap is written in that
/// unit and is still a per-round cap on the commanded speed.
fn speed_prog(rate: &str) -> String {
    format!(
        "hun 0\nrobot r {{\n  joints: w: rad/s\n  limits: w: -2.0rad/s..2.0rad/s\n  ratelimits: w: {rate}\n  hold: keep\n  reflex c() -> rad/s {{ deadline 0.002s\n    return 0.0rad/s }}\n  think p() -> dimensionless {{ deadline 0.1s\n    return 0.0 }}\n  main {{ set w = guard(0.05rad/s, w) }}\n}}\n"
    )
}

/// Rows that carry a time unit the joint does not have.
const PER_SECOND: [(&str, &str); 2] = [("2.0rad/s", "rad"), ("1.0rad/s", "rad")];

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

fn c(s: &str) -> CString {
    CString::new(s).unwrap()
}

fn take(p: *mut c_char) -> String {
    assert!(!p.is_null(), "C ABI returned NULL");
    let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
    hun_free_string(p);
    s
}

fn ast_checker_error(src: &str) -> Option<String> {
    let prog = hun_interp::parser::parse(src).expect("parses");
    hun_interp::checker::check_program(&prog).err().map(|e| e.0)
}

/// The error must say what is wrong and how to write it instead.
fn assert_explains(err: &str, when: &str) {
    assert!(err.contains("ratelimit for 'a'"), "{when}: error must name the joint: {err}");
    assert!(err.contains("per round"), "{when}: error must say the cap is per round: {err}");
    assert!(err.contains("a: 2rad") || err.contains("a: 1rad"), "{when}: error must show the per-round spelling: {err}");
    assert!(err.contains("min_period:"), "{when}: error must point to min_period: {err}");
    assert!(err.contains("D98"), "{when}: error must cite D98: {err}");
}

// ---- refused rows ----

#[test]
fn the_audit_case_no_longer_compiles() {
    // Before D98: outcome ok, `a` at 2.00rad after one round, because the
    // cap was read as 2.0 rad per round.
    let out = run(&prog("2.0rad/s"));
    assert_eq!(out.outcome, "compile_error", "{out:?}");
    assert_explains(&out.error.clone().unwrap_or_default(), "run_source");
    assert!(out.motors_exact.is_empty(), "no motor may be commanded: {out:?}");
}

#[test]
fn a_per_second_row_is_refused_by_every_rust_entry_point() {
    for (rate, _) in PER_SECOND {
        let src = prog(rate);
        let ast = ast_checker_error(&src).unwrap_or_else(|| panic!("{rate}: AST checker must refuse it"));
        assert_explains(&ast, &format!("{rate} AST checker"));
        assert!(SafetyCore::load(&src).is_err(), "{rate}: SafetyCore::load must refuse it");
        let (sess, err) = hun_interp::Session::open(&src, &HashMap::new(), &HashMap::new());
        assert!(sess.is_none(), "{rate}: Session::open must refuse it");
        assert!(err.unwrap_or_default().contains("D98"), "{rate}: Session::open error must cite D98");
    }
}

#[test]
fn a_per_second_row_is_refused_by_the_c_abi() {
    for (rate, _) in PER_SECOND {
        let src = c(&prog(rate));
        let j = take(hun_run_json(src.as_ptr(), 1, std::ptr::null(), std::ptr::null()));
        assert!(j.contains("\"outcome\":\"compile_error\""), "{rate}: hun_run_json: {j}");
        assert!(j.contains("D98"), "{rate}: hun_run_json error must cite D98: {j}");
        assert!(j.contains("\"motors_exact\":{}"), "{rate}: no motor may be commanded: {j}");
        let h = hun_session_open(src.as_ptr(), std::ptr::null(), std::ptr::null());
        if !h.is_null() {
            hun_session_close(h);
            panic!("{rate}: hun_session_open must refuse it");
        }
    }
}

#[test]
fn a_per_second_row_is_refused_by_cli_check_run_and_compile() {
    let dir = TestTmp::new("hun-d98");
    for (i, (rate, _)) in PER_SECOND.iter().enumerate() {
        let file = dir.join(format!("p{i}.hun"));
        std::fs::write(&file, prog(rate)).unwrap();
        let path = file.to_str().unwrap();

        let (code, text) = run_cli(&[path, "--check"]);
        assert_eq!(code, 2, "{rate}: --check must fail with exit 2: {text}");
        assert!(text.contains("COMPILE_ERROR") && text.contains("D98"), "{rate}: --check output: {text}");

        let (code, text) = run_cli(&[path, "--json"]);
        assert_eq!(code, 2, "{rate}: running must fail with exit 2: {text}");
        assert!(text.contains("\"compile_error\""), "{rate}: --json outcome: {text}");

        let rs = dir.join(format!("p{i}.rs"));
        let (code, text) = run_cli(&[path, "--compile", rs.to_str().unwrap()]);
        assert_eq!(code, 2, "{rate}: --compile must fail with exit 2: {text}");
        assert!(!rs.exists(), "{rate}: --compile must not write a transpiled program");
    }
}

#[test]
fn transpile_refuses_a_per_second_row_on_its_own() {
    // A HIR that skipped the gate must not become a binary whose cap reads
    // a per-second number as a per-round one.
    for (rate, _) in PER_SECOND {
        let ast = hun_interp::parser::parse(&prog(rate)).expect("parses");
        let hir = hun_interp::hir::lower(&ast.robot);
        let err = hun_interp::codegen::transpile(&hir).expect_err(&format!("{rate}: transpile must refuse it"));
        assert!(err.contains("D98"), "{rate}: transpile error must cite D98: {err}");
    }
}

#[test]
fn a_speed_joint_may_not_take_an_acceleration_cap_either() {
    // `rad/s2` on a `rad/s` joint is a per-second cap on a speed. It was
    // already refused as a unit mismatch; D98 gives it the same advice.
    let out = run(&speed_prog("0.5rad/s2"));
    assert_eq!(out.outcome, "compile_error", "{out:?}");
    let err = out.error.unwrap_or_default();
    assert!(err.contains("ratelimit for 'w'") && err.contains("per round") && err.contains("D98"), "{err}");
}

#[test]
fn another_wrong_unit_keeps_a_plain_mismatch_message() {
    let out = run(&prog("2.0kg"));
    assert_eq!(out.outcome, "compile_error", "{out:?}");
    let err = out.error.unwrap_or_default();
    assert!(err.contains("ratelimit for 'a'") && err.contains("does not match joint unit"), "{err}");
    assert!(!err.contains("rad/s"), "the old hint that rad/s is allowed must be gone: {err}");
}

#[test]
fn the_advice_never_suggests_a_cap_that_is_itself_refused() {
    for rate in ["0.0rad/s", "1e309rad/s"] {
        let out = run(&prog(rate));
        assert_eq!(out.outcome, "compile_error", "{rate}: {out:?}");
        let err = out.error.unwrap_or_default();
        assert!(err.contains("D98") && err.contains("`a: <cap>rad`"), "{rate}: {err}");
    }
}

// ---- rows that keep compiling ----

#[test]
fn a_per_round_cap_in_the_joint_unit_still_works() {
    // 2.0rad per round from 0.0rad: 2.0rad is exactly at the cap and passes.
    let out = run(&prog("2.0rad"));
    assert_eq!(out.outcome, "ok", "{out:?}");
    assert_eq!(out.motors_exact.get("a").map(String::as_str), Some("2rad"), "{out:?}");
    // 1.0rad per round refuses the same jump.
    let out = run(&prog("1.0rad"));
    assert_eq!(out.outcome, "reject", "{out:?}");
    assert!(ast_checker_error(&prog("1.0rad")).is_none());
    assert!(SafetyCore::load(&prog("1.0rad")).is_ok());
}

#[test]
fn a_speed_joint_still_takes_a_cap_in_its_own_unit() {
    let src = speed_prog("0.1rad/s");
    let out = run(&src);
    assert_eq!(out.outcome, "ok", "{out:?}");
    assert!(ast_checker_error(&src).is_none(), "AST checker must accept it");
    let err = SafetyCore::load(&src).expect_err("a session refuses a cap too small to stop the joint").message;
    assert!(err.contains("D103"), "{err}");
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
