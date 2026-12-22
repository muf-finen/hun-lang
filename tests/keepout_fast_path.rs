//! D102 with the policy fast path (D100): a policy with keep-out zones can
//! never run on the fast path, which has no zone check. Shown by what the
//! code does, on every entry point, not by reading `recognize`:
//!
//! - `FastPolicy::recognize` refuses every compiled zone program, and takes
//!   the same policy compiled without its zones (the positive control: the
//!   zones are the only reason it is refused);
//! - the slot API (`FastPolicy::recognize`, then `open` and `step` on slot
//!   arrays) cannot be built for a zone program at all, since `recognize`
//!   is its only way in; for the zone-free policy its rendered reports are
//!   the engine reference's;
//! - `Session`, the typed API (worker and inline) and the C ABI all report
//!   that they run the engine, and their step reports and motor commands
//!   are the engine reference's, step for step, along trajectories with
//!   accepted rounds and rounds refused for keep-out;
//! - the same trajectories on the zone-free policy (fast path) accept
//!   moves the zone policy refuses, so the comparison would catch a zone
//!   policy that slipped onto the fast path.
//!
//! The compiled programs keep the 2 ms reflex deadline that policy compile
//! writes (the fast path takes only those exact bytes). On a loaded test
//! machine a round can be late on one side and not the other, which holds
//! it for a reason that has nothing to do with zones. A comparison that
//! sees a late round on either side is run again from the start (at most
//! ten times); a run with no late round must match in every field.

