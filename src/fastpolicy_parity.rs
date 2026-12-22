//! D100: the policy fast path (`src/fastpolicy.rs`) must decide every
//! step exactly as the engine does. The engine (typed API, inline mode,
//! `SafetyCore::reference_engine`) is the reference: each step's whole
//! `StepReport` must be equal, field by field (verdict, per-joint outcomes
//! with reasons, commands, reject reasons, trap, hold evidence, missing and
//! non-finite sensors, unknown inputs, totals, deadline misses), on every
//! path the fast path serves: the typed API inline and in worker mode, and
//! the slot API. The C ABI JSON and the raw `Session` are compared in
//! `src/ffi.rs` (`fast_path_parity`); that a program written by
//! `hun-interp policy compile` takes the fast path, in `tests/fastpolicy_cli.rs`.
//!
//! Policies: the 22 D2 hazard tasks written by `measure/policy/policy.py`
//! (fixtures/d2), the repo's policy files compiled by `hun-interp policy
//! compile`, and generated policies. Inputs: the parity_policy.py value
//! pools plus adversarial values (ulps around limits and caps, -0.0,
//! subnormals, f64::MAX, NaN with either sign, infinities).
//!
//! FASTPOLICY_CASES (default 200, 40 in a debug build) sets cases per
//! policy, FASTPOLICY_SEED the generator seed, FASTPOLICY_POLICIES (default
//! 60, 15 in a debug build) how many policies are generated. Late rounds
//! (D86) and their traps are forced through `force_late_for_test`, which
//! exists only in this crate's test build. A long run:
//! `FASTPOLICY_CASES=2000 FASTPOLICY_POLICIES=300 cargo test --release --lib fastpolicy_parity -- --test-threads 1 --nocapture`

use crate::fastpolicy::FastPolicy;
use crate::safety::{SafetyCore, StepInput};
use std::path::Path;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn f(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn pick<T: Copy>(&mut self, v: &[T]) -> T {
        v[self.below(v.len())]
    }
}

/// How many times a case that met a real (not forced) deadline miss is run
/// again with the same inputs before it is counted as not compared:
/// `FASTPOLICY_TRIES`, default 5. `FASTPOLICY_TRIES=1` stops at the first
/// real miss, which shows how often each path misses (the misses are
/// printed in the order engine inline, fast inline, slot API, fast worker,
/// engine worker).
fn tries() -> u64 {
    std::env::var("FASTPOLICY_TRIES").ok().and_then(|v| v.parse().ok()).unwrap_or(5).max(1)
}

