use hun_interp::safety::{JointOutcome, SafetyController, SafetyCore, StepInput, StepReport, Verdict};

const LINE: &str = "HOLD(speed) set to 0: w (no command released this round, D103)";
const WHY: &str = "no speed command released this round: set to 0";

/// `w` rad/s and `p` rad. `s` gates both; `skip` above 0.5 skips both; `bad`
/// above 0.5 traps. Every sensor is read, so a round that lacks one is a
/// missing-sensor round: `on()` sends all three.
/// 10 s deadlines: no round here is late.
fn prog(hold: &str) -> String {
    format!("hun 0\nrobot r {{\n  joints: w: rad/s, p: rad\n  sensors: s: N, skip: N, bad: rad\n  limits: w: -2.0rad/s..2.0rad/s, p: -1.0rad..1.0rad\n  hold: {hold}\n  fn f(x: rad) -> rad {{\n    return f(x)\n  }}\n  reflex c() -> rad {{\n    deadline 10.0s\n    if present(sense skip) {{ if sense skip > 0.5N {{ return 0.0rad }} }}\n    if present(sense s) {{\n      if present(proposal_w) {{ set w = guard(unwrap_untrusted(proposal_w), w) }}\n      if present(proposal_p) {{ set p = guard(unwrap_untrusted(proposal_p), p) }}\n    }}\n    if present(sense bad) {{ if sense bad > 0.5rad {{ let y = f(0.0rad) }} }}\n    return 0.0rad\n  }}\n  think t() -> dimensionless {{\n    deadline 10.0s\n    propose w = ai(\"w\")\n    propose p = ai(\"p\")\n    return 0.0\n  }}\n  main {{ print(0) }}\n}}\n")
}
fn on() -> StepInput { StepInput::new().sense("s", 1.0).sense("skip", 0.0).sense("bad", 0.0) }
fn value(r: &StepReport, j: &str) -> Option<f64> { r.commands.iter().find(|c| c.joint == j).map(|c| c.value) }
fn outcome<'a>(r: &'a StepReport, j: &str) -> &'a JointOutcome { &r.outcomes.iter().find(|o| o.joint == j).unwrap().outcome }
fn driving(hold: &str) -> SafetyController {
    let mut k = SafetyCore::load(&prog(hold)).unwrap().open(&[]).unwrap();
    let r = k.step(&on().propose("w", 1.5).propose("p", 0.3));
    assert_eq!((value(&r, "w"), value(&r, "p")), (Some(1.5), Some(0.3)), "{r:?}");
    k
}

#[test]
fn silence_stops_a_speed_and_leaves_a_position() {
    for hold in ["keep", "zero"] {
        let mut k = driving(hold);
        let r = k.step(&on());
        assert_eq!((value(&r, "w"), value(&r, "p")), (Some(0.0), Some(0.3)), "{hold}: {r:?}");
        assert_eq!(r.verdict, Verdict::Accepted);
        assert_eq!(outcome(&r, "w"), &JointOutcome::Held { reason: WHY.into() });
        assert_eq!(outcome(&r, "p"), &JointOutcome::Unchanged);
        assert_eq!(r.hold_evidence, vec![LINE.to_string()]);
        let r = k.step(&on());
        assert_eq!(value(&r, "w"), Some(0.0));
        assert_eq!(outcome(&r, "w"), &JointOutcome::Unchanged);
        assert!(r.hold_evidence.is_empty(), "{r:?}");
    }
}
#[test]
fn a_missing_sensor_stops_a_speed() {
    let r = driving("keep").step(&StepInput::new().propose("w", 0.0));
    assert_eq!((value(&r, "w"), value(&r, "p")), (Some(0.0), Some(0.3)), "{r:?}");
    assert_eq!(r.hold_evidence, vec!["HOLD(keep) (missing sensor)".to_string(), LINE.to_string()]);
    assert_eq!(outcome(&r, "w"), &JointOutcome::Held { reason: "missing sensor".into() });
}
#[test]
fn a_rejected_command_stops_a_speed() {
    for bad in [f64::NAN, f64::INFINITY, 9.0] {
        let r = driving("keep").step(&on().propose("w", bad));
        assert_eq!(value(&r, "w"), Some(0.0), "{bad}: {r:?}");
        assert_eq!(r.verdict, Verdict::Rejected);
        assert!(matches!(outcome(&r, "w"), JointOutcome::Rejected { .. }));
        assert_eq!(r.hold_evidence, vec![LINE.to_string()]);
    }
}
#[test]
fn a_skipped_set_stops_a_speed() {
    let r = driving("keep").step(&on().sense("skip", 1.0).propose("w", 1.0));
    assert_eq!(value(&r, "w"), Some(0.0), "{r:?}");
}
#[test]
fn a_trap_stops_a_speed_in_every_later_report() {
    let mut k = driving("keep");
    let first = k.step(&on().sense("bad", 1.0).propose("w", 1.0));
    assert_eq!(first.verdict, Verdict::Held, "{first:?}");
    assert_eq!((value(&first, "w"), value(&first, "p")), (Some(0.0), Some(0.3)), "{first:?}");
    assert_eq!(first.hold_evidence, vec!["HOLD(keep) w=0.00rad/s p=0.30rad".to_string()]);
    assert_eq!(k.step(&on().propose("w", 1.0)), first);
}
#[test]
fn a_joint_that_never_had_a_value_stays_unset() {
    let mut k = SafetyCore::load(&prog("keep")).unwrap().open(&[]).unwrap();
    let r = k.step(&on());
    assert_eq!(value(&r, "w"), None);
    assert!(r.hold_evidence.is_empty());
}
#[test]
fn a_speed_can_be_commanded_again_right_after_a_stop() {
    let mut k = driving("keep");
    k.step(&on());
    assert_eq!(value(&k.step(&on().propose("w", 1.5)), "w"), Some(1.5));
}
#[test]
fn a_seeded_speed_lasts_until_the_first_round() {
    let mut k = SafetyCore::load(&prog("keep")).unwrap().open(&[("w", 1.0)]).unwrap();
    assert_eq!(k.commands()[0].value, 1.0);
    assert_eq!(value(&k.step(&on()), "w"), Some(0.0));
}

