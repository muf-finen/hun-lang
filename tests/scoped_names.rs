//! D82: block-scoped names, one type per name, bool conditions, and bare
//! sensor/proposal names typed Missing in the HIR gate.
//!
//! Audit 2026-12-19 (A-01, A-10, A-14, A-26; front-end findings FE-1,
//! FE-5, FE-7, FE-9, FE-10, FE-11, FE-13). The HIR gate kept one flat type
//! environment per body, so a `let` inside an `if`/`for` leaked out of its
//! block with the type of the branch lowered last, a re-`let` could change
//! a variable's type and unit, any value could be an `if` condition or an
//! `&&`/`||` operand, and a bare sensor or `proposal_<joint>` name was typed
//! `Unknown` (a wildcard) instead of `Missing`. A wrong-unit value reached
//! a motor (FE-1). The programs under `tests/scoped_names_probes/` are the
//! auditor's reproducers, copied unchanged; each one compiled before D82.
//!
//! New test file, appended to tests/ (owner approval for append-only new
//! tests). Written before the fix; the first run's failures are kept with
//! the fix worker's notes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn probe(name: &str) -> String {
    let p = root().join("tests/scoped_names_probes").join(format!("{name}.hun"));
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()))
}

fn run(src: &str) -> hun_interp::Outcome {
    hun_interp::run_source(src, 1, &HashMap::new(), &HashMap::new())
}

fn run_with(src: &str, sensors: &[(&str, f64)], ai: &[(&str, f64)]) -> hun_interp::Outcome {
    let s: HashMap<String, f64> = sensors.iter().map(|(k, v)| (k.to_string(), *v)).collect();
    let a: HashMap<String, f64> = ai.iter().map(|(k, v)| (k.to_string(), *v)).collect();
    hun_interp::run_source(src, 1, &a, &s)
}

fn hir_violations(src: &str) -> Vec<String> {
    let prog = hun_interp::parser::parse(src).expect("parses");
    hun_interp::hir::effect_violations(&hun_interp::hir::lower(&prog.robot))
}

fn ast_rejects(src: &str) -> bool {
    match hun_interp::parser::parse(src) {
        Ok(prog) => hun_interp::checker::check_program(&prog).is_err(),
        Err(_) => true,
    }
}

/// The program must be a compile error whose message contains `want`, the
/// same way through the run path, `--check` and the safety library.
fn assert_compile_error(name: &str, src: &str, want: &str) {
    let out = run(src);
    assert_eq!(out.outcome, "compile_error", "{name}: must not compile: {out:?}");
    let err = out.error.clone().unwrap_or_default();
    assert!(err.contains(want), "{name}: error must contain {want:?}, got: {err}");
    assert!(out.motors_exact.is_empty(), "{name}: no motor may be commanded: {out:?}");
    // the same verdict with inputs present, so no branch hides it
    let with = run_with(src, &[("force0", 6.0), ("pos0", 0.2), ("f", 3.0)], &[("shoulder", 0.5)]);
    assert_eq!(with.outcome, "compile_error", "{name}: must not compile with inputs either: {with:?}");
    assert!(hun_interp::safety::SafetyCore::load(src).is_err(), "{name}: SafetyCore::load must refuse it");
}

// ---- rule 1: a `let` inside a block is not visible after the block ----

#[test]
fn branch_let_is_not_visible_after_the_if() {
    for name in [
        "F1_unit_branch_let",
        "unit_conf_arith_runtime",
        "unit_conf_fn_return",
        "unit_conf_grip",
        "unit_conf_i32",
        "unit_conf_reflex",
        "branch_let_diff_units",
        "branch_let_unbound",
        "guarded_var_branch2",
        "ai_launder_branch_let",
        "ai_launder_branch_let2",
    ] {
        assert_compile_error(name, &probe(name), "unknown variable '");
    }
}

#[test]
fn branch_let_error_names_the_variable_and_the_rule() {
    let out = run(&probe("F1_unit_branch_let"));
    let err = out.error.unwrap_or_default();
    assert!(err.contains("unknown variable 'y'"), "{err}");
    assert!(err.contains("D82"), "the message must cite D82: {err}");
    assert!(err.contains("declared at line 10 inside a block that has ended"), "the message must point at the let whose block ended: {err}");
}

