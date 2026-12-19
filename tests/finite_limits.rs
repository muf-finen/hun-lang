//! D84: both bounds of every `limits` row must be finite.
//!
//! Audit 2026-12-20 (findings F01 and F-04): the limits check only asked
//! for `lo < hi`, so `limits: shoulder: -infrad..infrad` compiled, and so
//! did `1e309rad`, which the lexer reads as infinity. `guard` then accepted
//! every finite value: the probe commanded 1000rad with outcome `ok`. A
//! joint whose limits are infinite has no limits, and SPEC section 2 makes
//! missing limits a compile error. These tests pin the rejected rows on
//! every entry point and the rows that must keep compiling.
//!
//! New test file, appended to tests/. Written before the fix; the first
//! run's failures are kept in _internal/.

use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;

use hun_interp::ffi::{hun_free_string, hun_run_json, hun_session_close, hun_session_open};
use hun_interp::safety::SafetyCore;

/// One joint `shoulder` (radians) with the given limits. `main` commands
/// 1000rad, which any finite limit refuses.
fn prog(limits: &str) -> String {
    format!(
        "hun 0\nrobot r {{\n  joints: shoulder: rad\n  limits: shoulder: {limits}\n  hold: keep\n  reflex c() -> rad {{ deadline 0.002s\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    return 0.0 }}\n  main {{\n    set shoulder = guard(1000.0rad, shoulder)\n  }}\n}}\n"
    )
}

/// Two joints, so the error must name only the joint whose row is bad.
fn two_joint_prog(shoulder: &str, elbow: &str) -> String {
    format!(
        "hun 0\nrobot r {{\n  joints: shoulder: rad, elbow: rad\n  limits: shoulder: {shoulder}, elbow: {elbow}\n  reflex c() -> rad {{ deadline 0.002s\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    return 0.0 }}\n  main {{ set elbow = guard(0.1rad, elbow) }}\n}}\n"
    )
}

const NOT_FINITE: [&str; 6] = [
    "-infrad..infrad",
    "0.0rad..infrad",
    "-infrad..0.0rad",
    "-1e309rad..1e309rad",
    "-3.0rad..1e309rad",
    "-1e309rad..3.0rad",
];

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

/// The AST checker is kept for differential tests (B23); it must give the
/// same verdict as the HIR gate.
fn ast_checker_accepts(src: &str) -> bool {
    let prog = hun_interp::parser::parse(src).expect("parses");
    hun_interp::checker::check_program(&prog).is_ok()
}

fn assert_refused(src: &str, joint: &str, when: &str) {
    let out = run(src);
    assert_eq!(out.outcome, "compile_error", "{when}: must not compile: {out:?}");
    let err = out.error.clone().unwrap_or_default();
    assert!(err.contains(&format!("limits for '{joint}'")), "{when}: error must name joint {joint}: {err}");
    assert!(err.contains("finite"), "{when}: error must say the bounds must be finite: {err}");
    assert!(err.contains("D84"), "{when}: error must cite D84: {err}");
    assert!(out.motors_exact.is_empty(), "{when}: no motor may be commanded: {out:?}");
    assert!(!ast_checker_accepts(src), "{when}: AST checker must agree with the HIR gate");
    assert!(SafetyCore::load(src).is_err(), "{when}: SafetyCore::load must refuse it");
    let (sess, err) = hun_interp::Session::open(src, &HashMap::new(), &HashMap::new());
    assert!(sess.is_none(), "{when}: Session::open must refuse it");
    assert!(err.unwrap_or_default().contains("D84"), "{when}: Session::open error must cite D84");
}

// ---- refused rows ----

#[test]
fn infinite_or_overflowing_limits_are_compile_errors() {
    for limits in NOT_FINITE {
        assert_refused(&prog(limits), "shoulder", limits);
    }
}

#[test]
fn the_error_names_only_the_joint_whose_row_is_not_finite() {
    let src = two_joint_prog("-3.0rad..3.0rad", "-infrad..infrad");
    assert_refused(&src, "elbow", "elbow infinite");
    let err = run(&src).error.unwrap_or_default();
    assert!(!err.contains("limits for 'shoulder'"), "shoulder's row is finite and must not be named: {err}");
}