const ZONES: &str = "hun 0\nrobot a {\n  joints: j: rad, w: rad/s\n  limits: j: -3.0rad..3.0rad, w: -2.0rad/s..2.0rad/s\n  ratelimits: j: 0.5rad\n  chain: j revolute 0.0m 0.0m 0.3m 0.0rad 0.0rad 0.0rad 0.0 1.0 0.0, fixed 0.0m 0.0m 0.5m 0.0rad 0.0rad 0.0rad\n  body: radius 0.05m, calibration 0.0m, track 0.005m, step 0.01m, urdf \"sha256:0000000000000000000000000000000000000000000000000000000000000000\"\n  keepout: wall 0.3m..1.2m -1.0m..1.0m -0.5m..2.0m\n  hold: keep\n  reflex enforce() -> dimensionless {\n    deadline 10.0s\n    if present(proposal_j) { set j = guard(unwrap_untrusted(proposal_j), j) }\n    if present(proposal_w) { set w = guard(unwrap_untrusted(proposal_w), w) }\n    return 0.0\n  }\n  think accept() -> dimensionless {\n    deadline 10.0s\n    propose j = ai(\"j\")\n    propose w = ai(\"w\")\n    return 0.0\n  }\n  main { print(0) }\n}\n";
#[test]
fn a_keepout_refusal_stops_a_speed_whatever_it_was_told() {
    for told in [0.0, 1.0] {
        let mut k = SafetyCore::load(ZONES).unwrap().open(&[("j", 0.0), ("w", 0.0)]).unwrap();
        k.step(&StepInput::new().propose("j", 0.1).propose("w", 1.5));
        let r = k.step(&StepInput::new().propose("j", 0.6).propose("w", told));
        assert_eq!(r.verdict, Verdict::Rejected);
        assert_eq!((value(&r, "j"), value(&r, "w")), (Some(0.1), Some(0.0)), "{r:?}");
        assert_eq!(r.hold_evidence, vec!["HOLD(keep) (keep-out)".to_string(), LINE.to_string()]);
    }
}
/// The first accepted `set` stands when a later one is refused.
#[test]
fn an_accepted_set_survives_a_later_reject() {
    let two = |hold: &str| format!("hun 0\nrobot p {{\n  joints: w: rad/s\n  sensors: x: rad/s, y: rad/s\n  limits: w: -2.0rad/s..2.0rad/s\n  hold: {hold}\n  reflex e() -> dimensionless {{\n    deadline 10.0s\n    if present(sense x) {{ set w = guard(sense x, w) }}\n    if present(sense y) {{ set w = guard(sense y, w) }}\n    return 0.0\n  }}\n  think a() -> dimensionless {{\n    deadline 10.0s\n    return 0.0\n  }}\n  main {{ print(0) }}\n}}\n");
    for (hold, want) in [("keep", 1.0), ("zero", 0.0)] {
        let mut k = SafetyCore::load(&two(hold)).unwrap().open(&[]).unwrap();
        assert_eq!(value(&k.step(&StepInput::new().sense("x", 1.0).sense("y", 9.0)), "w"), Some(want), "{hold}");
    }
}
/// D67: a step that came too early is not a round.
#[test]
fn a_too_early_step_keeps_the_speed_and_the_next_round_stops_it() {
    let src = "hun 0\nrobot r {\n  joints: w: rad/s\n  limits: w: -2.0rad/s..2.0rad/s\n  min_period: 0.3s\n  hold: keep\n  reflex c() -> rad {\n    deadline 10.0s\n    if present(proposal_w) { set w = guard(unwrap_untrusted(proposal_w), w) }\n    return 0.0rad\n  }\n  think p() -> dimensionless {\n    deadline 10.0s\n    propose w = ai(\"w\")\n    return 0.0\n  }\n  main { print(0) }\n}\n";
    let mut k = SafetyCore::load(src).unwrap().open(&[]).unwrap();
    k.step(&StepInput::new().propose("w", 1.5));
    let early = k.step(&StepInput::new());
    assert!(early.reject_reasons[0].contains("step too early"), "{early:?}");
    assert_eq!(value(&early, "w"), Some(1.5));
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert_eq!(value(&k.step(&StepInput::new()), "w"), Some(0.0));
}

// ---- every entry point ----

use hun_interp::fastpolicy::FastPolicy;
use hun_interp::ffi::{hun_free_string, hun_session_close, hun_session_open, hun_session_step};
use hun_interp::Session;
use std::collections::{BTreeMap, HashMap};
use std::ffi::{CStr, CString};