/// `default` in a release build, `default / 5` in a debug build (the
/// gate runs `cargo test` unoptimized).
fn env_num(name: &str, default: u64) -> u64 {
    let default = if cfg!(debug_assertions) { (default / 5).max(1) } else { default };
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn rate_eps(cap: f64) -> f64 {
    cap.abs() * 1e-9 + 1e-12
}

/// Candidate commands for one joint: parity_policy.py's pool, then
/// adversarial values.
fn pool(lo: f64, hi: f64, cap: Option<f64>, pos: Option<f64>) -> Vec<f64> {
    let span = hi - lo;
    let mut v = vec![
        lo, hi, (lo + hi) / 2.0, lo - span * 1e-6 - 1e-9, hi + span * 1e-6 + 1e-9,
        lo + span * 0.25, hi - span * 0.25, hi + span, f64::NAN, f64::INFINITY, f64::NEG_INFINITY,
    ];
    if let (Some(cap), Some(pos)) = (cap, pos) {
        for d in [cap, -cap, cap * 0.5, -cap * 0.5, cap * 1.0000001, -cap * 1.01, cap * 3.0] {
            v.push((pos + d).max(lo - span).min(hi + span));
        }
        let e = cap + rate_eps(cap);
        for d in [e, -e] {
            let x = pos + d;
            v.extend([x, x.next_up(), x.next_down()]);
        }
        v.push(pos);
    }
    v.extend([
        lo.next_down(), lo.next_up(), hi.next_up(), hi.next_down(), 0.0, -0.0, 5e-324, -5e-324,
        f64::MAX, f64::MIN, -f64::NAN, f64::from_bits(0x7ff8_0000_0000_0001),
    ]);
    v
}

fn sensor_value(rng: &mut Rng) -> Option<f64> {
    let r = rng.f();
    if r < 0.15 {
        return None;
    }
    if r < 0.22 {
        return Some(rng.pick(&[f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -f64::NAN]));
    }
    Some(rng.pick(&[0.0, 1.0, -1.0, 0.5, 5.0, 100.0, -0.0, 5e-324, f64::MAX]))
}

/// Runs `cases` random cases of up to `max_rounds` rounds on `src`, engine
/// against fast path. Returns the number of steps compared.
fn parity(src: &str, seeds: &[(String, f64)], cases: u64, max_rounds: usize, rng: &mut Rng, label: &str) -> u64 {
    parity_with(src, seeds, cases, max_rounds, rng, label, 0.0, false)
}

/// The same inputs go to every path, and each step's whole `StepReport`
/// must equal the reference's (the engine, inline mode):
/// - the fast path through the typed API, inline mode (`SafetyCore::run_inline`),
/// - the slot API (`FastController::step` + `render`),
/// - with `workers`, the fast path and the engine through worker-mode
///   controllers (`SafetyCore::open`).
///
/// `late`: chance that a round's think or reflex is made late on every path
/// (`force_late_for_test`, which exists only in the test build), with runs of late
/// reflexes long enough to reach the 10-in-a-row trap.
#[allow(clippy::too_many_arguments)]
fn parity_with(src: &str, seeds: &[(String, f64)], cases: u64, max_rounds: usize, rng: &mut Rng, label: &str, late: f64, workers: bool) -> u64 {
    let fp = FastPolicy::recognize(src).unwrap_or_else(|| panic!("{label}: not recognized as a policy program"));
    let core = SafetyCore::load(src).unwrap_or_else(|e| panic!("{label}: engine refuses: {e}"));
    assert!(core.uses_fast_path(), "{label}: SafetyCore does not take the fast path");
    let reference = core.reference_engine();
    assert!(!reference.uses_fast_path());
    let seed_refs: Vec<(&str, f64)> = seeds.iter().map(|(j, v)| (j.as_str(), *v)).collect();
    let joints: Vec<(String, f64, f64, Option<f64>)> =
        core.joints().iter().map(|j| (j.name.clone(), j.limits.0, j.limits.1, j.rate_limit)).collect();
    let sensors: Vec<String> = core.sensors().iter().map(|s| s.name.clone()).collect();
    let mut steps = 0u64;
    let skips_before = TIMING_SKIPS.load(std::sync::atomic::Ordering::Relaxed);
    let seed0 = rng.next();
    let mut local = Rng(seed0 | 1);
    reference
        .run_inline(&seed_refs, |rctl| {
            assert!(!rctl.uses_fast_path());
            core.run_inline(&seed_refs, |fctl| {
                assert!(fctl.uses_fast_path(), "{label}: inline controller not on the fast path");
                for case in 0..cases {
                    // A case whose inputs were cut short by a real (not
                    // forced) deadline miss runs again from the start with
                    // the same inputs, up to `tries()` times (5 by default), before it is counted
                    // as not compared: an unoptimized build under parallel
                    // tests can miss 2 ms now and then.
                    let case_seed = local.next() | 1;
                    let mut attempt = 0;
                    'attempt: loop {
                    let mut local = Rng(case_seed);
                    if case > 0 || attempt > 0 {
                        rctl.reopen(&seed_refs).expect("reopen");
                        fctl.reopen(&seed_refs).expect("reopen");
                    }
                    let mut slot = fp.open(&seed_refs).expect("fast open");
                    let mut wk = workers.then(|| {
                        let f = core.open(&seed_refs).expect("worker open");
                        let r = reference.open(&seed_refs).expect("worker open");
                        assert!(f.uses_fast_path() && !r.uses_fast_path());
                        (f, r)
                    });
                    let rounds = 1 + local.below(max_rounds);
                    let mut trace: Vec<String> = Vec::new();
                    let mut burst = 0usize;
                    for round in 0..rounds {
                        let (mut lt, mut lr) = (false, false);
                        if late > 0.0 {
                            if burst == 0 && local.f() < late / 4.0 {
                                burst = 8 + local.below(5);
                            }
                            lr = burst > 0 || local.f() < late;
                            burst = burst.saturating_sub(1);
                            lt = local.f() < late / 2.0;
                        }
                                                {
                            rctl.force_late_for_test(lt, lr);
                            fctl.force_late_for_test(lt, lr);
                            slot.force_late_for_test(lt, lr);
                            if let Some((f, r)) = wk.as_mut() {
                                f.force_late_for_test(lt, lr);
                                r.force_late_for_test(lt, lr);
                            }
                        }
                        let pos: Vec<Option<f64>> = joints.iter().map(|(n, ..)| rctl.commands().iter().find(|c| &c.joint == n).map(|c| c.value)).collect();
                        let mut input = StepInput::new();
                        let mut props: Vec<Option<f64>> = vec![None; joints.len()];
                        for (i, (n, lo, hi, cap)) in joints.iter().enumerate() {
                            if local.f() < 0.75 {
                                let x = local.pick(&pool(*lo, *hi, *cap, pos[i]));
                                props[i] = Some(x);
                                input = input.propose(n, x);
                            }
                        }
                        let mut sens: Vec<Option<f64>> = vec![None; sensors.len()];
                        for (i, s) in sensors.iter().enumerate() {
                            sens[i] = sensor_value(&mut local);
                            input = input.sense_opt(s, sens[i]);
                        }
                        // Names the program does not declare: reported, not used.
                        let unknown = local.f() < 0.05;
                        let mut typed = input.clone();
                        if unknown {
                            typed = typed.propose("no_such_joint", 0.1).sense("no_such_sensor", 1.0);
                        }
                        trace.push(format!("{props:?} {sens:?} unknown {unknown} late think {lt} reflex {lr}"));
                        // A trapped session answers its trap's report again, deadline
                        // misses included, so only a live session's misses are checked.
                        let was_held = rctl.is_held();
                        let want = rctl.step(&typed);
                        let got_inline = fctl.step(&typed);
                        slot.step(&props, &sens).expect("one slot per joint and sensor");
                        let mut got_slot = slot.render();
                        if unknown {
                            // The slot API takes no names, so it has none to report.
                            got_slot = with_unknown(got_slot, &want);
                        }
                        let got_workers = wk.as_mut().map(|(f, r)| (f.step(&typed), r.step(&typed)));
                        // A real deadline miss (wall time, not forced) on any path
                        // is not a decision to compare: the rule is the same, the
                        // measured time is not. Such a case stops here and is counted.
                        let forced: Vec<String> = [("think", lt), ("reflex", lr)].iter().filter(|x| x.1).map(|x| x.0.to_string()).collect();
                        let mut misses = vec![&want.deadline_miss, &got_inline.deadline_miss, &got_slot.deadline_miss];
                        if let Some((f, r)) = &got_workers {
                            misses.push(&f.deadline_miss);
                            misses.push(&r.deadline_miss);
                        }
                        if !was_held && misses.iter().any(|m| **m != forced) {
                            attempt += 1;
                            if attempt < tries() {
                                continue 'attempt;
                            }
                            TIMING_SKIPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            eprintln!("{label}: case {case} round {round}: a real deadline miss ({misses:?}, forced {forced:?}) in {} runs; case not compared further", tries());
                            break;
                        }
                        assert_eq!(got_inline, want, "{label} case {case} round {round}: typed API (inline) fast path differs\ntrace: {trace:#?}");
                        assert_eq!(got_slot, want, "{label} case {case} round {round}: slot API differs\ntrace: {trace:#?}");
                        if let Some((f, r)) = got_workers {
                            assert_eq!(r, want, "{label} case {case} round {round}: engine worker differs from engine inline\ntrace: {trace:#?}");
                            assert_eq!(f, want, "{label} case {case} round {round}: typed API (worker) fast path differs\ntrace: {trace:#?}");
                        }
                        steps += 1;
                        note_coverage(&want);
                    }
                    break 'attempt;
                    }
                }
            })
            .expect("fast inline opens");
        })
        .expect("engine opens");
    // A real deadline miss stops a case uncompared; more than 1 in 20 cases
    // means the machine is too loaded for this run to show anything.
    let skips = TIMING_SKIPS.load(std::sync::atomic::Ordering::Relaxed) - skips_before;
    assert!(skips * 20 <= cases.max(20), "{label}: {skips} of {cases} cases stopped by a real deadline miss; rerun on a quieter machine");
    steps
}

