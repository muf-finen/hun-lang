//! D91 (audit H-09): `present(<sensor>)` is allowed only where `sense` is.
//!
//! SPEC section 4 allows sensor reads only in a reflex. `sense <sensor>`
//! outside a reflex was already a compile error, but `present(<sensor>)`
//! with a bare sensor name compiled in `think`, `main` and a user `fn`, and
//! inside that branch the sensor's value could be read (printed, compared,
//! bound). Since D91 `present(<sensor>)` follows the same context rule as
//! `sense`, in both checkers (HIR gate and AST checker). Joint names and
//! `proposal_<joint>` names inside `present(...)` are unchanged.

use std::collections::HashMap;
use std::process::Command;

use hun_interp::run_source;

/// `@THINK@`, `@MAIN@`, `@FN@` and `@REFLEX@` are replaced per case.
const TMPL: &str = "hun 0
robot r {
  joints: a: rad
  sensors: s: rad
  limits: a: -1.0rad..1.0rad
  hold: keep
  fn peek() -> dimensionless {
@FN@
    return 0.0
  }
  reflex c() -> rad {
    deadline 0.002s
@REFLEX@
    return 0.0rad
  }
  think p() -> dimensionless {
    deadline 0.1s
@THINK@
    return 0.0
  }
  main {
@MAIN@
  }
}
";

const NOOP: &str = "    print(0)";

fn prog(think: &str, main: &str, fun: &str, reflex: &str) -> String {
    TMPL.replace("@THINK@", think)
        .replace("@MAIN@", main)
        .replace("@FN@", fun)
        .replace("@REFLEX@", reflex)
}

/// Line 8 is the `@FN@` line, 13 `@REFLEX@`, 18 `@THINK@`, 22 `@MAIN@`.
fn refused() -> Vec<(&'static str, String, usize, &'static str)> {
    vec![
        ("think_branch", prog("    if present(s) { print(s) }", NOOP, NOOP, NOOP), 18, "think"),
        ("think_compare", prog("    if present(s) { if s > 0.5rad { print(1) } }", NOOP, NOOP, NOOP), 18, "think"),
        ("think_bind", prog("    let b = present(s)", NOOP, NOOP, NOOP), 18, "think"),
        ("main_branch", prog(NOOP, "    if present(s) { print(s) }", NOOP, NOOP), 22, "main"),
        ("main_not", prog(NOOP, "    if !present(s) { print(1) }", NOOP, NOOP), 22, "main"),
        ("fn_branch", prog(NOOP, "    let z = peek()", "    if present(s) { print(s) }", NOOP), 8, "fn"),
        // Same as `sense`: a fn is refused even if only the reflex calls it.
        (
            "fn_called_from_reflex",
            prog(NOOP, NOOP, "    if present(s) { print(s) }", "    let z = peek()"),
            8,
            "fn",
        ),
    ]
}

fn sensors(kv: &[(&str, f64)]) -> HashMap<String, f64> {
    kv.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}

fn ai(kv: &[(&str, f64)]) -> HashMap<String, f64> {
    sensors(kv)
}

#[test]
fn run_source_refuses_present_sensor_outside_reflex() {
    for (name, src, line, eff) in refused() {
        let o = run_source(&src, 2, &HashMap::new(), &sensors(&[("s", 0.7)]));
        assert_eq!(o.outcome, "compile_error", "{name}: {o:?}");
        assert_eq!(o.exit_code(), 2, "{name}: {o:?}");
        assert!(o.lines.is_empty(), "{name}: no line may be printed: {o:?}");
        assert!(o.motors.is_empty(), "{name}: {o:?}");
        let err = o.error.clone().unwrap_or_default();
        assert!(err.contains(&format!("line {line}:")), "{name}: must name line {line}: {err}");
        assert!(err.contains("D91"), "{name}: must name D91: {err}");
        assert!(err.contains("present(s)"), "{name}: {err}");
        assert!(err.contains("allowed only in reflex"), "{name}: {err}");
        assert!(err.contains(&format!("effect={eff}")), "{name}: {err}");
    }
}

