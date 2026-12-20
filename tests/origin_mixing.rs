//! D78 (audit 2026-12-19, A-04, A-06, A-07): run-time AI-origin tracking
//! must fail closed.
//!
//! A joint that holds an AI-sourced command reads back with that AI origin
//! (D38.2), and `guard` refuses such a value for any other joint. Three
//! shapes used to lose the origin:
//! - RT-1: arithmetic on two values with DIFFERENT AI origins (`a - b`)
//!   gave a plain value, so it could drive a third joint.
//! - RT-2: the same mix with a fresh unwrapped proposal
//!   (`unwrap_untrusted(proposal_a) + (b - b)`) guarded `a` as plain, and
//!   `a` then drove any joint.
//! - RT-4: a second `set` with a plain value whose bits equal the AI value
//!   a joint already holds cleared the joint's origin, so a loop that guesses
//!   values could copy an AI target to another joint.
//!
//! Now a value that mixes two different AI origins is rejected by `guard`
//! for every joint, with a reason naming both origins, and a plain re-set
//! of the same bits keeps the joint's AI origin.

use std::collections::HashMap;
use std::process::Command;

use hun_interp::checker::Interp;
use hun_interp::run_source;
use hun_interp::safety::SafetyCore;

const HEAD3: &str = "hun 0
robot r {
  joints: a: rad, b: rad, c: rad
  limits: a: -3.0rad..3.0rad, b: -3.0rad..3.0rad, c: -3.0rad..3.0rad
";

const THINK2: &str = "  think plan() -> dimensionless {
    deadline 0.1s
    propose a = ai(\"a\")
    propose b = ai(\"b\")
    return 0.0
  }
  main { print(0) }
}
";

/// RT-1 (audit probe p1_two_origins.hun).
fn two_origins(hold: &str) -> String {
    format!(
        "{HEAD3}  hold: {hold}
  reflex ctl() -> rad {{
    deadline 0.002s
    if present(proposal_a) {{
      set a = guard(unwrap_untrusted(proposal_a), a)
    }}
    if present(proposal_b) {{
      set b = guard(unwrap_untrusted(proposal_b), b)
    }}
    if present(a) {{
      if present(b) {{
        let s = a - b
        set c = guard(s, c)
        if guarded_ok(c) {{ print(\"C_MOVED_BY_AI\") }} else {{ print(\"C_REJECTED\") }}
      }}
    }}
    return 0.0rad
  }}
{THINK2}"
    )
}

/// RT-2 (audit probe p2_launder_plain.hun).
fn launder(hold: &str) -> String {
    format!(
        "{HEAD3}  hold: {hold}
  reflex ctl() -> rad {{
    deadline 0.002s
    if present(proposal_b) {{
      set b = guard(unwrap_untrusted(proposal_b), b)
    }}
    if present(proposal_a) {{
      if present(b) {{
        let u = unwrap_untrusted(proposal_a)
        set a = guard(u + (b - b), a)
      }}
    }}
    if present(a) {{
      set c = guard(a, c)
      if guarded_ok(c) {{ print(\"C_FOLLOWS_A\") }} else {{ print(\"C_REJECTED\") }}
    }}
    return 0.0rad
  }}
{THINK2}"
    )
}

/// RT-4 (audit probe p6_same_value_clear.hun): one of the 300 guesses
/// (i = 100) has the same bits as the AI value 1.0.
const SAME_VALUE: &str = "hun 0
robot r {
  joints: a: rad, c: rad
  limits: a: -3.0rad..3.0rad, c: -3.0rad..3.0rad
  hold: keep
  reflex ctl() -> rad {
    deadline 0.002s
    if present(proposal_a) {
      set a = guard(unwrap_untrusted(proposal_a), a)
      for i in 0..<300 {
        set a = guard(0.01rad * i, a)
      }
    }
    if present(a) {
      set c = guard(a, c)
    }
    return 0.0rad
  }
  think plan() -> dimensionless {
    deadline 0.1s
    propose a = ai(\"a\")
    return 0.0
  }
  main { print(0) }
}
";

fn ai2(a: f64, b: f64) -> HashMap<String, f64> {
    [("a".to_string(), a), ("b".to_string(), b)].into_iter().collect()
}

// D89 (owner-approved 2026-12-20): every D78 probe below reads back a joint
// commanded under present(proposal_<j>) into another joint, which the
// compile gate now refuses (D89). `run` keeps the gate for every other
// program (the D38.2 compile-time test at the end still sees its own
// error), and runs a program the gate refuses for D89 without the gate,
// so the run-time checks of D78 keep their exact assertions. Each test
// that relies on this also checks the D89 refusal with `assert_d89`.
fn run(src: &str, rounds: usize, ai: &HashMap<String, f64>) -> hun_interp::Outcome {
    let gated = run_source(src, rounds, ai, &HashMap::new());
    if gated.outcome == "compile_error" && gated.error.as_deref().is_some_and(|e| e.contains("D89")) {
        return run_ungated(src, rounds, ai, &HashMap::new());
    }
    gated
}

/// The interpreter without the compile gate (parse, then drive `Interp`,
/// as tests/unit_quotient_trap.rs does). Same outcome fields as
/// `run_source`.
fn run_ungated(src: &str, rounds: usize, ai: &HashMap<String, f64>, sensors: &HashMap<String, f64>) -> hun_interp::Outcome {
    let prog = hun_interp::parser::parse(src).expect("parses");
    let mut it = Interp::new(&prog.robot);
    set_inputs(&mut it, ai, sensors);
    it.run_main();
    for _ in 0..rounds {
        if !it.alive {
            break;
        }
        it.run_round();
    }
    outcome_of(&prog.robot, &it)
}

/// The inputs of the next round: exactly these proposals and readings.
fn set_inputs(it: &mut Interp<'_>, ai: &HashMap<String, f64>, sensors: &HashMap<String, f64>) {
    it.sensors.clear();
    it.sensors.extend(sensors.iter().map(|(k, v)| (k.clone(), *v)));
    it.sensors.extend(ai.iter().map(|(k, v)| (format!("ai:{k}"), *v)));
}

fn outcome_of(robot: &hun_interp::parser::Robot, it: &Interp<'_>) -> hun_interp::Outcome {
    let unit = |j: &str| robot.joints.iter().find(|(n, _)| n == j).map(|(_, u)| u.clone()).unwrap_or_default();
    hun_interp::Outcome {
        outcome: (if !it.alive { "trap" } else if it.rejects > 0 { "reject" } else { "ok" }).into(),
        lines: it.out.clone(),
        motors: it.motors_ref().iter().map(|(j, v)| (j.clone(), format!("{v:.2}{}", unit(j)))).collect(),
        motors_exact: it.motors_ref().iter().map(|(j, v)| (j.clone(), hun_interp::format_exact(*v, &unit(j)))).collect(),
        reject_reasons: it.reject_reasons.clone(),
        joint_order: robot.joints.iter().map(|(n, _)| n.clone()).collect(),
        rejects: it.rejects,
        overruns: it.overruns,
        think_overruns: it.think_overruns,
        reflex_overruns: it.reflex_overruns,
        deadline_miss: it.deadline_miss.clone(),
        trap: it.trap_msg.clone(),
        hold: it.hold_log.clone(),
        error: None,
    }
}

/// D89 (owner-approved 2026-12-20): the gate refuses the program, naming
/// D89, and moves no motor.
fn assert_d89(src: &str, ai: &HashMap<String, f64>) {
    let o = run_source(src, 1, ai, &HashMap::new());
    assert_eq!(o.outcome, "compile_error", "D89: the gate must refuse it: {o:?}");
    assert!(o.error.as_deref().unwrap_or("").contains("D89"), "{o:?}");
    assert!(o.motors.is_empty(), "{o:?}");
}

fn motor<'a>(o: &'a hun_interp::Outcome, j: &str) -> Option<&'a str> {
    o.motors.get(j).map(String::as_str)
}

fn mixed_reason(o: &hun_interp::Outcome, joint: &str) -> bool {
    let want = format!("joint '{joint}' value mixes the AI origins of joints 'a' and 'b'");
    o.reject_reasons.iter().any(|r| r.contains(&want))
}

#[test]
fn two_ai_readbacks_mixed_cannot_drive_a_third_joint() {
    for hold in ["keep", "zero"] {
        // D89 (owner-approved 2026-12-20): refused at compile time; `run`
        // checks the run-time backstop without the gate.
        assert_d89(&two_origins(hold), &ai2(1.0, 0.25));
        let o = run(&two_origins(hold), 2, &ai2(1.0, 0.25));
        assert_eq!(o.outcome, "reject", "{hold}: {o:?}");
        assert!(!o.lines.iter().any(|l| l == "C_MOVED_BY_AI"), "{hold}: {o:?}");
        assert_eq!(o.lines.iter().filter(|l| *l == "C_REJECTED").count(), 2, "{hold}: {o:?}");
        assert!(mixed_reason(&o, "c"), "{hold}: reason must name both origins: {:?}", o.reject_reasons);
        // The AI values still drive their own joints.
        assert_eq!(motor(&o, "a"), Some("1.00rad"), "{hold}: {o:?}");
        assert_eq!(motor(&o, "b"), Some("0.25rad"), "{hold}: {o:?}");
        let want_c = if hold == "zero" { Some("0.00rad") } else { None };
        assert_eq!(motor(&o, "c"), want_c, "{hold}: c must not get a - b: {o:?}");
    }
}

#[test]
fn a_mixed_value_is_refused_for_its_own_source_joints_too() {
    // `a - b + b` equals a's value but mixes both origins: no joint takes it.
    for target in ["a", "b", "c"] {
        let src = format!(
            "{HEAD3}  hold: keep
  reflex ctl() -> rad {{
    deadline 0.002s
    if present(proposal_a) {{ set a = guard(unwrap_untrusted(proposal_a), a) }}
    if present(proposal_b) {{ set b = guard(unwrap_untrusted(proposal_b), b) }}
    if present(a) {{
      if present(b) {{
        set {target} = guard(a - b + b, {target})
      }}
    }}
    return 0.0rad
  }}
{THINK2}"
        );
        // D89 (owner-approved 2026-12-20): refused at compile time; `run`
        // checks the run-time backstop without the gate.
        assert_d89(&src, &ai2(1.0, 0.25));
        let o = run(&src, 2, &ai2(1.0, 0.25));
        assert_eq!(o.outcome, "reject", "{target}: {o:?}");
        assert!(mixed_reason(&o, target), "{target}: {:?}", o.reject_reasons);
    }
}

#[test]
fn an_unwrapped_proposal_mixed_with_another_ai_readback_is_rejected() {
    for hold in ["keep", "zero"] {
        // D89 (owner-approved 2026-12-20): refused at compile time; `run`
        // checks the run-time backstop without the gate.
        assert_d89(&launder(hold), &ai2(1.0, 0.25));
        let o = run(&launder(hold), 2, &ai2(1.0, 0.25));
        assert_eq!(o.outcome, "reject", "{hold}: {o:?}");
        if hold == "keep" {
            assert!(!o.lines.iter().any(|l| l == "C_FOLLOWS_A"), "{hold}: {o:?}");
        }
        assert!(mixed_reason(&o, "a"), "{hold}: {:?}", o.reject_reasons);
        assert_eq!(motor(&o, "b"), Some("0.25rad"), "{hold}: {o:?}");
        // a never got the AI value; with hold: zero the reject put it at 0
        // (a plain value), and c may follow that 0, never 1.0.
        let want = if hold == "zero" { Some("0.00rad") } else { None };
        assert_eq!(motor(&o, "a"), want, "{hold}: {o:?}");
        assert_eq!(motor(&o, "c"), want, "{hold}: {o:?}");
    }
}

#[test]
fn a_plain_re_set_of_the_same_bits_keeps_the_ai_origin() {
    let ai: HashMap<String, f64> = [("a".to_string(), 1.0)].into_iter().collect();
    // D89 (owner-approved 2026-12-20): refused at compile time; `run`
    // checks the run-time backstop without the gate.
    assert_d89(SAME_VALUE, &ai);
    let o = run(SAME_VALUE, 2, &ai);
    assert_eq!(motor(&o, "a"), Some("1.00rad"), "{o:?}");
    assert_eq!(motor(&o, "c"), None, "the AI value for a reached c: {o:?}");
    assert!(
        o.reject_reasons.iter().any(|r| r.contains("joint 'c' value carries another joint's AI origin ('a')")),
        "{:?}",
        o.reject_reasons.iter().filter(|r| r.contains("'c'")).collect::<Vec<_>>()
    );
}

// ---- controls: single-origin behaviour is unchanged ----

#[test]
fn single_origin_cases_are_unchanged() {
    // An AI readback still cannot drive another joint (D38.2).
    let one = format!(
        "{HEAD3}  hold: keep
  reflex ctl() -> rad {{
    deadline 0.002s
    if present(proposal_a) {{ set a = guard(unwrap_untrusted(proposal_a), a) }}
    if present(a) {{ set c = guard(a, c) }}
    return 0.0rad
  }}
{THINK2}"
    );
    // D89 (owner-approved 2026-12-20): `one` and `plain_b` are refused at
    // compile time; `run` checks the run-time backstop without the gate.
    assert_d89(&one, &ai2(1.0, 0.25));
    let o = run(&one, 2, &ai2(1.0, 0.25));
    assert_eq!(o.outcome, "reject", "{o:?}");
    assert_eq!(motor(&o, "a"), Some("1.00rad"), "{o:?}");
    assert_eq!(motor(&o, "c"), None, "{o:?}");
    assert!(o.reject_reasons.iter().all(|r| r.contains("another joint's AI origin ('a')")), "{:?}", o.reject_reasons);

    // An AI value for its own joint, alone, scaled or offset, still passes.
    for e in ["unwrap_untrusted(proposal_a)", "unwrap_untrusted(proposal_a) + 0.1rad", "unwrap_untrusted(proposal_a) * 0.5"] {
        let src = format!(
            "{HEAD3}  hold: keep
  reflex ctl() -> rad {{
    deadline 0.002s
    if present(proposal_a) {{ set a = guard({e}, a) }}
    return 0.0rad
  }}
{THINK2}"
        );
        let o = run(&src, 2, &ai2(1.0, 0.25));
        assert_eq!(o.outcome, "ok", "{e}: {o:?}");
        assert!(motor(&o, "a").is_some(), "{e}: {o:?}");
    }

    // One AI readback mixed with a plain readback keeps the single origin:
    // the old cross-joint reason, not the mixed one.
    let plain_b = format!(
        "{HEAD3}  hold: keep
  reflex ctl() -> rad {{
    deadline 0.002s
    if present(proposal_a) {{ set a = guard(unwrap_untrusted(proposal_a), a) }}
    set b = guard(0.25rad, b)
    if present(a) {{ if present(b) {{ set c = guard(a - b, c) }} }}
    return 0.0rad
  }}
{THINK2}"
    );
    assert_d89(&plain_b, &ai2(1.0, 0.25));
    let o = run(&plain_b, 2, &ai2(1.0, 0.25));
    assert_eq!(o.outcome, "reject", "{o:?}");
    assert_eq!(motor(&o, "c"), None, "{o:?}");
    assert!(o.reject_reasons.iter().any(|r| r.contains("another joint's AI origin ('a')")), "{:?}", o.reject_reasons);
    assert!(!o.reject_reasons.iter().any(|r| r.contains("mixes")), "{:?}", o.reject_reasons);

    // Two plain readbacks mix freely.
    let plain = format!(
        "{HEAD3}  hold: keep
  reflex ctl() -> rad {{
    deadline 0.002s
    set a = guard(1.0rad, a)
    set b = guard(0.25rad, b)
    if present(a) {{ if present(b) {{ set c = guard(a - b, c) }} }}
    return 0.0rad
  }}
{THINK2}"
    );
    let o = run(&plain, 2, &ai2(1.0, 0.25));
    assert_eq!(o.outcome, "ok", "{o:?}");
    assert_eq!(motor(&o, "c"), Some("0.75rad"), "{o:?}");
}

// ---- typed API ----

// D89 (owner-approved 2026-12-20): the typed API loads through the same
// compile gate, so these programs are now load errors naming D89. The
// typed API has no path around the gate, so the step-by-step run-time
// checks run on the interpreter without the gate, one round per step;
// the per-step `from_ai` flags of the typed report cannot be read there.
fn d89_load_error(src: &str) {
    let err = SafetyCore::load(src).err().unwrap_or_else(|| panic!("D89: SafetyCore::load must refuse it"));
    assert!(err.message.contains("D89"), "{}", err.message);
}

fn new_reasons(it: &Interp<'_>, before: usize) -> Vec<String> {
    it.reject_reasons[before..].to_vec()
}

#[test]
fn typed_api_reports_the_mixed_value_as_rejected() {
    let src = two_origins("keep");
    d89_load_error(&src);
    let prog = hun_interp::parser::parse(&src).expect("parses");
    let mut it = Interp::new(&prog.robot);
    it.run_main();
    for _ in 0..2 {
        let before = it.reject_reasons.len();
        set_inputs(&mut it, &ai2(1.0, 0.25), &HashMap::new());
        it.run_round();
        let o = outcome_of(&prog.robot, &it);
        assert_eq!(motor(&o, "c"), None, "{o:?}");
        let r = new_reasons(&it, before);
        assert!(r.iter().any(|x| x.contains("joint 'c' value mixes the AI origins of joints 'a' and 'b'")), "c must be rejected: {r:?}");
        assert_eq!(motor(&o, "a"), Some("1.00rad"), "{o:?}");
        assert_eq!(motor(&o, "b"), Some("0.25rad"), "{o:?}");
    }
}

#[test]
fn typed_api_a_same_bits_plain_re_set_in_a_later_step_keeps_the_origin() {
    // Step 1 sets a from AI (0.5). Step 2 has no proposal and sets the
    // plain literal 0.5: the same physical command, so a still holds an AI
    // value and c may not copy it. Step 3 sets a different plain value,
    // which is a real plain command, so c may follow it.
    let src = "hun 0
robot r {
  joints: a: rad, c: rad
  sensors: k: dimensionless
  limits: a: -3.0rad..3.0rad, c: -3.0rad..3.0rad
  hold: keep
  reflex ctl() -> rad {
    deadline 0.002s
    if present(proposal_a) {
      set a = guard(unwrap_untrusted(proposal_a), a)
    } else {
      if present(sense k) {
        set a = guard(0.25rad * sense k, a)
      }
    }
    if present(a) { set c = guard(a, c) }
    return 0.0rad
  }
  think plan() -> dimensionless {
    deadline 0.1s
    propose a = ai(\"a\")
    return 0.0
  }
  main { print(0) }
}
";
    d89_load_error(src);
    let prog = hun_interp::parser::parse(src).expect("parses");
    let mut it = Interp::new(&prog.robot);
    it.run_main();
    let none = HashMap::new();
    let k = |v: f64| -> HashMap<String, f64> { [("k".to_string(), v)].into_iter().collect() };
    let a = |v: f64| -> HashMap<String, f64> { [("a".to_string(), v)].into_iter().collect() };
    set_inputs(&mut it, &a(0.5), &none);
    it.run_round();
    let o = outcome_of(&prog.robot, &it);
    assert_eq!(motor(&o, "a"), Some("0.50rad"), "{o:?}");
    assert_eq!(motor(&o, "c"), None, "{o:?}");
    let before = it.reject_reasons.len();
    set_inputs(&mut it, &none, &k(2.0));
    it.run_round();
    let o = outcome_of(&prog.robot, &it);
    assert_eq!(motor(&o, "a"), Some("0.50rad"), "{o:?}");
    assert_eq!(motor(&o, "c"), None, "a re-set to the same bits passed the AI value to c: {o:?}");
    let r = new_reasons(&it, before);
    assert!(r.iter().any(|x| x.contains("joint 'c' value carries another joint's AI origin ('a')")), "c must be rejected: {r:?}");
    let before = it.reject_reasons.len();
    set_inputs(&mut it, &none, &k(3.0));
    it.run_round();
    let o = outcome_of(&prog.robot, &it);
    assert_eq!(motor(&o, "a"), Some("0.75rad"), "{o:?}");
    assert_eq!(motor(&o, "c"), Some("0.75rad"), "{o:?}");
    assert!(new_reasons(&it, before).is_empty(), "a plain a must drive c: {:?}", new_reasons(&it, before));
}

// ---- compiled binary ----

fn sh(exe: &str, args: &[&str]) -> (i32, String) {
    let out = Command::new(exe).args(args).output().expect("run binary");
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned())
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
fn compiled_binary_refuses_the_same_mixes() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "rustc".to_string());
    let exe = env!("CARGO_BIN_EXE_hun-interp");
    let dir = TestTmp::new("hun-d78");
    std::fs::create_dir_all(&dir).unwrap();
    let cases: Vec<(&str, String, &[&str], &str, &str)> = vec![
        ("two_origins", two_origins("keep"), &["--ai", "a=1.0", "--ai", "b=0.25"], "{\"a\":\"1.00rad\",\"b\":\"0.25rad\"}", "mixes the AI origins of joints 'a' and 'b'"),
        ("two_origins_zero", two_origins("zero"), &["--ai", "a=1.0", "--ai", "b=0.25"], "{\"a\":\"1.00rad\",\"b\":\"0.25rad\",\"c\":\"0.00rad\"}", "mixes the AI origins of joints 'a' and 'b'"),
        ("launder", launder("keep"), &["--ai", "a=1.0", "--ai", "b=0.25"], "{\"b\":\"0.25rad\"}", "mixes the AI origins of joints 'a' and 'b'"),
        ("same_value", SAME_VALUE.to_string(), &["--ai", "a=1.0"], "{\"a\":\"1.00rad\"}", "joint 'c' value carries another joint's AI origin ('a')"),
    ];
    for (name, src, ai, want_motors, want_reason) in cases {
        let f = dir.join(format!("{name}.hun"));
        std::fs::write(&f, &src).unwrap();
        let rs = f.with_extension("rs");
        let bin = f.with_extension("bin");
        // D89 (owner-approved 2026-12-20): the CLI gate now refuses these
        // programs (`--compile` and a run both exit 2 naming D89), so the
        // Rust source comes from codegen::transpile directly and the
        // interpreter side runs without the gate (`run_ungated`).
        let c = Command::new(exe).args([f.to_str().unwrap(), "--compile", rs.to_str().unwrap()]).output().expect("run --compile");
        let ctext = format!("{}{}", String::from_utf8_lossy(&c.stdout), String::from_utf8_lossy(&c.stderr));
        assert_eq!(c.status.code(), Some(2), "{name} --compile: {ctext}");
        assert!(ctext.contains("D89"), "{name} --compile: {ctext}");
        let prog = hun_interp::parser::parse(&src).expect("parses");
        let code = hun_interp::codegen::transpile(&hun_interp::hir::lower(&prog.robot)).expect("transpile");
        std::fs::write(&rs, code).unwrap();
        let r = Command::new(&rustc).args(["-O", rs.to_str().unwrap(), "-o", bin.to_str().unwrap()]).output().expect("rustc");
        assert!(r.status.success(), "{name}: rustc failed: {}", String::from_utf8_lossy(&r.stderr));
        let mut args = vec![f.to_str().unwrap(), "--rounds", "2", "--json"];
        args.extend_from_slice(ai);
        let (crc, cout) = sh(exe, &args);
        assert_eq!(crc, 2, "{name}: the CLI gate must refuse it: {cout}");
        assert!(cout.contains("D89"), "{name}: {cout}");
        let ai_map: HashMap<String, f64> = ai
            .chunks(2)
            .map(|p| {
                let (j, v) = p[1].split_once('=').unwrap();
                (j.to_string(), v.parse().unwrap())
            })
            .collect();
        let o = run_ungated(&src, 2, &ai_map, &HashMap::new());
        let imotors = format!(
            "{{{}}}",
            o.joint_order.iter().filter_map(|j| o.motors.get(j).map(|v| format!("\"{j}\":\"{v}\""))).collect::<Vec<_>>().join(",")
        );
        let (grc, gout) = sh(bin.to_str().unwrap(), &args);
        assert_eq!(o.outcome, "reject", "{name}: interpreter must reject: {o:?}");
        assert_eq!(grc, 3, "{name}: exit codes differ: interp {o:?} compiled {gout}");
        assert_eq!(imotors, want_motors, "{name}: interpreter {o:?}");
        assert_eq!(field(&gout, "motors"), imotors, "{name}: compiled {gout}");
        assert_eq!(field(&gout, "rejects"), o.rejects.to_string(), "{name}: compiled {gout}");
        assert!(o.reject_reasons.iter().any(|x| x.contains(want_reason)), "{name}: interpreter reason: {o:?}");
        assert!(gout.contains(want_reason), "{name}: compiled reason: {gout}");
    }
}

// ---- compile time ----

#[test]
fn the_compile_gate_refuses_a_mix_of_two_ai_readbacks_it_can_see() {
    // When both joints are set from AI earlier in the same block, the
    // compile-time readback check (D38.2) sees both origins. A mix of the
    // two is a compile error for every joint, as one such readback already
    // is for any other joint.
    for target in ["a", "b", "c"] {
        let src = format!(
            "{HEAD3}  hold: keep
  reflex ctl() -> rad {{
    deadline 0.002s
    if present(proposal_a) {{
      if present(proposal_b) {{
        set a = guard(unwrap_untrusted(proposal_a), a)
        set b = guard(unwrap_untrusted(proposal_b), b)
        if present(a) {{ if present(b) {{ set {target} = guard(a - b, {target}) }} }}
      }}
    }}
    return 0.0rad
  }}
{THINK2}"
        );
        let o = run(&src, 1, &ai2(1.0, 0.25));
        assert_eq!(o.outcome, "compile_error", "{target}: {o:?}");
        let err = o.error.unwrap_or_default();
        assert!(err.contains("value mixes the AI origins of joints 'a' and 'b'"), "{target}: {err}");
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