type Kv = Vec<(&'static str, f64)>;

/// One round's inputs: proposals and sensor readings.
#[derive(Clone, Default)]
struct In {
    ai: Kv,
    sensors: Kv,
}

impl In {
    fn step_input(&self) -> StepInput {
        let i = self.ai.iter().fold(StepInput::new(), |i, (n, v)| i.propose(n, *v));
        self.sensors.iter().fold(i, |i, (n, v)| i.sense(n, *v))
    }
}

/// What the matrix reads from the round under test, on any entry point.
struct Obs {
    w: Option<f64>,
    other: Option<f64>,
    rejects: String,
    holds: String,
    trapped: bool,
    late: bool,
}

/// One cause on one program: `drive` sets `w` to 1.5 and `other.0` to
/// `other.1`, `stop` is the round under test.
struct Case {
    cause: &'static str,
    program: String,
    /// A policy program, which runs on the fast path.
    fast: bool,
    seeds: Kv,
    drive: In,
    stop: In,
    other: (&'static str, f64),
    /// `other` after the round under test.
    other_after: f64,
}

/// A policy program as `policy compile` writes it, with its 2 ms deadline.
fn policy_prog(hold: &str) -> String {
    format!("hun 0\nrobot r {{\n  joints: w: rad/s, p: rad\n  sensors: s: N\n  limits: w: -2.0rad/s..2.0rad/s, p: -1.0rad..1.0rad\n  hold: {hold}\n  reflex enforce() -> dimensionless {{\n    deadline 0.002s\n    if present(sense s) {{ if present(proposal_w) {{ set w = guard(unwrap_untrusted(proposal_w), w) }} }}\n    if present(sense s) {{ if present(proposal_p) {{ set p = guard(unwrap_untrusted(proposal_p), p) }} }}\n    return 0.0\n  }}\n  think accept() -> dimensionless {{\n    deadline 0.1s\n    propose w = ai(\"w\")\n    propose p = ai(\"p\")\n    return 0.0\n  }}\n  main {{ print(0) }}\n}}\n")
}

/// `prog` with a 10 ms reflex deadline that `heavy` above 0.5 overruns.
fn late_prog(hold: &str) -> String {
    prog(hold)
        .replace("s: N, skip: N, bad: rad", "s: N, skip: N, bad: rad, heavy: N")
        .replace(
            "deadline 10.0s\n    if present(sense skip)",
            "deadline 0.01s\n    if present(sense heavy) { if sense heavy > 0.5N { for i in 0..<2000000 { let x = 0.001rad } } }\n    if present(sense skip)",
        )
}

/// `program` with a cap on `w` that is just enough for one step to 0 from
/// either end of its limits, -2.0 and 2.0. A capped joint needs a seed.
fn with_cap(mut c: Case) -> Case {
    c.program = if c.program.contains("  ratelimits: j: 0.5rad\n") {
        c.program.replace("  ratelimits: j: 0.5rad\n", "  ratelimits: j: 0.5rad, w: 2.0rad/s\n")
    } else {
        c.program.replace("  hold: ", "  ratelimits: w: 2.0rad/s\n  hold: ")
    };
    assert_eq!(c.program.matches("w: 2.0rad/s\n").count(), 1, "{}", c.program);
    if !c.seeds.iter().any(|(n, _)| *n == "w") {
        c.seeds.push(("w", 0.0));
    }
    if c.cause == "out of range" {
        // Within the cap from 1.5: guard looks at the cap before the limits.
        c.stop.ai = vec![("w", 3.0)];
    }
    c
}

/// Every cause, without and with a cap on `w`. With one there is one more:
/// a command inside the limits and past the cap.
fn cases() -> Vec<(String, Case)> {
    let mut out = plain_cases();
    for (name, c) in plain_cases() {
        out.push((format!("{name}, capped"), with_cap(c)));
    }
    for (name, c) in plain_cases().into_iter().filter(|(_, c)| c.cause == "out of range") {
        let mut c = with_cap(c);
        c.cause = "past the cap";
        c.stop.ai = vec![("w", -1.5)];
        out.push((name.replace("out of range", "past the cap"), c));
    }
    out
}

fn plain_cases() -> Vec<(String, Case)> {
    let mut out = Vec::new();
    for hold in ["keep", "zero"] {
        let zeroed = if hold == "zero" { 0.0 } else { 0.3 };
        let drive = |sensors: Kv| In { ai: vec![("w", 1.5), ("p", 0.3)], sensors };
        let engine = vec![("s", 1.0), ("skip", 0.0), ("bad", 0.0)];
        for fast in [false, true] {
            let sensors = if fast { vec![("s", 1.0)] } else { engine.clone() };
            let program = if fast { policy_prog(hold) } else { prog(hold) };
            let case = |cause, stop: In, other_after| Case {
                cause,
                program: program.clone(),
                fast,
                seeds: vec![],
                drive: drive(sensors.clone()),
                stop,
                other: ("p", 0.3),
                other_after,
            };
            let with = |ai: Kv| In { ai, sensors: sensors.clone() };
            let mut list = vec![
                case("silence", with(vec![]), 0.3),
                case("missing sensor", In { ai: vec![("w", 1.0)], sensors: vec![] }, zeroed),
                case("NaN", with(vec![("w", f64::NAN)]), 0.3),
                case("out of range", with(vec![("w", 9.0)]), 0.3),
            ];
            if !fast {
                list.push(case("skipped set", In { ai: vec![("w", 1.0)], sensors: vec![("s", 1.0), ("skip", 1.0), ("bad", 0.0)] }, 0.3));
                list.push(case("trap", In { ai: vec![("w", 1.0)], sensors: vec![("s", 1.0), ("skip", 0.0), ("bad", 1.0)] }, zeroed));
                // D86: a late round keeps the position, also under `hold: zero`.
                let mut late = case("late round", In { ai: vec![("w", 1.0), ("p", 0.5)], sensors: engine.clone() }, 0.3);
                late.program = late_prog(hold);
                late.drive.sensors.push(("heavy", 0.0));
                late.stop.sensors.push(("heavy", 1.0));
                list.push(late);
            }
            let kind = if fast { "policy" } else { "engine" };
            out.extend(list.into_iter().map(|c| (format!("{} ({kind}, hold {hold})", c.cause), c)));
        }
    }
    // Keep-out zones cannot be used with `hold: zero` (D102).
    out.push((
        "keep-out refusal (engine, hold keep)".to_string(),
        Case {
            cause: "keep-out refusal",
            program: ZONES.to_string(),
            fast: false,
            seeds: vec![("j", 0.0), ("w", 0.0)],
            drive: In { ai: vec![("j", 0.1), ("w", 1.5)], sensors: vec![] },
            stop: In { ai: vec![("j", 0.6), ("w", 1.0)], sensors: vec![] },
            other: ("j", 0.1),
            other_after: 0.1,
        },
    ));
    out
}

fn obs(r: &StepReport, other: &str) -> Obs {
    Obs {
        w: value(r, "w"),
        other: value(r, other),
        rejects: r.reject_reasons.join("; "),
        holds: r.hold_evidence.join("; "),
        trapped: r.trap.is_some(),
        late: r.deadline_miss.iter().any(|m| m == "reflex"),
    }
}

/// The driving round then the round under test. `None` when the driving round
/// missed a deadline, so the case starts again.
fn typed_rounds(c: &Case, mut step: impl FnMut(&StepInput) -> StepReport) -> Option<Obs> {
    let r = step(&c.drive.step_input());
    if !r.deadline_miss.is_empty() {
        return None;
    }
    assert_eq!((value(&r, "w"), value(&r, c.other.0)), (Some(1.5), Some(c.other.1)), "{}: {r:?}", c.cause);
    Some(obs(&step(&c.stop.step_input()), c.other.0))
}

fn worker(c: &Case, core: &SafetyCore, fast: bool) -> Option<Obs> {
    let mut k = core.open(&c.seeds).unwrap();
    assert_eq!(k.uses_fast_path(), fast, "{}: controller backend", c.cause);
    typed_rounds(c, |i| k.step(i))
}

fn inline(c: &Case) -> Option<Obs> {
    let core = SafetyCore::load(&c.program).unwrap();
    core.run_inline(&c.seeds, |k| {
        assert_eq!(k.uses_fast_path(), c.fast, "{}: inline backend", c.cause);
        typed_rounds(c, |i| k.step(i))
    })
    .unwrap()
}

fn map(kv: &Kv) -> HashMap<String, f64> {
    kv.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}

fn session(c: &Case) -> Option<Obs> {
    let (s, e) = Session::open(&c.program, &map(&c.seeds), &HashMap::new());
    let mut s = s.unwrap_or_else(|| panic!("{}: {e:?}", c.cause));
    assert_eq!(s.uses_fast_path(), c.fast, "{}: Session backend", c.cause);
    let o = s.step(&map(&c.drive.ai), &map(&c.drive.sensors));
    if !o.deadline_miss.is_empty() {
        return None;
    }
    assert_eq!((s.motors().get("w"), s.motors().get(c.other.0)), (Some(&1.5), Some(&c.other.1)), "{}: {o:?}", c.cause);
    let o = s.step(&map(&c.stop.ai), &map(&c.stop.sensors));
    let m = s.motors();
    Some(Obs {
        w: m.get("w").copied(),
        other: m.get(c.other.0).copied(),
        rejects: o.reject_reasons.join("; "),
        holds: o.hold.join("; "),
        trapped: o.trap.is_some(),
        late: o.deadline_miss.iter().any(|m| m == "reflex"),
    })
}

fn kv_text(kv: &Kv) -> CString {
    CString::new(kv.iter().map(|(k, v)| format!("{k}={v:?}")).collect::<Vec<_>>().join(",")).unwrap()
}

/// The text of one field of a session reply, up to the next field.
fn field<'a>(json: &'a str, name: &str, next: &str) -> &'a str {
    let from = json.find(&format!("\"{name}\":")).unwrap_or_else(|| panic!("no {name}: {json}")) + name.len() + 3;
    let len = json[from..].find(&format!(",\"{next}\":")).unwrap_or_else(|| panic!("no {next}: {json}"));
    &json[from..from + len]
}