#[test]
fn for_body_let_is_not_visible_after_the_loop() {
    assert_compile_error("for_let_leak", &probe("for_let_leak"), "unknown variable 'z'");
    assert_compile_error("ai_launder_for_let", &probe("ai_launder_for_let"), "unknown variable 'y'");
}

#[test]
fn loop_variable_is_not_visible_after_the_loop() {
    let src = main_prog("for i in 0..<2 { print(i) }\n    print(i)");
    assert_compile_error("loopvar_after", &src, "unknown variable 'i'");
}

#[test]
fn a_bare_block_ends_its_names_too() {
    // the parser has no bare `{ }` statement; an `if true` block is the
    // smallest block an author can write.
    let src = main_prog("if true { if true { let t = 0.5rad } print(t) }");
    assert_compile_error("nested_block", &src, "unknown variable 't'");
}

#[test]
fn assignment_to_a_name_whose_block_ended_is_an_error() {
    let src = main_prog("if true { let t = 0.5rad }\n    t = 1.0rad");
    assert_compile_error("assign_after_block", &src, "assignment to undeclared 't'");
}

// ---- rule 2: one type and unit per name ----

#[test]
fn relet_with_another_type_or_unit_is_an_error() {
    assert_compile_error("relet_change_unit", &probe("relet_change_unit"), "'x' is already declared");
    // in a nested block, the outer name is still visible
    assert_compile_error("guarded_for_reassign", &probe("guarded_for_reassign"), "'g' is already declared");
    assert_compile_error("guarded_var_branch", &probe("guarded_var_branch"), "'g' is already declared");
    assert_compile_error("origin_relet_shadow", &probe("origin_relet_shadow"), "'y' is already declared");
    for body in [
        "let a = 1\n    let a = 1.0rad",
        "let a = true\n    let a = 1",
        "let a = 0.5rad\n    if true { let a = 0.5m }",
        "let a = 0.5rad\n    for i in 0..<1 { let a = 1 }",
    ] {
        assert_compile_error(body, &main_prog(body), "'a' is already declared");
    }
}

#[test]
fn relet_in_a_nested_block_is_an_error_even_with_the_same_type() {
    // Before D82 the interpreter overwrote the outer `x` (printed 2.00rad)
    // and the compiled binary shadowed it (printed 1.00rad).
    let src = main_prog("let x = 1.0rad\n    if true { let x = 2.0rad }\n    print(x)\n    set shoulder = guard(x, shoulder)");
    assert_compile_error("nested_same_type", &src, "'x' is already declared (line 17) in an enclosing block");
    let src = main_prog("let n = 1\n    for i in 0..<2 { let n = 5 }\n    print(n)");
    assert_compile_error("loop_same_type", &src, "'n' is already declared");
}

#[test]
fn a_loop_variable_cannot_reuse_a_visible_name() {
    // The interpreter removes the loop variable when the loop ends, so the
    // outer `i` would be gone after the loop (it trapped before D82).
    assert_compile_error("loopvar_shadow_outer", &probe("loopvar_shadow_outer"), "'i' is already declared");
    assert_compile_error("loopvar_same_type", &main_prog("let i = 7\n    for i in 0..<2 { print(i) }\n    print(i)"), "'i' is already declared");
}

// ---- rule 3: conditions are bool ----

#[test]
fn if_condition_must_be_bool() {
    for name in ["if_nonbool_cond", "if_int_cond", "if_str_cond"] {
        assert_compile_error(name, &probe(name), "condition of `if` must be bool");
    }
}

#[test]
fn and_or_operands_must_be_bool() {
    assert_compile_error("and_non_bool", &probe("and_non_bool"), "'&&' needs bool operands");
    assert_compile_error("or_non_bool", &main_prog("let b = 1 || 0\n    print(b)"), "'||' needs bool operands");
    assert_compile_error("or_mixed", &main_prog("let b = true || 1.0rad\n    print(b)"), "'||' needs bool operands");
}