/// The AST checker agrees with the HIR gate.
#[test]
fn ast_checker_refuses_present_sensor_outside_reflex() {
    for (name, src, line, _) in refused() {
        let prog = hun_interp::parser::parse(&src).expect("parses");
        match hun_interp::checker::check_program(&prog) {
            Ok(()) => panic!("{name}: the AST checker must refuse"),
            Err(e) => {
                assert!(e.0.contains(&format!("line {line}:")), "{name}: {}", e.0);
                assert!(e.0.contains("D91"), "{name}: {}", e.0);
            }
        }
    }
}

fn sh(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_hun-interp")).args(args).output().expect("run binary");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn cli_check_and_run_refuse_present_sensor_outside_reflex() {
    let dir = TestTmp::new("hun-d91");
    for (name, src, line, _) in refused() {
        let f = dir.join(format!("{name}.hun"));
        std::fs::write(&f, &src).unwrap();
        let fs = f.to_str().unwrap();

        let (rc, out, err) = sh(&[fs, "--check"]);
        assert_eq!(rc, 2, "{name} --check: {out} {err}");
        assert!(out.contains("COMPILE_ERROR"), "{name} --check: {out}");
        assert!(err.contains(&format!("line {line}:")) && err.contains("D91"), "{name} --check: {err}");

        let (rc, out, err) = sh(&[fs, "--rounds", "2", "--sensor", "s=0.7", "--json"]);
        assert_eq!(rc, 2, "{name} run: {out} {err}");
        assert!(out.contains("\"outcome\":\"compile_error\""), "{name} run: {out}");
        assert!(out.contains("D91"), "{name} run: {out}");
    }
}

/// `present(<sensor>)` and `present(sense <sensor>)` in the reflex still
/// work, and the sensor's value is read inside the branch.
#[test]
fn present_sensor_in_reflex_still_works() {
    for reflex in [
        "    if present(s) { if s > 0.5rad { set a = guard(0.0rad, a) } }",
        "    if present(sense s) { if sense s > 0.5rad { set a = guard(0.0rad, a) } }",
    ] {
        let src = prog(NOOP, "    set a = guard(0.9rad, a)", NOOP, reflex);
        let o = run_source(&src, 1, &HashMap::new(), &sensors(&[("s", 0.7)]));
        assert_eq!(o.outcome, "ok", "{reflex}: {o:?}");
        assert_eq!(o.motors.get("a").map(String::as_str), Some("0.00rad"), "{reflex}: {o:?}");
        let o = run_source(&src, 1, &HashMap::new(), &sensors(&[("s", 0.1)]));
        assert_eq!(o.outcome, "ok", "{reflex}: {o:?}");
        assert_eq!(o.motors.get("a").map(String::as_str), Some("0.90rad"), "{reflex}: {o:?}");
    }
}

/// Joint names and `proposal_<joint>` names inside `present(...)` keep
/// working where they worked before D91.
#[test]
fn present_joint_and_proposal_unchanged() {
    let joint = "    if present(a) { print(a) }";
    let proposal = "    if present(proposal_a) { print(1) }";
    for (name, src) in [
        ("joint_in_think", prog(joint, "    set a = guard(0.5rad, a)", NOOP, NOOP)),
        ("joint_in_main", prog(NOOP, &format!("    set a = guard(0.5rad, a)\n{joint}"), NOOP, NOOP)),
        ("joint_in_reflex", prog(NOOP, "    set a = guard(0.5rad, a)", NOOP, joint)),
        ("proposal_in_think", prog(proposal, NOOP, NOOP, NOOP)),
        ("proposal_in_main", prog(NOOP, proposal, NOOP, NOOP)),
    ] {
        let o = run_source(&src, 1, &ai(&[("a", 0.3)]), &HashMap::new());
        assert_eq!(o.outcome, "ok", "{name}: {o:?}");
    }
    let unwrap = "    if present(proposal_a) { set a = guard(unwrap_untrusted(proposal_a), a) }";
    let src = prog("    propose a = ai(\"x\")", NOOP, NOOP, unwrap);
    let o = run_source(&src, 1, &ai(&[("a", 0.3)]), &HashMap::new());
    assert_eq!(o.outcome, "ok", "{o:?}");
    assert_eq!(o.motors.get("a").map(String::as_str), Some("0.30rad"), "{o:?}");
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
