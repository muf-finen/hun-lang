// Audit A-11 (FE-6, IF-03): hostile but small programs must end in a
// controlled result, never a crash of the host process.
//
// * Prefix operators (`-`, `!`) used to recurse in the parser with no
//   depth count, so 100,000 of them overflowed the stack: rc 134 in the
//   CLI and SIGSEGV of a host calling the C ABI. They now count against
//   the same nesting limit as parentheses and give a compile error.
// * Parentheses and operator chains each had a limit, but together they
//   still allowed a tree about 65,000 levels deep, which overflowed the
//   stack in the checker or interpreter. One expression tree is now at
//   most 4,096 levels deep.
// * HIR lowering re-derived the type of every subtree from every node,
//   so check time grew with the square of expression depth (a 10,000-deep
//   `+` chain took seconds). Lowering now types each node once.

use std::collections::HashMap;
use std::ffi::{CStr, CString};

fn program(expr: &str) -> String {
    format!(
        "hun 0\nrobot r {{\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex control() -> rad {{\n    deadline 0.002s\n    return 0.0rad\n  }}\n  think plan() -> dimensionless {{\n    deadline 0.1s\n    return 0.0\n  }}\n  main {{\n    let k = {expr}\n    print(k)\n  }}\n}}\n"
    )
}

/// `levels` nested parentheses, each holding a chain of `ops` `+1`
/// operands. Inside both parser limits when levels <= 128 and ops < 512.
fn nested_chains(levels: usize, ops: usize) -> String {
    let mut e = String::from("1");
    for _ in 0..levels {
        e = format!("({e}{})", "+1".repeat(ops));
    }
    e
}

fn write_temp(name: &str, src: &str) -> TestTmp {
    let dir = TestTmp::new("hun-parser-depth");
    std::fs::create_dir_all(&dir).expect("temp dir");
    let p = dir.file(name);
    std::fs::write(&p, src).expect("write program");
    p
}

fn cli_check(name: &str, src: &str) -> (i32, String) {
    let path = write_temp(name, src);
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_hun-interp"))
        .arg(&path)
        .arg("--check")
        .output()
        .expect("run hun-interp");
    let _ = std::fs::remove_file(&path);
    // A signal (stack overflow abort, SIGSEGV) has no exit code.
    let code = out.status.code().unwrap_or(-1);
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    (code, text)
}

fn run_json(src: &str) -> String {
    let c = CString::new(src).expect("no NUL in source");
    let p = hun_interp::ffi::hun_run_json(c.as_ptr(), 1, std::ptr::null(), std::ptr::null());
    assert!(!p.is_null(), "hun_run_json returned NULL");
    let s = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
    hun_interp::ffi::hun_free_string(p);
    s
}

fn tail(s: &str) -> &str {
    let n = s.len();
    let mut i = n.saturating_sub(300);
    while !s.is_char_boundary(i) {
        i += 1;
    }
    &s[i..]
}

#[test]
fn cli_check_deep_unary_minus_is_compile_error() {
    let src = program(&format!("{}1.0rad", "-".repeat(100_000)));
    let (code, text) = cli_check("neg100k.hun", &src);
    assert_eq!(code, 2, "100,000 prefix '-' must be compile_error (rc 2), got {code}: {}", tail(&text));
    assert!(text.contains("nesting too deep"), "{}", tail(&text));
}

#[test]
fn cli_check_deep_bang_is_compile_error() {
    let src = program(&format!("{}true", "!".repeat(400_000)));
    let (code, text) = cli_check("bang400k.hun", &src);
    assert_eq!(code, 2, "400,000 prefix '!' must be compile_error (rc 2), got {code}: {}", tail(&text));
    assert!(text.contains("nesting too deep"), "{}", tail(&text));
}

#[test]
fn c_abi_run_json_deep_unary_minus_is_compile_error() {
    let json = run_json(&program(&format!("{}1.0rad", "-".repeat(100_000))));
    assert!(json.contains("\"outcome\":\"compile_error\""), "{}", tail(&json));
    assert!(json.contains("nesting too deep"), "{}", tail(&json));
}

#[test]
fn c_abi_run_json_deep_bang_is_compile_error() {
    let json = run_json(&program(&format!("{}true", "!".repeat(400_000))));
    assert!(json.contains("\"outcome\":\"compile_error\""), "{}", tail(&json));
    assert!(json.contains("nesting too deep"), "{}", tail(&json));
}