#[test]
fn infinite_limits_are_refused_by_the_c_abi() {
    for limits in NOT_FINITE {
        let src = c(&prog(limits));
        let j = take(hun_run_json(src.as_ptr(), 1, std::ptr::null(), std::ptr::null()));
        assert!(j.contains("\"outcome\":\"compile_error\""), "{limits}: hun_run_json: {j}");
        assert!(j.contains("D84"), "{limits}: hun_run_json error must cite D84: {j}");
        assert!(j.contains("\"motors_exact\":{}"), "{limits}: no motor may be commanded: {j}");
        let h = hun_session_open(src.as_ptr(), std::ptr::null(), std::ptr::null());
        if !h.is_null() {
            hun_session_close(h);
            panic!("{limits}: hun_session_open must refuse it");
        }
    }
}

#[test]
fn infinite_limits_are_refused_by_cli_check_run_and_compile() {
    let dir = TestTmp::new("hun-d84");
    for (i, limits) in NOT_FINITE.iter().enumerate() {
        let file = dir.join(format!("p{i}.hun"));
        std::fs::write(&file, prog(limits)).unwrap();
        let path = file.to_str().unwrap();

        let (code, text) = run_cli(&[path, "--check"]);
        assert_eq!(code, 2, "{limits}: --check must fail with exit 2: {text}");
        assert!(text.contains("COMPILE_ERROR") && text.contains("D84"), "{limits}: --check output: {text}");

        let (code, text) = run_cli(&[path, "--json"]);
        assert_eq!(code, 2, "{limits}: running must fail with exit 2: {text}");
        assert!(text.contains("\"compile_error\""), "{limits}: --json outcome: {text}");

        let rs = dir.join(format!("p{i}.rs"));
        let (code, text) = run_cli(&[path, "--compile", rs.to_str().unwrap()]);
        assert_eq!(code, 2, "{limits}: --compile must fail with exit 2: {text}");
        assert!(!rs.exists(), "{limits}: --compile must not write a transpiled program");
    }
}

#[test]
fn transpile_refuses_infinite_limits_on_its_own() {
    // A HIR that skipped the gate must still not become a binary whose
    // guard accepts everything (the same rule as D81 for reflexes).
    for limits in NOT_FINITE {
        let ast = hun_interp::parser::parse(&prog(limits)).expect("parses");
        let hir = hun_interp::hir::lower(&ast.robot);
        let r = hun_interp::codegen::transpile(&hir);
        let err = r.expect_err(&format!("{limits}: transpile must refuse it"));
        assert!(err.contains("D84"), "{limits}: transpile error must cite D84: {err}");
    }
}

// ---- rows that keep compiling ----

#[test]
fn finite_limits_still_run_and_still_reject_out_of_range() {
    for limits in ["-3.0rad..3.0rad", "-1e308rad..999.0rad", "0.0rad..0.5rad"] {
        let src = prog(limits);
        let out = run(&src);
        assert_eq!(out.outcome, "reject", "{limits}: 1000rad must be rejected: {out:?}");
        assert!(ast_checker_accepts(&src), "{limits}: AST checker must accept it");
        assert!(SafetyCore::load(&src).is_ok(), "{limits}: SafetyCore::load must accept it");
    }
}

#[test]
fn a_huge_but_finite_limit_still_compiles() {
    // 1e308 is finite, so the row is valid; the guard compares against it.
    let out = run(&prog("-1e308rad..1e308rad"));
    assert_eq!(out.outcome, "ok", "{out:?}");
    assert_eq!(out.motors_exact.get("shoulder").map(String::as_str), Some("1000rad"), "{out:?}");
}

#[test]
fn nan_limits_keep_their_existing_message() {
    // NaN was already refused by `lo must be < hi`; D84 does not change
    // that message.
    for limits in ["NaNrad..3.0rad", "-3.0rad..NaNrad"] {
        let out = run(&prog(limits));
        assert_eq!(out.outcome, "compile_error", "{limits}: {out:?}");
        let err = out.error.unwrap_or_default();
        assert!(err.contains("lo must be < hi"), "{limits}: {err}");
    }
}

// ---- temporary files --------------------------------------------------
// Temporary files for these tests live in a fresh directory under
// CARGO_TARGET_TMPDIR (`<target>/tmp`), never in the system temp dir: some
// antivirus tools block executables that are run from %TEMP%. Each
// directory is unique per process and per call and is removed on drop.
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