/// What is between the brackets of a list field.
fn items(json: &str, name: &str, next: &str) -> String {
    let list = field(json, name, next);
    list[1..list.len() - 1].to_string()
}

fn exact(json: &str, joint: &str) -> Option<f64> {
    let motors = field(json, "motors_exact", "reject_reasons");
    let text = motors.split(&format!("\"{joint}\":\"")).nth(1)?;
    let number: String = text.chars().take_while(|c| c.is_ascii_digit() || "+-.e".contains(*c)).collect();
    Some(number.parse().unwrap_or_else(|_| panic!("motor {joint}: {json}")))
}

fn c_abi(c: &Case) -> Option<Obs> {
    let src = CString::new(c.program.as_str()).unwrap();
    let h = hun_session_open(src.as_ptr(), kv_text(&c.seeds).as_ptr(), std::ptr::null());
    assert!(!h.is_null(), "{}: C ABI open", c.cause);
    let step = |i: &In| {
        let p = hun_session_step(h, kv_text(&i.ai).as_ptr(), kv_text(&i.sensors).as_ptr());
        let json = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
        hun_free_string(p);
        json
    };
    let first = step(&c.drive);
    let seen = if field(&first, "deadline_miss", "trap") != "[]" {
        None
    } else {
        assert_eq!((exact(&first, "w"), exact(&first, c.other.0)), (Some(1.5), Some(c.other.1)), "{}: {first}", c.cause);
        let j = step(&c.stop);
        Some(Obs {
            w: exact(&j, "w"),
            other: exact(&j, c.other.0),
            rejects: items(&j, "reject_reasons", "rejects"),
            holds: items(&j, "hold", "outcomes"),
            trapped: field(&j, "trap", "hold") != "null",
            late: field(&j, "deadline_miss", "trap").contains("reflex"),
        })
    };
    hun_session_close(h);
    seen
}