// ---- rule 4: bare sensor and proposal names are possibly Missing ----

#[test]
fn bare_sensor_names_are_missing_outside_present() {
    for (name, want) in [
        ("F5_bare_sensor_main", "cannot print a possibly-Missing value"),
        ("bare_sensor_print_main", "cannot print a possibly-Missing value"),
        ("bare_sensor_in_main", "possibly-Missing value on left of '>'"),
        ("bare_sensor_think", "possibly-Missing value on left of '>'"),
        ("bare_sensor_fn", "possibly-Missing value on left of '>'"),
        ("bare_sensor_cmp", "possibly-Missing value on left of '>'"),
    ] {
        assert_compile_error(name, &probe(name), want);
    }
    // These three were already compile errors before D82 (through a later
    // use of the name); they keep their first message, and D82 adds the
    // Missing rule's own message to the list.
    for (name, first, also) in [
        ("bare_sensor_arith_guard", "guard value has wrong type Unknown", "possibly-Missing value on left of '+'"),
        ("bare_sensor_let", "unknown variable 'f'", "binding a possibly-Missing value"),
        ("bare_sensor_guard", "guard value has wrong type Unknown", "binding a possibly-Missing value"),
    ] {
        assert_compile_error(name, &probe(name), first);
        let v = hir_violations(&probe(name));
        assert!(v.iter().any(|m| m.contains(also)), "{name}: violations must include {also:?}: {v:?}");
    }
}

#[test]
fn bare_proposal_names_are_missing_outside_present() {
    for (name, want) in [
        ("bare_proposal_print", "cannot print a possibly-Missing value"),
        ("bare_proposal_cmp_print", "possibly-Missing value on left of '>'"),
        ("bare_proposal_cmp_same", "possibly-Missing value on left of '>'"),
        ("bare_proposal_in_main", "possibly-Missing value on left of '>'"),
        ("bare_proposal_cmp", "possibly-Missing value on left of '>'"),
    ] {
        assert_compile_error(name, &probe(name), want);
    }
}

// ---- positive controls: these must keep compiling and running ----

fn main_prog(main_body: &str) -> String {
    reflex_main_prog("", main_body)
}

