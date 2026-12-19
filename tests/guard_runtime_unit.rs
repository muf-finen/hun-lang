//! Audit A-25 / A-01 (2026-12-19): `guard` checks the value's unit at run
//! time, as SAFETY_CONTRACT S1 says.
//!
//! The compile gate is the main unit check, but it had holes: a `let` inside
//! an `if` leaked out of the branch with the type of the other branch, so a
//! value in metres (or a bare i32) passed the gate and `guard` sent it to a
//! joint measured in radians. `guard` dropped the unit, so nothing stopped
//! it. Now a unit that does not match the joint's traps the program (the
//! gate missed something, so the program is stopped, not just this step).

use std::collections::HashMap;
use std::process::Command;

use hun_interp::run_source;

const HEAD: &str = "hun 0
robot r {
  joints: shoulder: rad, grip: m
  sensors: force0: N
  limits: shoulder: -3.0rad..3.0rad, grip: 0.0m..0.08m
";

fn prog(body_main: &str, extra: &str) -> String {
    format!(
        "{HEAD}{extra}
  reflex control() -> rad {{ deadline 0.002s
    return 0.0rad }}
  think plan() -> dimensionless {{ deadline 0.1s
    return 0.0 }}
  main {{
    {body_main}
  }}
}}
"
    )
}

/// (name, program) pairs that passed the compile gate on v0.10.0 and
/// commanded `shoulder` (rad) with a value in another unit.
fn wrong_unit_programs() -> Vec<(&'static str, String)> {
    vec![
        ("metres_from_branch_let", prog("if true { let y = 2.0m } else { let y = 0.5rad }\n    set shoulder = guard(y, shoulder)", "")),
        ("i32_from_branch_let", prog("if true { let y = 2 } else { let y = 0.5rad }\n    set shoulder = guard(y, shoulder)", "")),
        (
            "metres_through_fn_return",
            prog(
                "set shoulder = guard(f(true), shoulder)",
                "  fn f(c: bool) -> rad { if c { let y = 0.07m } else { let y = 0.5rad }\n    return y }\n",
            ),
        ),
    ]
}

#[test]
fn a_value_in_the_wrong_unit_never_reaches_a_motor() {
    for (name, src) in wrong_unit_programs() {
        let o = run_source(&src, 0, &HashMap::new(), &HashMap::new());
        // Since D82 the compile gate refuses these programs (the name is
        // out of scope after its branch). The run-time unit check stays as
        // defence in depth for any shape the gate still misses.
        match o.outcome.as_str() {
            "compile_error" => assert!(o.error.as_deref().unwrap_or("").contains("y"), "{name}: compile error must name the variable: {:?}", o.error),
            "trap" => assert!(o.trap.as_deref().unwrap_or("").contains("unit"), "{name}: trap reason must name the unit: {:?}", o.trap),
            other => panic!("{name}: a wrong-unit value must be a compile error or a trap, got {other}: {o:?}"),
        }
        assert!(o.motors.get("shoulder").is_none(), "{name}: shoulder must not be commanded: {o:?}");
    }
}

#[test]
fn the_right_unit_still_runs() {
    let o = run_source(&prog("let y = 0.5rad\n    if true { y = 2.0rad }\n    set shoulder = guard(y, shoulder)\n    set grip = guard(0.05m, grip)", ""), 0, &HashMap::new(), &HashMap::new());
    assert_eq!(o.outcome, "ok", "{o:?}");
    assert_eq!(o.motors.get("shoulder").map(String::as_str), Some("2.00rad"), "{o:?}");
    assert_eq!(o.motors.get("grip").map(String::as_str), Some("0.05m"), "{o:?}");
}

fn sh(exe: &str, args: &[&str]) -> (i32, String) {
    let out = Command::new(exe).args(args).output().expect("run binary");
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The `--compile` path must never produce a binary that commands the
/// motor. For these programs rustc itself refuses the generated code (Rust
/// scoping sees that the name leaks out of its branch); if a future shape
/// builds, the binary must trap like the interpreter (codegen mirrors the
/// run-time unit check).
#[test]
fn compiled_binary_checks_the_unit_like_the_interpreter() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "rustc".to_string());
    let exe = env!("CARGO_BIN_EXE_hun-interp");
    let dir = TestTmp::new("hun-a25");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, src) in wrong_unit_programs() {
        let f = dir.join(format!("{name}.hun"));
        std::fs::write(&f, src).unwrap();
        let rs = f.with_extension("rs");
        let bin = f.with_extension("bin");
        let (crc, ctext) = sh(exe, &[f.to_str().unwrap(), "--compile", rs.to_str().unwrap()]);
        let args = [f.to_str().unwrap(), "--rounds", "0", "--json"];
        let (irc, iout) = sh(exe, &args);
        // Since D82 both engines refuse these programs at compile time.
        if crc == 2 {
            assert_eq!(irc, 2, "{name}: --compile refused it, so the interpreter must too: {iout}");
            continue;
        }
        assert_eq!(crc, 0, "{name}: --compile: {ctext}");
        let r = Command::new(&rustc).args(["-O", rs.to_str().unwrap(), "-o", bin.to_str().unwrap()]).output().expect("rustc");
        assert_eq!(irc, 4, "{name}: interpreter must trap: {iout}");
        if !r.status.success() {
            let err = String::from_utf8_lossy(&r.stderr);
            assert!(err.contains("E0425"), "{name}: rustc refused for another reason: {err}");
            continue;
        }
        let (grc, gout) = sh(bin.to_str().unwrap(), &args);
        assert_eq!(grc, irc, "{name}: exit codes differ: interp {iout} compiled {gout}");
        assert!(gout.contains("\"motors\":{}"), "{name}: compiled binary commanded a motor: {gout}");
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