use hun_interp::fastpolicy::FastPolicy;
use hun_interp::ffi::{hun_free_string, hun_session_close, hun_session_open, hun_session_step};
use hun_interp::safety::{SafetyCore, StepInput, StepReport, Verdict};
use hun_interp::Session;
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn tmp_dir(name: &str) -> PathBuf {
    let d = root().join("target/tmp").join(format!("keepout-fast-path-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// `hun-interp policy compile`, as a user runs it.
fn compile(policy: &Path, name: &str) -> String {
    let out = tmp_dir(name).join("program.hun");
    let o = Command::new(env!("CARGO_BIN_EXE_hun-interp")).args(["policy", "compile", policy.to_str().unwrap(), "-o", out.to_str().unwrap()]).output().unwrap();
    assert!(o.status.success(), "{name}: {}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    std::fs::read_to_string(out).unwrap()
}

/// The policy file with everything from `[workspace]` on removed (the zone
/// tables come last), written next to the original so relative paths hold.
fn without_zones(policy: &Path) -> PathBuf {
    let text = std::fs::read_to_string(policy).unwrap();
    let head = text.split("[workspace]").next().unwrap();
    assert!(head.len() < text.len(), "{policy:?} has a [workspace] table");
    let p = policy.with_file_name(format!("nozones-{}.toml", std::process::id()));
    std::fs::write(&p, head).unwrap();
    p
}

/// The policies of this test: the example and the three reference arms.
fn policies() -> Vec<(&'static str, PathBuf)> {
    vec![
        ("example-arm6", root().join("examples/keepout/arm6.toml")),
        ("arm6", root().join("measure/keepout/scenarios/arm6/policy.toml")),
        ("tilted", root().join("measure/keepout/scenarios/tilted/policy.toml")),
        ("urlike", root().join("measure/keepout/scenarios/urlike/policy.toml")),
    ]
}

struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Joints with limits and rate cap, read from the compiled program.
fn joints(program: &str) -> Vec<(String, f64, f64, f64)> {
    let core = SafetyCore::load(program).unwrap();
    let names: Vec<String> = core.joints().iter().map(|j| j.name.clone()).collect();
    let line = |key: &str| program.lines().find(|l| l.trim_start().starts_with(key)).unwrap_or("").to_string();
    let (limits, rates) = (line("limits:"), line("ratelimits:"));
    let num = |s: &str| -> f64 { s.trim().trim_end_matches(|c: char| c.is_alphabetic()).parse().unwrap() };
    names
        .into_iter()
        .map(|n| {
            let l = limits.split(&format!(" {n}: ")).nth(1).unwrap().split(',').next().unwrap();
            let (lo, hi) = l.split_once("..").unwrap();
            let cap = rates.split(&format!(" {n}: ")).nth(1).map(|r| num(r.split(',').next().unwrap())).unwrap_or(num(hi) - num(lo));
            (n, num(lo), num(hi), cap)
        })
        .collect()
}

/// A walk of proposals, made against the engine reference so that each
/// round starts from the pose the engine released: each joint keeps a
/// direction for a while (so the arm drifts into zones), most proposals
/// within the rate cap, one in twenty past it. Starts from a seed pose the
/// policy accepts.
/// Joint values by name: seeds, or one round's proposals.
type Pose = Vec<(String, f64)>;

fn trajectory(program: &str, seed: u64, rounds: usize) -> (Pose, Vec<Pose>) {
    let js = joints(program);
    let mut rng = Rng(seed);
    let core = SafetyCore::load(program).unwrap().reference_engine();
    let mut start: Vec<(String, f64)> = Vec::new();
    let mut ctl = None;
    for _ in 0..500 {
        start = js.iter().map(|(n, lo, hi, _)| (n.clone(), lo + (hi - lo) * (0.3 + 0.4 * rng.f()))).collect();
        let pairs: Vec<(&str, f64)> = start.iter().map(|(n, v)| (n.as_str(), *v)).collect();
        if let Ok(c) = core.open(&pairs) {
            ctl = Some(c);
            break;
        }
    }
    let mut ctl = ctl.expect("a clear seed pose");
    let mut pos: Vec<f64> = start.iter().map(|(_, v)| *v).collect();
    let mut dir: Vec<f64> = js.iter().map(|_| 1.0).collect();
    let mut out = Vec::new();
    for _ in 0..rounds {
        let mut step = Vec::new();
        for (k, (n, lo, hi, cap)) in js.iter().enumerate() {
            if rng.f() < 0.08 {
                dir[k] = -dir[k];
            }
            if rng.f() < 0.9 {
                let size = if rng.f() < 0.05 { 1.2 } else { 0.3 + 0.6 * rng.f() };
                let v = (pos[k] + dir[k] * cap * size).clamp(*lo, *hi);
                if v == *lo || v == *hi {
                    dir[k] = -dir[k];
                }
                step.push((n.clone(), v));
            }
        }
        let r = ctl.step(&input(&step));
        for c in &r.commands {
            if let Some(k) = js.iter().position(|(n, ..)| *n == c.joint) {
                pos[k] = c.value;
            }
        }
        out.push(step);
    }
    ctl.close();
    (start, out)
}

fn input(step: &[(String, f64)]) -> StepInput {
    step.iter().fold(StepInput::new(), |i, (n, v)| i.propose(n, *v))
}

fn is_keepout(r: &StepReport) -> bool {
    r.verdict == Verdict::Rejected && r.reject_reasons.iter().any(|x| x.contains("keep-out"))
}

fn late(r: &StepReport) -> bool {
    r.hold_evidence.iter().any(|h| h.contains("overrun")) || r.outcomes.iter().any(|o| format!("{:?}", o.outcome).contains("overrun"))
}

/// Runs `f` until it completes without a late round (Err), at most 10 times.
fn without_late_rounds<T>(name: &str, mut f: impl FnMut() -> Result<T, String>) -> T {
    for attempt in 1..=10 {
        match f() {
            Ok(v) => return v,
            Err(why) => eprintln!("{name}: attempt {attempt} had a late round ({why}); running it again"),
        }
    }
    panic!("{name}: ten attempts in a row had a late round");
}

/// The typed API, worker and inline, against the engine reference.
fn typed_matches_reference(name: &str, program: &str, seeds: &[(String, f64)], steps: &[Vec<(String, f64)>], fast: bool) -> (usize, usize, Vec<StepReport>) {
    without_late_rounds(name, || typed_once(name, program, seeds, steps, fast))
}

fn typed_once(name: &str, program: &str, seeds: &[(String, f64)], steps: &[Vec<(String, f64)>], fast: bool) -> Result<(usize, usize, Vec<StepReport>), String> {
    let core = SafetyCore::load(program).unwrap();
    assert_eq!(core.uses_fast_path(), fast, "{name}: SafetyCore::uses_fast_path");
    let reference = core.reference_engine();
    assert!(!reference.uses_fast_path());
    let pairs: Vec<(&str, f64)> = seeds.iter().map(|(n, v)| (n.as_str(), *v)).collect();
    let mut worker = core.open(&pairs).unwrap();
    let mut refc = reference.open(&pairs).unwrap();
    assert_eq!(worker.uses_fast_path(), fast, "{name}: controller");
    let (mut accepted, mut keepout) = (0, 0);
    let mut want = Vec::new();
    for (round, s) in steps.iter().enumerate() {
        let (a, b) = (worker.step(&input(s)), refc.step(&input(s)));
        if late(&a) || late(&b) {
            worker.close();
            refc.close();
            return Err(format!("worker round {round}"));
        }
        assert_eq!(a, b, "{name} round {round}: worker StepReport differs from the engine reference");
        accepted += usize::from(a.verdict == Verdict::Accepted);
        keepout += usize::from(is_keepout(&a));
        want.push(a);
    }
    worker.close();
    refc.close();
    let got = core
        .run_inline(&pairs, |ctl| {
            assert_eq!(ctl.uses_fast_path(), fast, "{name}: inline controller");
            steps.iter().map(|s| ctl.step(&input(s))).collect::<Vec<_>>()
        })
        .unwrap();
    let got_ref = reference.run_inline(&pairs, |ctl| steps.iter().map(|s| ctl.step(&input(s))).collect::<Vec<_>>()).unwrap();
    if got.iter().chain(&got_ref).any(late) {
        return Err("inline".into());
    }
    assert_eq!(got, got_ref, "{name}: inline differs from the engine reference");
    assert_eq!(got, want, "{name}: inline differs from worker");
    Ok((accepted, keepout, want))
}

/// `Session` (the Rust host API the C ABI wraps) against `open_reference`,
/// and the C ABI's JSON against the same reference.
fn session_and_c_abi_match_reference(name: &str, program: &str, seeds: &[(String, f64)], steps: &[Vec<(String, f64)>], fast: bool) {
    without_late_rounds(name, || session_once(name, program, seeds, steps, fast))
}

fn session_once(name: &str, program: &str, seeds: &[(String, f64)], steps: &[Vec<(String, f64)>], fast: bool) -> Result<(), String> {
    let seed_map: HashMap<String, f64> = seeds.iter().cloned().collect();
    let (Some(mut s), None) = Session::open(program, &seed_map, &HashMap::new()) else { panic!("{name}: open") };
    let (Some(mut r), None) = Session::open_reference(program, &seed_map, &HashMap::new()) else { panic!("{name}: reference open") };
    assert_eq!(s.uses_fast_path(), fast, "{name}: Session::uses_fast_path");
    assert!(!r.uses_fast_path());
    let src = CString::new(program).unwrap();
    let seed_text = CString::new(seeds.iter().map(|(n, v)| format!("{n}={v:?}")).collect::<Vec<_>>().join(",")).unwrap();
    let h = hun_session_open(src.as_ptr(), seed_text.as_ptr(), std::ptr::null());
    assert!(!h.is_null(), "{name}: C ABI open");
    for (round, st) in steps.iter().enumerate() {
        let ai: HashMap<String, f64> = st.iter().cloned().collect();
        let (a, b) = (s.step(&ai, &HashMap::new()), r.step(&ai, &HashMap::new()));
        let kv = CString::new(st.iter().map(|(n, v)| format!("{n}={v:?}")).collect::<Vec<_>>().join(",")).unwrap();
        let p = hun_session_step(h, kv.as_ptr(), std::ptr::null());
        let json = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
        hun_free_string(p);
        if a.overruns + b.overruns > 0 || !json.contains("\"overruns\":0") {
            hun_session_close(h);
            s.close();
            r.close();
            return Err(format!("Session or C ABI round {round}"));
        }
        assert_eq!(outcome_key(&a), outcome_key(&b), "{name} round {round}: Session outcome");
        assert_eq!(s.motors(), r.motors(), "{name} round {round}: Session motors");
        assert!(json.contains(&format!("\"outcome\":\"{}\"", b.outcome)), "{name} round {round}: C ABI outcome, want {}: {json}", b.outcome);
        for (j, v) in &b.motors_exact {
            assert!(json.contains(&format!("\"{j}\":\"{v}\"")), "{name} round {round}: C ABI motor {j}={v}: {json}");
        }
        if b.reject_reasons.iter().any(|x| x.contains("keep-out")) {
            assert!(json.contains("keep-out"), "{name} round {round}: C ABI keep-out reason: {json}");
        }
    }
    hun_session_close(h);
    s.close();
    r.close();
    Ok(())
}

/// The slot API on the zone-free policy (the fast path's own interface):
/// each step's rendered report equals the engine reference's.
fn slot_api_matches_reference(name: &str, program: &str, seeds: &[(String, f64)], steps: &[Vec<(String, f64)>]) {
    without_late_rounds(name, || {
        let policy = FastPolicy::recognize(program).expect("recognized");
        let pairs: Vec<(&str, f64)> = seeds.iter().map(|(n, v)| (n.as_str(), *v)).collect();
        let mut ctl = policy.open(&pairs).unwrap();
        let reference = SafetyCore::load(program).unwrap().reference_engine();
        let mut refc = reference.open(&pairs).unwrap();
        let names: Vec<String> = policy.joints().iter().map(|j| j.name().to_string()).collect();
        let no_sensors = vec![None; policy.sensors().len()];
        for (round, st) in steps.iter().enumerate() {
            let slots: Vec<Option<f64>> = names.iter().map(|n| st.iter().find(|(m, _)| m == n).map(|(_, v)| *v)).collect();
            ctl.step(&slots, &no_sensors).unwrap();
            let (a, b) = (ctl.render(), refc.step(&input(st)));
            if late(&a) || late(&b) {
                refc.close();
                return Err(format!("slot API round {round}"));
            }
            assert_eq!(a, b, "{name} round {round}: slot API report differs from the engine reference");
        }
        refc.close();
        Ok(())
    })
}

/// Every field of a step's `Outcome`, with the motor maps sorted.
fn outcome_key(o: &hun_interp::Outcome) -> String {
    let sorted = |m: &HashMap<String, String>| format!("{:?}", m.iter().collect::<std::collections::BTreeMap<_, _>>());
    format!(
        "{} {:?} {} {} {:?} {:?} {} {} {} {} {:?} {:?} {:?} {:?}",
        o.outcome, o.lines, sorted(&o.motors), sorted(&o.motors_exact), o.reject_reasons, o.joint_order, o.rejects, o.overruns,
        o.think_overruns, o.reflex_overruns, o.deadline_miss, o.trap, o.hold, o.error
    )
}

#[test]
fn a_policy_with_zones_never_runs_on_the_fast_path() {
    let rounds = if cfg!(debug_assertions) { 150 } else { 600 };
    for (seed, (name, policy)) in policies().into_iter().enumerate() {
        let zones = compile(&policy, name);
        assert!(zones.contains("  chain: ") && zones.contains("  body: "), "{name}");
        let plain_path = without_zones(&policy);
        let plain = compile(&plain_path, &format!("{name}-plain"));
        std::fs::remove_file(&plain_path).unwrap();
        assert!(!plain.contains("chain:"), "{name}");

        // Recognition, as the code does it.
        assert!(FastPolicy::recognize(&zones).is_none(), "{name}: the fast path must refuse a program with zones");
        assert!(FastPolicy::recognize(&plain).is_some(), "{name}: positive control, the same policy without zones is on the fast path");
        // The slot API is built only from `recognize`, so a zone program
        // cannot reach it; the same holds with CRLF line ends.
        for variant in [zones.clone(), zones.replace('\n', "\r\n")] {
            assert!(FastPolicy::recognize(&variant).is_none(), "{name}: a zone program variant reached the slot API");
        }

        let (seeds, steps) = trajectory(&zones, 0x9E37_79B9_7F4A_7C15 ^ seed as u64, rounds);
        // Zones: every entry point runs the engine and matches it.
        let (acc, ko, with_zones) = typed_matches_reference(name, &zones, &seeds, &steps, false);
        assert!(acc >= rounds / 10 && ko >= 5, "{name}: the trajectory needs accepted rounds ({acc}) and keep-out refusals ({ko})");
        session_and_c_abi_match_reference(name, &zones, &seeds, &steps, false);
        // No zones: the fast path, also matching the engine (its own
        // parity), and it accepts rounds the zone policy refused.
        let (acc_plain, ko_plain, plain_reports) = typed_matches_reference(&format!("{name} without zones"), &plain, &seeds, &steps, true);
        assert_eq!(ko_plain, 0, "{name}: no zones, no keep-out refusals");
        // The fast path has no zone check, so a zone program on it would
        // give the zone-free reports. They differ from the zone program's
        // reference on these rounds, so the comparisons above would fail.
        let differ = with_zones.iter().zip(&plain_reports).filter(|(a, b)| a != b).count();
        assert!(differ >= ko, "{name}: the zone-free run differs in {differ} rounds, fewer than the {ko} keep-out refusals");
        session_and_c_abi_match_reference(&format!("{name} without zones"), &plain, &seeds, &steps, true);
        slot_api_matches_reference(&format!("{name} without zones, slot API"), &plain, &seeds, &steps);
        eprintln!("{name}: {rounds} rounds; with zones {acc} accepted, {ko} refused for keep-out; without zones (fast path) {acc_plain} accepted; {differ} rounds differ");
    }
}