/// `got` with the reference's `unknown_inputs`, when only that may differ.
fn with_unknown(got: crate::safety::StepReport, want: &crate::safety::StepReport) -> crate::safety::StepReport {
    let mut g = got;
    g.unknown_inputs = want.unknown_inputs.clone();
    g
}

static TIMING_SKIPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static COVERAGE: std::sync::Mutex<std::collections::BTreeMap<String, u64>> = std::sync::Mutex::new(std::collections::BTreeMap::new());

fn note_coverage(r: &crate::safety::StepReport) {
    let mut c = COVERAGE.lock().unwrap();
    let mut add = |k: String| *c.entry(k).or_insert(0) += 1;
    add(format!("verdict {:?}", r.verdict));
    for x in &r.reject_reasons {
        let kind = if x.contains("not finite") { "not finite" } else if x.contains("ratelimit") { "ratelimit" } else if x.contains("out of range") { "out of range" } else { "other" };
        add(format!("reject: {kind}"));
    }
    for h in &r.hold_evidence {
        if h.starts_with("HOLD(speed)") {
            add("speed joint set to 0".into());
            continue;
        }
        let policy = if h.starts_with("HOLD(zero)") { "zero" } else { "keep" };
        let kind = if h.contains("(reflex overrun; set to 0") { "reflex overrun, a speed joint set to 0" }
            else if h.contains("(reflex overrun)") { "reflex overrun" }
            else if h.contains("(missing sensor)") { "missing sensor" }
            else if h.contains("(reject)") { "reject" }
            else { "trap snapshot" };
        add(format!("hold line {policy}: {kind}"));
    }
    if let Some(t) = &r.trap {
        add(format!("trap: {}", if t.contains("10x") { "10 late reflexes in a row" } else if t.contains("cannot be set to 0") { "speed joint cannot be stopped" } else { t.as_str() }));
    }
    if r.deadline_miss.iter().any(|d| d == "think") { add("late think".into()); }
    if r.deadline_miss.iter().any(|d| d == "reflex") { add("late reflex".into()); }
    if !r.nonfinite_sensors.is_empty() { add("step with a non-finite sensor".into()); }
    if !r.missing_sensors.is_empty() { add("step with a missing sensor".into()); }
    for o in &r.outcomes {
        add(format!("joint outcome {}", match &o.outcome { crate::safety::JointOutcome::Commanded { .. } => "Commanded".to_string(), crate::safety::JointOutcome::Held { reason } => format!("Held ({reason})"), crate::safety::JointOutcome::Rejected { .. } => "Rejected".to_string(), _ => "Unchanged".to_string() }));
    }
}

#[test]
fn zz_print_coverage() {
    // Runs last with --test-threads 1 (name order); prints what the
    // parity tests above covered in this process.
    eprintln!("cases stopped by a real (not forced) deadline miss: {}", TIMING_SKIPS.load(std::sync::atomic::Ordering::Relaxed));
    for (k, v) in COVERAGE.lock().unwrap().iter() {
        eprintln!("coverage {v:9} {k}");
    }
}

