//! D81 (audit A-08, FE-4, FE-13): a robot has exactly one reflex, and a
//! reflex takes no parameters.
//!
//! Before D81 only the first `reflex` ran (checker.rs `.first()`, mirrored
//! by codegen). A second reflex compiled and never executed, so a safety
//! stop written in it was silently dead code. A reflex with parameters also
//! compiled and trapped at run time, because nothing binds them. Both are
//! now compile errors at every entry point: CLI run, `--check`,
//! `--compile`, `run_source`, `Session::open`, `SafetyCore::load` and the
//! C ABI.

use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::process::Command;

use hun_interp::ffi::{hun_free_string, hun_run_json, hun_session_close, hun_session_open};
use hun_interp::safety::SafetyCore;
use hun_interp::{run_source, Session};

/// Audit probe F4: the second reflex holds the only safety stop.
const TWO_REFLEXES: &str = "hun 0
robot r {
  joints: a: rad
  sensors: f: N
  limits: a: -1.0rad..1.0rad
  reflex control() -> rad { deadline 0.002s
    return 0.0rad }
  reflex safety_stop() -> rad { deadline 0.002s
    print(\"SAFETY-REFLEX-RAN\")
    if present(sense f) { if sense f > 5.0N { set a = guard(0.0rad, a) } }
    return 0.0rad }
  think t() -> dimensionless { deadline 0.1s
    return 0.0 }
  main { set a = guard(0.9rad, a) }
}
";

const SAME_NAME: &str = "hun 0
robot r {
  joints: a: rad
  limits: a: -1.0rad..1.0rad
  reflex c() -> rad { deadline 0.002s return 0.0rad }
  reflex c() -> rad { deadline 0.002s set a = guard(0.5rad, a) return 0.0rad }
  think t() -> dimensionless { deadline 0.1s return 0.0 }
  main { set a = guard(0.1rad, a) }
}
";

const THREE_REFLEXES: &str = "hun 0
robot r {
  joints: a: rad
  limits: a: -1.0rad..1.0rad
  reflex c1() -> rad { deadline 0.002s return 0.0rad }
  reflex c2() -> rad { deadline 0.002s return 0.0rad }
  reflex c3() -> rad { deadline 0.002s return 0.0rad }
  think t() -> dimensionless { deadline 0.1s return 0.0 }
  main { set a = guard(0.1rad, a) }
}
";

/// FE-13: `x` is never bound, so this used to compile and then trap.
const REFLEX_PARAMS: &str = "hun 0
robot r {
  joints: a: rad
  limits: a: -1.0rad..1.0rad
  reflex c(x: rad) -> rad { deadline 0.002s
    set a = guard(x, a)
    return 0.0rad }
  think t() -> dimensionless { deadline 0.1s return 0.0 }
  main { set a = guard(0.1rad, a) }
}
";

const REFLEX_UNTYPED_PARAM: &str = "hun 0
robot r {
  joints: a: rad
  limits: a: -1.0rad..1.0rad
  reflex c(x) -> rad { deadline 0.002s return 0.0rad }
  think t() -> dimensionless { deadline 0.1s return 0.0 }
  main { set a = guard(0.1rad, a) }
}
";

const NO_REFLEX: &str = "hun 0
robot r {
  joints: a: rad
  limits: a: -1.0rad..1.0rad
  think t() -> dimensionless { deadline 0.1s return 0.0 }
  main { set a = guard(0.1rad, a) }
}
";

const ONE_REFLEX: &str = "hun 0
robot r {
  joints: a: rad
  sensors: f: N
  limits: a: -1.0rad..1.0rad
  reflex safety_stop() -> rad { deadline 0.002s
    print(\"SAFETY-REFLEX-RAN\")
    if present(sense f) { if sense f > 5.0N { set a = guard(0.0rad, a) } }
    return 0.0rad }
  think t() -> dimensionless { deadline 0.1s return 0.0 }
  main { set a = guard(0.9rad, a) }
}
";

const MULTI_MSG: &str = "only one reflex is supported";
const PARAM_MSG: &str = "must not have parameters";

/// (case name, source, text the compile error must contain)
const REFUSED: &[(&str, &str, &str)] = &[
    ("two_reflexes", TWO_REFLEXES, MULTI_MSG),
    ("same_name", SAME_NAME, MULTI_MSG),
    ("three_reflexes", THREE_REFLEXES, MULTI_MSG),
    ("reflex_params", REFLEX_PARAMS, PARAM_MSG),
    ("reflex_untyped_param", REFLEX_UNTYPED_PARAM, PARAM_MSG),
    ("no_reflex", NO_REFLEX, "at least one reflex"),
];

fn sensors(kv: &[(&str, f64)]) -> HashMap<String, f64> {
    kv.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}

#[test]
fn run_source_refuses_more_than_one_reflex_and_reflex_params() {
    for (name, src, why) in REFUSED {
        let o = run_source(src, 2, &HashMap::new(), &sensors(&[("f", 9.0)]));
        assert_eq!(o.outcome, "compile_error", "{name}: {o:?}");
        let err = o.error.as_deref().unwrap_or("");
        assert!(err.contains(why), "{name}: error {err:?} must contain {why:?}");
        assert!(o.lines.is_empty(), "{name}: nothing may run: {o:?}");
    }
}

#[test]
fn error_names_the_count_and_the_reflex() {
    let o = run_source(THREE_REFLEXES, 1, &HashMap::new(), &HashMap::new());
    let err = o.error.unwrap_or_default();
    assert!(err.contains("3 reflexes"), "{err}");
    assert!(err.contains("D81"), "{err}");
    let o = run_source(REFLEX_PARAMS, 1, &HashMap::new(), &HashMap::new());
    let err = o.error.unwrap_or_default();
    assert!(err.contains("reflex 'c'"), "{err}");
    assert!(err.contains("D81"), "{err}");
}

#[test]
fn session_open_refuses() {
    for (name, src, why) in REFUSED {
        let (s, e) = Session::open(src, &HashMap::new(), &HashMap::new());
        assert!(s.is_none(), "{name}: Session::open must refuse");
        let e = e.unwrap_or_default();
        assert!(e.contains(why), "{name}: {e:?}");
    }
}

#[test]
fn safety_core_load_refuses() {
    for (name, src, why) in REFUSED {
        match SafetyCore::load(src) {
            Ok(_) => panic!("{name}: SafetyCore::load must refuse"),
            Err(e) => assert!(e.message.contains(why), "{name}: {}", e.message),
        }
    }
}

fn c(s: &str) -> CString {
    CString::new(s).unwrap()
}

fn take(p: *mut c_char) -> String {
    assert!(!p.is_null());
    let s = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
    hun_free_string(p);
    s
}

#[test]
fn c_abi_refuses() {
    for (name, src, why) in REFUSED {
        let j = take(hun_run_json(c(src).as_ptr(), 2, std::ptr::null(), c("f=9").as_ptr()));
        assert!(j.contains("\"outcome\":\"compile_error\""), "{name}: {j}");
        assert!(j.contains(why), "{name}: {j}");
        let h = hun_session_open(c(src).as_ptr(), std::ptr::null(), std::ptr::null());
        if !h.is_null() {
            hun_session_close(h);
            panic!("{name}: hun_session_open must return NULL");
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
fn cli_run_check_and_compile_refuse() {
    let dir = TestTmp::new("hun-d81");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, src, why) in REFUSED {
        let f = dir.join(format!("{name}.hun"));
        std::fs::write(&f, src).unwrap();
        let fs = f.to_str().unwrap();

        let (rc, out, err) = sh(&[fs, "--rounds", "2", "--sensor", "f=9", "--json"]);
        assert_eq!(rc, 2, "{name} run: {out} {err}");
        assert!(out.contains("\"outcome\":\"compile_error\""), "{name} run: {out}");
        assert!(out.contains(why), "{name} run: {out}");
        assert!(!out.contains("SAFETY-REFLEX-RAN"), "{name} run: {out}");

        let (rc, out, err) = sh(&[fs, "--check"]);
        assert_eq!(rc, 2, "{name} --check: {out} {err}");
        assert!(out.contains("COMPILE_ERROR"), "{name} --check: {out}");
        assert!(err.contains(why), "{name} --check: {err}");

        let rs = dir.join(format!("{name}.rs"));
        let _ = std::fs::remove_file(&rs);
        let (rc, out, err) = sh(&[fs, "--compile", rs.to_str().unwrap()]);
        assert_eq!(rc, 2, "{name} --compile: {out} {err}");
        assert!(err.contains(why), "{name} --compile: {err}");
        assert!(!rs.exists(), "{name}: --compile must not write source");
    }
}

/// Defense in depth: codegen refuses on its own even if handed a HIR that
/// skipped the gate, so the compiled binary can never run "first only".
#[test]
fn codegen_refuses_without_the_gate() {
    for (name, src, why) in REFUSED.iter().filter(|(n, _, _)| *n != "no_reflex") {
        let prog = hun_interp::parser::parse(src).expect("parses");
        let hir = hun_interp::hir::lower(&prog.robot);
        match hun_interp::codegen::transpile(&hir) {
            Ok(_) => panic!("{name}: transpile must refuse"),
            Err(e) => assert!(e.contains(why), "{name}: {e}"),
        }
    }
}

/// The single-reflex form keeps working, in both engines.
#[test]
fn one_reflex_still_runs() {
    let o = run_source(ONE_REFLEX, 2, &HashMap::new(), &sensors(&[("f", 9.0)]));
    assert_eq!(o.outcome, "ok", "{o:?}");
    assert_eq!(o.lines, vec!["SAFETY-REFLEX-RAN".to_string(), "SAFETY-REFLEX-RAN".to_string()], "{o:?}");
    assert_eq!(o.motors.get("a").map(String::as_str), Some("0.00rad"), "{o:?}");
    assert!(SafetyCore::load(ONE_REFLEX).is_ok());
    let (s, e) = Session::open(ONE_REFLEX, &HashMap::new(), &HashMap::new());
    assert!(s.is_some(), "{e:?}");
}

fn field<'a>(json: &'a str, key: &str) -> &'a str {
    let k = format!("\"{key}\":");
    let start = json.find(&k).map(|i| i + k.len()).unwrap_or_else(|| panic!("no {key} in {json}"));
    let rest = &json[start..];
    let end = if rest.starts_with('{') {
        rest.find('}').unwrap() + 1
    } else if rest.starts_with('[') {
        rest.find(']').unwrap() + 1
    } else {
        rest.find(',').unwrap_or(rest.len())
    };
    &rest[..end]
}

#[test]
fn compiled_binary_runs_the_one_reflex_like_the_interpreter() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "rustc".to_string());
    let dir = TestTmp::new("hun-d81-bin");
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("one.hun");
    std::fs::write(&f, ONE_REFLEX).unwrap();
    let rs = f.with_extension("rs");
    let bin = f.with_extension("bin");
    let (crc, cout, cerr) = sh(&[f.to_str().unwrap(), "--compile", rs.to_str().unwrap()]);
    assert_eq!(crc, 0, "--compile: {cout} {cerr}");
    let r = Command::new(&rustc).args(["-O", rs.to_str().unwrap(), "-o", bin.to_str().unwrap()]).output().expect("rustc");
    assert!(r.status.success(), "rustc failed: {}", String::from_utf8_lossy(&r.stderr));
    for sensor in ["f=9", "f=1"] {
        let args = [f.to_str().unwrap(), "--rounds", "2", "--sensor", sensor, "--json"];
        let (irc, iout, _) = sh(&args);
        let out = Command::new(&bin).args(args).output().expect("run compiled");
        let gout = String::from_utf8_lossy(&out.stdout).into_owned();
        assert_eq!(irc, 0, "{sensor}: {iout}");
        assert_eq!(out.status.code(), Some(irc), "{sensor}: interp {iout} compiled {gout}");
        for key in ["outcome", "lines", "motors", "hold", "rejects", "trap"] {
            assert_eq!(field(&gout, key), field(&iout, key), "{sensor} {key}: interp {iout} compiled {gout}");
        }
    }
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
