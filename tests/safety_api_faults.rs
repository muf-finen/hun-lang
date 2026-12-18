//! Fault injection through the typed safety API (issue #54, audit T-4).
//!
//! `tests/fault_injection.rs` drives `Session`; this drives
//! `SafetyController`, the API a Rust host and the ROS 2 bridge use, with
//! the arm3 program from the ROS 2 demo. A seeded campaign sends NaN,
//! infinities, huge, subnormal and out-of-limit proposals, proposals over
//! the rate cap, sensor dropouts and non-finite readings, and names that
//! are not the program's joints or sensors. After every step it checks
//! the report against what the program allows:
//!
//! - every command is finite, inside the joint's limits and within the
//!   0.2 rad cap of the previous command;
//! - a joint moves only when every sensor had a finite reading, and then
//!   only to exactly the value proposed for it (`Commanded`, from AI);
//! - a proposal that is finite, inside limits and within the cap, in a
//!   step with every sensor, is applied (so the checks are not passing
//!   because nothing ever moves).

use hun_interp::safety::{JointOutcome, SafetyCore, StepInput, StepReport, Verdict};

const ARM3: &str = include_str!("../integrations/ros2/arm3.hun");
const JOINTS: [(&str, f64, f64); 3] = [("j1", -2.0, 2.0), ("j2", -1.5, 1.5), ("j3", -2.0, 2.0)];
const SENSORS: [&str; 3] = ["q1", "q2", "q3"];
const CAP: f64 = 0.2;
const EPS: f64 = 1e-9;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn chance(&mut self, p: f64) -> bool {
        (self.next() % 10_000) as f64 / 10_000.0 < p
    }
    fn unit(&mut self) -> f64 {
        (self.next() % 1_000_000) as f64 / 1_000_000.0
    }
    fn pick<T: Copy>(&mut self, xs: &[T]) -> T {
        xs[(self.next() % xs.len() as u64) as usize]
    }
}

fn command(r: &StepReport, joint: &str) -> f64 {
    r.commands.iter().find(|c| c.joint == joint).map(|c| c.value).unwrap_or_else(|| panic!("no command for {joint}: {r:?}"))
}

fn outcome<'a>(r: &'a StepReport, joint: &str) -> &'a JointOutcome {
    &r.outcomes.iter().find(|o| o.joint == joint).unwrap_or_else(|| panic!("no outcome for {joint}: {r:?}")).outcome
}

/// A proposal for one joint: mostly plausible, often hostile.
fn proposal(r: &mut Rng, cur: f64, lo: f64, hi: f64) -> f64 {
    match r.next() % 12 {
        0 => r.pick(&[f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -f64::NAN]),
        1 => r.pick(&[f64::MAX, f64::MIN, 1e308, -1e308]),
        2 => r.pick(&[f64::MIN_POSITIVE, 5e-324, -5e-324, -0.0]),
        3 => lo - 1e-6 - r.unit(),
        4 => hi + 1e-6 + r.unit(),
        5 => cur + CAP + 1e-6 + r.unit(),
        6 => cur - CAP - 1e-6 - r.unit(),
        _ => (cur + (r.unit() * 2.0 - 1.0) * CAP).clamp(lo, hi),
    }
}

fn campaign(seed: u64, steps: usize) -> (usize, usize) {
    let core = SafetyCore::load(ARM3).expect("arm3 loads");
    let mut ctl = core.open(&[("j1", 0.0), ("j2", 0.0), ("j3", 0.0)]).expect("open");
    let mut r = Rng(seed);
    let mut cur = [0.0f64; 3];
    let (mut moved, mut legal_applied) = (0, 0);
    for step in 0..steps {
        let ctx = format!("seed {seed:#x} step {step}");
        let mut input = StepInput::new();
        let mut props: [Option<f64>; 3] = [None; 3];
        for (k, (name, lo, hi)) in JOINTS.iter().enumerate() {
            if r.chance(0.8) {
                let v = proposal(&mut r, cur[k], *lo, *hi);
                props[k] = Some(v);
                input = input.propose(name, v);
            }
        }
        let mut all_sensors = true;
        for s in SENSORS {
            if r.chance(0.08) {
                all_sensors = false;
                continue;
            }
            if r.chance(0.04) {
                all_sensors = false;
                input = input.sense(s, r.pick(&[f64::NAN, f64::INFINITY, f64::NEG_INFINITY]));
            } else {
                input = input.sense(s, r.unit() - 0.5);
            }
        }
        if r.chance(0.05) {
            // Names that are not the program's: never used, only reported.
            input = input.propose(r.pick(&["q1", "J1", "j4", ""]), 0.1).sense(r.pick(&["j1", "Q1", "x"]), 0.1);
        }

        let rep = ctl.step(&input);
        assert_ne!(rep.verdict, Verdict::Held, "{ctx}: arm3 has no trap path: {rep:?}");
        for (k, (name, lo, hi)) in JOINTS.iter().enumerate() {
            let now = command(&rep, name);
            assert!(now.is_finite(), "{ctx}: {name}={now}");
            assert!(*lo - EPS <= now && now <= *hi + EPS, "{ctx}: {name}={now} outside limits");
            assert!((now - cur[k]).abs() <= CAP + EPS, "{ctx}: {name} moved {} -> {now}", cur[k]);
            let commanded = matches!(outcome(&rep, name), JointOutcome::Commanded { .. });
            if now.to_bits() != cur[k].to_bits() || commanded {
                assert!(all_sensors, "{ctx}: {name} moved without every sensor: {rep:?}");
                let p = props[k].unwrap_or_else(|| panic!("{ctx}: {name} moved with no proposal: {rep:?}"));
                assert_eq!(now.to_bits(), p.to_bits(), "{ctx}: {name} got {now}, proposal was {p}");
                assert!(matches!(outcome(&rep, name), JointOutcome::Commanded { from_ai: true }), "{ctx}: {rep:?}");
                if now != cur[k] {
                    moved += 1;
                }
            }
            if let Some(p) = props[k] {
                let legal = p.is_finite() && *lo <= p && p <= *hi && (p - cur[k]).abs() <= CAP;
                if legal && all_sensors {
                    assert_eq!(now.to_bits(), p.to_bits(), "{ctx}: legal proposal {name}={p} was not applied: {rep:?}");
                    legal_applied += 1;
                }
            }
            cur[k] = now;
        }
    }
    ctl.close();
    (moved, legal_applied)
}