fn d2_dir() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fastpolicy_fixtures/d2"))
}

/// (task id, program, seeds)
type Policy = (String, String, Vec<(String, f64)>);

fn d2_policies() -> Vec<Policy> {
    let mut names: Vec<String> = std::fs::read_dir(d2_dir())
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".hun").map(str::to_string))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|id| {
            let src = std::fs::read_to_string(d2_dir().join(format!("{id}.hun"))).unwrap();
            let seeds = std::fs::read_to_string(d2_dir().join(format!("{id}.seeds")))
                .unwrap()
                .lines()
                .map(|l| {
                    let (j, v) = l.split_once('=').unwrap();
                    (j.to_string(), v.parse::<f64>().unwrap())
                })
                .collect();
            (id, src, seeds)
        })
        .collect()
}

#[test]
fn recognizes_all_22_d2_policies() {
    let all = d2_policies();
    assert_eq!(all.len(), 22);
    for (id, src, _) in &all {
        assert!(FastPolicy::recognize(src).is_some(), "{id} not recognized");
    }
}

/// Anything that is not exactly the policy shape goes to the engine.
#[test]
fn falls_back_on_anything_else() {
    let (_, base, _) = d2_policies().into_iter().find(|(id, ..)| id == "P01").unwrap();
    let variants: Vec<(&str, String)> = vec![
        ("comment", base.replacen("hun 0\n", "hun 0\n// note\n", 1)),
        ("other number spelling", base.replace("-1.0rad", "-1.00rad")),
        ("reflex deadline", base.replace("deadline 0.002s", "deadline 0.003s")),
        ("think deadline", base.replace("deadline 0.1s", "deadline 0.2s")),
        ("min_period", base.replace("  hold: keep\n", "  hold: keep\n  min_period: 0.01s\n")),
        ("extra print", base.replace("    return 0.0\n  }\n  think", "    print(1)\n    return 0.0\n  }\n  think")),
        ("main", base.replace("main { print(0) }", "main { print(1) }")),
        ("no trailing newline", base.trim_end().to_string()),
        ("CRLF", base.replace('\n', "\r\n")),
        ("guard swapped joint order", {
            let a = "    if present(proposal_wrist) { set wrist = guard(unwrap_untrusted(proposal_wrist), wrist) }\n";
            let b = "    if present(sense finger_force) { if present(proposal_finger) { set finger = guard(unwrap_untrusted(proposal_finger), finger) } }\n";
            base.replace(&format!("{a}{b}"), &format!("{b}{a}"))
        }),
        ("sensor check inside the proposal check", base.replace("if present(sense finger_force) { if present(proposal_finger) { set finger = guard(unwrap_untrusted(proposal_finger), finger) } }", "if present(proposal_finger) { if present(sense finger_force) { set finger = guard(unwrap_untrusted(proposal_finger), finger) } }")),
        ("else branch", base.replace("if present(sense finger_force) { if present(proposal_finger) { set finger = guard(unwrap_untrusted(proposal_finger), finger) } }", "if present(sense finger_force) { if present(proposal_finger) { set finger = guard(unwrap_untrusted(proposal_finger), finger) } } else { set finger = guard(0.0m, finger) }")),
        ("two sets", base.replace("set wrist = guard(unwrap_untrusted(proposal_wrist), wrist) }", "set wrist = guard(unwrap_untrusted(proposal_wrist), wrist)\n set wrist = guard(0.0rad, wrist) }")),
        ("plain value", base.replace("set wrist = guard(unwrap_untrusted(proposal_wrist), wrist)", "set wrist = guard(0.5rad, wrist)")),
    ];
    for (what, src) in variants {
        assert_ne!(src, base, "variant '{what}' did not change the program");
        assert!(FastPolicy::recognize(&src).is_none(), "variant '{what}' was taken by the fast path:\n{src}");
    }
}

#[test]
fn parity_d2_policies() {
    let cases = env_num("FASTPOLICY_CASES", 200);
    let mut rng = Rng(env_num("FASTPOLICY_SEED", 1) * 2 + 1);
    let mut steps = 0;
    for (id, src, seeds) in d2_policies() {
        steps += parity(&src, &seeds, cases, 8, &mut rng, &id);
    }
    eprintln!("parity_d2_policies: 22 policies, {} cases, {steps} steps, 0 differ", 22 * cases);
}

/// The policy text as `policy compile` writes it (src/policy.rs `to_hun`),
/// written here again so a mismatch with the recognizer's writer shows.
fn number(x: f64) -> String {
    let text = format!("{x:?}");
    match text.split_once('e') {
        None => text,
        Some((digits, exponent)) => {
            let (sign, exponent) = match exponent.strip_prefix('-') {
                Some(e) => ('-', e),
                None => ('+', exponent),
            };
            format!("{digits}e{sign}{exponent:0>2}")
        }
    }
}

struct GenJoint {
    name: String,
    unit: &'static str,
    lo: f64,
    hi: f64,
    cap: Option<f64>,
    requires: Vec<String>,
}