fn reflex_main_prog(reflex_body: &str, main_body: &str) -> String {
    format!(
        "hun 0
robot r {{
  joints: shoulder: rad, elbow: rad, grip: m
  sensors: force0: N
  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad, grip: 0.0m..0.08m
  reflex control() -> rad {{
    deadline 0.002s
    {reflex_body}
    return 0.0rad
  }}
  think plan() -> dimensionless {{
    deadline 0.1s
    propose shoulder = ai(\"x\")
    return 0.0
  }}
  main {{
    {main_body}
  }}
}}
"
    )
}

/// (name, reflex body, main body, sensors, ai, expected lines, expected motors)
type Control = (&'static str, &'static str, &'static str, &'static [(&'static str, f64)], &'static [(&'static str, f64)], &'static [&'static str], &'static [(&'static str, &'static str)]);

const CONTROLS: &[Control] = &[
    ("let_and_use", "", "let target = 0.5rad\n    set shoulder = guard(target, shoulder)\n    print(target)", &[], &[], &["0.50rad"], &[("shoulder", "0.50rad")]),
    ("nested_blocks_read_outer", "", "let base = 0.5rad\n    if true { if 1 < 2 { let t = base + 0.1rad\n      set shoulder = guard(t, shoulder) } }\n    print(base)", &[], &[], &["0.50rad"], &[("shoulder", "0.60rad")]),
    ("assign_outer_in_branch", "", "let y = 0.1rad\n    if true { y = 0.7rad } else { y = 0.2rad }\n    set shoulder = guard(y, shoulder)", &[], &[], &[], &[("shoulder", "0.70rad")]),
    ("loop_accumulates", "", "let acc = 0.0rad\n    for i in 0..<3 { let step = 0.1rad\n      acc = acc + step }\n    set shoulder = guard(acc, shoulder)\n    print(acc)", &[], &[], &["0.30rad"], &[("shoulder", "0.30rad")]),
    ("loop_var_inside", "", "let n = 0\n    for i in 0..<4 { n = n + i }\n    print(n)", &[], &[], &["6"], &[]),
    ("sibling_blocks_reuse_a_name", "", "if true { let y = 0.05m\n      set grip = guard(y, grip) } else { let y = 0.5rad\n      set shoulder = guard(y, shoulder) }\n    if false { let y = 1 print(y) } else { let y = \"s\" print(y) }", &[], &[], &["s"], &[("grip", "0.05m")]),
    ("sequential_loops_reuse_var", "", "for i in 0..<2 { print(i) }\n    for i in 0..<1 { print(i) }", &[], &[], &["0", "1", "0"], &[]),
    ("bool_conditions", "", "let b = 1 < 2\n    if b && true { print(\"AND\") }\n    if false || b { print(\"OR\") }\n    if b == true { print(\"EQ\") }", &[], &[], &["AND", "OR", "EQ"], &[]),
    ("present_sensor_in_reflex", "if present(sense force0) { let f = sense force0\n      if f > 8.0N { set shoulder = guard(0.0rad, shoulder) } else { set shoulder = guard(0.3rad, shoulder) } }", "", &[("force0", 3.0)], &[], &[], &[("shoulder", "0.30rad")]),
    ("present_bare_sensor_in_reflex", "if present(force0) { if force0 > 8.0N { print(\"HIGH\") } else { print(\"LOW\") } }", "", &[("force0", 9.0)], &[], &["HIGH"], &[]),
    ("present_proposal_in_reflex", "if present(proposal_shoulder) { let raw = unwrap_untrusted(proposal_shoulder)\n      set shoulder = guard(raw, shoulder) }", "", &[], &[("shoulder", 0.4)], &[], &[("shoulder", "0.40rad")]),
    ("guarded_var_in_branch", "", "if true { let g = guard(0.05m, grip)\n      set grip = g }", &[], &[], &[], &[("grip", "0.05m")]),
];

#[test]
fn positive_controls_compile_and_run() {
    for (name, reflex, main, sensors, ai, lines, motors) in CONTROLS {
        let src = reflex_main_prog(reflex, main);
        let v = hir_violations(&src);
        assert!(v.is_empty(), "{name}: must compile, got {v:?}");
        let out = run_with(&src, sensors, ai);
        assert_eq!(out.outcome, "ok", "{name}: {out:?}");
        let want: Vec<String> = lines.iter().map(|s| s.to_string()).collect();
        assert_eq!(out.lines, want, "{name}: printed lines");
        for (j, m) in *motors {
            assert_eq!(out.motors.get(*j).map(String::as_str), Some(*m), "{name}: motor {j}: {out:?}");
        }
    }
}

#[test]
fn present_narrowing_still_works_in_fn_and_main_readbacks() {
    // a joint read back under present(<joint>) in main, and a same-scope
    // re-let with the same type (both legal before and after D82)
    let src = main_prog("set elbow = guard(0.2rad, elbow)\n    if present(elbow) { let e = elbow\n      let e = e + 0.1rad\n      set elbow = guard(e, elbow) }");
    let v = hir_violations(&src);
    assert!(v.is_empty(), "{v:?}");
    let out = run(&src);
    assert_eq!(out.outcome, "ok", "{out:?}");
    assert_eq!(out.motors.get("elbow").map(String::as_str), Some("0.30rad"));
}

// ---- the retired AST checker vs the HIR gate ----

fn hun_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if p.is_dir() {
            if name == "target" || name.starts_with('.') { continue; }
            hun_files(&p, out);
        } else if name.ends_with(".hun") {
            out.push(p);
        }
    }
}

/// The AST checker is no longer the gate (B23), but it was written to the
/// same SPEC. Every audit probe it rejects must be rejected by the HIR
/// gate as well; before D82 the HIR gate accepted several of them.
#[test]
fn hir_rejects_every_probe_the_ast_checker_rejects() {
    let mut files = Vec::new();
    hun_files(&root().join("tests/scoped_names_probes"), &mut files);
    assert!(files.len() >= 30, "probe corpus missing: {}", files.len());
    let mut bad = Vec::new();
    for f in &files {
        let src = std::fs::read_to_string(f).unwrap();
        if ast_rejects(&src) && hir_violations(&src).is_empty() {
            bad.push(f.display().to_string());
        }
    }
    assert!(bad.is_empty(), "the HIR gate accepts probes the AST checker rejects: {bad:#?}");
}

/// Side by side on the whole repo corpus. Programs where the two front ends
/// disagree are listed here so a new disagreement cannot appear silently.
/// HIR stricter than the AST checker is expected (the HIR gate gained rules
/// after B23: D53, D72, D82, ...). The reverse (the AST checker rejects, the
/// HIR gate accepts) must stay empty.
#[test]
fn ast_checker_and_hir_gate_on_the_repo_corpus() {
    let mut files = Vec::new();
    hun_files(&root(), &mut files);
    files.sort();
    assert!(files.len() > 150, "corpus too small: {}", files.len());
    let mut ast_only = Vec::new();
    for f in &files {
        let src = std::fs::read_to_string(f).unwrap();
        let Ok(prog) = hun_interp::parser::parse(&src) else { continue };
        let ast = hun_interp::checker::check_program(&prog).is_err();
        let hir = !hun_interp::hir::effect_violations(&hun_interp::hir::lower(&prog.robot)).is_empty();
        if ast && !hir {
            ast_only.push(f.strip_prefix(root()).unwrap().display().to_string());
        }
    }
    assert!(ast_only.is_empty(), "programs the AST checker rejects but the HIR gate accepts: {ast_only:#?}");
}

// ---- the --compile path ----

fn sh(exe: &str, args: &[&str]) -> (i32, String) {
    let out = Command::new(exe).args(args).output().expect("run binary");
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    (out.status.code().unwrap_or(-1), text)
}

/// Every positive control transpiles, the generated Rust compiles, and the
/// binary prints exactly what the interpreter prints. A rejected probe is
/// refused by `--compile` too.
#[test]
fn compiled_binary_matches_the_interpreter_on_scoped_programs() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "rustc".to_string());
    let exe = env!("CARGO_BIN_EXE_hun-interp");
    let dir = TestTmp::new("hun-d82");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, reflex, main, sensors, ai, _, _) in CONTROLS {
        let f = dir.join(format!("{name}.hun"));
        std::fs::write(&f, reflex_main_prog(reflex, main)).unwrap();
        let rs = f.with_extension("rs");
        let bin = f.with_extension("bin");
        let (crc, ctext) = sh(exe, &[f.to_str().unwrap(), "--compile", rs.to_str().unwrap()]);
        assert_eq!(crc, 0, "{name}: --compile: {ctext}");
        let r = Command::new(&rustc).args(["-O", rs.to_str().unwrap(), "-o", bin.to_str().unwrap()]).output().expect("rustc");
        assert!(r.status.success(), "{name}: rustc failed: {}", String::from_utf8_lossy(&r.stderr));
        let mut args: Vec<String> = vec![f.to_str().unwrap().into(), "--rounds".into(), "1".into(), "--json".into()];
        for (k, v) in *sensors { args.push("--sensor".into()); args.push(format!("{k}={v}")); }
        for (k, v) in *ai { args.push("--ai".into()); args.push(format!("{k}={v}")); }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let (irc, iout) = sh(exe, &args);
        let (grc, gout) = sh(bin.to_str().unwrap(), &args);
        assert_eq!(irc, 0, "{name}: interpreter: {iout}");
        assert_eq!(grc, irc, "{name}: exit codes differ: interp {iout} compiled {gout}");
        let strip = |s: &str| s.split("\"overruns\":").next().unwrap_or("").to_string();
        assert_eq!(strip(&gout), strip(&iout), "{name}: compiled output differs");
    }
    let f = dir.join("F1.hun");
    std::fs::write(&f, probe("F1_unit_branch_let")).unwrap();
    let (crc, ctext) = sh(exe, &[f.to_str().unwrap(), "--compile", f.with_extension("rs").to_str().unwrap()]);
    assert_eq!(crc, 2, "--compile must refuse F1: {ctext}");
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