fn slots(c: &Case) -> Option<Obs> {
    let policy = FastPolicy::recognize(&c.program).expect("a policy program");
    let mut k = policy.open(&c.seeds).unwrap();
    let find = |kv: &Kv, name: &str| kv.iter().find(|(n, _)| *n == name).map(|(_, v)| *v);
    typed_rounds_slots(c, |i| {
        let ai: Vec<Option<f64>> = policy.joints().iter().map(|j| find(&i.ai, j.name())).collect();
        let sensors: Vec<Option<f64>> = policy.sensors().iter().map(|(n, _)| find(&i.sensors, n)).collect();
        k.step(&ai, &sensors).unwrap();
        k.render()
    })
}

/// `typed_rounds` for an interface that takes `In` and not `StepInput`.
fn typed_rounds_slots(c: &Case, mut step: impl FnMut(&In) -> StepReport) -> Option<Obs> {
    let r = step(&c.drive);
    if !r.deadline_miss.is_empty() {
        return None;
    }
    assert_eq!((value(&r, "w"), value(&r, c.other.0)), (Some(1.5), Some(c.other.1)), "{}: {r:?}", c.cause);
    Some(obs(&step(&c.stop), c.other.0))
}

/// Whether the round under test really had the cause its case names.
fn cause_happened(cause: &str, o: &Obs) -> bool {
    match cause {
        "missing sensor" => o.holds.contains("(missing sensor)"),
        "NaN" => o.rejects.contains("not finite"),
        "out of range" => o.rejects.contains("out of range"),
        "past the cap" => o.rejects.contains("exceeds ratelimit"),
        "late round" => o.late,
        "trap" => o.trapped,
        "keep-out refusal" => o.rejects.contains("keep-out"),
        // Silence and a skipped `set`: nothing is refused or held for them.
        _ => o.rejects.is_empty() && !o.trapped && !o.holds.contains("missing sensor"),
    }
}