fn write_policy(name: &str, hold: &str, sensors: &[(String, &str)], joints: &[GenJoint]) -> String {
    let mut out = format!("hun 0\nrobot {name} {{\n");
    out += &format!("  joints: {}\n", joints.iter().map(|j| format!("{}: {}", j.name, j.unit)).collect::<Vec<_>>().join(", "));
    if !sensors.is_empty() {
        out += &format!("  sensors: {}\n", sensors.iter().map(|(s, u)| format!("{s}: {u}")).collect::<Vec<_>>().join(", "));
    }
    out += &format!(
        "  limits: {}\n",
        joints.iter().map(|j| format!("{}: {}{u}..{}{u}", j.name, number(j.lo), number(j.hi), u = j.unit)).collect::<Vec<_>>().join(", ")
    );
    let capped: Vec<String> = joints.iter().filter_map(|j| j.cap.map(|c| format!("{}: {}{}", j.name, number(c), j.unit))).collect();
    if !capped.is_empty() {
        out += &format!("  ratelimits: {}\n", capped.join(", "));
    }
    out += &format!("  hold: {hold}\n  reflex enforce() -> dimensionless {{\n    deadline 0.002s\n");
    for j in joints {
        let n = &j.name;
        let mut c = format!("if present(proposal_{n}) {{ set {n} = guard(unwrap_untrusted(proposal_{n}), {n}) }}");
        for s in j.requires.iter().rev() {
            c = format!("if present(sense {s}) {{ {c} }}");
        }
        out += &format!("    {c}\n");
    }
    out += "    return 0.0\n  }\n  think accept() -> dimensionless {\n    deadline 0.1s\n";
    for j in joints {
        out += &format!("    propose {0} = ai(\"{0}\")\n", j.name);
    }
    out += "    return 0.0\n  }\n  main { print(0) }\n}\n";
    out
}

fn random_bound(rng: &mut Rng) -> f64 {
    let mag = rng.pick(&[1e-3, 0.04, 0.1, 1.0, 2.5, 10.0, 250.0, 1e6]);
    let x = (rng.f() * 2.0 - 1.0) * mag;
    if rng.f() < 0.3 { (x * 100.0).round() / 100.0 } else { x }
}

#[test]
fn parity_generated_policies() {
    let n_policies = env_num("FASTPOLICY_POLICIES", 60);
    let cases = env_num("FASTPOLICY_CASES", 200) / 2;
    let mut rng = Rng(env_num("FASTPOLICY_SEED", 1) * 7919 + 3);
    let units = ["rad", "m", "rad/s", "m/s", "N", "deg", "mm", "kg"];
    let (mut tried, mut used, mut steps) = (0, 0, 0);
    while used < n_policies {
        tried += 1;
        let n_sensors = rng.below(6);
        let sensors: Vec<(String, &str)> = (0..n_sensors)
            .map(|i| (format!("s{i}"), rng.pick(&["N", "rad", "dimensionless", "m/s"])))
            .collect();
        let hold = if rng.f() < 0.5 { "keep" } else { "zero" };
        let n_joints = 1 + rng.below(8);
        let mut joints = Vec::new();
        for i in 0..n_joints {
            let (mut lo, mut hi) = (random_bound(&mut rng), random_bound(&mut rng));
            if lo > hi {
                std::mem::swap(&mut lo, &mut hi);
            }
            if lo == hi {
                hi = lo + 1.0;
            }
            if rng.f() < 0.4 && !(lo <= 0.0 && 0.0 <= hi) {
                lo = -lo.abs();
                hi = hi.abs().max(lo.abs() * 0.5 + 0.01);
            }
            let cap = (rng.f() < 0.5).then(|| ((hi - lo) * rng.pick(&[0.01, 0.1, 0.3, 1.0])).max(1e-6));
            let mut requires: Vec<String> = sensors.iter().filter(|_| rng.f() < 0.35).map(|(s, _)| s.clone()).collect();
            if requires.len() > 1 && rng.f() < 0.5 {
                requires.reverse();
            }
            joints.push(GenJoint { name: format!("j{i}"), unit: rng.pick(&units), lo, hi, cap, requires });
        }
        let src = write_policy(&format!("g{tried}"), hold, &sensors, &joints);
        if SafetyCore::load(&src).is_err() {
            // The engine refuses it (for example hold: zero with 0 outside
            // an uncapped joint's limits); then the fast path must too.
            assert!(FastPolicy::recognize(&src).is_none(), "fast path took a program the engine refuses:\n{src}");
            continue;
        }
        let mut seeds: Vec<(String, f64)> = Vec::new();
        for j in &joints {
            if j.cap.is_some() || rng.f() < 0.5 {
                let r = rng.f();
                let t = rng.pick(&[0.0, 0.5, 1.0, r]);
                seeds.push((j.name.clone(), (j.lo + (j.hi - j.lo) * t).clamp(j.lo, j.hi)));
            }
        }
        steps += parity(&src, &seeds, cases, 12, &mut rng, &format!("generated policy {tried}\n{src}"));
        used += 1;
    }
    eprintln!("parity_generated_policies: {used} policies ({tried} generated), {} cases, {steps} steps, 0 differ", used * cases);
}

/// Long sessions: state carried over many rounds (rate anchors, hold zero
/// after rejects, sensors coming and going).
#[test]
fn parity_long_sessions() {
    let mut rng = Rng(env_num("FASTPOLICY_SEED", 1) * 104729 + 11);
    let mut steps = 0;
    for (id, src, seeds) in d2_policies() {
        steps += parity(&src, &seeds, 5, 400, &mut rng, &format!("{id} long"));
    }
    eprintln!("parity_long_sessions: {steps} steps, 0 differ");
}