#[test]
fn session_open_deep_prefix_operators_is_compile_error() {
    for expr in [format!("{}1.0rad", "-".repeat(100_000)), format!("{}true", "!".repeat(400_000))] {
        let (sess, err) = hun_interp::Session::open(&program(&expr), &HashMap::new(), &HashMap::new());
        assert!(sess.is_none(), "open must fail");
        let err = err.expect("open must give a reason");
        assert!(err.contains("nesting too deep"), "{err}");
    }
    // The C ABI open answers NULL for the same program.
    let c = CString::new(program(&format!("{}1.0rad", "-".repeat(100_000)))).unwrap();
    let h = hun_interp::ffi::hun_session_open(c.as_ptr(), std::ptr::null(), std::ptr::null());
    assert!(h.is_null(), "hun_session_open must return NULL on a compile error");
}

// The limit counts prefix operators and parentheses together, with the
// same message as the parenthesis limit. Under it, programs keep working.
#[test]
fn prefix_operators_under_the_limit_still_run() {
    let src = program(&format!("{}1.0rad", "-".repeat(100)));
    let out = hun_interp::run_source(&src, 0, &HashMap::new(), &HashMap::new());
    assert_eq!(out.outcome, "ok", "{out:?}");
    assert_eq!(out.lines, vec!["1.00rad".to_string()]);
    let src = program(&format!("{}1.0rad", "-".repeat(101)));
    let out = hun_interp::run_source(&src, 0, &HashMap::new(), &HashMap::new());
    assert_eq!(out.outcome, "ok", "{out:?}");
    assert_eq!(out.lines, vec!["-1.00rad".to_string()]);
    let src = program(&format!("{}1.0rad", "-".repeat(1000)));
    let out = hun_interp::run_source(&src, 0, &HashMap::new(), &HashMap::new());
    assert_eq!(out.outcome, "compile_error", "{out:?}");
    assert!(out.error.as_deref().unwrap_or("").contains("expression nesting too deep (limit 128)"), "{out:?}");
}

// FE-6: 120 levels of parentheses, each with 500 `+1` operands, is within
// the nesting and chain limits but builds a tree about 60,000 levels
// deep. It overflowed the stack (after 93 s of quadratic lowering). The
// whole expression tree is now bounded, so it is a quick compile error.
#[test]
fn nested_operator_chains_end_in_a_normal_result() {
    let src = program(&nested_chains(120, 500));
    let t = std::time::Instant::now();
    let (code, text) = cli_check("chains120x500.hun", &src);
    let secs = t.elapsed().as_secs_f64();
    assert_eq!(code, 2, "rc {code} after {secs:.1}s: {}", tail(&text));
    assert!(text.contains("expression tree too deep (limit 4096 levels)"), "{}", tail(&text));
    // Very loose bound (it took over 90 s before); only a sanity check.
    assert!(secs < 60.0, "took {secs:.1}s");
    let json = run_json(&src);
    assert!(json.contains("\"outcome\":\"compile_error\""), "{}", tail(&json));
}

// The tree-depth limit sits far above real programs and below the depth
// where any pass overflows its 64 MiB stack (about 7,000 levels in a
// debug build). Just under it, a program still checks and runs; just over
// it, the program is a compile error.
#[test]
fn expression_tree_depth_limit_boundary() {
    // 8 levels x 510 operands: 8 * 511 + 1 = 4,089 levels.
    let src = program(&nested_chains(8, 510));
    let out = hun_interp::run_source(&src, 0, &HashMap::new(), &HashMap::new());
    assert_eq!(out.outcome, "ok", "{:?}", out.error);
    assert_eq!(out.lines, vec![(8 * 510 + 1).to_string()]);
    let (code, text) = cli_check("chains8x510.hun", &src);
    assert_eq!(code, 0, "{}", tail(&text));
    // 9 levels x 500: about 4,509 levels.
    let src = program(&nested_chains(9, 500));
    let out = hun_interp::run_source(&src, 0, &HashMap::new(), &HashMap::new());
    assert_eq!(out.outcome, "compile_error", "{out:?}");
    assert!(out.error.as_deref().unwrap_or("").contains("expression tree too deep (limit 4096 levels)"), "{out:?}");
}

// Lowering is linear in expression depth (counted exactly in the unit
// tests in src/hir_lower_tests.rs). Before, a tree at the depth limit took
// about 1 s to check in a release build and 3 s in debug. This bound is
// loose on purpose so it cannot flake; it only catches a gross regression.
#[test]
fn deep_operator_chain_checks_quickly() {
    let src = program(&nested_chains(8, 510));
    let t = std::time::Instant::now();
    let (sess, err) = hun_interp::Session::open(&src, &HashMap::new(), &HashMap::new());
    let secs = t.elapsed().as_secs_f64();
    assert!(sess.is_some(), "a program inside the limits must open: {err:?}");
    assert!(secs < 10.0, "checking a 4,089-deep chain took {secs:.1}s");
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