#[test]
fn every_cause_stops_a_speed_on_every_session_entry_point() {
    type Entry = (&'static str, fn(&Case) -> Option<Obs>);
    let entries: [Entry; 6] = [
        ("typed worker", |c| worker(c, &SafetyCore::load(&c.program).unwrap(), c.fast)),
        ("typed inline", inline),
        ("reference_engine", |c| worker(c, &SafetyCore::load(&c.program).unwrap().reference_engine(), false)),
        ("Session::step", session),
        ("C ABI session", c_abi),
        ("slot API", slots),
    ];
    let mut failures = Vec::new();
    let mut ran = 0;
    for (name, case) in cases() {
        assert_eq!(FastPolicy::recognize(&case.program).is_some(), case.fast, "{name}: recognize");
        for (entry, run) in entries {
            // The slot API takes only policy programs.
            if entry == "slot API" && !case.fast {
                continue;
            }
            let seen = (0..5).find_map(|_| run(&case)).unwrap_or_else(|| panic!("{name} / {entry}: the driving round was late 5 times"));
            ran += 1;
            if seen.w != Some(0.0) {
                failures.push(format!("{name} / {entry}: w = {:?}", seen.w));
            }
            if seen.other != Some(case.other_after) {
                failures.push(format!("{name} / {entry}: {} = {:?}, want {}", case.other.0, seen.other, case.other_after));
            }
            if seen.trapped != (case.cause == "trap") {
                failures.push(format!("{name} / {entry}: trapped = {}", seen.trapped));
            }
            if !cause_happened(case.cause, &seen) {
                failures.push(format!("{name} / {entry}: the cause did not happen: rejects [{}] holds [{}]", seen.rejects, seen.holds));
            }
        }
    }
    // Engine: 7 causes, 2 hold modes, and keep-out, on 5 entry points.
    // Policy: 4 causes, 2 hold modes, on 6. All of it without and with a cap,
    // and "past the cap" in 2 hold modes on both.
    assert_eq!(ran, 2 * ((7 * 2 + 1) * 5 + 4 * 2 * 6) + 2 * (5 + 6));
    assert!(failures.is_empty(), "{} failures:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn reopen_after_a_stop_starts_clean() {
    let engine = (prog("keep"), on());
    let policy = (policy_prog("keep"), StepInput::new().sense("s", 1.0));
    for ((src, sensors), fast) in [(engine, false), (policy, true)] {
        let core = SafetyCore::load(&src).unwrap();
        core.run_inline(&[], |k| {
            assert_eq!(k.uses_fast_path(), fast);
            // As in the matrix: a late driving round starts the case again.
            let drove = (0..5).any(|_| {
                k.reopen(&[]).unwrap();
                let r = k.step(&sensors.clone().propose("w", 1.5));
                r.deadline_miss.is_empty() && value(&r, "w") == Some(1.5)
            });
            assert!(drove, "fast {fast}: the driving round did not command 1.5");
            assert_eq!(value(&k.step(&sensors), "w"), Some(0.0));
            k.reopen(&[("w", 1.0)]).unwrap();
            assert_eq!(k.commands()[0].value, 1.0);
            let r = k.step(&sensors.clone().propose("w", 1.2));
            // The round under test is never retried. On the policy program's
            // 2 ms deadline it can be late, and D86 then drops its command.
            let late = r.deadline_miss.iter().any(|m| m == "reflex");
            assert!(fast || !late, "the engine program has a 10 s deadline: {r:?}");
            if late {
                assert_eq!(value(&r, "w"), Some(0.0), "{r:?}");
                // So no `HOLD(speed)` line: the late round did the stopping.
                assert_eq!(r.hold_evidence, vec!["HOLD(keep) (reflex overrun; set to 0: w)".to_string()], "{r:?}");
            } else {
                assert_eq!(value(&r, "w"), Some(1.2), "fast {fast}: {r:?}");
                assert_eq!(outcome(&r, "w"), &JointOutcome::Commanded { from_ai: true });
                assert!(r.hold_evidence.is_empty(), "fast {fast}: {r:?}");
            }
        })
        .unwrap();
    }
}

/// `w` is driven by a sensor: D53 lets a proposal for `w` steer only `w`, so
/// a program may branch on `w` only when `w` does not come from the AI.
#[test]
fn a_program_reads_zero_after_a_stop() {
    let src = "hun 0\nrobot r {\n  joints: w: rad/s, p: rad\n  sensors: cmd: rad/s\n  limits: w: -2.0rad/s..2.0rad/s, p: -1.0rad..1.0rad\n  hold: keep\n  reflex c() -> rad {\n    deadline 10.0s\n    if present(sense cmd) { if sense cmd > 0.0rad/s { set w = guard(sense cmd, w) } }\n    if present(w) { if w > 0.5rad/s { set p = guard(0.3rad, p) } else { set p = guard(-0.3rad, p) } }\n    return 0.0rad\n  }\n  think t() -> dimensionless {\n    deadline 10.0s\n    return 0.0\n  }\n  main { print(0) }\n}\n";
    let mut k = SafetyCore::load(src).unwrap().open(&[]).unwrap();
    let r = k.step(&StepInput::new().sense("cmd", 1.5));
    assert_eq!((value(&r, "w"), value(&r, "p")), (Some(1.5), Some(0.3)), "{r:?}");
    // The silent round still reads 1.5: the speed is stopped when it ends.
    let r = k.step(&StepInput::new().sense("cmd", 0.0));
    assert_eq!((value(&r, "w"), value(&r, "p")), (Some(0.0), Some(0.3)), "{r:?}");
    let r = k.step(&StepInput::new().sense("cmd", 0.0));
    assert_eq!((value(&r, "w"), value(&r, "p")), (Some(0.0), Some(-0.3)), "{r:?}");
}

#[test]
fn a_speed_sent_every_second_round_alternates() {
    let mut k = SafetyCore::load(&prog("keep")).unwrap().open(&[]).unwrap();
    for round in 0..20 {
        let sent = round % 2 == 0;
        let r = k.step(&if sent { on().propose("w", 1.5) } else { on() });
        assert_eq!(value(&r, "w"), Some(if sent { 1.5 } else { 0.0 }), "round {round}: {r:?}");
        assert_eq!(r.verdict, Verdict::Accepted, "round {round}: {r:?}");
        assert_eq!(r.trap, None);
        assert_eq!(r.rejects_total, 0);
    }
}

#[test]
fn one_stopped_wheel_does_not_stop_the_other() {
    let src = "hun 0\nrobot r {\n  joints: left: rad/s, right: rad/s\n  limits: left: -2.0rad/s..2.0rad/s, right: -2.0rad/s..2.0rad/s\n  hold: keep\n  reflex c() -> rad {\n    deadline 10.0s\n    if present(proposal_left) { set left = guard(unwrap_untrusted(proposal_left), left) }\n    if present(proposal_right) { set right = guard(unwrap_untrusted(proposal_right), right) }\n    return 0.0rad\n  }\n  think t() -> dimensionless {\n    deadline 10.0s\n    propose left = ai(\"left\")\n    propose right = ai(\"right\")\n    return 0.0\n  }\n  main { print(0) }\n}\n";
    let mut k = SafetyCore::load(src).unwrap().open(&[]).unwrap();
    k.step(&StepInput::new().propose("left", 1.0).propose("right", 1.5));
    let r = k.step(&StepInput::new().propose("right", 1.5));
    assert_eq!((value(&r, "left"), value(&r, "right")), (Some(0.0), Some(1.5)), "{r:?}");
    assert_eq!(r.hold_evidence, vec!["HOLD(speed) set to 0: left (no command released this round, D103)".to_string()]);
    assert_eq!(outcome(&r, "right"), &JointOutcome::Commanded { from_ai: true });
}

// ---- properties over random programs ----

struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn chance(&mut self, p: f64) -> bool {
        self.f() < p
    }
    fn below(&mut self, n: usize) -> usize {
        (self.f() * n as f64) as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    /// As `policy compile` writes it: the fast path.
    Policy,
    /// Engine only: a `set` can be skipped, a round can trap or be late.
    Gated,
    /// Engine only: a skipped `set`, a trap, and a keep-out zone on `j`.
    Zones,
}

struct Joint {
    name: String,
    unit: &'static str,
    lo: f64,
    hi: f64,
    cap: Option<f64>,
    /// The gate sensor this joint's `set` needs, if any.
    gate: Option<usize>,
    /// The `set` is skipped when `skip` is this or more (engine shapes).
    skip_at: f64,
}

struct Robot {
    shape: Shape,
    zero: bool,
    joints: Vec<Joint>,
    source: String,
}

fn robot(rng: &mut Rng, shape: Shape) -> Robot {
    let zero = shape != Shape::Zones && rng.chance(0.5);
    let mut joints = Vec::new();
    let speeds = 1 + rng.below(3);
    let positions = 1 + rng.below(2);
    for i in 0..speeds + positions {
        let speed = i < speeds;
        let unit = if speed { ["rad/s", "m/s", "rad/s2", "N/s"][rng.below(4)] } else { ["rad", "m"][rng.below(2)] };
        let (lo, hi) = (-((1 + rng.below(6)) as f64) / 2.0, (1 + rng.below(6)) as f64 / 2.0);
        // A speed joint may have a cap that covers its farther limit.
        let cap = if speed { [1.0, 1.5][rng.below(2)] * hi.max(-lo) } else { 0.25 };
        let cap = rng.chance(0.4).then_some(cap);
        let gate = rng.chance(0.6).then(|| rng.below(2));
        let name = format!("{}{i}", if speed { "v" } else { "p" });
        joints.push(Joint { name, unit, lo, hi, cap, gate, skip_at: 1.5 + rng.below(3) as f64 });
    }
    // Declaration order is random.
    for i in (1..joints.len()).rev() {
        joints.swap(i, rng.below(i + 1));
    }
    if shape == Shape::Zones {
        joints.insert(0, Joint { name: "j".into(), unit: "rad", lo: -3.0, hi: 3.0, cap: Some(0.5), gate: None, skip_at: 9.0 });
    }
    let list = |f: &dyn Fn(&Joint) -> String| joints.iter().map(f).collect::<Vec<_>>().join(", ");
    let mut s = format!("hun 0\nrobot r {{\n  joints: {}\n", list(&|j| format!("{}: {}", j.name, j.unit)));
    s += "  sensors: g0: N, g1: N";
    s += if shape == Shape::Policy { "\n" } else { ", skip: N, bad: rad, heavy: N\n" };
    s += &format!("  limits: {}\n", list(&|j| format!("{}: {:?}{u}..{:?}{u}", j.name, j.lo, j.hi, u = j.unit)));
    let capped: Vec<String> = joints.iter().filter_map(|j| j.cap.map(|c| format!("{}: {c:?}{}", j.name, j.unit))).collect();
    if !capped.is_empty() {
        s += &format!("  ratelimits: {}\n", capped.join(", "));
    }
    if shape == Shape::Zones {
        s += &ZONES[ZONES.find("  chain:").unwrap()..ZONES.find("  hold:").unwrap()];
    }
    s += &format!("  hold: {}\n", if zero { "zero" } else { "keep" });
    if shape != Shape::Policy {
        s += "  fn f(x: rad) -> rad {\n    return f(x)\n  }\n";
    }
    s += "  reflex enforce() -> dimensionless {\n";
    s += match shape {
        Shape::Policy => "    deadline 0.002s\n",
        Shape::Gated => "    deadline 0.01s\n    if present(sense heavy) { if sense heavy > 0.5N { for i in 0..<2000000 { let x = 0.001rad } } }\n",
        Shape::Zones => "    deadline 10.0s\n",
    };
    for j in &joints {
        let n = &j.name;
        let mut set = format!("if present(proposal_{n}) {{ set {n} = guard(unwrap_untrusted(proposal_{n}), {n}) }}");
        if let Some(g) = j.gate {
            set = format!("if present(sense g{g}) {{ {set} }}");
        }
        if shape != Shape::Policy {
            set = format!("if present(sense skip) {{ if sense skip < {:?}N {{ {set} }} }}", j.skip_at);
        }
        s += &format!("    {set}\n");
    }
    if shape != Shape::Policy {
        s += "    if present(sense bad) { if sense bad > 0.5rad { let y = f(0.0rad) } }\n";
    }
    s += "    return 0.0\n  }\n  think accept() -> dimensionless {\n    deadline 0.1s\n";
    for j in &joints {
        s += &format!("    propose {0} = ai(\"{0}\")\n", j.name);
    }
    s += "    return 0.0\n  }\n  main { print(0) }\n}\n";
    Robot { shape, zero, joints, source: s }
}

/// One random round: most are clean, the rest mix the causes.
fn random_round(rng: &mut Rng, robot: &Robot, now: &BTreeMap<String, f64>) -> (BTreeMap<String, f64>, BTreeMap<String, f64>) {
    let mut ai = BTreeMap::new();
    let silent = rng.chance(0.1);
    for j in &robot.joints {
        if silent || rng.chance(0.1) {
            continue;
        }
        let at = now.get(&j.name).copied().unwrap_or(0.0);
        let v = if rng.chance(0.02) {
            f64::NAN
        } else if rng.chance(0.03) {
            j.hi + 1.0
        } else if let Some(cap) = j.cap {
            (at + cap * (2.0 * rng.f() - 1.0) * 0.99).clamp(j.lo, j.hi)
        } else {
            j.lo + (j.hi - j.lo) * rng.f()
        };
        ai.insert(j.name.clone(), v);
    }
    let mut sensors = BTreeMap::new();
    for g in ["g0", "g1"] {
        if rng.chance(0.93) {
            sensors.insert(g.to_string(), 0.0);
        }
    }
    if robot.shape != Shape::Policy {
        sensors.insert("skip".to_string(), 4.0 * rng.f());
        sensors.insert("bad".to_string(), if rng.chance(0.01) { 1.0 } else { 0.0 });
        sensors.insert("heavy".to_string(), if robot.shape == Shape::Gated && rng.chance(0.01) { 1.0 } else { 0.0 });
    }
    (ai, sensors)
}

#[test]
fn no_command_ever_leaves_its_limits() {
    let mut rng = Rng(0x0D10_3D10_3D10_3D10);
    // Rounds in which each cause met a speed that was not 0.
    let mut seen: BTreeMap<&str, u32> =
        ["silence", "missing sensor", "NaN", "out of range", "skipped set", "late round", "trap", "keep-out refusal"].into_iter().map(|c| (c, 0)).collect();
    for n in 0..200 {
        let shape = [Shape::Policy, Shape::Policy, Shape::Gated, Shape::Zones][n % 4];
        let robot = robot(&mut rng, shape);
        let core = SafetyCore::load(&robot.source).unwrap_or_else(|e| panic!("program {n}: {e}\n{}", robot.source));
        assert_eq!(core.uses_fast_path(), shape == Shape::Policy, "program {n}\n{}", robot.source);
        // Every capped joint needs a seed.
        let seeds: Vec<(&str, f64)> = robot.joints.iter().filter(|j| j.cap.is_some()).map(|j| (j.name.as_str(), 0.0)).collect();
        core.run_inline(&seeds, |k| {
            let mut held = false;
            for round in 0..100 {
                if held && rng.chance(0.3) {
                    k.reopen(&seeds).unwrap();
                    held = false;
                }
                let before: BTreeMap<String, f64> = k.commands().into_iter().map(|c| (c.joint, c.value)).collect();
                let (ai, sensors) = random_round(&mut rng, &robot, &before);
                let input = ai.iter().fold(StepInput::new(), |i, (j, v)| i.propose(j, *v));
                let input = sensors.iter().fold(input, |i, (s, v)| i.sense(s, *v));
                let r = k.step(&input);
                let at = |what: &str| format!("program {n} round {round}: {what}\n{r:?}\nbefore {before:?}\n{}", robot.source);
                let trapped = r.verdict == Verdict::Held;
                let late = r.deadline_miss.iter().any(|m| m == "reflex");
                let mut moving = false;
                let mut skipped = false;
                for j in &robot.joints {
                    let now = value(&r, &j.name);
                    let was = before.get(&j.name).copied();
                    // A trap releases nothing, whatever a snapshot says.
                    let commanded = !trapped && matches!(outcome(&r, &j.name), JointOutcome::Commanded { .. });
                    if let Some(v) = now {
                        assert!(v.is_finite() && v >= j.lo && v <= j.hi, "{}", at(&format!("{} = {v} leaves its limits", j.name)));
                    }
                    // No round moves a capped joint past its cap, a stop
                    // included (with the tolerance of D38.1).
                    if let (Some(cap), Some(was), Some(now)) = (j.cap, was, now) {
                        assert!((now - was).abs() <= cap + (cap * 1e-9 + 1e-12), "{}", at(&format!("{} went from {was} to {now} past its cap", j.name)));
                    }
                    if commanded {
                        assert_eq!(now, ai.get(&j.name).copied(), "{}", at(&format!("{} is not its proposal", j.name)));
                    }
                    if j.unit.contains("/s") {
                        assert!(commanded || now.is_none_or(|v| v == 0.0), "{}", at(&format!("speed {} stands with no command", j.name)));
                        // The same without the engine's own outcome: these
                        // rounds cannot have released a command for it.
                        let refused = r.reject_reasons.iter().any(|x| x.contains("keep-out"));
                        if late || trapped || refused || !ai.contains_key(&j.name) {
                            assert!(now.is_none_or(|v| v == 0.0), "{}", at(&format!("speed {} stands after a round that released nothing for it", j.name)));
                        }
                        moving |= was.is_some_and(|v| v != 0.0);
                        // It had a proposal and nothing but the program's
                        // own `skip` test can have passed it over.
                        skipped |= shape != Shape::Policy
                            && ai.contains_key(&j.name)
                            && sensors["skip"] >= j.skip_at
                            && !commanded;
                    } else if now != was && !commanded {
                        assert!(robot.zero && j.cap.is_none() && now == Some(0.0), "{}", at(&format!("position {} moved with no command", j.name)));
                    }
                }
                let new_trap = trapped && !held;
                held = trapped;
                if !moving {
                    continue;
                }
                let rejected = |what: &str| r.reject_reasons.iter().any(|x| x.contains(what));
                let missing = r.hold_evidence.iter().any(|h| h.contains("(missing sensor)"));
                for (cause, met) in [
                    ("silence", ai.is_empty() && !missing && !late && !trapped),
                    ("missing sensor", missing),
                    ("NaN", rejected("not finite")),
                    ("out of range", rejected("out of range")),
                    ("skipped set", skipped && !late && !trapped),
                    ("late round", late),
                    ("trap", new_trap),
                    ("keep-out refusal", rejected("keep-out")),
                ] {
                    *seen.get_mut(cause).unwrap() += u32::from(met);
                }
            }
        })
        .unwrap();
    }
    eprintln!("rounds in which a cause met a moving speed: {seen:?}");
    assert!(seen.values().all(|&c| c > 0), "a cause never occurred: {seen:?}");
}

/// `hold: zero` does not touch a capped joint (D39), so there an accepted set
/// stands after a later reject under both holds; the next silent round stops it.
#[test]
fn an_accepted_set_of_a_capped_speed_survives_a_later_reject() {
    for hold in ["keep", "zero"] {
        let src = format!("hun 0\nrobot p {{\n  joints: w: rad/s\n  sensors: x: rad/s, y: rad/s\n  limits: w: -2.0rad/s..2.0rad/s\n  ratelimits: w: 2.0rad/s\n  hold: {hold}\n  reflex e() -> dimensionless {{\n    deadline 10.0s\n    if present(sense x) {{ set w = guard(sense x, w) }}\n    if present(sense y) {{ set w = guard(sense y, w) }}\n    return 0.0\n  }}\n  think a() -> dimensionless {{\n    deadline 10.0s\n    return 0.0\n  }}\n  main {{ print(0) }}\n}}\n");
        let mut k = SafetyCore::load(&src).unwrap().open(&[("w", 0.0)]).unwrap();
        let o = k.step(&StepInput::new().sense("x", 1.0).sense("y", 9.0));
        assert_eq!((value(&o, "w"), o.verdict), (Some(1.0), Verdict::Rejected), "{hold}");
        assert_eq!(value(&k.step(&StepInput::new()), "w"), Some(0.0), "{hold}");
    }
}