/// D86 and traps: late thinks and reflexes, and runs of late reflexes
/// that reach the 10-in-a-row trap, on the D2 policies and on generated
/// policies with speed joints (rad/s, m/s).
#[test]
fn parity_late_rounds_and_traps() {
    let cases = env_num("FASTPOLICY_CASES", 200);
    let mut rng = Rng(env_num("FASTPOLICY_SEED", 1) * 15485863 + 5);
    let mut steps = 0;
    for (id, src, seeds) in d2_policies() {
        steps += parity_with(&src, &seeds, cases / 2, 30, &mut rng, &format!("{id} late"), 0.2, false);
    }
    let units = ["rad/s", "m/s", "rad", "m"];
    let mut used = 0;
    let mut tried = 0;
    while used < 40 {
        tried += 1;
        let hold = if rng.f() < 0.5 { "keep" } else { "zero" };
        let sensors: Vec<(String, &str)> = (0..rng.below(3)).map(|i| (format!("s{i}"), "N")).collect();
        let mut joints = Vec::new();
        for i in 0..(1 + rng.below(5)) {
            let zero_inside = rng.f() < 0.6;
            let (lo, hi) = if zero_inside { (-1.0 - rng.f(), 1.0 + rng.f()) } else { (0.5, 2.0 + rng.f()) };
            let cap = (rng.f() < 0.4).then_some(0.25);
            let requires = sensors.iter().filter(|_| rng.f() < 0.4).map(|(s, _)| s.clone()).collect();
            joints.push(GenJoint { name: format!("v{i}"), unit: rng.pick(&units), lo, hi, cap, requires });
        }
        let src = write_policy(&format!("late{tried}"), hold, &sensors, &joints);
        if SafetyCore::load(&src).is_err() {
            assert!(FastPolicy::recognize(&src).is_none());
            continue;
        }
        let seeds: Vec<(String, f64)> = joints.iter().filter(|j| j.cap.is_some() || rng.f() < 0.7).map(|j| (j.name.clone(), j.hi.min(1.0))).collect();
        steps += parity_with(&src, &seeds, cases / 2, 30, &mut rng, &format!("late policy {tried}\n{src}"), 0.25, false);
        used += 1;
    }
    eprintln!("parity_late_rounds_and_traps: {steps} steps, 0 differ");
}

/// D103: speed joints whose cap lets them reach 0 in one step from either
/// limit, next to capped positions, with late rounds and traps.
#[test]
fn parity_capped_speed_joints() {
    let cases = env_num("FASTPOLICY_CASES", 200);
    let mut rng = Rng(env_num("FASTPOLICY_SEED", 1) * 49979687 + 7);
    let mut steps = 0;
    for n in 0..20 {
        let hold = if n % 2 == 0 { "keep" } else { "zero" };
        let sensors: Vec<(String, &str)> = (0..rng.below(3)).map(|i| (format!("s{i}"), "N")).collect();
        let mut joints = Vec::new();
        for i in 0..(2 + rng.below(4)) {
            let (lo, hi) = (-2.0 * rng.f(), 0.1 + 2.0 * rng.f());
            // Joint 0 is always a capped speed.
            let unit = if i == 0 { "rad/s" } else { rng.pick(&["rad/s", "m/s", "rad", "m"]) };
            let cap = if unit.ends_with("/s") { hi.max(-lo) * rng.pick(&[1.0, 1.2, 3.0]) } else { 0.25 };
            let cap = (i == 0 || rng.f() < 0.7).then_some(cap);
            let requires = sensors.iter().filter(|_| rng.f() < 0.4).map(|(s, _)| s.clone()).collect();
            joints.push(GenJoint { name: format!("v{i}"), unit, lo, hi, cap, requires });
        }
        let src = write_policy(&format!("capped{n}"), hold, &sensors, &joints);
        let seeds: Vec<(String, f64)> = joints.iter().filter(|j| j.cap.is_some() || rng.f() < 0.7).map(|j| (j.name.clone(), seed_end(j, n))).collect();
        steps += parity_with(&src, &seeds, cases / 2, 30, &mut rng, &format!("capped speeds {n}\n{src}"), 0.2, false);
    }
    eprintln!("parity_capped_speed_joints: {steps} steps, 0 differ");
}

/// A seed at one end of the joint's limits.
fn seed_end(j: &GenJoint, n: usize) -> f64 {
    if n % 4 < 2 { j.lo } else { j.hi }
}

/// Worker mode: the fast path and the engine behind `SafetyCore::open`
/// (the engine on its worker thread), with late rounds where the feature
/// allows them.
#[test]
fn parity_worker_mode() {
    let cases = env_num("FASTPOLICY_CASES", 200) / 4;
    let mut rng = Rng(env_num("FASTPOLICY_SEED", 1) * 32452843 + 9);
    let late = 0.15;
    let mut steps = 0;
    for (id, src, seeds) in d2_policies() {
        steps += parity_with(&src, &seeds, cases, 20, &mut rng, &format!("{id} workers"), late, true);
    }
    eprintln!("parity_worker_mode: {steps} steps, 0 differ");
}

