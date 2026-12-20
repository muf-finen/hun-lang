//! D89 (audit H-10): `present(proposal_<j>)` and `guarded_ok(<j>)` cannot
//! steer another joint.
//!
//! D53 made it a compile error for an AI value to steer another joint
//! through `if`/`for`/`return`/`break` or a bool/i32 derived from it, but
//! left two one-bit channels open: whether joint A has a proposal this
//! round (`present(proposal_a)`) and whether A's last guard passed
//! (`guarded_ok(a)`). Before D89 the AI could choose that bit (propose or
//! not, propose inside or outside A's limits) and a program could use it to
//! command joint B. A `set B` whose control flow or value depends on such a
//! bit about A (A != B) is now a compile error. Using the bit for A itself
//! stays legal: that is the standard `present(proposal_a)` pattern and the
//! `guarded_ok(a)` fallback. `overruns()` (timing) stays a recorded residual.

use std::collections::HashMap;
use std::process::Command;

use hun_interp::{run_source, Session};

/// Two joints, one sensor; think proposes for `shoulder` only. `{FNS}` is
/// replaced by user fns, `{BODY}` by the reflex body.
const FRAME: &str = "hun 0
robot r {
  joints: shoulder: rad, elbow: rad
  sensors: f: N
  limits: shoulder: -1.0rad..1.0rad, elbow: -1.0rad..1.0rad
{FNS}
  reflex c() -> rad { deadline 0.002s
{BODY}
    return 0.0rad }
  think p() -> dimensionless { deadline 0.1s
    propose shoulder = ai(\"x\")
    return 0.0 }
  main { print(0) }
}
";

fn prog(fns: &str, body: &str) -> String {
    FRAME.replace("{FNS}", fns).replace("{BODY}", body)
}

/// Cross-joint cases: each lets shoulder's proposal (or shoulder's guard
/// outcome) decide whether or how elbow is commanded. Every one ran `ok`
/// and moved elbow before D89.
fn cross_cases() -> Vec<(&'static str, String)> {
    vec![
        // the owner's example: presence bit picks whether elbow moves
        ("present_if", prog("", "    if present(proposal_shoulder) { set elbow = guard(0.5rad, elbow) }")),
        // presence bit carried in a bool variable
        ("present_bool_let", prog("", "    let has = present(proposal_shoulder)\n    if has { set elbow = guard(0.5rad, elbow) }")),
        // negated presence bit
        ("present_not", prog("", "    if !present(proposal_shoulder) { set elbow = guard(0.5rad, elbow) }")),
        // presence bit picks the value, not the branch of the set
        ("present_value", prog("", "    let x = 0.0rad\n    if present(proposal_shoulder) { x = 0.5rad }\n    set elbow = guard(x, elbow)")),
        // presence bit decides a break; the set after it is conditional
        ("present_for_break", prog("", "    for i in 0..<3 {\n      if present(proposal_shoulder) { break }\n      set elbow = guard(0.5rad, elbow)\n    }")),
        // presence bit counted in a loop, then compared
        ("present_for_counter", prog("", "    let n = 0\n    for i in 0..<3 { if present(proposal_shoulder) { n = n + 1 } }\n    if n > 1 { set elbow = guard(0.5rad, elbow) }")),
        // early return from the reflex under the presence bit
        ("present_return_reflex", prog("", "    if present(proposal_shoulder) { return 0.0rad }\n    set elbow = guard(0.5rad, elbow)")),
        // early return inside a user fn under the presence bit
        ("present_return_fn", prog(
            "  fn g() -> rad {\n    if present(proposal_shoulder) { return 0.0rad }\n    set elbow = guard(0.5rad, elbow)\n    return 0.0rad\n  }",
            "    let z = g()",
        )),
        // guard outcome of an AI command for shoulder steers elbow
        ("guarded_ok_if", prog(
            "",
            "    if present(proposal_shoulder) { set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder) }\n    if guarded_ok(shoulder) { set elbow = guard(0.5rad, elbow) }",
        )),
        // ... through a bool variable and a value
        ("guarded_ok_bool_value", prog(
            "",
            "    if present(proposal_shoulder) { set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder) }\n    let ok = guarded_ok(shoulder)\n    let x = 0.0rad\n    if ok { x = 0.5rad }\n    set elbow = guard(x, elbow)",
        )),
        // ... read before the AI guard in the round: it reports the last
        // round's guard, which is still an AI outcome
        ("guarded_ok_previous_round", prog(
            "",
            "    if guarded_ok(shoulder) { set elbow = guard(0.5rad, elbow) }\n    if present(proposal_shoulder) { set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder) }",
        )),
    ]
}

fn ai(v: f64) -> HashMap<String, f64> {
    let mut m = HashMap::new();
    m.insert("shoulder".to_string(), v);
    m
}

#[test]
fn present_and_guarded_ok_cannot_steer_another_joint_run_source() {
    let mut failures = Vec::new();
    for (name, src) in cross_cases() {
        let out = run_source(&src, 2, &ai(0.5), &HashMap::new());
        let err = out.error.clone().unwrap_or_default();
        if out.outcome != "compile_error" || !err.contains("D89") || !err.contains("'elbow'") || !err.contains("'shoulder'") {
            failures.push(format!("{name}: outcome {} motors {:?} error {err:?}", out.outcome, out.motors_exact));
        }
    }
    assert!(failures.is_empty(), "cross-joint presence/guard channels must be compile errors naming D89:\n{}", failures.join("\n"));
}

#[test]
fn present_and_guarded_ok_cannot_steer_another_joint_session_open() {
    for (name, src) in cross_cases() {
        let (sess, err) = Session::open(&src, &HashMap::new(), &HashMap::new());
        if let Some(s) = sess {
            s.close();
            panic!("{name}: Session::open must refuse");
        }
        let err = err.unwrap_or_default();
        assert!(err.contains("D89"), "{name}: {err}");
    }
}

#[test]
fn present_and_guarded_ok_cannot_steer_another_joint_cli_check() {
    let dir = TestTmp::new("hun-d89");
    for (name, src) in cross_cases() {
        let f = dir.join(format!("{name}.hun"));
        std::fs::write(&f, &src).unwrap();
        let fs = f.to_str().unwrap();
        let (rc, out, err) = sh(&[fs, "--check"]);
        assert_eq!(rc, 2, "{name} --check: {out} {err}");
        assert!(err.contains("D89"), "{name} --check stderr: {err}");
        let (rc, out, _) = sh(&[fs, "--rounds", "2", "--ai", "shoulder=0.5", "--json"]);
        assert_eq!(rc, 2, "{name} run: {out}");
        assert!(out.contains("\"outcome\":\"compile_error\"") && out.contains("D89"), "{name} run: {out}");
    }
}

/// The message names both joints, says which bit it was, and carries a hint.
#[test]
fn d89_message_names_the_channel_and_both_joints() {
    let src = prog("", "    if present(proposal_shoulder) { set elbow = guard(0.5rad, elbow) }");
    let out = run_source(&src, 1, &ai(0.5), &HashMap::new());
    let err = out.error.unwrap_or_default();
    assert!(err.contains("joint 'elbow'") && err.contains("'shoulder'"), "{err}");
    assert!(err.contains("present(proposal_shoulder)") || err.contains("present"), "{err}");
    assert!(err.contains("D89") && err.contains("[hint:"), "{err}");
    assert!(err.contains("line 8"), "the error names the line of the set: {err}");
}

/// The guard outcome also reaches another joint through a readback. On
/// main 402502d (before D89) this ran: `--ai shoulder=0.5` left elbow
/// unset (the runtime refused shoulder's AI value for elbow), and
/// `--ai shoulder=9.9` moved elbow to 0.25rad (shoulder's AI value was
/// out of limits, so shoulder kept its plain 0.25rad and that drove elbow).
/// Elbow moved exactly when the AI's value failed shoulder's guard. A
/// joint commanded under `present(proposal_<j>)` now reads back as
/// depending on that bit, so this is a compile error.
#[test]
fn guard_outcome_through_a_readback_is_refused() {
    let src = "hun 0
robot r {
  joints: shoulder: rad, elbow: rad
  limits: shoulder: -1.0rad..1.0rad, elbow: -1.0rad..1.0rad
  hold: keep
  reflex c() -> rad { deadline 0.002s
    if present(proposal_shoulder) { set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder) }
    if present(shoulder) { set elbow = guard(shoulder, elbow) }
    return 0.0rad }
  think p() -> dimensionless { deadline 0.1s
    propose shoulder = ai(\"x\")
    return 0.0 }
  main { set shoulder = guard(0.25rad, shoulder) }
}
";
    for v in [0.5, 9.9] {
        let out = run_source(src, 1, &ai(v), &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "{out:?}");
        let err = out.error.unwrap_or_default();
        assert!(err.contains("line 8") && err.contains("'elbow'") && err.contains("D89"), "{err}");
    }
}

fn motor(out: &hun_interp::Outcome, j: &str) -> Option<String> {
    out.motors_exact.get(j).cloned()
}

/// The standard pattern: the presence bit of shoulder's proposal gates
/// shoulder's own command. A plain elbow command beside it is unaffected.
#[test]
fn same_joint_present_pattern_still_runs() {
    let src = prog(
        "",
        "    if present(proposal_shoulder) { set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder) }\n    set elbow = guard(0.25rad, elbow)",
    );
    let out = run_source(&src, 1, &ai(0.5), &HashMap::new());
    assert_eq!(out.outcome, "ok", "{out:?}");
    assert_eq!(motor(&out, "shoulder").as_deref(), Some("0.5rad"), "{out:?}");
    assert_eq!(motor(&out, "elbow").as_deref(), Some("0.25rad"), "{out:?}");

    let out = run_source(&src, 1, &HashMap::new(), &HashMap::new());
    assert_eq!(out.outcome, "ok", "{out:?}");
    assert_eq!(motor(&out, "shoulder"), None, "{out:?}");
    assert_eq!(motor(&out, "elbow").as_deref(), Some("0.25rad"), "{out:?}");

    // the same pattern inside a loop and through a bool variable
    let src = prog(
        "",
        "    let has = present(proposal_shoulder)\n    for i in 0..<1 {\n      if present(proposal_shoulder) { if has { set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder) } }\n    }",
    );
    let out = run_source(&src, 1, &ai(-0.75), &HashMap::new());
    assert_eq!(out.outcome, "ok", "{out:?}");
    assert_eq!(motor(&out, "shoulder").as_deref(), Some("-0.75rad"), "{out:?}");
}

/// `guarded_ok(shoulder)` used to fall back on shoulder itself.
#[test]
fn same_joint_guarded_ok_fallback_still_runs() {
    let src = prog(
        "",
        "    if present(proposal_shoulder) { set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder) }\n    if !guarded_ok(shoulder) { set shoulder = guard(0.0rad, shoulder) }\n    set elbow = guard(0.25rad, elbow)",
    );
    let out = run_source(&src, 1, &ai(0.5), &HashMap::new());
    assert_eq!(out.outcome, "ok", "{out:?}");
    assert_eq!(motor(&out, "shoulder").as_deref(), Some("0.5rad"), "{out:?}");
    assert_eq!(motor(&out, "elbow").as_deref(), Some("0.25rad"), "{out:?}");

    // out of limits: the AI command is rejected, the fallback commands 0
    let out = run_source(&src, 1, &ai(9.9), &HashMap::new());
    assert_eq!(out.outcome, "reject", "{out:?}");
    assert_eq!(motor(&out, "shoulder").as_deref(), Some("0rad"), "{out:?}");
    assert_eq!(motor(&out, "elbow").as_deref(), Some("0.25rad"), "{out:?}");

    // no proposal: never guarded, the fallback commands 0
    let out = run_source(&src, 1, &HashMap::new(), &HashMap::new());
    assert_eq!(out.outcome, "ok", "{out:?}");
    assert_eq!(motor(&out, "shoulder").as_deref(), Some("0rad"), "{out:?}");
}

/// Precise rule: `guarded_ok(j)` is a D89 source only when joint j guards
/// an AI-dependent value somewhere in the program. Elbow here only ever
/// guards plain values, so its guard outcome may steer shoulder.
#[test]
fn guarded_ok_of_a_joint_without_ai_commands_may_steer_another_joint() {
    let src = prog(
        "",
        "    set elbow = guard(0.25rad, elbow)\n    if guarded_ok(elbow) { set shoulder = guard(0.1rad, shoulder) }",
    );
    let out = run_source(&src, 1, &ai(0.5), &HashMap::new());
    assert_eq!(out.outcome, "ok", "{out:?}");
    assert_eq!(motor(&out, "shoulder").as_deref(), Some("0.1rad"), "{out:?}");
    assert_eq!(motor(&out, "elbow").as_deref(), Some("0.25rad"), "{out:?}");
}

/// Sensors are host inputs (N5), not AI values: `present(<sensor>)` may
/// still steer any joint, also next to an AI command.
#[test]
fn sensor_presence_may_still_steer_any_joint() {
    let src = prog(
        "",
        "    if present(proposal_shoulder) { set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder) }\n    if present(sense f) { set elbow = guard(0.25rad, elbow) }",
    );
    let mut sensors = HashMap::new();
    sensors.insert("f".to_string(), 1.0);
    let out = run_source(&src, 1, &ai(0.5), &sensors);
    assert_eq!(out.outcome, "ok", "{out:?}");
    assert_eq!(motor(&out, "shoulder").as_deref(), Some("0.5rad"), "{out:?}");
    assert_eq!(motor(&out, "elbow").as_deref(), Some("0.25rad"), "{out:?}");
}

/// A program that D53 already refuses keeps its D53 message, also when the
/// offending set is under `present(proposal_<other joint>)` as well.
#[test]
fn d53_programs_keep_their_d53_message() {
    let src = prog(
        "",
        "    if present(proposal_shoulder) {\n      let o = unwrap_untrusted(proposal_shoulder)\n      if o > 0.0rad { set elbow = guard(0.1rad, elbow) }\n    }",
    );
    let out = run_source(&src, 1, &ai(0.5), &HashMap::new());
    assert_eq!(out.outcome, "compile_error", "{out:?}");
    let err = out.error.unwrap_or_default();
    assert!(err.contains("D53") && !err.contains("D89"), "{err}");
}

fn sh(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_hun-interp")).args(args).output().expect("run binary");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

// Test files go under CARGO_TARGET_TMPDIR, never the system temp dir (see
// tests/single_reflex.rs). Removed on drop.
struct TestTmp {
    root: std::path::PathBuf,
}

impl TestTmp {
    fn new(tag: &str) -> TestTmp {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let base = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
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
