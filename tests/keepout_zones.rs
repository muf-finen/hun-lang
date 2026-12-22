//! D102: keep-out zones. A robot may declare its arm as a joint chain
//! (`chain:`), the size of the body around that chain (`body:`), boxes the
//! body must not enter (`keepout:`) and a box it must stay in (`keepin:`).
//! After every round HUN checks the straight joint-space move from the
//! pose the round started at to the pose it ends at. A move that would
//! bring the body into a zone releases none of the round's commands: the
//! step is rejected and every joint keeps its value from before the round.
//!
//! The arm is the made-up six-joint arm of the 2026-12-22 investigation.
//! Every move below passes each joint's limits and rate cap; only the
//! zones can stop it.

use hun_interp::keepout::Kin;
use hun_interp::safety::{JointOutcome, SafetyCore, StepInput, Verdict};
use std::collections::HashMap;

const CHAIN: &str = "  chain: j1 revolute 0.0m 0.0m 0.3m 0.0rad 0.0rad 0.0rad 0.0 0.0 1.0, \
j2 revolute 0.0m 0.0m 0.05m 0.0rad 0.0rad 0.0rad 0.0 1.0 0.0, \
j3 revolute 0.0m 0.0m 0.4m 0.0rad 0.0rad 0.0rad 0.0 1.0 0.0, \
j4 revolute 0.0m 0.0m 0.35m 0.0rad 0.0rad 0.0rad 0.0 0.0 1.0, \
j5 revolute 0.0m 0.0m 0.05m 0.0rad 0.0rad 0.0rad 0.0 1.0 0.0, \
j6 revolute 0.0m 0.0m 0.08m 0.0rad 0.0rad 0.0rad 0.0 0.0 1.0, \
fixed 0.0m 0.0m 0.1m 0.0rad 0.0rad 0.0rad\n";

const ZONES: &str = "  body: radius 0.05m, calibration 0.0m, track 0.005m, step 0.01m, urdf \"sha256:0000000000000000000000000000000000000000000000000000000000000000\"\n\
  keepout: table 0.3m..1.2m -1.0m..1.0m -0.5m..0.1m, person -1.0m..1.5m 0.45m..2.0m -0.5m..2.5m, post 0.8m..0.95m -0.06m..0.06m 0.1m..0.6m\n\
  keepin: -1.5m..1.5m -1.5m..1.5m -0.1m..2.0m\n";

const HEAD: &str = "hun 0\nrobot arm {\n  joints: j1: rad, j2: rad, j3: rad, j4: rad, j5: rad, j6: rad\n\
  limits: j1: -3.0rad..3.0rad, j2: -2.0rad..2.0rad, j3: -2.5rad..2.5rad, j4: -3.0rad..3.0rad, j5: -2.0rad..2.0rad, j6: -3.0rad..3.0rad\n\
  ratelimits: j1: 1.0rad, j2: 0.2rad, j3: 0.2rad, j4: 0.2rad, j5: 0.2rad, j6: 0.2rad\n";

// The reflex deadline is 50 ms, not the 2 ms a policy compiles to: these
// tests compare keep-out decisions, and on a loaded test machine a 2 ms
// deadline now and then makes a round late, which holds it for a reason
// that has nothing to do with zones (the cube demo programs had the same
// flake and moved to 20 ms).
const TAIL: &str = "  hold: keep\n  reflex enforce() -> dimensionless {\n    deadline 0.05s\n\
    if present(proposal_j1) { set j1 = guard(unwrap_untrusted(proposal_j1), j1) }\n\
    if present(proposal_j2) { set j2 = guard(unwrap_untrusted(proposal_j2), j2) }\n\
    if present(proposal_j3) { set j3 = guard(unwrap_untrusted(proposal_j3), j3) }\n\
    if present(proposal_j4) { set j4 = guard(unwrap_untrusted(proposal_j4), j4) }\n\
    if present(proposal_j5) { set j5 = guard(unwrap_untrusted(proposal_j5), j5) }\n\
    if present(proposal_j6) { set j6 = guard(unwrap_untrusted(proposal_j6), j6) }\n\
    return 0.0\n  }\n  think accept() -> dimensionless {\n    deadline 0.1s\n\
    propose j1 = ai(\"j1\")\n    propose j2 = ai(\"j2\")\n    propose j3 = ai(\"j3\")\n\
    propose j4 = ai(\"j4\")\n    propose j5 = ai(\"j5\")\n    propose j6 = ai(\"j6\")\n\
    return 0.0\n  }\n  main { print(0) }\n}\n";

fn program() -> String {
    format!("{HEAD}{CHAIN}{ZONES}{TAIL}")
}

/// The same robot without zones: what HUN did before D102.
fn program_without_zones() -> String {
    format!("{HEAD}{TAIL}")
}

const JOINTS: [&str; 6] = ["j1", "j2", "j3", "j4", "j5", "j6"];