#[test]
fn open_refuses_what_the_engine_refuses_with_the_same_message() {
    let (_, src, _) = d2_policies().into_iter().find(|(id, src, _)| id.starts_with('T') && src.contains("ratelimits")).unwrap();
    let core = SafetyCore::load(&src).unwrap();
    let fp = FastPolicy::recognize(&src).unwrap();
    let j0 = core.joints()[0].name.clone();
    let cases: Vec<Vec<(&str, f64)>> = vec![
        vec![],
        vec![("nosuch", 0.0)],
        vec![(j0.as_str(), f64::NAN)],
        vec![(j0.as_str(), 1e300)],
        vec![(j0.as_str(), 0.0), (j0.as_str(), 0.0)],
    ];
    for seeds in cases {
        let want = core.open(&seeds).err().map(|e| e.message);
        let got = fp.open(&seeds).err().map(|e| e.message);
        assert_eq!(got, want, "seeds {seeds:?}");
    }
}

/// Malformed and unsupported programs: every mutant of a policy program is
/// either refused by both paths with the same message, or run by the
/// engine (no fast path), or taken by the fast path and then decided the
/// same as the engine. Nothing in between: the fast path never takes a
/// program the engine refuses, and never runs one it cannot match.
#[test]
fn mutated_and_unsupported_programs_fall_back_or_match() {
    use std::collections::HashMap;
    let per_policy = env_num("FASTPOLICY_MUTANTS", 300);
    let mut rng = Rng(env_num("FASTPOLICY_SEED", 1) * 49979687 + 13);
    let (mut refused, mut engine, mut fast, mut steps) = (0u64, 0u64, 0u64, 0u64);
    let mut check = |src: &str, seeds: &HashMap<String, f64>, label: &str, rng: &mut Rng| {
        let r = crate::Session::open_reference(src, seeds, &HashMap::new());
        let f = crate::Session::open(src, seeds, &HashMap::new());
        match (r, f) {
            ((None, Some(re)), (None, Some(fe))) => {
                assert_eq!(fe, re, "{label}: refused with another message\n{src}");
                refused += 1;
            }
            ((Some(mut rs), None), (Some(mut fs), None)) => {
                assert_eq!(fs.uses_fast_path(), FastPolicy::recognize(src).is_some(), "{label}: open and recognize disagree\n{src}");
                if fs.uses_fast_path() { fast += 1 } else { engine += 1 }
                let (joints, sensors) = { let (j, s) = rs.input_names(); (j.to_vec(), s.to_vec()) };
                // On the engine both sessions run the same code; with
                // `min_period:` their reports carry measured times, which
                // differ between any two sessions, so they are not compared.
                let rounds = if !fs.uses_fast_path() && src.contains("min_period") { 0 } else { 40 };
                for round in 0..rounds {
                    let mut ai = HashMap::new();
                    for j in &joints {
                        if rng.f() < 0.8 {
                            ai.insert(j.clone(), rng.pick(&[0.0, 0.01, -0.01, 0.5, -1.0, 1e9, f64::NAN, f64::INFINITY]));
                        }
                    }
                    let mut sens = HashMap::new();
                    for s in &sensors {
                        if rng.f() < 0.8 {
                            sens.insert(s.clone(), rng.pick(&[0.0, 1.0, f64::NAN]));
                        }
                    }
                    let want = rs.step_with_events(&ai, &sens);
                    let got = fs.step_with_events(&ai, &sens);
                    if want.0.deadline_miss.is_empty() && got.0.deadline_miss.is_empty() {
                        assert_eq!(got, want, "{label} round {round}: differs\n{src}");
                        assert_eq!(fs.motors(), rs.motors(), "{label} round {round}: motors differ\n{src}");
                    } else {
                        break; // a real deadline miss: not a decision to compare
                    }
                    steps += 1;
                }
            }
            (r, f) => panic!("{label}: one path opened and the other did not: engine {:?}, fast {:?}\n{src}", r.1, f.1),
        }
    };
    for (id, src, seeds) in d2_policies() {
        let seeds: HashMap<String, f64> = seeds.into_iter().collect();
        let lines: Vec<&str> = src.lines().collect();
        for k in 0..per_policy {
            let mut m: Vec<char> = src.chars().collect();
            let pos = |rng: &mut Rng, n: usize| rng.below(n.max(1));
            let mutant = match rng.below(9) {
                0 => { let i = pos(&mut rng, m.len()); m.remove(i); m.into_iter().collect() }
                1 => { let i = pos(&mut rng, m.len()); let c = m[i]; m.insert(i, c); m.into_iter().collect() }
                2 => { let i = pos(&mut rng, m.len()); m[i] = rng.pick(&['0', '1', '9', '.', '-', 'e', 'a', ' ', '{', '}', '(', ')', ',', ':', '_', '\n']); m.into_iter().collect() }
                3 => { let mut l = lines.clone(); let (a, b) = (pos(&mut rng, l.len()), pos(&mut rng, l.len())); l.swap(a, b); l.join("\n") + "\n" }
                4 => { let mut l = lines.clone(); l.remove(pos(&mut rng, l.len())); l.join("\n") + "\n" }
                5 => { let mut l = lines.clone(); let i = pos(&mut rng, l.len()); l.insert(i, l[i]); l.join("\n") + "\n" }
                6 => {
                    // change one digit
                    let digits: Vec<usize> = m.iter().enumerate().filter(|(_, c)| c.is_ascii_digit()).map(|(i, _)| i).collect();
                    let i = digits[pos(&mut rng, digits.len())];
                    m[i] = rng.pick(&['0', '1', '2', '5', '9']);
                    m.into_iter().collect()
                }
                7 => src.replace("hold: keep", "hold: zero").replace("deadline 0.002s", rng.pick(&["deadline 0.002s", "deadline 0.0020s", "deadline 0.004s"])),
                _ => src.replacen("  hold:", rng.pick(&["  // x\n  hold:", "  min_period: 0.01s\n  hold:", "  hold:"]), 1),
            };
            check(&mutant, &seeds, &format!("{id} mutant {k}"), &mut rng);
        }
    }
    // Unsupported: more joints or sensors than the fast path takes.
    for (nj, ns) in [(65usize, 1usize), (2, 65), (64, 64)] {
        let sensors: Vec<(String, &str)> = (0..ns).map(|i| (format!("s{i}"), "N")).collect();
        let joints: Vec<GenJoint> = (0..nj)
            .map(|i| GenJoint { name: format!("j{i}"), unit: "rad", lo: -1.0, hi: 1.0, cap: None, requires: vec![format!("s{}", i % ns)] })
            .collect();
        let src = write_policy("big", "keep", &sensors, &joints);
        let label = format!("{nj} joints, {ns} sensors");
        let taken = FastPolicy::recognize(&src).is_some();
        assert_eq!(taken, nj <= 64 && ns <= 64, "{label}");
        check(&src, &HashMap::new(), &label, &mut rng);
    }
    eprintln!("mutated_and_unsupported_programs_fall_back_or_match: refused by both {refused}, engine (no fast path) {engine}, fast path {fast}; {steps} steps compared, 0 differ");
}

