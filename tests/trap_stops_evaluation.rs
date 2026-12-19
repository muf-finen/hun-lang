//! Audit A-05 (2026-12-19): a trap must stop evaluation.
//!
//! `to_int` failure, i32 overflow and integer division by zero used to call
//! `trap()` and then hand a placeholder `0` back to the expression around
//! them. The enclosing `guard`/`set` then ran on that 0 after HOLD had been
//! applied, so the motor ended on a value the program never computed (2.5
//! here), `hold: zero` was overridden, and the HOLD evidence line disagreed
//! with the reported motors. After a trap no motor may change, and the
//! reported motors must match the HOLD line.

use std::collections::HashMap;
use std::process::Command;

use hun_interp::run_source;

/// `expr` is an i32 expression that traps for the sensor value the test
/// passes; the reflex would command `a` to 2.5 if it evaluated to 0.
fn program(hold: &str, expr: &str) -> String {
    format!(
        "hun 0
robot r {{
  joints: a: rad
  sensors: k: dimensionless
  limits: a: -3.0rad..3.0rad
  hold: {hold}
  reflex ctl() -> rad {{
    deadline 0.002s
    if present(sense k) {{
      set a = guard(2.5rad - 1.0rad * {expr}, a)
    }}
    return 0.0rad
  }}
  think plan() -> dimensionless {{ deadline 0.1s return 0.0 }}
  main {{ set a = guard(0.5rad, a) }}
}}
"
    )
}

/// (name, trapping expression, sensor value, expected trap text)
const CASES: &[(&str, &str, f64, &str)] = &[
    ("to_int", "to_int(sense k)", 1e12, "to_int failed"),
    ("add_overflow", "(to_int(sense k) + 2147483647)", 1.0, "i32 overflow"),
    ("sub_overflow", "(0 - 2147483647 - to_int(sense k))", 2.0, "i32 overflow"),
    ("mul_overflow", "(to_int(sense k) * 2147483647)", 2.0, "i32 overflow"),
    ("int_div_zero", "(10 / to_int(sense k))", 0.0, "division by zero"),
];

fn run(src: &str, k: f64) -> hun_interp::Outcome {
    let sensors: HashMap<String, f64> = [("k".to_string(), k)].into_iter().collect();
    run_source(src, 1, &HashMap::new(), &sensors)
}

#[test]
fn a_trap_inside_guard_never_commands_the_motor_with_hold_zero() {
    for (name, expr, k, why) in CASES {
        let o = run(&program("zero", expr), *k);
        assert_eq!(o.outcome, "trap", "{name}: {o:?}");
        assert!(o.trap.as_deref().unwrap_or("").contains(why), "{name}: trap reason {:?}", o.trap);
        assert_eq!(o.hold, vec!["HOLD(zero) a=0.00rad".to_string()], "{name}");
        assert_eq!(o.motors.get("a").map(String::as_str), Some("0.00rad"), "{name}: motor must match the HOLD line: {o:?}");
        assert_eq!(o.rejects, 0, "{name}: nothing after the trap may be guarded: {o:?}");
    }
}

#[test]
fn a_trap_inside_guard_never_commands_the_motor_with_hold_keep() {
    for (name, expr, k, why) in CASES {
        let o = run(&program("keep", expr), *k);
        assert_eq!(o.outcome, "trap", "{name}: {o:?}");
        assert!(o.trap.as_deref().unwrap_or("").contains(why), "{name}: trap reason {:?}", o.trap);
        assert_eq!(o.hold, vec!["HOLD(keep) a=0.50rad".to_string()], "{name}");
        assert_eq!(o.motors.get("a").map(String::as_str), Some("0.50rad"), "{name}: motor must keep main's value: {o:?}");
        assert_eq!(o.rejects, 0, "{name}: {o:?}");
    }
}

#[test]
fn the_same_programs_run_normally_when_nothing_traps() {
    // Sanity: with a value that does not trap the reflex commands the motor,
    // so the tests above really exercise the trap path.
    let o = run(&program("zero", "to_int(sense k)"), 1.0);
    assert_eq!(o.outcome, "ok", "{o:?}");
    assert_eq!(o.motors.get("a").map(String::as_str), Some("1.50rad"), "{o:?}");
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

fn sh(exe: &str, args: &[&str]) -> (i32, String) {
    let out = Command::new(exe).args(args).output().expect("run binary");
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The `--compile` binary is a hand-written mirror of the interpreter
/// (codegen.rs); it must stop the same way.
#[test]
fn compiled_binary_stops_at_a_trap_like_the_interpreter() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "rustc".to_string());
    let exe = env!("CARGO_BIN_EXE_hun-interp");
    let dir = TestTmp::new("hun-a05");
    std::fs::create_dir_all(&dir).unwrap();
    // One program covers every case: a flag sensor picks which trap fires.
    let src = "hun 0
robot r {
  joints: a: rad
  sensors: k: dimensionless, w: dimensionless
  limits: a: -3.0rad..3.0rad
  hold: zero
  reflex ctl() -> rad {
    deadline 0.002s
    if present(sense k) {
      if present(sense w) {
        let which = to_int(sense w)
        if which == 0 { set a = guard(2.5rad - 1.0rad * to_int(sense k), a) }
        if which == 1 { set a = guard(2.5rad - 1.0rad * (to_int(sense k) + 2147483647), a) }
        if which == 2 { set a = guard(2.5rad - 1.0rad * (to_int(sense k) * 2147483647), a) }
        if which == 3 { set a = guard(2.5rad - 1.0rad * (10 / to_int(sense k)), a) }
      }
    }
    return 0.0rad
  }
  think plan() -> dimensionless { deadline 0.1s return 0.0 }
  main { set a = guard(0.5rad, a) }
}
";
    let f = dir.join("a05.hun");
    std::fs::write(&f, src).unwrap();
    let rs = f.with_extension("rs");
    let bin = f.with_extension("bin");
    let (crc, ctext) = sh(exe, &[f.to_str().unwrap(), "--compile", rs.to_str().unwrap()]);
    assert_eq!(crc, 0, "--compile: {ctext}");
    let r = Command::new(&rustc).args(["-O", rs.to_str().unwrap(), "-o", bin.to_str().unwrap()]).output().expect("rustc");
    assert!(r.status.success(), "rustc failed: {}", String::from_utf8_lossy(&r.stderr));
    for (w, k) in [("0", "1e12"), ("1", "1"), ("2", "2"), ("3", "0")] {
        let kv = format!("k={k}");
        let wv = format!("w={w}");
        let args = [f.to_str().unwrap(), "--rounds", "1", "--sensor", &kv, "--sensor", &wv, "--json"];
        let (irc, iout) = sh(exe, &args);
        let (grc, gout) = sh(bin.to_str().unwrap(), &args);
        assert_eq!(irc, 4, "w={w}: interpreter must trap: {iout}");
        assert_eq!(grc, irc, "w={w}: exit codes differ: interp {iout} compiled {gout}");
        assert_eq!(field(&iout, "motors"), "{\"a\":\"0.00rad\"}", "w={w}: interpreter motor after trap: {iout}");
        assert_eq!(field(&gout, "motors"), field(&iout, "motors"), "w={w}: compiled {gout}");
        assert_eq!(field(&gout, "hold"), field(&iout, "hold"), "w={w}");
        assert_eq!(field(&gout, "rejects"), "0", "w={w}: compiled {gout}");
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