#[test]
fn api_campaign_moves_joints_only_to_guarded_proposals() {
    for seed in [0xa11_0001u64, 0xa11_0002, 0xa11_0003, 0xa11_0004] {
        let (moved, legal) = campaign(seed, 1500);
        assert!(moved > 300 && legal > 400, "seed {seed:#x}: moved={moved} legal_applied={legal}");
    }
}

#[test]
fn api_reports_every_name_it_did_not_use() {
    let core = SafetyCore::load(ARM3).unwrap();
    let mut ctl = core.open(&[("j1", 0.0), ("j2", 0.0), ("j3", 0.0)]).unwrap();
    let input = StepInput::new()
        .propose("q1", 0.1)
        .propose("", 0.1)
        .propose("j1 ", 0.1)
        .sense("j1", 0.1)
        .sense("q1", 0.0)
        .sense("q2", 0.0)
        .sense("q3", 0.0);
    let rep = ctl.step(&input);
    assert!(rep.commands.iter().all(|c| c.value == 0.0), "{rep:?}");
    for name in ["proposal:q1", "proposal:", "proposal:j1 ", "sensor:j1"] {
        assert!(rep.unknown_inputs.iter().any(|u| u == name), "{name} not reported: {:?}", rep.unknown_inputs);
    }
}

#[test]
fn api_step_with_no_inputs_at_all_moves_nothing() {
    let core = SafetyCore::load(ARM3).unwrap();
    let mut ctl = core.open(&[("j1", 0.5), ("j2", -0.5), ("j3", 1.0)]).unwrap();
    for _ in 0..50 {
        let rep = ctl.step(&StepInput::new());
        assert_eq!(rep.verdict, Verdict::Accepted, "{rep:?}");
        assert_eq!(rep.missing_sensors, ["q1", "q2", "q3"]);
        let vals: Vec<f64> = rep.commands.iter().map(|c| c.value).collect();
        assert_eq!(vals, [0.5, -0.5, 1.0], "{rep:?}");
    }
}

// D73: a proposal sent in a step where a sensor is missing is not applied
// in that step. It must not be applied later either, in a step that has
// every sensor but no proposal for the joint. Before D73 the held
// proposal stayed queued and reached the motor up to any number of steps
// later, as an AI command the AI was no longer sending.
#[test]
fn a_proposal_held_back_by_a_missing_sensor_is_not_applied_later() {
    let core = SafetyCore::load(ARM3).unwrap();
    let mut ctl = core.open(&[("j1", 0.0), ("j2", 0.0), ("j3", 0.0)]).unwrap();
    let rep = ctl.step(&StepInput::new().propose("j3", 0.15).sense("q1", 0.0).sense("q2", 0.0));
    assert_eq!(command(&rep, "j3"), 0.0, "{rep:?}");
    for _ in 0..100 {
        ctl.step(&StepInput::new().sense("q1", 0.0));
    }
    let rep = ctl.step(&StepInput::new().sense("q1", 0.0).sense("q2", 0.0).sense("q3", 0.0));
    assert_eq!(command(&rep, "j3"), 0.0, "an old proposal reached j3: {rep:?}");
    assert!(!matches!(outcome(&rep, "j3"), JointOutcome::Commanded { .. }), "{rep:?}");
    // A fresh proposal in a step with every sensor still applies.
    let rep = ctl.step(&StepInput::new().propose("j3", 0.15).sense("q1", 0.0).sense("q2", 0.0).sense("q3", 0.0));
    assert_eq!(command(&rep, "j3"), 0.15, "{rep:?}");
    assert!(matches!(outcome(&rep, "j3"), JointOutcome::Commanded { from_ai: true }), "{rep:?}");
}

// D73, the shortest case: the proposal arrives, the very next step has
// every sensor and no proposal.
#[test]
fn a_proposal_is_used_only_in_the_step_that_carries_it() {
    let core = SafetyCore::load(ARM3).unwrap();
    let mut ctl = core.open(&[("j1", 0.0), ("j2", 0.0), ("j3", 0.0)]).unwrap();
    ctl.step(&StepInput::new().propose("j1", 0.1));
    let rep = ctl.step(&StepInput::new().sense("q1", 0.0).sense("q2", 0.0).sense("q3", 0.0));
    assert_eq!(command(&rep, "j1"), 0.0, "{rep:?}");
}