/// Concurrent sessions: eight threads, each with its own fast-path and
/// engine session on a different policy, step at the same time and must
/// agree on every step; and eight threads share one C ABI handle on the
/// fast path, whose steps the handle's lock serializes.
#[test]
fn concurrent_fast_sessions_match_the_engine() {
    use std::collections::HashMap;
    let policies = d2_policies();
    std::thread::scope(|scope| {
        for (t, (id, src, seeds)) in policies.iter().take(8).enumerate() {
            scope.spawn(move || {
                let seeds: HashMap<String, f64> = seeds.iter().cloned().collect();
                let (Some(mut f), None) = crate::Session::open(src, &seeds, &HashMap::new()) else { panic!("{id}") };
                let (Some(mut r), None) = crate::Session::open_reference(src, &seeds, &HashMap::new()) else { panic!("{id}") };
                assert!(f.uses_fast_path());
                let (joints, sensors) = { let (j, s) = r.input_names(); (j.to_vec(), s.to_vec()) };
                let mut rng = Rng(t as u64 * 7 + 1);
                for round in 0..2000 {
                    let mut ai: HashMap<String, f64> = HashMap::new();
                    for j in &joints {
                        if rng.f() < 0.8 {
                            ai.insert(j.clone(), rng.pick(&[0.0, 0.01, -0.02, 0.3, 5.0, f64::NAN]));
                        }
                    }
                    let sens: HashMap<String, f64> = sensors.iter().filter(|_| rng.f() < 0.9).map(|s| (s.clone(), 1.0)).collect();
                    let (want, got) = (r.step_with_events(&ai, &sens), f.step_with_events(&ai, &sens));
                    if !want.0.deadline_miss.is_empty() || !got.0.deadline_miss.is_empty() {
                        break;
                    }
                    assert_eq!(got, want, "{id} thread {t} round {round}");
                }
            });
        }
    });
    // One handle, many threads: the registry's lock serializes the steps.
    let (_, src, _) = policies.iter().find(|(id, ..)| id == "P01").unwrap();
    let csrc = std::ffi::CString::new(src.as_str()).unwrap();
    let seeds = std::ffi::CString::new("wrist=0.0,finger=0.04").unwrap();
    let h = crate::ffi::hun_session_open(csrc.as_ptr(), seeds.as_ptr(), std::ptr::null());
    assert!(!h.is_null());
    let h = h as usize;
    std::thread::scope(|scope| {
        for t in 0..8 {
            scope.spawn(move || {
                for k in 0..500 {
                    let ai = std::ffi::CString::new(format!("wrist={},finger=0.02", ((t * 500 + k) % 7) as f64 * 0.1 - 0.3)).unwrap();
                    let sens = std::ffi::CString::new("finger_force=1.0").unwrap();
                    let p = crate::ffi::hun_session_step(h as *mut std::ffi::c_void, ai.as_ptr(), sens.as_ptr());
                    let out = unsafe { std::ffi::CStr::from_ptr(p) }.to_str().unwrap().to_string();
                    crate::ffi::hun_free_string(p);
                    assert!(out.contains("\"outcome\":\"ok\"") || out.contains("\"outcome\":\"reject\""), "{out}");
                }
            });
        }
    });
    crate::ffi::hun_session_close(h as *mut std::ffi::c_void);
}
