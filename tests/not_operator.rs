//! D79 (audit A-03, findings FE-3 and IF-01): prefix `!` is a logical NOT.
//!
//! The parser used to read `!` and drop it, so `!x` meant `x`. A stop
//! written as `if !present(sense f) { stop }` fired on every good reading
//! and never on a missing one, and an interlock "move only while the force
//! is NOT above 5 N" moved exactly when the force was above 5 N. `!` now
//! negates a bool; any other operand is a compile error. `!present(x)`
//! never narrows `x`, in either branch.

use std::collections::HashMap;
use std::process::Command;

use hun_interp::run_source;

fn sensors(kv: &[(&str, f64)]) -> HashMap<String, f64> {
    kv.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}

fn run(src: &str, rounds: usize, s: &[(&str, f64)]) -> hun_interp::Outcome {
    run_source(src, rounds, &HashMap::new(), &sensors(s))
}

fn run_ai(src: &str, rounds: usize, ai: &[(&str, f64)], s: &[(&str, f64)]) -> hun_interp::Outcome {
    run_source(src, rounds, &sensors(ai), &sensors(s))
}

/// The audit probe F3_bang_ignored.hun, unchanged.
const F3: &str = "hun 0
robot r {
  joints: shoulder: rad
  sensors: force0: N
  limits: shoulder: -3.0rad..3.0rad
  reflex c() -> rad { deadline 0.002s
    if !present(sense force0) { set shoulder = guard(0.0rad, shoulder); print(\"SAFE-STOP\") } else { print(\"SENSOR-OK\") }
    return 0.0rad }
  think t() -> dimensionless { deadline 0.1s
    return 0.0 }
  main { set shoulder = guard(1.0rad, shoulder) }
}
";

#[test]
fn missing_sensor_takes_the_stop_branch() {
    let o = run(F3, 1, &[]);
    assert_eq!(o.outcome, "ok", "{o:?}");
    assert_eq!(o.lines, vec!["SAFE-STOP".to_string()], "{o:?}");
    assert_eq!(o.motors.get("shoulder").map(String::as_str), Some("0.00rad"), "{o:?}");
}

#[test]
fn present_sensor_takes_the_ok_branch() {
    let o = run(F3, 1, &[("force0", 1.0)]);
    assert_eq!(o.outcome, "ok", "{o:?}");
    assert_eq!(o.lines, vec!["SENSOR-OK".to_string()], "{o:?}");
    assert_eq!(o.motors.get("shoulder").map(String::as_str), Some("1.00rad"), "{o:?}");
}

fn main_only(body: &str) -> String {
    format!(
        "hun 0
robot r {{
  joints: a: rad
  limits: a: -1.0rad..1.0rad
  fn yes() -> bool {{ return true }}
  reflex c() -> rad {{ deadline 0.002s return 0.0rad }}
  think p() -> dimensionless {{ deadline 0.1s return 0.0 }}
  main {{
{body}
  }}
}}
"
    )
}

/// The audit probe bang.hun plus a few more shapes.
#[test]
fn not_negates_literals_comparisons_calls_and_variables() {
    let src = main_only(
        "    if !(1.0 > 2.0) { print(111) } else { print(222) }
    if !true { print(333) } else { print(444) }
    print(!false)
    print(!true)
    print(!!true)
    let b = 2 > 1
    print(!b)
    print(!yes())
    print(!(1.0rad < 0.5rad) && !false)
    print(!(true || false))",
    );
    let o = run(&src, 0, &[]);
    assert_eq!(o.outcome, "ok", "{o:?}");
    let want = ["111", "444", "true", "false", "true", "false", "false", "true", "false"];
    assert_eq!(o.lines, want.iter().map(|s| s.to_string()).collect::<Vec<_>>(), "{o:?}");
}

#[test]
fn not_binds_tighter_than_comparison_and_logic() {
    // `!a && b` is `(!a) && b`; `!x == y` is `(!x) == y`.
    let src = main_only(
        "    print(!false && false)
    print(!true || true)
    print(!true == false)",
    );
    let o = run(&src, 0, &[]);
    assert_eq!(o.outcome, "ok", "{o:?}");
    assert_eq!(o.lines, vec!["false".to_string(), "true".to_string(), "true".to_string()], "{o:?}");
}

#[test]
fn not_guarded_ok_sees_a_rejected_guard() {
    let src = main_only(
        "    set a = guard(999.0rad, a)
    if !guarded_ok(a) { print(\"REJECTED\") } else { print(\"APPROVED\") }
    set a = guard(0.5rad, a)
    if !guarded_ok(a) { print(\"REJECTED\") } else { print(\"APPROVED\") }",
    );
    let o = run(&src, 0, &[]);
    assert_eq!(o.lines, vec!["REJECTED".to_string(), "APPROVED".to_string()], "{o:?}");
}

/// The audit probe bang_motor.hun: an interlock that moves `a` only while
/// the contact force is NOT above 5 N.
const INTERLOCK: &str = "hun 0
robot r {
  joints: a: rad
  sensors: force: N
  limits: a: -1.0rad..1.0rad
  reflex c() -> rad {
    deadline 0.002s
    if present(sense force) {
      if !(sense force > 5.0N) {
        set a = guard(0.5rad, a)
      }
    }
    return 0.0rad
  }
  think p() -> dimensionless { deadline 0.1s return 0.0 }
  main { print(0) }
}
";

#[test]
fn interlock_does_not_move_under_high_force() {
    let o = run(INTERLOCK, 1, &[("force", 100.0)]);
    assert_eq!(o.outcome, "ok", "{o:?}");
    assert_eq!(o.motors.get("a"), None, "a must not move at 100 N: {o:?}");
    let o = run(INTERLOCK, 1, &[("force", 1.0)]);
    assert_eq!(o.motors.get("a").map(String::as_str), Some("0.50rad"), "a moves at 1 N: {o:?}");
}

fn assert_compile_error(src: &str, needle: &str) {
    let o = run(src, 1, &[]);
    assert_eq!(o.outcome, "compile_error", "must not compile:\n{src}\n{o:?}");
    let err = o.error.unwrap_or_default();
    assert!(err.contains(needle), "error should mention {needle:?}: {err}");
}

#[test]
fn not_of_a_non_bool_is_a_compile_error() {
    for expr in ["!1.0rad", "!0", "!1.5", "!\"x\"", "!(1.0rad + 2.0rad)", "!to_int(2.0)"] {
        assert_compile_error(&main_only(&format!("    print({expr})")), "`!` needs a bool");
    }
    // In a condition too, and through a variable.
    assert_compile_error(&main_only("    let x = 1.0rad\n    if !x { print(1) }"), "`!` needs a bool");
}

fn reflex(body: &str) -> String {
    format!(
        "hun 0
robot r {{
  joints: a: rad, b: rad
  sensors: f: N
  limits: a: -1.0rad..1.0rad, b: -1.0rad..1.0rad
  reflex c() -> rad {{
    deadline 0.002s
{body}
    return 0.0rad
  }}
  think p() -> dimensionless {{ deadline 0.1s propose a = ai(\"x\") return 0.0 }}
  main {{ print(0) }}
}}
"
    )
}

#[test]
fn not_of_a_possibly_missing_value_is_a_compile_error() {
    // A bare sensor read is possibly Missing, not a bool.
    assert_compile_error(&reflex("    if !(sense f) { print(1) }"), "");
}

#[test]
fn not_present_does_not_narrow_the_then_branch() {
    assert_compile_error(&reflex("    if !present(sense f) { let v = sense f }"), "");
    assert_compile_error(&reflex("    if !present(sense f) { print(sense f > 1.0N) }"), "");
    assert_compile_error(
        &reflex("    if !present(proposal_a) { set a = guard(unwrap_untrusted(proposal_a), a) }"),
        "",
    );
}

#[test]
fn not_present_does_not_narrow_the_else_branch_either() {
    // Sound but not supported: only `present(x)` narrows, and only in its
    // then-branch. Write `if present(x) { use x } else { stop }` instead.
    assert_compile_error(&reflex("    if !present(sense f) { print(0) } else { let v = sense f }"), "");
    assert_compile_error(
        &reflex("    if !present(proposal_a) { print(0) } else { set a = guard(unwrap_untrusted(proposal_a), a) }"),
        "",
    );
}

#[test]
fn ai_value_under_not_still_steers_only_its_own_joint() {
    // D53: an AI-dependent bool under `!` steering another joint is an error...
    let other = reflex(
        "    if present(proposal_a) {
      let o = unwrap_untrusted(proposal_a)
      if !(o > 0.2rad) { set b = guard(0.3rad, b) }
    }",
    );
    assert_compile_error(&other, "D53");
    let via_let = reflex(
        "    if present(proposal_a) {
      let o = unwrap_untrusted(proposal_a)
      let far = !(o > 0.2rad)
      if far { set b = guard(0.3rad, b) }
    }",
    );
    assert_compile_error(&via_let, "D53");
    // ...and steering its own joint is not.
    let same = reflex(
        "    if present(proposal_a) {
      let o = unwrap_untrusted(proposal_a)
      if !(o > 0.2rad) { set a = guard(o, a) }
    }",
    );
    let r = run_ai(&same, 1, &[("a", 0.1)], &[]);
    assert_eq!(r.outcome, "ok", "{r:?}");
    assert_eq!(r.motors.get("a").map(String::as_str), Some("0.10rad"), "{r:?}");
    let r = run_ai(&same, 1, &[("a", 0.5)], &[]);
    assert_eq!(r.motors.get("a"), None, "{r:?}");
}

#[test]
fn not_does_not_hide_effects() {
    // A fn that sets a motor stays out of think when called under `!`.
    let src = "hun 0
robot r {
  joints: a: rad
  limits: a: -1.0rad..1.0rad
  fn mover() -> bool {
    set a = guard(0.5rad, a)
    return true
  }
  reflex c() -> rad { deadline 0.002s return 0.0rad }
  think p() -> dimensionless {
    deadline 0.1s
    if !mover() { print(1) }
    return 0.0
  }
  main { print(0) }
}
";
    assert_compile_error(src, "not allowed in think");
    // `sense` under `!` stays reflex-only.
    let src = "hun 0
robot r {
  joints: a: rad
  sensors: f: N
  limits: a: -1.0rad..1.0rad
  reflex c() -> rad { deadline 0.002s return 0.0rad }
  think p() -> dimensionless { deadline 0.1s return 0.0 }
  main { if !present(sense f) { print(1) } }
}
";
    assert_compile_error(src, "`sense` allowed only in reflex");
}

#[test]
fn not_counts_toward_the_nesting_limit() {
    // 100 `!` in a row is fine and even; 1,000 is over the D77 limit.
    let o = run(&main_only(&format!("    print({}true)", "!".repeat(100))), 0, &[]);
    assert_eq!(o.outcome, "ok", "{o:?}");
    assert_eq!(o.lines, vec!["true".to_string()]);
    let o = run(&main_only(&format!("    print({}true)", "!".repeat(101))), 0, &[]);
    assert_eq!(o.lines, vec!["false".to_string()]);
    let o = run(&main_only(&format!("    print({}true)", "!".repeat(1000))), 0, &[]);
    assert_eq!(o.outcome, "compile_error", "{o:?}");
    assert!(o.error.unwrap_or_default().contains("expression nesting too deep"));
}

fn sh(exe: &str, args: &[&str]) -> (i32, String) {
    let out = Command::new(exe).args(args).output().expect("run binary");
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned())
}

fn tmpdir(tag: &str) -> TestTmp {
    let dir = TestTmp::new(&format!("hun-d79-{tag}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// One program for the CLI and `--compile` checks: the F3 stop, the
/// interlock, `!guarded_ok` and a few printed values.
const BOTH: &str = "hun 0
robot r {
  joints: a: rad, b: rad
  sensors: force: N, f2: N
  limits: a: -1.0rad..1.0rad, b: -1.0rad..1.0rad
  hold: keep
  reflex c() -> rad {
    deadline 0.002s
    if !present(sense force) {
      set a = guard(0.0rad, a)
      print(\"SAFE-STOP\")
    } else {
      print(\"SENSOR-OK\")
    }
    if present(sense f2) {
      if !(sense f2 > 5.0N) { set b = guard(0.5rad, b) }
    }
    set b = guard(9.0rad, b)
    print(!guarded_ok(b), !(1.0 > 2.0), !true, !!false)
    return 0.0rad
  }
  think p() -> dimensionless { deadline 0.1s return 0.0 }
  main { set a = guard(0.7rad, a) }
}
";

#[test]
fn compiled_binary_agrees_with_the_interpreter() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "rustc".to_string());
    let exe = env!("CARGO_BIN_EXE_hun-interp");
    let dir = tmpdir("compile");
    let f = dir.join("d79.hun");
    std::fs::write(&f, BOTH).unwrap();
    let rs = f.with_extension("rs");
    let bin = f.with_extension("bin");
    let (crc, ctext) = sh(exe, &[f.to_str().unwrap(), "--compile", rs.to_str().unwrap()]);
    assert_eq!(crc, 0, "--compile: {ctext}");
    let r = Command::new(&rustc).args(["-O", rs.to_str().unwrap(), "-o", bin.to_str().unwrap()]).output().expect("rustc");
    assert!(r.status.success(), "rustc failed: {}", String::from_utf8_lossy(&r.stderr));
    let cases: &[(&[&str], &str, &str)] = &[
        (&[], "SAFE-STOP", "\"a\":\"0.00rad\""),
        (&["--sensor", "force=1"], "SENSOR-OK", "\"a\":\"0.70rad\""),
        (&["--sensor", "force=1", "--sensor", "f2=1"], "SENSOR-OK", "\"b\":\"0.50rad\""),
        (&["--sensor", "f2=100"], "SAFE-STOP", "\"a\":\"0.00rad\""),
    ];
    for (extra, line, motor) in cases {
        let mut args: Vec<&str> = vec![f.to_str().unwrap(), "--rounds", "1", "--json"];
        args.extend_from_slice(extra);
        let (irc, iout) = sh(exe, &args);
        let (grc, gout) = sh(bin.to_str().unwrap(), &args);
        // The 9.0rad guard is rejected on purpose (for `!guarded_ok`): rc 3.
        assert_eq!(irc, 3, "{extra:?}: interpreter: {iout}");
        assert!(iout.contains(line), "{extra:?}: want {line}: {iout}");
        assert!(iout.contains(motor), "{extra:?}: want {motor}: {iout}");
        assert!(iout.contains("\"true true false false\""), "{extra:?}: printed values: {iout}");
        assert_eq!(grc, irc, "{extra:?}: exit codes differ");
        // overruns is a wall-clock counter; everything else must match.
        let strip = |s: &str| s.split(",\"overruns\":").next().unwrap_or("").to_string();
        assert_eq!(strip(&gout), strip(&iout), "{extra:?}: compiled {gout}\n interp {iout}");
    }
    // `--compile` refuses a non-bool `!` like `--check` does.
    let bad = dir.join("bad.hun");
    std::fs::write(&bad, main_only("    print(!1.0rad)")).unwrap();
    let (rc, out) = sh(exe, &[bad.to_str().unwrap(), "--compile", dir.join("bad.rs").to_str().unwrap()]);
    assert_eq!(rc, 2, "{out}");
}

#[test]
fn fmt_prints_not_and_round_trips() {
    let exe = env!("CARGO_BIN_EXE_hun-interp");
    let dir = tmpdir("fmt");
    let f = dir.join("d79.hun");
    std::fs::write(&f, BOTH).unwrap();
    let (rc, once) = sh(exe, &[f.to_str().unwrap(), "--fmt"]);
    assert_eq!(rc, 0, "{once}");
    assert!(once.contains("if !present(sense force) {"), "{once}");
    assert!(once.contains("if !(sense f2 > 5.0N) {"), "{once}");
    assert!(once.contains("print(!guarded_ok(b), !(1.0 > 2.0), !__true(), !!__false())"), "{once}");
    let g = dir.join("d79-fmt.hun");
    std::fs::write(&g, &once).unwrap();
    let (rc, twice) = sh(exe, &[g.to_str().unwrap(), "--fmt"]);
    assert_eq!(rc, 0, "{twice}");
    assert_eq!(twice, once, "--fmt must be idempotent");
    for extra in [&[][..], &["--sensor", "force=1", "--sensor", "f2=1"][..]] {
        let mut a: Vec<&str> = vec![f.to_str().unwrap(), "--rounds", "1", "--json"];
        a.extend_from_slice(extra);
        let mut b = a.clone();
        b[0] = g.to_str().unwrap();
        // Reformatting moves lines, so compare up to the reject reasons
        // (which carry line numbers): outcome, printed lines and motors.
        let strip = |s: &str| s.split(",\"reject_reasons\":").next().unwrap_or("").to_string();
        assert_eq!(strip(&sh(exe, &b).1), strip(&sh(exe, &a).1), "formatted program must run the same");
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
