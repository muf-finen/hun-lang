//! D80 (audit A-02 / FE-2, 2026-12-19): one name, one function.
//!
//! Two `fn` with the same name used to compile. The HIR effect summary
//! looked up the LAST one, while call typing, the interpreter and the
//! compiled binary used the FIRST one. A `think` could then call a fn
//! whose first body sets a motor while the effect check read the second,
//! harmless body (invariant 4). The `--compile` output defined the Rust
//! function twice and failed in rustc.
//!
//! A user `fn` named like a builtin (`to_int`, `guard`, `present`, ...)
//! had the same split: the HIR applied the user fn's effects and
//! parameter types to the call, while the interpreter and the compiled
//! binary ran the builtin and the user fn never ran.
//!
//! Both are compile errors now, in every entry point. A fn named like a
//! joint, sensor, reflex or think is unchanged: a call always meant the fn
//! there, in every layer.

use std::collections::HashMap;
use std::process::Command;

use hun_interp::safety::SafetyCore;
use hun_interp::{run_source, Session};

/// The audit probe `F2_dup_fn_think_set.hun`, verbatim: the first `f`
/// sets the motor, the second does not, and `think` calls `f`.
const F2: &str = "hun 0
robot r {
  joints: shoulder: rad
  limits: shoulder: -3.0rad..3.0rad
  fn f() -> i32 { set shoulder = guard(1.0rad, shoulder); print(\"SET-FROM-F\"); return 0 }
  fn f() -> i32 { return 0 }
  reflex c() -> rad { deadline 0.002s
    return 0.0rad }
  think t() -> dimensionless { deadline 0.1s
    print(\"THINK\")
    let k = f()
    return 0.0 }
  main { print(\"MAIN\") }
}
";

fn exe() -> &'static str { env!("CARGO_BIN_EXE_hun-interp") }

fn write_tmp(tag: &str, src: &str) -> TestTmp {
    let dir = TestTmp::new(&format!("hun-d80-{tag}"));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.file(&format!("{tag}.hun"));
    std::fs::write(&f, src).unwrap();
    f
}

fn sh(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(exe()).args(args).output().expect("run binary");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn run(src: &str) -> hun_interp::Outcome {
    run_source(src, 1, &HashMap::new(), &HashMap::new())
}

fn assert_names_both_lines(msg: &str, name: &str, first: usize, second: usize) {
    assert!(msg.contains(&format!("duplicate fn '{name}'")), "message must name the fn: {msg}");
    assert!(msg.contains(&format!("line {second}")), "message must name the second line {second}: {msg}");
    assert!(msg.contains(&format!("line {first}")), "message must name the first line {first}: {msg}");
}

#[test]
fn f2_probe_is_a_compile_error_in_run_source() {
    let o = run(F2);
    assert_eq!(o.outcome, "compile_error", "{o:?}");
    assert!(o.lines.is_empty(), "nothing may run: {o:?}");
    assert!(o.motors.is_empty(), "no motor may move: {o:?}");
    assert_names_both_lines(o.error.as_deref().unwrap_or(""), "f", 5, 6);
}

#[test]
fn f2_probe_is_a_compile_error_in_cli_check_and_run() {
    let f = write_tmp("check", F2);
    let path = f.to_str().unwrap();
    let (rc, out, err) = sh(&[path, "--check"]);
    assert_eq!(rc, 2, "--check must refuse: {out} {err}");
    assert!(out.contains("COMPILE_ERROR"), "{out}");
    assert_names_both_lines(&err, "f", 5, 6);

    let (rc, out, _) = sh(&[path, "--rounds", "1", "--json"]);
    assert_eq!(rc, 2, "{out}");
    assert!(out.contains("\"outcome\":\"compile_error\""), "{out}");
    assert!(out.contains("duplicate fn 'f'"), "{out}");
    assert!(!out.contains("SET-FROM-F"), "{out}");
}

#[test]
fn f2_probe_is_a_compile_error_in_compile_mode() {
    let f = write_tmp("compile", F2);
    let rs = f.with_extension("rs");
    let _ = std::fs::remove_file(&rs);
    let (rc, out, err) = sh(&[f.to_str().unwrap(), "--compile", rs.to_str().unwrap()]);
    assert_eq!(rc, 2, "--compile must refuse: {out} {err}");
    assert!(out.contains("COMPILE_ERROR"), "{out}");
    assert_names_both_lines(&err, "f", 5, 6);
    assert!(!rs.exists(), "no Rust source may be written for a refused program");
}

#[test]
fn f2_probe_is_refused_by_session_open_and_the_typed_api() {
    let (s, e) = Session::open(F2, &HashMap::new(), &HashMap::new());
    assert!(s.is_none(), "Session::open must refuse");
    assert_names_both_lines(&e.unwrap_or_default(), "f", 5, 6);

    let err = SafetyCore::load(F2).err().expect("SafetyCore::load must refuse");
    assert_names_both_lines(&format!("{err:?}"), "f", 5, 6);
}

#[test]
fn reversed_order_and_three_copies_name_the_first_declaration() {
    // Reversed: the harmless body first. Before, HIR read the setting
    // body and refused for a different reason; now the reason is the name.
    let rev = F2.replace(
        "  fn f() -> i32 { set shoulder = guard(1.0rad, shoulder); print(\"SET-FROM-F\"); return 0 }\n  fn f() -> i32 { return 0 }\n",
        "  fn f() -> i32 { return 0 }\n  fn f() -> i32 { set shoulder = guard(1.0rad, shoulder); print(\"SET-FROM-F\"); return 0 }\n",
    );
    assert_ne!(rev, F2);
    let o = run(&rev);
    assert_eq!(o.outcome, "compile_error", "{o:?}");
    assert_names_both_lines(o.error.as_deref().unwrap_or(""), "f", 5, 6);

    // Three copies: the error is reported at the second one and names
    // the first.
    let three = F2.replace("  fn f() -> i32 { return 0 }\n", "  fn f() -> i32 { return 0 }\n  fn f() -> i32 { return 1 }\n");
    let o = run(&three);
    assert_eq!(o.outcome, "compile_error", "{o:?}");
    assert_names_both_lines(o.error.as_deref().unwrap_or(""), "f", 5, 6);
}

#[test]
fn same_body_or_different_signature_is_still_a_duplicate() {
    // Identical copies are refused too: one name, one fn, no overloading.
    let same = F2.replace(
        "  fn f() -> i32 { set shoulder = guard(1.0rad, shoulder); print(\"SET-FROM-F\"); return 0 }\n",
        "  fn f() -> i32 { return 0 }\n",
    );
    let o = run(&same);
    assert_eq!(o.outcome, "compile_error", "{o:?}");
    assert_names_both_lines(o.error.as_deref().unwrap_or(""), "f", 5, 6);

    let overload = F2.replace("  fn f() -> i32 { return 0 }\n", "  fn f(x: i32) -> i32 { return x }\n");
    let o = run(&overload);
    assert_eq!(o.outcome, "compile_error", "{o:?}");
    assert_names_both_lines(o.error.as_deref().unwrap_or(""), "f", 5, 6);
}

/// A program with one user fn `decl` placed before the reflex and one
/// statement `use_` in main.
fn with_fn(decl: &str, use_: &str) -> String {
    format!(
        "hun 0
robot r {{
  joints: shoulder: rad
  sensors: f: dimensionless
  limits: shoulder: -3.0rad..3.0rad
  {decl}
  reflex c() -> rad {{ deadline 0.002s
    return 0.0rad }}
  think t() -> dimensionless {{ deadline 0.1s return 0.0 }}
  main {{ {use_} }}
}}
"
    )
}

/// Every builtin call name the HIR knows. A user fn with one of these
/// names never ran (the builtin did), while the HIR checked the call
/// against the user fn's effects and parameter types.
const BUILTIN_NAMES: &[&str] = &[
    "sense", "present", "ai", "guard", "guarded_ok", "overruns", "unwrap_untrusted", "to_int",
    "isfinite", "to_rad", "to_deg", "to_m", "to_mm", "print", "__true", "__false",
];

#[test]
fn a_fn_named_like_a_builtin_is_a_compile_error() {
    for name in BUILTIN_NAMES {
        let src = with_fn(&format!("fn {name}() -> i32 {{ print(\"USER\"); return 7 }}"), "print(1)");
        let o = run(&src);
        assert_eq!(o.outcome, "compile_error", "fn {name}: {o:?}");
        let msg = o.error.as_deref().unwrap_or("");
        assert!(msg.contains(&format!("fn '{name}'")) && msg.contains("builtin"), "fn {name}: {msg}");
        assert!(msg.contains("line 6"), "fn {name}: message must give the line: {msg}");
    }
}

#[test]
fn the_audit_probe_for_builtin_names_is_refused() {
    // Before D80 this printed 2 (the builtin ran), not USER-TO_INT / 7.
    let src = with_fn(
        "fn to_int(x: dimensionless) -> i32 { print(\"USER-TO_INT\"); return 7 }",
        "let k = to_int(2.0)\n print(k)",
    );
    let o = run(&src);
    assert_eq!(o.outcome, "compile_error", "{o:?}");
    assert!(o.error.as_deref().unwrap_or("").contains("fn 'to_int'"), "{o:?}");
}

#[test]
fn distinct_names_and_names_shared_with_joints_sensors_reflex_think_still_work() {
    // Control: two different fns.
    let src = F2.replace("  fn f() -> i32 { return 0 }\n", "  fn g() -> i32 { return 0 }\n")
        .replace("    let k = f()\n", "    let k = g()\n");
    let o = run(&src);
    assert_eq!(o.outcome, "ok", "{o:?}");
    assert_eq!(o.lines, vec!["MAIN".to_string(), "THINK".to_string()], "{o:?}");

    // A call `x()` always meant the fn, in every layer, so these keep
    // compiling and keep their meaning.
    for (decl, use_, want) in [
        ("fn shoulder() -> rad { print(\"FN\"); return 2.0rad }", "set shoulder = guard(shoulder(), shoulder)", "FN"),
        ("fn f() -> dimensionless { print(\"FN\"); return 1.0 }", "print(f())", "FN"),
        ("fn c() -> dimensionless { print(\"FN\"); return 1.0 }", "print(c())", "FN"),
        ("fn t() -> dimensionless { print(\"FN\"); return 1.0 }", "print(t())", "FN"),
    ] {
        let o = run(&with_fn(decl, use_));
        assert_eq!(o.outcome, "ok", "{decl}: {o:?}");
        assert_eq!(o.lines.first().map(String::as_str), Some(want), "{decl}: {o:?}");
    }
}

#[test]
fn hir_gate_and_ast_checker_refuse_duplicates_built_behind_the_parser() {
    // The parser refuses first in every entry point; this checks that a
    // program assembled another way still cannot reach the interpreter.
    let src = F2.replace("  fn f() -> i32 { return 0 }\n", "");
    let mut prog = hun_interp::parser::parse(&src).expect("one f parses");
    let hir = hun_interp::hir::lower(&prog.robot);
    assert!(hun_interp::hir::effect_violations(&hir).iter().all(|m| !m.contains("D80")));

    let mut dup = prog.robot.fns[0].clone();
    dup.line = 6;
    prog.robot.fns.push(dup);
    let hir = hun_interp::hir::lower(&prog.robot);
    let v = hun_interp::hir::effect_violations(&hir);
    assert!(v.iter().any(|m| m.contains("duplicate fn 'f'")), "{v:?}");
    let e = hun_interp::checker::check_program(&prog).err().expect("AST checker must refuse");
    assert_names_both_lines(&e.0, "f", 5, 6);

    let mut builtin = prog.robot.fns[0].clone();
    builtin.name = "to_int".into();
    prog.robot.fns = vec![builtin];
    let hir = hun_interp::hir::lower(&prog.robot);
    let v = hun_interp::hir::effect_violations(&hir);
    assert!(v.iter().any(|m| m.contains("fn 'to_int'") && m.contains("builtin")), "{v:?}");
    assert!(hun_interp::checker::check_program(&prog).is_err());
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