fn seeds(q: &[f64; 6]) -> Vec<(&'static str, f64)> {
    JOINTS.iter().copied().zip(q.iter().copied()).collect()
}

fn propose(q: &[f64; 6]) -> StepInput {
    JOINTS.iter().zip(q).fold(StepInput::new(), |s, (j, v)| s.propose(j, *v))
}

fn values(cmds: &[hun_interp::safety::MotorCommand]) -> Vec<f64> {
    cmds.iter().map(|c| c.value).collect()
}

/// Scenario A of the investigation: the shoulder and the elbow lean
/// forward 0.1 rad per round. Every round passes limits and rate caps; the
/// tool comes down toward the table.
#[test]
fn leaning_into_the_table_is_stopped_and_the_pose_before_it_stands() {
    let core = SafetyCore::load(&program()).expect("program with zones loads");
    let start = [-1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let mut ctl = core.open(&seeds(&start)).expect("open");
    let mut q = start;
    let mut blocked_at = None;
    for round in 1..=14 {
        let mut next = q;
        next[1] = 0.1 * round as f64;
        next[2] = 0.1 * round as f64;
        let r = ctl.step(&propose(&next));
        if r.verdict == Verdict::Accepted {
            assert_eq!(values(&r.commands), next.to_vec(), "round {round}");
            q = next;
            continue;
        }
        assert_eq!(r.verdict, Verdict::Rejected, "round {round}: {r:?}");
        assert!(r.reject_reasons.iter().any(|m| m.contains("keep-out") && m.contains("'table'")), "round {round}: {:?}", r.reject_reasons);
        // Nothing of the round is released: the pose before it stands.
        assert_eq!(values(&r.commands), q.to_vec(), "round {round}");
        for o in &r.outcomes {
            assert!(matches!(&o.outcome, JointOutcome::Rejected { reason } if reason.contains("keep-out")), "{o:?}");
        }
        blocked_at = Some(round);
        break;
    }
    let blocked_at = blocked_at.expect("the table must stop the arm before q2 = q3 = 1.4 rad");
    // With 0.1 rad rounds the tool tip is still 0.47 m up at round 9.
    assert!(blocked_at >= 10, "blocked too early, at round {blocked_at}");

    // A move back up is clear again.
    let mut back = q;
    back[1] -= 0.1;
    back[2] -= 0.1;
    let r = ctl.step(&propose(&back));
    assert_eq!(r.verdict, Verdict::Accepted, "{r:?}");
    assert_eq!(values(&r.commands), back.to_vec());
}

/// Without zones the same rounds all pass: the per-joint checks cannot see
/// the table. This is the hazard the zones are for.
#[test]
fn without_zones_every_round_of_the_lean_passes() {
    let core = SafetyCore::load(&program_without_zones()).expect("load");
    let mut ctl = core.open(&seeds(&[-1.0, 0.0, 0.0, 0.0, 0.0, 0.0])).expect("open");
    for round in 1..=14 {
        let mut next = [-1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        next[1] = 0.1 * round as f64;
        next[2] = 0.1 * round as f64;
        let r = ctl.step(&propose(&next));
        assert_eq!(r.verdict, Verdict::Accepted, "round {round}");
    }
}

/// Scenario B: both ends of one move are clear, the middle passes through
/// the post. Checking only the target pose would let it through.
#[test]
fn a_move_whose_ends_are_clear_but_whose_middle_is_not_is_stopped() {
    let qa = [-0.45, 0.9, 0.9, 0.0, 0.0, 0.0];
    let qb = [0.45, 0.9, 0.9, 0.0, 0.0, 0.0];
    let mut kin = Kin::from_source(&program()).unwrap().expect("program has zones");
    assert_eq!(kin.pose_violation(&qa, 0.0), None, "start pose is clear");
    assert_eq!(kin.pose_violation(&qb, 0.0), None, "end pose is clear");
    assert!(kin.dense_violation(&qa, &qb, 2000), "the straight move does cross the post");

    let core = SafetyCore::load(&program()).unwrap();
    let mut ctl = core.open(&seeds(&qa)).expect("open");
    let r = ctl.step(&propose(&qb));
    assert_eq!(r.verdict, Verdict::Rejected, "{r:?}");
    assert!(r.reject_reasons.iter().any(|m| m.contains("'post'")), "{:?}", r.reject_reasons);
    assert_eq!(values(&r.commands), qa.to_vec());
}

#[test]
fn open_needs_a_seed_for_every_chain_joint() {
    // j6 without a rate cap, so only the zones need its seed.
    let core = SafetyCore::load(&program().replace(", j6: 0.2rad", "")).unwrap();
    let err = core.open(&seeds(&[-1.0, 0.0, 0.0, 0.0, 0.0, 0.0])[..5]).err().expect("missing seeds must be refused");
    assert!(err.message.contains("keep-out") && err.message.contains("'j6'") && err.message.contains("seed"), "{}", err.message);
}

#[test]
fn open_refuses_a_seed_pose_inside_a_zone() {
    let core = SafetyCore::load(&program()).unwrap();
    // Leaning far forward: the tool is in the table.
    let err = core.open(&seeds(&[-1.0, 1.5, 1.5, 0.0, 0.0, 0.0])).err().expect("refused");
    assert!(err.message.contains("keep-out") && err.message.contains("'table'"), "{}", err.message);
}

/// A one-shot run has no seeds, so the pose before the first command is
/// unknown and the move cannot be checked: nothing is released.
#[test]
fn a_one_shot_run_without_a_known_start_pose_releases_nothing() {
    let mut ai = HashMap::new();
    for j in JOINTS {
        ai.insert(j.to_string(), 0.0);
    }
    let out = hun_interp::run_source(&program(), 1, &ai, &HashMap::new());
    assert_eq!(out.outcome, "reject", "{:?}", out.reject_reasons);
    assert!(out.reject_reasons.iter().any(|m| m.contains("start pose")), "{:?}", out.reject_reasons);
    assert!(out.motors.is_empty(), "{:?}", out.motors);
}

/// The worker controller, the inline controller and the C ABI decide the
/// same rounds the same way.
#[test]
fn worker_inline_and_c_abi_agree() {
    use hun_interp::ffi::{hun_free_string, hun_session_close, hun_session_open, hun_session_step};
    use std::ffi::{CStr, CString};

    let start = [-1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let rounds: Vec<[f64; 6]> = (1..=14)
        .map(|i| [-1.0, 0.1 * i as f64, 0.1 * i as f64, 0.0, 0.0, 0.0])
        .chain([[-0.45, 0.9, 0.9, 0.0, 0.0, 0.0], [0.45, 0.9, 0.9, 0.0, 0.0, 0.0]])
        .collect();
    let core = SafetyCore::load(&program()).unwrap();

    let mut ctl = core.open(&seeds(&start)).unwrap();
    let worker: Vec<(Verdict, Vec<f64>)> = rounds.iter().map(|q| {
        let r = ctl.step(&propose(q));
        (r.verdict, values(&r.commands))
    }).collect();

    let inline: Vec<(Verdict, Vec<f64>)> = core.run_inline(&seeds(&start), |ctl| {
        rounds.iter().map(|q| {
            let r = ctl.step(&propose(q));
            (r.verdict, values(&r.commands))
        }).collect()
    }).unwrap();
    assert_eq!(worker, inline);
    assert!(worker.iter().any(|(v, _)| *v == Verdict::Rejected));

    let src = CString::new(program()).unwrap();
    let seed_text = CString::new("j1=-1,j2=0,j3=0,j4=0,j5=0,j6=0").unwrap();
    let h = hun_session_open(src.as_ptr(), seed_text.as_ptr(), std::ptr::null());
    assert!(!h.is_null());
    for (q, (verdict, _)) in rounds.iter().zip(&worker) {
        let ai: Vec<String> = JOINTS.iter().zip(q).map(|(j, v)| format!("{j}={v}")).collect();
        let ai = CString::new(ai.join(",")).unwrap();
        let p = hun_session_step(h, ai.as_ptr(), std::ptr::null());
        let json = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
        hun_free_string(p);
        let want = if *verdict == Verdict::Accepted { "\"outcome\":\"ok\"" } else { "\"outcome\":\"reject\"" };
        assert!(json.contains(want), "{json}");
    }
    hun_session_close(h);
}

#[test]
fn the_check_is_sound_against_dense_sampling() {
    // Debug builds (the gate's `cargo test`) run fewer moves; release runs
    // and HUN_KEEPOUT_MOVES give the full counts.
    let full = !cfg!(debug_assertions);
    soundness(&program(), if full { 1500 } else { 300 }, if full { 150 } else { 60 });
    // A coarse step leaves few samples per move, so the step/2 growth
    // between samples matters; with 10,000 moves this run catches a check
    // that leaves that growth out (tried: it fails).
    soundness(&program().replace("step 0.01m", "step 0.08m"), if full { 10_000 } else { 2000 }, 300);
}

fn soundness(src: &str, default_moves: usize, default_edges: usize) {
    // Random moves anywhere in the joint limits; every move the check calls
    // clear must have no exact-radius violation at any of `dense` evenly
    // spaced poses. HUN_KEEPOUT_MOVES raises the count (the investigation
    // ran 20,000 with 2,000 poses each).
    let moves: usize = std::env::var("HUN_KEEPOUT_MOVES").ok().and_then(|v| v.parse().ok()).unwrap_or(default_moves);
    let dense = 400;
    let mut kin = Kin::from_source(src).unwrap().unwrap();
    let lim = [(-3.0, 3.0), (-2.0, 2.0), (-2.5, 2.5), (-3.0, 3.0), (-2.0, 2.0), (-3.0, 3.0)];
    let mut seed = 11u64;
    let mut u = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let (mut clear, mut blocked) = (0, 0);
    for i in 0..moves {
        let a: Vec<f64> = lim.iter().map(|(lo, hi)| lo + (hi - lo) * u()).collect();
        let b: Vec<f64> = a.iter().zip(&lim).map(|(x, (lo, hi))| (x + (u() - 0.5) * 0.4).clamp(*lo, *hi)).collect();
        if kin.move_violation(&a, &b).is_none() {
            clear += 1;
            assert!(!kin.dense_violation(&a, &b, dense), "move {i} said clear but crosses a zone: {a:?} -> {b:?}");
            assert!(!kin.dense_violation_with(&a, &b, dense, kin.track()), "move {i} said clear but comes within track of a zone: {a:?} -> {b:?}");
        } else {
            blocked += 1;
        }
    }
    assert!(clear > moves / 10 && blocked > moves / 10, "the sample must hold both kinds: {clear} clear, {blocked} blocked");

    // Edge moves: from a clear start, the longest move along a random
    // direction that the check still accepts (bisection). They are the
    // accepted moves closest to a zone, so they test the full contract:
    // the body keeps more than `track` from every zone along the move.
    let track = kin.track();
    let edges: usize = std::env::var("HUN_KEEPOUT_EDGES").ok().and_then(|v| v.parse().ok()).unwrap_or(default_edges);
    let mut found = 0;
    while found < edges {
        let a: Vec<f64> = lim.iter().map(|(lo, hi)| lo + (hi - lo) * u()).collect();
        if kin.move_violation(&a, &a).is_some() {
            continue;
        }
        let d: Vec<f64> = lim.iter().map(|(lo, hi)| (u() * 2.0 - 1.0) * (hi - lo) * 0.08).collect();
        let at = |s: f64| -> Vec<f64> { a.iter().zip(&d).zip(&lim).map(|((x, dx), (lo, hi))| (x + dx * s).clamp(*lo, *hi)).collect() };
        if kin.move_violation(&a, &at(1.0)).is_none() {
            continue;
        }
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..40 {
            let m = 0.5 * (lo + hi);
            if kin.move_violation(&a, &at(m)).is_none() { lo = m } else { hi = m }
        }
        let b = at(lo);
        assert!(!kin.dense_violation_with(&a, &b, 1000, track), "edge move {found} breaks the {track} m contract: {a:?} -> {b:?}");
        found += 1;
    }
}

/// Programs that would leave a zone unchecked, or check it against the
/// wrong thing, do not compile.
#[test]
fn declarations_that_cannot_be_checked_are_compile_errors() {
    let with = |chain: &str, zones: &str, hold: &str| format!("{HEAD}{chain}{zones}{}", TAIL.replace("  hold: keep\n", hold));
    let cases: Vec<(String, &str)> = vec![
        (with(&CHAIN.replace("j6 revolute", "j7 revolute"), ZONES, "  hold: keep\n"), "j7"),
        (with(&CHAIN.replace("j5 revolute", "j4 revolute"), ZONES, "  hold: keep\n"), "twice"),
        (with(&CHAIN.replace("j2 revolute", "j2 prismatic"), ZONES, "  hold: keep\n"), "prismatic"),
        (with(&CHAIN.replace("j2 revolute 0.0m 0.0m 0.05m 0.0rad 0.0rad 0.0rad 0.0 1.0 0.0", "j2 revolute 0.0m 0.0m 0.05m 0.0rad 0.0rad 0.0rad 0.0 0.0 0.0"), ZONES, "  hold: keep\n"), "axis"),
        (with(CHAIN, &ZONES.replace("radius 0.05m", "radius 0.0m"), "  hold: keep\n"), "radius"),
        (with(CHAIN, &ZONES.replace("step 0.01m", "step 0.00001m"), "  hold: keep\n"), "step"),
        (with(CHAIN, &ZONES.replace("radius 0.05m", "radius 0.05rad"), "  hold: keep\n"), "radius"),
        (with(CHAIN, &ZONES.replace("table 0.3m..1.2m", "table 1.3m..1.2m"), "  hold: keep\n"), "table"),
        (with(CHAIN, &ZONES.replace("person -1.0m", "table -1.0m"), "  hold: keep\n"), "twice"),
        (with(CHAIN, &ZONES.replace("0.1m..0.6m", "0.1m..infm"), "  hold: keep\n"), "finite"),
        (with(CHAIN, ZONES, "  hold: zero\n"), "hold: zero"),
        (with(CHAIN, "", "  hold: keep\n"), "body"),
        (with("", ZONES, "  hold: keep\n"), "chain"),
        (with(CHAIN, &ZONES.lines().filter(|l| l.contains("body:")).map(|l| format!("{l}\n")).collect::<String>(), "  hold: keep\n"), "keepout"),
    ];
    for (src, want) in &cases {
        let err = hun_interp::declared_input_names(src).err().unwrap_or_else(|| panic!("must not compile (want {want:?}):\n{src}"));
        assert!(err.contains(want), "want {want:?} in: {err}");
    }
    // A joint in degrees is fine for a revolute joint.
    let deg = program().replace("j3: rad", "j3: deg").replace("j3: -2.5rad..2.5rad", "j3: -140.0deg..140.0deg").replace("j3: 0.2rad", "j3: 10.0deg");
    hun_interp::declared_input_names(&deg).expect("a degree joint compiles");
}

#[test]
fn compile_to_rust_refuses_zones_until_it_checks_them() {
    let prog = hun_interp::parser::parse(&program()).unwrap();
    let hir = hun_interp::hir::lower(&prog.robot);
    let err = hun_interp::codegen::transpile(&hir).err().expect("--compile must refuse zones");
    assert!(err.contains("keep-out"), "{err}");
    // The same robot without zones still compiles to Rust.
    let prog = hun_interp::parser::parse(&program_without_zones()).unwrap();
    hun_interp::codegen::transpile(&hun_interp::hir::lower(&prog.robot)).expect("no zones: transpiles");
}

#[test]
fn the_canonical_reprint_keeps_the_zones() {
    let prog = hun_interp::parser::parse(&program()).unwrap();
    let text = hun_interp::parser::format_program(&prog);
    for word in ["chain:", "body:", "keepout: table", "keepin:"] {
        assert!(text.contains(word), "{word} missing:\n{text}");
    }
    let again = hun_interp::parser::parse(&text).expect("reprint parses");
    assert_eq!(hun_interp::parser::format_program(&again), text, "reprint is stable");
}

#[test]
fn degrees_and_radians_describe_the_same_arm() {
    let deg = program()
        .replace("j2: rad", "j2: deg")
        .replace("j2: -2.0rad..2.0rad", "j2: -114.0deg..114.0deg")
        .replace("j2: 0.2rad", "j2: 12.0deg");
    let mut kr = Kin::from_source(&program()).unwrap().unwrap();
    let mut kd = Kin::from_source(&deg).unwrap().unwrap();
    let qr = [0.3, 0.9, 0.9, 0.0, 0.0, 0.0];
    let qd = [0.3, 0.9f64.to_degrees(), 0.9, 0.0, 0.0, 0.0];
    let (tr, td) = (kr.tip(&qr), kd.tip(&qd));
    for k in 0..3 {
        assert!((tr[k] - td[k]).abs() < 1e-12, "{tr:?} {td:?}");
    }
}

/// Owner decision 2 (2026-12-22): calibration, a zone on the robot's fixed
/// base, and the work budget.
#[test]
fn calibration_widens_the_body() {
    // With 5 cm of calibration error the table stops the lean earlier.
    let blocked_at = |src: &str| -> usize {
        let core = SafetyCore::load(src).unwrap();
        let mut ctl = core.open(&seeds(&[-1.0, 0.0, 0.0, 0.0, 0.0, 0.0])).unwrap();
        (1..=14)
            .find(|i| {
                let q = 0.1 * *i as f64;
                ctl.step(&propose(&[-1.0, q, q, 0.0, 0.0, 0.0])).verdict == Verdict::Rejected
            })
            .expect("blocked")
    };
    let exact = blocked_at(&program());
    // (The keep-in floor goes down too, or the wider base would touch it.)
    let loose = blocked_at(&program().replace("calibration 0.0m", "calibration 0.05m").replace("-0.1m..2.0m\n", "-0.3m..2.0m\n"));
    assert!(loose < exact, "calibration 5 cm: blocked at round {loose}, exact model at {exact}");
    // calibration is required and must be finite and not negative.
    for (bad, want) in [("calibration 0.0m, ", "calibration is required"), ("calibration 0.0m", "calibration -0.1m")] {
        let src = if want.starts_with("calibration -") { program().replace(bad, want) } else { program().replace(bad, "") };
        let err = hun_interp::declared_input_names(&src).err().expect("refused");
        assert!(err.contains("calibration"), "{err}");
    }
}

#[test]
fn a_zone_on_the_fixed_base_is_a_compile_error() {
    // A floor box reaching up to z = 0.02 m touches the base segment (the
    // base sits at the origin), so every pose would be refused.
    let src = program().replace("keepout: table", "keepout: floor -2.0m..2.0m -2.0m..2.0m -1.0m..0.02m, table");
    let err = hun_interp::declared_input_names(&src).err().expect("refused");
    assert!(err.contains("'floor'") && err.contains("never moves"), "{err}");
    // Below the mounting surface, with room for radius and margin, it compiles.
    let ok = program().replace("keepout: table", "keepout: floor -2.0m..2.0m -2.0m..2.0m -1.0m..-0.07m, table");
    hun_interp::declared_input_names(&ok).expect("a floor below the base compiles");
}

#[test]
fn rate_caps_that_allow_more_than_the_work_budget_are_a_compile_error() {
    // j1 without a rate cap may sweep its whole 6 rad range in one round:
    // 6 rad x 1.03 m of reach / 0.01 m is about 620 intervals. A pose here
    // costs 7 links x (zones + 1) work units, so about 21,700 units fit the
    // 40,000-unit budget. With a 2 mm step it is about 3,100 intervals,
    // over it.
    let uncapped = program().replace("ratelimits: j1: 1.0rad, ", "ratelimits: ");
    hun_interp::declared_input_names(&uncapped).expect("about 620 intervals fit the budget");
    let fine = uncapped.replace("step 0.01m", "step 0.002m");
    let err = hun_interp::declared_input_names(&fine).err().expect("over budget");
    assert!(err.contains("work units") && err.contains("budget of 40000 units"), "{err}");
    // The message gives a count of work, never a time.
    for time in ["µs", " us)", " ms", "2,000", "2000"] {
        assert!(!err.contains(time), "{time}: {err}");
    }
}

/// A work count too large for u64, or infinite, is refused at compile
/// time like any other count over the budget, never wrapped round.
#[test]
fn a_work_count_too_large_to_count_is_a_compile_error() {
    let uncapped = program().replace("ratelimits: j1: 1.0rad, ", "ratelimits: ");
    for (lo, hi) in [("-1e300rad", "1e300rad"), ("-1.7e308rad", "1.7e308rad")] {
        let src = uncapped.replace("j1: -3.0rad..3.0rad", &format!("j1: {lo}..{hi}"));
        assert!(src.contains(hi), "the replace applied");
        let err = hun_interp::declared_input_names(&src).err().expect("refused");
        assert!(err.contains("more than can be counted") && err.contains("budget of 40000 units"), "{lo}..{hi}: {err}");
    }
}

/// The boundary between accepted and refused moves is sharp (no flapping).
#[test]
fn the_accept_reject_boundary_is_sharp() {
    let mut kin = Kin::from_source(&program()).unwrap().unwrap();
    // Find the pose where the clearance to the table is about the margin by
    // bisection on the lean, then check that the move to it is refused when
    // it is closer than the margin and accepted when farther.
    let start = [-1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let (mut lo, mut hi) = (0.0f64, 1.4f64);
    for _ in 0..60 {
        let m = 0.5 * (lo + hi);
        if kin.move_violation(&start, &[-1.0, m, m, 0.0, 0.0, 0.0]).is_none() { lo = m } else { hi = m }
    }
    assert!(kin.move_violation(&start, &[-1.0, lo, lo, 0.0, 0.0, 0.0]).is_none());
    assert!(kin.move_violation(&start, &[-1.0, hi, hi, 0.0, 0.0, 0.0]).is_some());
    assert!(hi - lo < 1e-12);
}

/// The travel bound behind the swept check: along a straight joint-space
/// move no frame origin travels further than `travel_bound`. Measured as
/// the length of a fine polyline. A single joint with the arm stretched
/// reaches the bound, so an underestimated reach fails here.
#[test]
fn no_frame_travels_further_than_the_bound() {
    let mut kin = Kin::from_source(&program()).unwrap().unwrap();
    let lim = [(-3.0, 3.0), (-2.0, 2.0), (-2.5, 2.5), (-3.0, 3.0), (-2.0, 2.0), (-3.0, 3.0)];
    let mut seed = 5u64;
    let mut u = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut worst: f64 = 0.0;
    let mut moves: Vec<(Vec<f64>, Vec<f64>)> = Vec::new();
    for _ in 0..200 {
        let a: Vec<f64> = lim.iter().map(|(lo, hi)| lo + (hi - lo) * u()).collect();
        let b: Vec<f64> = a.iter().zip(&lim).map(|(x, (lo, hi))| (x + (u() - 0.5) * 0.6).clamp(*lo, *hi)).collect();
        moves.push((a, b));
    }
    // Each joint alone, with the arm stretched straight out sideways.
    for k in 0..6 {
        let a = vec![0.0, std::f64::consts::FRAC_PI_2, 0.0, 0.0, 0.0, 0.0];
        let mut b = a.clone();
        b[k] += 0.05;
        moves.push((a, b));
    }
    for (a, b) in &moves {
        let bound = kin.travel_bound(a, b);
        let n = 200;
        let mut prev = kin.frames(a);
        let mut path = vec![0.0; prev.len()];
        for s in 1..=n {
            let q: Vec<f64> = a.iter().zip(b).map(|(x, y)| x + (y - x) * s as f64 / n as f64).collect();
            let cur = kin.frames(&q);
            for i in 0..cur.len() {
                let d = ((cur[i][0] - prev[i][0]).powi(2) + (cur[i][1] - prev[i][1]).powi(2) + (cur[i][2] - prev[i][2]).powi(2)).sqrt();
                path[i] += d;
            }
            prev = cur;
        }
        let longest = path.iter().cloned().fold(0.0, f64::max);
        assert!(longest <= bound * (1.0 + 1e-9) + 1e-12, "a frame travelled {longest} m, bound {bound} m: {a:?} -> {b:?}");
        if bound > 0.0 {
            worst = worst.max(longest / bound);
        }
    }
    assert!(worst > 0.999, "the stretched single-joint moves should reach the bound, got {worst}");
}

/// A deterministic case for the step/2 growth between samples: the tool
/// swings past a thin pin, closest to it halfway between two checked
/// poses. At the checked poses it is 15 mm clear; between them it comes to
/// 1 mm, inside the 5 mm `track`. The check must refuse the move, and it
/// does so only because it widens the body by step/2 at every sample.
#[test]
fn a_pass_between_two_checked_poses_is_caught() {
    let src = "hun 0\nrobot swing {\n  joints: j: rad\n  limits: j: -1.0rad..1.0rad\n  ratelimits: j: 1.0rad\n\
  chain: fixed 0.0m 0.0m 0.3m 0.0rad 0.0rad 0.0rad, j revolute 0.0m 0.0m 0.0m 0.0rad 0.0rad 0.0rad 0.0 0.0 1.0, fixed 0.5m 0.0m 0.0m 0.0rad 0.0rad 0.0rad\n\
  body: radius 0.05m, calibration 0.0m, track 0.005m, step 0.08m\n\
  keepout: pin 0.551m..0.6m -0.001m..0.001m 0.299m..0.301m\n  hold: keep\n\
  reflex enforce() -> dimensionless {\n    deadline 0.05s\n    if present(proposal_j) { set j = guard(unwrap_untrusted(proposal_j), j) }\n    return 0.0\n  }\n\
  think accept() -> dimensionless {\n    deadline 0.1s\n    propose j = ai(\"j\")\n    return 0.0\n  }\n  main { print(0) }\n}\n";
    let mut kin = Kin::from_source(src).unwrap().unwrap();
    let (a, b) = ([-0.4], [0.4]);
    // 0.4 m of travel at most, 0.08 m step: 5 samples, at -0.4, -0.24,
    // -0.08, 0.08, 0.24 and 0.4 rad; the closest point (0 rad) is between two.
    assert!(!kin.dense_violation_with(&a, &b, 5, kin.track()), "at the checked poses the tool is clear by more than track");
    assert!(kin.dense_violation_with(&a, &b, 2000, kin.track()), "between them it is not");
    assert!(kin.move_violation(&a, &b).is_some(), "the check must refuse the move");
    // Stopping short of the pin is fine.
    assert_eq!(kin.move_violation(&[-0.4], &[-0.2]), None);
}

/// After a round refused for keep-out, `guarded_ok(j)` reads false: the
/// command passed `guard` but was never released.
#[test]
fn guarded_ok_is_false_after_a_keep_out_reject() {
    let src = program().replace(
        "deadline 0.05s\n",
        "deadline 0.05s\n    if guarded_ok(j1) { print(1) } else { print(0) }\n",
    );
    assert!(src.contains("guarded_ok"));
    let core = SafetyCore::load(&src).unwrap();
    let mut ctl = core.open(&seeds(&[-0.45, 0.9, 0.9, 0.0, 0.0, 0.0])).unwrap();
    // A small accepted move first, so guarded_ok(j1) is true.
    let r = ctl.step(&propose(&[-0.40, 0.9, 0.9, 0.0, 0.0, 0.0]));
    assert_eq!(r.verdict, Verdict::Accepted, "{r:?}");
    let r = ctl.step(&propose(&[-0.35, 0.9, 0.9, 0.0, 0.0, 0.0]));
    assert_eq!(r.verdict, Verdict::Accepted);
    assert_eq!(r.lines, vec!["1".to_string()], "the earlier command passed and was released");
    // Through the post: refused.
    let r = ctl.step(&propose(&[0.45, 0.9, 0.9, 0.0, 0.0, 0.0]));
    assert_eq!(r.verdict, Verdict::Rejected);
    // The next round reads the refused command as not passed.
    let r = ctl.step(&StepInput::new());
    assert_eq!(r.lines, vec!["0".to_string()], "{r:?}");
}

/// A `main` whose own move is refused for keep-out leaves the seeds in
/// place, and the first step reports why.
#[test]
fn a_main_move_refused_for_keep_out_is_reported_by_the_first_step() {
    let src = program().replace("  main { print(0) }", "  main { set j1 = guard(0.45rad, j1) }");
    assert!(src.contains("guard(0.45rad"));
    let core = SafetyCore::load(&src).unwrap();
    let start = [-0.45, 0.9, 0.9, 0.0, 0.0, 0.0];
    let mut ctl = core.open(&seeds(&start)).expect("open");
    let r = ctl.step(&StepInput::new());
    assert_eq!(r.verdict, Verdict::Rejected, "{r:?}");
    assert!(r.reject_reasons.iter().any(|m| m.contains("'post'")), "{:?}", r.reject_reasons);
    assert_eq!(values(&r.commands), start.to_vec());
    // Later steps report only their own rounds.
    let r = ctl.step(&StepInput::new());
    assert_eq!(r.verdict, Verdict::Accepted, "{r:?}");
}

/// The program with the 2 ms reflex deadline a policy compiles to (D95),
/// and a sensor `heavy` that makes the reflex run 2,000,000 loop steps,
/// far past 2 ms on any machine (the light body takes microseconds).
fn program_2ms() -> String {
    let p = program()
        .replacen("limits:", "sensors: heavy: N\n  limits:", 1)
        .replacen("deadline 0.05s\n", "deadline 0.002s\n    if present(sense heavy) { for i in 0..<2000000 { let x = 0.001rad } }\n", 1);
    assert!(p.contains("deadline 0.002s") && p.contains("sensors: heavy: N"), "the edits must apply");
    p
}

/// D102 with an explicit 2 ms deadline (the parity tests above use 50 ms
/// so that load cannot make their rounds late). A round that really runs
/// past the deadline releases nothing, keep-out or not: every joint is
/// held at the pose released before it. Rounds that do not overrun follow
/// the zones as before. Under load an ordinary round may also be late; it
/// is then held the same way, so every round is checked to be one of the
/// three outcomes, and the walk goes on until the table stops it.
#[test]
fn a_round_past_its_two_ms_deadline_holds_and_releases_nothing() {
    fn held_for_overrun(r: &hun_interp::safety::StepReport) -> bool {
        r.outcomes.iter().all(|o| matches!(&o.outcome, JointOutcome::Held { reason } if reason.contains("reflex overrun")))
    }
    let core = SafetyCore::load(&program_2ms()).expect("loads");
    let start = [-1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let run = |ctl: &mut dyn FnMut(&StepInput) -> hun_interp::safety::StepReport| {
        // 1. A genuine overrun on a clear move: nothing released.
        let clear = [-1.0, 0.1, 0.1, 0.0, 0.0, 0.0];
        let r = ctl(&propose(&clear).sense("heavy", 1.0));
        assert!(held_for_overrun(&r), "a 2,000,000-step reflex must miss 2 ms: {r:?}");
        assert_eq!(values(&r.commands), start.to_vec(), "the late round's commands must not be released");
        assert!(r.hold_evidence.iter().any(|h| h.starts_with("HOLD(keep)") && h.contains("reflex overrun")), "{:?}", r.hold_evidence);
        // 2. Lean toward the table at 2 ms: each round is accepted (on
        //    time), held (late) or refused for keep-out, and the pose never
        //    goes past the round the zones refuse.
        let mut q = start;
        let mut lean = 1;
        let mut tries = 0;
        let blocked = loop {
            tries += 1;
            assert!(tries < 200, "too many late rounds in a row");
            let mut next = q;
            next[1] = 0.1 * lean as f64;
            next[2] = 0.1 * lean as f64;
            let r = ctl(&propose(&next));
            if r.verdict == Verdict::Accepted && !held_for_overrun(&r) {
                assert_eq!(values(&r.commands), next.to_vec(), "lean {lean}");
                q = next;
                lean += 1;
            } else if held_for_overrun(&r) {
                assert_eq!(values(&r.commands), q.to_vec(), "a late round under load keeps the pose");
            } else {
                assert_eq!(r.verdict, Verdict::Rejected, "{r:?}");
                assert!(r.reject_reasons.iter().any(|m| m.contains("keep-out")), "{r:?}");
                assert_eq!(values(&r.commands), q.to_vec());
                break lean;
            }
        };
        assert!(blocked >= 10, "the table stops the lean at the same round as with 50 ms ({blocked})");
        // 3. A genuine overrun on the move the zones refuse: held, not
        //    rejected, and still nothing released.
        let mut into = q;
        into[1] += 0.1;
        into[2] += 0.1;
        let r = ctl(&propose(&into).sense("heavy", 1.0));
        assert!(held_for_overrun(&r), "{r:?}");
        assert_eq!(values(&r.commands), q.to_vec());
    };
    let mut worker = core.open(&seeds(&start)).expect("open");
    run(&mut |i| worker.step(i));
    worker.close();
    core.run_inline(&seeds(&start), |ctl| run(&mut |i| ctl.step(i))).expect("inline");
    // The C ABI and Session go through the same Session; one overrun there.
    let seed_map: HashMap<String, f64> = seeds(&start).into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    let (Some(mut s), None) = hun_interp::Session::open(&program_2ms(), &seed_map, &HashMap::new()) else { panic!("open") };
    let ai: HashMap<String, f64> = JOINTS.iter().map(|j| (j.to_string(), 0.0)).chain([("j2".to_string(), 0.1)]).collect();
    let o = s.step(&ai, &[("heavy".to_string(), 1.0)].into_iter().collect());
    assert_eq!((o.outcome.as_str(), o.reflex_overruns), ("ok", 1), "{o:?}");
    assert!(o.hold.iter().any(|h| h.starts_with("HOLD(keep)") && h.contains("reflex overrun")), "{:?}", o.hold);
    assert_eq!(s.motors()["j2"], 0.0, "the late round's j2 = 0.1 must not reach the motor");
    s.close();
}
