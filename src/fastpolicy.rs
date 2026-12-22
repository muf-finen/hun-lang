//! The policy fast path (D100): a table checker for policy programs.
//!
//! A policy file (D95/D97) compiles to one fixed shape of HUN program:
//! per joint, "if every required sensor is present and a proposal came,
//! set the joint to guard(proposal)". The engine interprets that program
//! with string-keyed maps and unit-carrying values. This module recognizes
//! exactly that shape and decides each step from fixed arrays, with no heap
//! allocation and no thread. The engine stays the reference: every field of
//! every step must be what the engine gives (`tests/fastpolicy_parity.rs`,
//! `ffi::fast_path_parity`).
//!
//! Two ways in:
//! - automatic: `Session`, the typed API (`safety`) and the C ABI session
//!   run a policy program here (`FastSession`). Their reports, JSON
//!   included, are byte for byte the engine's.
//! - the slot API: `FastPolicy::recognize` and `FastController::step` take
//!   one slot per joint and per sensor and answer codes; `render` turns
//!   them into the engine's `StepReport` when the host wants text.
//!
//! Recognition is strict: the program must pass the engine's own compile
//! gate, and the policy read back from it must write the very same bytes
//! (`policy_text`, the same writer as `hun-interp policy compile`). Any
//! other program, even one that means the same, is left to the engine.
//!
//! What a step does (from checker.rs `run_round`, `eval_call("guard")`,
//! `exec_stmt(SetMotor)`, D38.1, D39, D69, D86, D99, D103), for this program:
//! 1. round start: the released state is the current motors (D99).
//! 2. think: each joint's proposal is the host's value for it, if any.
//!    Its time is checked against the think deadline: late counts only.
//!    (Here think does no work, so only preemption can make it late.)
//! 3. reflex, joints in declaration order: the required sensors are read
//!    in order; the first one missing marks the round's sensor loss and
//!    skips the joint. With a proposal, guard rejects a non-finite value,
//!    then a move past the rate cap (|x - prev| > cap + eps, a capped joint
//!    with no value yet is free), then a value outside [lo, hi]. A reject
//!    under `hold: zero` sets an uncapped joint to 0. A pass sets the joint.
//! 4. after reflex, a sensor loss applies the hold policy to the robot.
//! 5. a reflex past its deadline releases none of its commands (D86) and
//!    ten in a row trap; a trap goes back to the released state, holds, and
//!    sets every speed joint that has a value to 0 (D103).
//! 6. a speed joint this round released no command for is set to 0 (D103).
//! 7. once trapped, every later step answers the trap's report.

use crate::checker::{no_stop, JointEvent, NoStop};
use crate::parser::{Expr, Robot, Stmt};
use crate::safety::{JointOutcome, JointReport, MotorCommand, OpenError, StepReport, Verdict};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Most joints and sensors the fast path takes (one bit each in a u64).
pub const MAX_JOINTS: usize = 64;
pub const MAX_SENSORS: usize = 64;

/// One joint of a recognized policy program.
#[derive(Debug, Clone)]
pub struct FastJoint {
    name: String,
    unit: String,
    lo: f64,
    hi: f64,
    cap: Option<f64>,
    /// Required sensors, as indices into `sensors`, in the order checked.
    requires: Vec<usize>,
    /// Line of this joint's `guard` in the program (for reject reasons).
    line: usize,
    /// cap + D38.1 epsilon.
    cap_eps: f64,
    /// The unit is a rate (`.../s`, D86).
    rate_unit: bool,
    /// Why it may not be set to 0 from every value it can have (D86).
    no_stop: Option<NoStop>,
}

/// A policy program the fast path can run, with everything a step needs
/// precomputed.
#[derive(Debug, Clone)]
pub struct FastPolicy {
    name: String,
    hold_zero: bool,
    joints: Vec<FastJoint>,
    sensors: Vec<(String, String)>,
    /// Sensor indices in name order, for the sorted missing lists.
    sensors_sorted: Vec<usize>,
    all_sensors: u64,
    /// Joints without a rate cap (the ones `hold: zero` sets to 0, D39).
    uncapped: u64,
    hold_zero_missing_line: String,
    reflex_deadline_s: f64,
    think_deadline_s: f64,
    /// The program text, for an engine fallback or a check.
    source: String,
}

impl FastJoint {
    pub fn name(&self) -> &str { &self.name }
    pub fn unit(&self) -> &str { &self.unit }
    pub fn lo(&self) -> f64 { self.lo }
    pub fn hi(&self) -> f64 { self.hi }
    pub fn cap(&self) -> Option<f64> { self.cap }
    /// Required sensors, as indices into `FastPolicy::sensors`, in order.
    pub fn requires(&self) -> &[usize] { &self.requires }
}

fn bit(i: usize) -> u64 {
    1u64 << i
}

/// D38.1: the rate cap tolerance, as `checker::rate_eps`.
fn rate_eps(cap: f64) -> f64 {
    cap.abs() * 1e-9 + 1e-12
}

/// `x` as Python's `repr` writes it (src/policy.rs `number`).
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

/// The program `hun-interp policy compile` writes for this policy, byte for
/// byte (src/policy.rs `to_hun`).
fn policy_text(name: &str, hold_zero: bool, sensors: &[(String, String)], joints: &[FastJoint]) -> String {
    let list = |items: Vec<String>| items.join(", ");
    let mut out = format!("hun 0\nrobot {name} {{\n");
    let mut line = |text: String| {
        out.push_str(&text);
        out.push('\n');
    };
    line(format!("  joints: {}", list(joints.iter().map(|j| format!("{}: {}", j.name, j.unit)).collect())));
    if !sensors.is_empty() {
        // The parser keeps `dimensionless` as an empty unit.
        let unit = |u: &str| if u.is_empty() { "dimensionless".to_string() } else { u.to_string() };
        line(format!("  sensors: {}", list(sensors.iter().map(|(s, u)| format!("{s}: {}", unit(u))).collect())));
    }
    let limits = joints.iter().map(|j| format!("{}: {}{u}..{}{u}", j.name, number(j.lo), number(j.hi), u = j.unit));
    line(format!("  limits: {}", list(limits.collect())));
    let capped: Vec<String> = joints.iter().filter_map(|j| j.cap.map(|c| format!("{}: {}{}", j.name, number(c), j.unit))).collect();
    if !capped.is_empty() {
        line(format!("  ratelimits: {}", list(capped)));
    }
    line(format!("  hold: {}", if hold_zero { "zero" } else { "keep" }));
    line("  reflex enforce() -> dimensionless {".into());
    line("    deadline 0.002s".into());
    for j in joints {
        let name = &j.name;
        let mut command = format!("if present(proposal_{name}) {{ set {name} = guard(unwrap_untrusted(proposal_{name}), {name}) }}");
        for &s in j.requires.iter().rev() {
            command = format!("if present(sense {}) {{ {command} }}", sensors[s].0);
        }
        line(format!("    {command}"));
    }
    line("    return 0.0".into());
    line("  }".into());
    line("  think accept() -> dimensionless {".into());
    line("    deadline 0.1s".into());
    for j in joints {
        line(format!("    propose {0} = ai(\"{0}\")", j.name));
    }
    line("    return 0.0".into());
    line("  }".into());
    line("  main { print(0) }".into());
    line("}".into());
    out
}

/// One reflex statement: the sensors it checks (in order) and its joint.
fn read_joint_stmt(s: &Stmt) -> Option<(Vec<String>, String)> {
    let mut requires = Vec::new();
    let mut s = s;
    loop {
        let Stmt::If(Expr::Call(f, args, _), then, els, _) = s else { return None };
        if f != "present" || args.len() != 1 || then.len() != 1 || !els.is_empty() {
            return None;
        }
        match &args[0] {
            Expr::Call(g, a, _) if g == "sense" && a.len() == 1 => {
                let Expr::Var(sensor, _) = &a[0] else { return None };
                requires.push(sensor.clone());
                s = &then[0];
            }
            Expr::Var(p, _) => {
                let joint = p.strip_prefix("proposal_")?;
                return Some((requires, joint.to_string()));
            }
            _ => return None,
        }
    }
}

impl FastPolicy {
    /// The fast path for `src`, or `None` when `src` is not exactly a
    /// policy program (then the engine runs it).
    pub fn recognize(src: &str) -> Option<Arc<FastPolicy>> {
        let owned = src.to_owned();
        // The engine's own gate, on its big-stack worker: nothing the
        // engine refuses gets a fast path.
        crate::on_big_stack(move || {
            let prog = crate::compile_gate(&owned).ok()?;
            FastPolicy::from_program(&owned, &prog.robot).map(Arc::new)
        })
    }

    /// The fast path for a program that already passed the compile gate.
    pub(crate) fn from_program(src: &str, r: &Robot) -> Option<FastPolicy> {
        // D102: the fast path has no keep-out check, so a robot with zones
        // always runs on the engine. The byte check below refuses such a
        // program too (the policy writer here writes no zone lines); this
        // says it outright, so the two cannot drift apart.
        if r.zones.is_some() {
            return None;
        }
        if r.min_period_s.is_some() || !r.fns.is_empty() || r.reflexes.len() != 1 || r.thinks.len() != 1 {
            return None;
        }
        if r.joints.is_empty() || r.joints.len() > MAX_JOINTS || r.sensors.len() > MAX_SENSORS {
            return None;
        }
        let reflex = &r.reflexes[0];
        let think = &r.thinks[0];
        // deadline, one statement per joint, return
        if reflex.body.len() != r.joints.len() + 2 {
            return None;
        }
        let header = 3 + usize::from(!r.sensors.is_empty()) + 1 + usize::from(!r.ratelimits.is_empty()) + 1;
        let mut joints = Vec::with_capacity(r.joints.len());
        for (i, (name, unit)) in r.joints.iter().enumerate() {
            let (sensors, joint) = read_joint_stmt(&reflex.body[i + 1])?;
            if &joint != name {
                return None;
            }
            let requires = sensors
                .iter()
                .map(|s| r.sensors.iter().position(|(n, _)| n == s))
                .collect::<Option<Vec<usize>>>()?;
            let (_, lo, hi, _) = r.limits.iter().find(|(j, ..)| j == name)?;
            let cap = r.ratelimits.iter().find(|(j, ..)| j == name).map(|(_, v, _)| *v);
            // D103: as `session_gate`; `recognize` reaches here without it.
            if crate::checker::speed_stop_violation(name, *lo, *hi, unit, cap).is_some() {
                return None;
            }
            joints.push(FastJoint {
                name: name.clone(),
                unit: unit.clone(),
                lo: *lo,
                hi: *hi,
                cap,
                requires,
                // reflex line, deadline line, then one line per joint
                line: header + 2 + i + 1,
                cap_eps: cap.map(|c| c + rate_eps(c)).unwrap_or(f64::INFINITY),
                rate_unit: unit.contains("/s"),
                no_stop: no_stop(*lo, *hi, cap),
            });
        }
        // The whole program, byte for byte, is the policy shape. This also
        // pins the deadlines, think, main, and every number's spelling.
        if policy_text(&r.name, r.hold_zero, &r.sensors, &joints) != src {
            return None;
        }
        let mut sensors_sorted: Vec<usize> = (0..r.sensors.len()).collect();
        sensors_sorted.sort_by(|a, b| r.sensors[*a].0.cmp(&r.sensors[*b].0));
        let uncapped = joints.iter().enumerate().filter(|(_, j)| j.cap.is_none()).fold(0, |m, (i, _)| m | bit(i));
        // checker.rs `hold_zero_missing_line`
        let hold_zero_missing_line = {
            let kept: Vec<&str> = joints.iter().filter(|j| j.cap.is_some()).map(|j| j.name.as_str()).collect();
            let zeroed: Vec<&str> = joints.iter().filter(|j| j.cap.is_none()).map(|j| j.name.as_str()).collect();
            if kept.is_empty() {
                "HOLD(zero) (missing sensor)".to_string()
            } else {
                let zeroed = if zeroed.is_empty() { "none".to_string() } else { zeroed.join(", ") };
                format!("HOLD(zero) (missing sensor) zeroed {zeroed}; kept {} (ratelimits, D39)", kept.join(", "))
            }
        };
        Some(FastPolicy {
            name: r.name.clone(),
            hold_zero: r.hold_zero,
            joints,
            sensors: r.sensors.clone(),
            sensors_sorted,
            all_sensors: if r.sensors.len() == 64 { u64::MAX } else { bit(r.sensors.len()) - 1 },
            uncapped,
            hold_zero_missing_line,
            reflex_deadline_s: reflex.deadline_s,
            think_deadline_s: think.deadline_s,
            source: src.to_string(),
        })
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    /// Read-only: a `FastPolicy` only comes from `recognize`, so what it
    /// enforces is always the program it matched byte for byte.
    pub fn joints(&self) -> &[FastJoint] {
        &self.joints
    }

    /// (name, unit) per sensor; the unit is empty for `dimensionless`.
    pub fn sensors(&self) -> &[(String, String)] {
        &self.sensors
    }

    pub fn robot_name(&self) -> &str {
        &self.name
    }

    pub fn hold_zero(&self) -> bool {
        self.hold_zero
    }

    /// Open a controller from the robot's real joint positions. Refuses the
    /// same seeds as `SafetyCore::open`, with the same message. Seed speed
    /// joints, or stop the drive first, as for `SafetyCore::open` (D103):
    /// a new controller does not know that a joint is moving.
    pub fn open(self: &Arc<Self>, seeds: &[(&str, f64)]) -> Result<FastController, OpenError> {
        let map = crate::safety::seed_map(seeds)?;
        if let Some(message) = crate::check_session_seeds(&self.robot_for_seed_check(), &map) {
            return Err(OpenError { message });
        }
        Ok(self.controller(&map))
    }

    /// A controller from seeds that already passed `check_session_seeds`.
    pub(crate) fn controller(self: &Arc<Self>, seeds: &HashMap<String, f64>) -> FastController {
        let n = self.joints.len();
        let mut run = Run {
            motors: vec![0.0; n],
            has: 0,
            released: vec![0.0; n],
            released_has: 0,
            alive: true,
            rejects: 0,
            overruns: 0,
            think_overruns: 0,
            reflex_overruns: 0,
            streak: 0,
            clock: Clock::System,
            force_late: (false, false),
            report: FastReport {
                outcome: Outcome::Ok,
                events: vec![Event::Unchanged; n],
                rejects: Vec::with_capacity(n),
                holds: Vec::with_capacity(n + 5),
                trap: None,
                trap_motors: vec![0.0; n],
                trap_has: 0,
                overrun_stopped: 0,
                speed_stopped: 0,
                think_late: false,
                reflex_late: false,
                rejects_total: 0,
                overruns_total: 0,
                think_overruns_total: 0,
                reflex_overruns_total: 0,
                missing: 0,
                nonfinite: 0,
            },
        };
        // `seed_motor_for_session`: finite seeds of declared joints.
        for (j, v) in seeds {
            if let Some(i) = self.joints.iter().position(|x| x.name == *j) {
                if v.is_finite() {
                    run.motors[i] = *v;
                    run.has |= bit(i);
                }
            }
        }
        FastController { p: Arc::clone(self), s: run }
    }

    /// The parts of a `Robot` that `check_session_seeds` reads.
    fn robot_for_seed_check(&self) -> Robot {
        Robot {
            joints: self.joints.iter().map(|j| (j.name.clone(), j.unit.clone())).collect(),
            limits: self.joints.iter().map(|j| (j.name.clone(), j.lo, j.hi, j.unit.clone())).collect(),
            ratelimits: self.joints.iter().filter_map(|j| j.cap.map(|c| (j.name.clone(), c, j.unit.clone()))).collect(),
            ..Robot::default()
        }
    }
}

/// Where a controller reads the time for its deadlines.
enum Clock {
    System,
    /// Tests: each read returns the next of these offsets from `base`.
    #[allow(dead_code)]
    Scripted { base: Instant, offsets: Vec<Duration>, next: usize },
}

impl Clock {
    #[inline]
    fn now(&mut self) -> Instant {
        match self {
            Clock::System => Instant::now(),
            Clock::Scripted { base, offsets, next } => {
                let t = *base + offsets[*next];
                *next += 1;
                t
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Ok,
    Reject,
    Trap,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Event {
    Unchanged,
    Commanded,
    HeldMissing,
    HeldOverrun,
    HeldOverrunZero,
    /// D103: no speed command released this round.
    HeldSpeed,
    HeldTrap,
    /// Index into the step's rejects.
    Rejected(u32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum RejectKind {
    NotFinite,
    Rate,
    Range,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Reject {
    joint: u32,
    kind: RejectKind,
    value: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Hold {
    ZeroReject(u32),
    MissingKeep,
    MissingZero,
    Overrun,
    /// D103: the joints in `speed_stopped` were set to 0.
    Speed,
    Trap,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Trap {
    Overrun10x,
    /// joint, and why it cannot be set to 0
    CannotStop(u32, NoStop),
}

/// What one step decided, as codes. `FastController::render` turns it into
/// the engine's `StepReport`, strings included.
#[derive(Debug, Clone)]
pub struct FastReport {
    outcome: Outcome,
    events: Vec<Event>,
    rejects: Vec<Reject>,
    holds: Vec<Hold>,
    trap: Option<Trap>,
    trap_motors: Vec<f64>,
    trap_has: u64,
    overrun_stopped: u64,
    speed_stopped: u64,
    think_late: bool,
    reflex_late: bool,
    rejects_total: u64,
    overruns_total: u64,
    think_overruns_total: u64,
    reflex_overruns_total: u64,
    missing: u64,
    nonfinite: u64,
}

impl FastReport {
    pub fn verdict(&self) -> Verdict {
        match self.outcome {
            Outcome::Ok => Verdict::Accepted,
            Outcome::Reject => Verdict::Rejected,
            Outcome::Trap => Verdict::Held,
        }
    }
}

/// `step` was given slices that do not have one slot per joint and one
/// per sensor. Nothing ran, so the drive keeps its last speed (D103, see
/// [`FastController::step`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputShapeError {
    pub joints: usize,
    pub sensors: usize,
    pub proposals_given: usize,
    pub sensors_given: usize,
}

/// A running fast-path controller. Same decisions as the engine's
/// controllers for the same inputs; all state in fixed arrays.
pub struct FastController {
    p: Arc<FastPolicy>,
    s: Run,
}

/// A controller's state. Kept apart from the policy so a step can read the
/// policy while it writes the state.
struct Run {
    motors: Vec<f64>,
    has: u64,
    released: Vec<f64>,
    released_has: u64,
    alive: bool,
    rejects: u64,
    overruns: u64,
    think_overruns: u64,
    reflex_overruns: u64,
    streak: u32,
    clock: Clock,
    report: FastReport,
    /// Tests only: the next round's think / reflex counts as late.
    force_late: (bool, bool),
}

impl FastController {
    /// Tests only: the next step's think and/or reflex counts as late, as
    /// `test_late_rounds::set` does for the engine, so parity tests can
    /// compare D86 and its trap.
    #[cfg(test)]
    pub(crate) fn force_late_for_test(&mut self, think: bool, reflex: bool) {
        self.s.force_late = (think, reflex);
    }

    /// One control round. `proposals[i]` is the AI value for joint `i`
    /// (declaration order), `None` when none came; `sensors[i]` is sensor
    /// `i`'s reading, `None` when none came. A non-finite reading counts as
    /// missing, as at the typed API and the C ABI (D61, D76).
    ///
    /// Slices of the wrong length are refused with no change to any state
    /// (no round runs), so a host bug cannot panic the safety layer. No
    /// speed joint is set to 0 by such a call (D103): treat the `Err` as "no
    /// command was sent", and if it repeats, stop the drive.
    pub fn step(&mut self, proposals: &[Option<f64>], sensors: &[Option<f64>]) -> Result<&FastReport, InputShapeError> {
        let p = &*self.p;
        if proposals.len() != p.joints.len() || sensors.len() != p.sensors.len() {
            return Err(InputShapeError { joints: p.joints.len(), sensors: p.sensors.len(), proposals_given: proposals.len(), sensors_given: sensors.len() });
        }
        let mut present = 0u64;
        let mut nonfinite = 0u64;
        for (i, s) in sensors.iter().enumerate() {
            match s {
                Some(v) if v.is_finite() => present |= bit(i),
                Some(_) => nonfinite |= bit(i),
                None => {}
            }
        }
        self.s.report.missing = p.all_sensors & !present;
        self.s.report.nonfinite = nonfinite;
        self.s.round(p, proposals, present);
        Ok(&self.s.report)
    }

    /// The round itself, for the session layer: `present` has a bit per
    /// sensor that counts as present (the caller decides what a reading is).
    pub(crate) fn step_present(&mut self, proposals: &[Option<f64>], present: u64) -> &FastReport {
        self.s.round(&self.p, proposals, present);
        &self.s.report
    }

    /// The motor value to send for joint `i`, if it has one.
    #[inline]
    pub fn command(&self, i: usize) -> Option<f64> {
        (self.s.has & bit(i) != 0).then(|| self.s.motors[i])
    }

    pub fn report(&self) -> &FastReport {
        &self.s.report
    }

    pub fn is_held(&self) -> bool {
        !self.s.alive
    }

    fn trap_text(&self, t: Trap) -> String {
        match t {
            Trap::Overrun10x => format!("reflex overrun 10x (deadline {}s)", self.p.reflex_deadline_s),
            Trap::CannotStop(i, cause) => {
                let j = &self.p.joints[i as usize];
                let why = if cause == NoStop::Ratelimit { "its ratelimit" } else { "its limits" };
                format!(
                    "reflex overrun: joint '{}' is in {} and cannot be set to 0 within {why}, so its speed would be repeated (D86)",
                    j.name, j.unit
                )
            }
        }
    }

    fn held_text(&self, e: Event, trap: Option<&str>) -> String {
        match e {
            Event::HeldMissing => "missing sensor".into(),
            Event::HeldOverrun => "reflex overrun".into(),
            Event::HeldOverrunZero => "reflex overrun: set to 0".into(),
            Event::HeldSpeed => "no speed command released this round: set to 0".into(),
            _ => format!("trap: {}", trap.unwrap_or("")),
        }
    }

    fn reject_text(&self, r: &Reject) -> String {
        let j = &self.p.joints[r.joint as usize];
        let (ln, jt) = (j.line, &j.name);
        match r.kind {
            RejectKind::NotFinite => format!("line {ln}: joint '{jt}' value is not finite"),
            RejectKind::Rate => format!("line {ln}: joint '{jt}' exceeds ratelimit (per-round travel cap)"),
            RejectKind::Range => {
                format!("line {ln}: joint '{jt}' value {} out of range [{}, {}] (limits)", r.value, j.lo, j.hi)
            }
        }
    }

    /// The joints in `mask`, in declaration order, joined by `, `.
    fn joint_list(&self, mask: u64) -> String {
        let names: Vec<&str> = self.p.joints.iter().enumerate().filter(|(i, _)| mask & bit(*i) != 0).map(|(_, j)| j.name.as_str()).collect();
        names.join(", ")
    }

    fn hold_text(&self, h: &Hold) -> String {
        let p = &*self.p;
        match h {
            Hold::ZeroReject(i) => {
                let j = &p.joints[*i as usize];
                format!("HOLD(zero) {}=0.00{} (reject)", j.name, j.unit)
            }
            Hold::MissingKeep => "HOLD(keep) (missing sensor)".to_string(),
            Hold::MissingZero => p.hold_zero_missing_line.clone(),
            Hold::Overrun => {
                let stopped = self.s.report.overrun_stopped;
                if stopped == 0 {
                    "HOLD(keep) (reflex overrun)".to_string()
                } else {
                    format!("HOLD(keep) (reflex overrun; set to 0: {})", self.joint_list(stopped))
                }
            }
            Hold::Speed => format!("HOLD(speed) set to 0: {} (no command released this round, D103)", self.joint_list(self.s.report.speed_stopped)),
            Hold::Trap => {
                let held: Vec<String> = p
                    .joints
                    .iter()
                    .enumerate()
                    .map(|(i, j)| {
                        if self.s.report.trap_has & bit(i) != 0 {
                            format!("{}={:.2}{}", j.name, self.s.report.trap_motors[i], j.unit)
                        } else {
                            format!("{}=<unset>", j.name)
                        }
                    })
                    .collect();
                format!("HOLD({}) {}", if p.hold_zero { "zero" } else { "keep" }, held.join(" "))
            }
        }
    }

    /// The last step's report in the engine's form (allocates; not for the
    /// control loop). Unknown inputs cannot occur here: inputs are slots.
    pub fn render(&self) -> StepReport {
        let p = &*self.p;
        let r = &self.s.report;
        let trap = r.trap.map(|t| self.trap_text(t));
        let outcomes = p
            .joints
            .iter()
            .zip(&r.events)
            .map(|(j, e)| {
                let outcome = match e {
                    Event::Unchanged => JointOutcome::Unchanged,
                    Event::Commanded => JointOutcome::Commanded { from_ai: true },
                    held @ (Event::HeldMissing | Event::HeldOverrun | Event::HeldOverrunZero | Event::HeldSpeed | Event::HeldTrap) => {
                        JointOutcome::Held { reason: self.held_text(*held, trap.as_deref()) }
                    }
                    Event::Rejected(k) => JointOutcome::Rejected { reason: self.reject_text(&r.rejects[*k as usize]) },
                };
                JointReport { joint: j.name.clone(), outcome }
            })
            .collect();
        let commands = p
            .joints
            .iter()
            .enumerate()
            .filter_map(|(i, j)| self.command(i).map(|v| MotorCommand { joint: j.name.clone(), value: v, unit: j.unit.clone() }))
            .collect();
        let names = |mask: u64| -> Vec<String> {
            p.sensors_sorted.iter().filter(|&&s| mask & bit(s) != 0).map(|&s| p.sensors[s].0.clone()).collect()
        };
        let mut deadline_miss = Vec::new();
        if r.think_late {
            deadline_miss.push("think".to_string());
        }
        if r.reflex_late {
            deadline_miss.push("reflex".to_string());
        }
        crate::safety::step_report_from_parts(
            match r.outcome {
                Outcome::Ok => Verdict::Accepted,
                Outcome::Reject => Verdict::Rejected,
                Outcome::Trap => Verdict::Held,
            },
            outcomes,
            commands,
            r.rejects.iter().map(|x| self.reject_text(x)).collect(),
            trap,
            r.holds.iter().map(|h| self.hold_text(h)).collect(),
            names(r.missing),
            names(r.nonfinite),
            [r.rejects_total, r.overruns_total, r.think_overruns_total, r.reflex_overruns_total],
            deadline_miss,
        )
    }
}

impl Run {
    fn round(&mut self, p: &FastPolicy, proposals: &[Option<f64>], present: u64) {
        // Tests only: a forced late round is for the round this call runs.
        // A trapped controller runs none, so the force is dropped; the
        // engine drops its pending force on reopen, the only way on.
        let (force_think, force_reflex) = std::mem::take(&mut self.force_late);
        if !self.alive {
            // The trap's report, forever (SessionCore::step `locked`).
            return;
        }
        let rejects_before = self.rejects;
        {
            let r = &mut self.report;
            r.events.fill(Event::Unchanged);
            r.rejects.clear();
            r.holds.clear();
            r.overrun_stopped = 0;
            r.speed_stopped = 0;
            r.think_late = false;
            r.reflex_late = false;
        }
        // Round start: what is released now is what a trap goes back to
        // (anchor_rates, D99). Think does not move motors, so this is also
        // the state before reflex (D86).
        self.released.copy_from_slice(&self.motors);
        self.released_has = self.has;

        // think: the proposals are the host's values, so there is no think
        // work here. The engine times its think (D16: late counts, never
        // holds); this keeps the same rule on the same clock, which in
        // practice only fires if this thread is preempted right here.
        let t0 = self.clock.now();
        let t1 = self.clock.now();
        if force_think || t1.saturating_duration_since(t0).as_secs_f64() > p.think_deadline_s {
            self.overruns += 1;
            self.think_overruns += 1;
            self.report.think_late = true;
        }

        // reflex
        let mut missing = false;
        // D103: the joints that got an accepted command this round.
        let mut commanded = 0u64;
        for (i, j) in p.joints.iter().enumerate() {
            let mut sensors_ok = true;
            for &s in &j.requires {
                if present & bit(s) == 0 {
                    missing = true;
                    sensors_ok = false;
                    break;
                }
            }
            if !sensors_ok {
                continue;
            }
            let Some(x) = proposals[i] else { continue };
            let prev = (self.has & bit(i) != 0).then(|| self.motors[i]);
            let rate_bad = match (j.cap, prev) {
                // A capped joint with no value yet: the first command is
                // free (D38.1); seeds make this unreachable at open.
                (Some(_), Some(prev)) => (x - prev).abs() > j.cap_eps,
                _ => false,
            };
            let kind = if !x.is_finite() {
                Some(RejectKind::NotFinite)
            } else if rate_bad {
                Some(RejectKind::Rate)
            } else if x < j.lo || x > j.hi {
                Some(RejectKind::Range)
            } else {
                None
            };
            match kind {
                Some(kind) => {
                    self.rejects += 1;
                    let r = &mut self.report;
                    r.events[i] = Event::Rejected(r.rejects.len() as u32);
                    r.rejects.push(Reject { joint: i as u32, kind, value: x });
                    if p.hold_zero && j.cap.is_none() {
                        self.motors[i] = 0.0;
                        self.has |= bit(i);
                        r.holds.push(Hold::ZeroReject(i as u32));
                    }
                }
                None => {
                    self.motors[i] = x;
                    self.has |= bit(i);
                    self.report.events[i] = Event::Commanded;
                    commanded |= bit(i);
                }
            }
        }
        if missing {
            if p.hold_zero {
                self.zero_uncapped(p);
                self.report.holds.push(Hold::MissingZero);
            } else {
                self.report.holds.push(Hold::MissingKeep);
            }
            // mark_hold: a zeroed joint is Held whatever happened; any other
            // only if nothing happened to it this step.
            for (i, e) in self.report.events.iter_mut().enumerate() {
                if (p.hold_zero && p.uncapped & bit(i) != 0) || *e == Event::Unchanged {
                    *e = Event::HeldMissing;
                }
            }
        }
        let t2 = self.clock.now();
        if force_reflex || t2.saturating_duration_since(t1).as_secs_f64() > p.reflex_deadline_s {
            self.overruns += 1;
            self.reflex_overruns += 1;
            self.report.reflex_late = true;
            self.drop_late_round(p, missing);
            self.streak += 1;
            if self.streak >= 10 && self.alive {
                self.trap(p, Trap::Overrun10x);
            }
        } else {
            self.streak = 0;
        }
        // A late round has set its speed joints to 0 above, so the commands
        // it took back leave nothing here to stop.
        if self.alive {
            let stopped = self.stop_speeds(p, commanded);
            if stopped != 0 {
                let r = &mut self.report;
                r.speed_stopped = stopped;
                r.holds.push(Hold::Speed);
                for (i, e) in r.events.iter_mut().enumerate() {
                    if stopped & bit(i) != 0 && *e == Event::Unchanged {
                        *e = Event::HeldSpeed;
                    }
                }
            }
        }

        let r = &mut self.report;
        r.outcome = if !self.alive {
            Outcome::Trap
        } else if self.rejects > rejects_before {
            Outcome::Reject
        } else {
            Outcome::Ok
        };
        r.rejects_total = self.rejects;
        r.overruns_total = self.overruns;
        r.think_overruns_total = self.think_overruns;
        r.reflex_overruns_total = self.reflex_overruns;
    }

    fn zero_uncapped(&mut self, p: &FastPolicy) {
        for (i, j) in p.joints.iter().enumerate() {
            if j.cap.is_none() {
                self.motors[i] = 0.0;
                self.has |= bit(i);
            }
        }
    }

    /// D103 (`stop_speeds`): set each speed joint outside `keep` that has a
    /// non-zero value to 0. Returns the joints it stopped.
    fn stop_speeds(&mut self, p: &FastPolicy, keep: u64) -> u64 {
        let mut stopped = 0u64;
        for (i, j) in p.joints.iter().enumerate() {
            if j.rate_unit && self.has & !keep & bit(i) != 0 && self.motors[i] != 0.0 {
                self.motors[i] = 0.0;
                stopped |= bit(i);
            }
        }
        stopped
    }

    /// D86 (`drop_late_reflex_round`): a late reflex releases none of its
    /// commands.
    fn drop_late_round(&mut self, p: &FastPolicy, missing: bool) {
        self.motors.copy_from_slice(&self.released);
        self.has = self.released_has;
        if missing && p.hold_zero {
            self.zero_uncapped(p);
        }
        let mut stopped = 0u64;
        let mut cannot_stop: Option<Trap> = None;
        for (i, j) in p.joints.iter().enumerate() {
            if !j.rate_unit || self.has & bit(i) == 0 {
                continue;
            }
            if self.motors[i] == 0.0 {
                continue;
            }
            match j.no_stop {
                None => {
                    self.motors[i] = 0.0;
                    stopped |= bit(i);
                }
                Some(cause) => {
                    cannot_stop.get_or_insert(Trap::CannotStop(i as u32, cause));
                }
            }
        }
        self.released.copy_from_slice(&self.motors);
        self.released_has = self.has;
        self.report.overrun_stopped = stopped;
        self.report.holds.push(Hold::Overrun);
        for (i, e) in self.report.events.iter_mut().enumerate() {
            *e = if stopped & bit(i) != 0 { Event::HeldOverrunZero } else { Event::HeldOverrun };
        }
        if let Some(t) = cannot_stop {
            self.trap(p, t);
        }
    }

    /// `Interp::trap` (D99, D103, SPEC section 11).
    fn trap(&mut self, p: &FastPolicy, why: Trap) {
        if self.alive {
            self.motors.copy_from_slice(&self.released);
            self.has = self.released_has;
            if p.hold_zero {
                self.zero_uncapped(p);
            }
            // D103: for a trap added later; today's follow `drop_late_round`,
            // which stopped every speed a loadable program can have.
            self.stop_speeds(p, 0);
            self.report.trap_motors.copy_from_slice(&self.motors);
            self.report.trap_has = self.has;
            self.report.holds.push(Hold::Trap);
            self.report.events.fill(Event::HeldTrap);
            self.report.trap = Some(why);
        }
        self.alive = false;
    }
}


/// A HUN session on the fast path: what `Session` and the typed API's
/// inline mode run for a policy program. For the same inputs it answers
/// the same `Outcome` and joint events as the engine's `SessionCore::step`,
/// and it fails closed the same way if a step panics.
pub(crate) struct FastSession {
    ctl: FastController,
    /// `ai:<joint>`: the legacy proposal channel in the sensor map (D17).
    ai_keys: Vec<String>,
    proposals: Vec<Option<f64>>,
    locked: Option<(crate::Outcome, crate::JointEvents)>,
    poisoned: bool,
    motors: HashMap<String, f64>,
    no_motors: HashMap<String, f64>,
    #[cfg(test)]
    pub(crate) panic_next_step: bool,
}

impl FastSession {
    /// `seeds` must already have passed `check_session_seeds`.
    pub(crate) fn new(p: Arc<FastPolicy>, seeds: &HashMap<String, f64>) -> FastSession {
        let ctl = p.controller(seeds);
        let mut s = FastSession {
            ai_keys: p.joints.iter().map(|j| format!("ai:{}", j.name)).collect(),
            proposals: vec![None; p.joints.len()],
            ctl,
            locked: None,
            poisoned: false,
            motors: HashMap::new(),
            no_motors: HashMap::new(),
            #[cfg(test)]
            panic_next_step: false,
        };
        s.sync_motors();
        s
    }

    #[cfg(test)]
    pub(crate) fn force_late_for_test(&mut self, think: bool, reflex: bool) {
        self.ctl.force_late_for_test(think, reflex);
    }

    /// One round with the engine's inputs: `ai` (joint -> value) and the
    /// sensor map as the engine gets it. A sensor is present when its name
    /// is a key with a reading, by the engine's own rule
    /// ([`crate::is_sensor_reading`], D101): a NaN or infinite value is
    /// Missing, on every entry point. A proposal comes from `ai`, else from
    /// the legacy `ai:<joint>` key (D17), whatever its value, so a NaN
    /// proposal still reaches the guard and is rejected there.
    pub(crate) fn step(&mut self, ai: &HashMap<String, f64>, sensors: &HashMap<String, f64>, motor_strings: bool) -> (crate::Outcome, crate::JointEvents) {
        if let Some(l) = &self.locked {
            return l.clone();
        }
        let p = Arc::clone(&self.ctl.p);
        for (i, j) in p.joints.iter().enumerate() {
            self.proposals[i] = ai.get(&j.name).copied().or_else(|| sensors.get(&self.ai_keys[i]).copied());
        }
        let mut present = 0u64;
        for (i, (name, _)) in p.sensors.iter().enumerate() {
            if sensors.get(name).is_some_and(|v| crate::is_sensor_reading(name, *v)) {
                present |= bit(i);
            }
        }
        #[cfg(test)]
        let inject = std::mem::take(&mut self.panic_next_step);
        // As SessionCore::step: the round and its report are built inside
        // the guard, so any panic in the step fails closed.
        let round = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            #[cfg(test)]
            if inject {
                panic!("injected test panic");
            }
            self.ctl.step_present(&self.proposals, present);
            self.sync_motors();
            let trapped = !self.ctl.s.alive;
            (self.outcome(motor_strings || trapped), trapped)
        }));
        let Ok((result, trapped)) = round else {
            // As SessionCore::step: fail closed, no motor reported again.
            self.poisoned = true;
            let why = "internal panic in a session step";
            let out = crate::Outcome {
                outcome: "trap".into(), lines: vec![], motors: HashMap::new(), motors_exact: HashMap::new(), reject_reasons: vec![],
                joint_order: p.joints.iter().map(|j| j.name.clone()).collect(), rejects: 0, overruns: 0, think_overruns: 0, reflex_overruns: 0, deadline_miss: vec![],
                trap: Some(why.into()), hold: vec![], error: None,
            };
            let events: crate::JointEvents = p.joints.iter().map(|j| (j.name.clone(), JointEvent::Held(why.into()))).collect();
            self.locked = Some((out.clone(), events.clone()));
            return (out, events);
        };
        if trapped {
            self.locked = Some(result.clone());
        }
        result
    }

    /// Start over from `seeds`, as `SessionCore::reopen`: refuses the same
    /// seeds with the same message and then changes nothing.
    pub(crate) fn reopen(&mut self, seeds: &HashMap<String, f64>) -> Result<(), String> {
        let p = Arc::clone(&self.ctl.p);
        if let Some(e) = crate::check_session_seeds(&p.robot_for_seed_check(), seeds) {
            return Err(e);
        }
        *self = FastSession::new(p, seeds);
        Ok(())
    }

    /// Current guarded motor values, as `SessionCore::motors`.
    pub(crate) fn motors(&self) -> &HashMap<String, f64> {
        if self.poisoned { &self.no_motors } else { &self.motors }
    }

    fn sync_motors(&mut self) {
        let c = &self.ctl;
        for (i, j) in c.p.joints.iter().enumerate() {
            match c.command(i) {
                Some(v) => match self.motors.get_mut(&j.name) {
                    Some(m) => *m = v,
                    None => {
                        self.motors.insert(j.name.clone(), v);
                    }
                },
                None => {
                    self.motors.remove(&j.name);
                }
            }
        }
    }

    /// The step's `Outcome` and joint events, as `session_outcome` and
    /// `take_joint_events` build them.
    fn outcome(&self, motor_strings: bool) -> (crate::Outcome, crate::JointEvents) {
        let c = &self.ctl;
        let p = &*c.p;
        let r = &c.s.report;
        let mut motors = HashMap::new();
        let mut motors_exact = HashMap::new();
        if motor_strings {
            for (i, j) in p.joints.iter().enumerate() {
                if let Some(v) = c.command(i) {
                    motors.insert(j.name.clone(), format!("{v:.2}{}", j.unit));
                    motors_exact.insert(j.name.clone(), crate::format_exact(v, &j.unit));
                }
            }
        }
        let trap = r.trap.map(|t| c.trap_text(t));
        let mut events = crate::JointEvents::new();
        for (j, e) in p.joints.iter().zip(&r.events) {
            let ev = match e {
                Event::Unchanged => continue,
                Event::Commanded => JointEvent::Commanded { from_ai: true },
                Event::Rejected(k) => JointEvent::Rejected(c.reject_text(&r.rejects[*k as usize])),
                held => JointEvent::Held(c.held_text(*held, trap.as_deref())),
            };
            events.insert(j.name.clone(), ev);
        }
        let mut deadline_miss = Vec::new();
        if r.think_late {
            deadline_miss.push("think".to_string());
        }
        if r.reflex_late {
            deadline_miss.push("reflex".to_string());
        }
        let out = crate::Outcome {
            outcome: match r.outcome {
                Outcome::Ok => "ok",
                Outcome::Reject => "reject",
                Outcome::Trap => "trap",
            }
            .into(),
            lines: vec![],
            motors,
            motors_exact,
            reject_reasons: r.rejects.iter().map(|x| c.reject_text(x)).collect(),
            joint_order: p.joints.iter().map(|j| j.name.clone()).collect(),
            rejects: r.rejects_total,
            overruns: r.overruns_total,
            think_overruns: r.think_overruns_total,
            reflex_overruns: r.reflex_overruns_total,
            deadline_miss,
            trap,
            hold: r.holds.iter().map(|h| c.hold_text(h)).collect(),
            error: None,
        };
        (out, events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: &str = "hun 0\nrobot t {\n  joints: a: rad/s, b: rad, c: m/s\n  sensors: s: N\n  limits: a: -1.0rad/s..1.0rad/s, b: -1.0rad..1.0rad, c: -2.0m/s..2.0m/s\n  ratelimits: b: 0.1rad\n  hold: keep\n  reflex enforce() -> dimensionless {\n    deadline 0.002s\n    if present(proposal_a) { set a = guard(unwrap_untrusted(proposal_a), a) }\n    if present(sense s) { if present(proposal_b) { set b = guard(unwrap_untrusted(proposal_b), b) } }\n    if present(proposal_c) { set c = guard(unwrap_untrusted(proposal_c), c) }\n    return 0.0\n  }\n  think accept() -> dimensionless {\n    deadline 0.1s\n    propose a = ai(\"a\")\n    propose b = ai(\"b\")\n    propose c = ai(\"c\")\n    return 0.0\n  }\n  main { print(0) }\n}\n";

    fn scripted(c: &mut FastController, steps: &[(u64, u64)]) {
        // per step: three clock reads: t0, t1 = t0 + think_us, t2 = t1 + reflex_us
        let mut offsets = Vec::new();
        let mut t = 0u64;
        for (think_us, reflex_us) in steps {
            offsets.push(Duration::from_micros(t));
            t += think_us;
            offsets.push(Duration::from_micros(t));
            t += reflex_us;
            offsets.push(Duration::from_micros(t));
            t += 10;
        }
        c.s.clock = Clock::Scripted { base: Instant::now(), offsets, next: 0 };
    }

    #[test]
    fn recognizes_the_test_policy() {
        assert!(FastPolicy::recognize(P).is_some());
    }

    /// D86: a late reflex releases nothing; a rate joint with 0 in its
    /// limits and no cap is set to 0.
    #[test]
    fn late_reflex_drops_the_round_and_stops_speed_joints() {
        let fp = FastPolicy::recognize(P).unwrap();
        let mut c = fp.open(&[("a", 0.5), ("b", 0.0), ("c", 1.0)]).unwrap();
        scripted(&mut c, &[(1, 2001)]);
        c.step(&[Some(0.2), Some(0.05), Some(1.5)], &[Some(1.0)]).unwrap();
        let r = c.render();
        assert_eq!(r.verdict, Verdict::Accepted);
        assert_eq!(r.deadline_miss, vec!["reflex".to_string()]);
        assert_eq!(r.trap, None);
        // a and c were stopped (0 within limits, no cap); b back to its seed
        assert_eq!(r.hold_evidence, vec!["HOLD(keep) (reflex overrun; set to 0: a, c)".to_string()]);
        assert_eq!(c.command(0), Some(0.0));
        assert_eq!(c.command(1), Some(0.0));
        assert_eq!(c.command(2), Some(0.0));
    }

    #[test]
    fn ten_late_rounds_in_a_row_trap_and_an_on_time_round_resets() {
        let fp = FastPolicy::recognize(P).unwrap();
        // a and c start with no value: a late round has no speed to stop
        let mut c = fp.open(&[("b", 0.0)]).unwrap();
        let mut steps = vec![(1, 3000); 9];
        steps.push((1, 10));
        steps.extend(vec![(1, 3000); 10]);
        scripted(&mut c, &steps);
        for k in 0..9 {
            c.step(&[Some(0.1), None, None], &[Some(1.0)]).unwrap();
            assert_eq!(c.render().verdict, Verdict::Accepted, "round {k}");
            assert_eq!(c.command(0), None, "a late round releases nothing: a never got a value");
        }
        c.step(&[Some(0.1), None, None], &[Some(1.0)]).unwrap();
        assert_eq!(c.command(0), Some(0.1));
        for _ in 0..9 {
            c.step(&[None, None, None], &[Some(1.0)]).unwrap();
            assert!(!c.is_held());
            assert_eq!(c.command(0), Some(0.0), "a speed joint is stopped on a late round");
        }
        c.step(&[None, None, None], &[Some(1.0)]).unwrap();
        let r = c.render();
        assert_eq!(r.trap.as_deref(), Some("reflex overrun 10x (deadline 0.002s)"));
        assert_eq!(r.reflex_overruns_total, 19);
    }

    /// D103: a cap that lets a speed joint reach 0 in one step from either
    /// limit does not stop D86 from setting it to 0, and is no reason to trap.
    #[test]
    fn a_late_round_stops_a_capped_speed_joint() {
        for hold in ["keep", "zero"] {
            let src = P.replace("ratelimits: b: 0.1rad", "ratelimits: a: 1.0rad/s, b: 0.1rad, c: 2.5m/s").replace("hold: keep", &format!("hold: {hold}"));
            let fp = FastPolicy::recognize(&src).expect("both caps cover the farther limit");
            let mut c = fp.open(&[("a", -1.0), ("b", 0.05), ("c", 2.0)]).unwrap();
            scripted(&mut c, &[(1, 2001)]);
            c.step(&[Some(0.0), Some(0.0), Some(1.5)], &[Some(1.0)]).unwrap();
            let r = c.render();
            assert_eq!((r.verdict, r.trap.as_deref()), (Verdict::Accepted, None), "{hold}");
            assert_eq!(r.hold_evidence, vec!["HOLD(keep) (reflex overrun; set to 0: a, c)".to_string()]);
            assert_eq!((c.command(0), c.command(1), c.command(2)), (Some(0.0), Some(0.05), Some(0.0)));
        }
    }

    /// D103: a round with no command for a speed joint sets it to 0 and says
    /// so once; a position joint keeps its value.
    #[test]
    fn silence_stops_speed_joints_on_the_fast_path() {
        let fp = FastPolicy::recognize(P).unwrap();
        let mut c = fp.open(&[("b", 0.0)]).unwrap();
        scripted(&mut c, &[(1, 10); 3]);
        c.step(&[Some(0.5), Some(0.05), Some(1.0)], &[Some(1.0)]).unwrap();
        assert_eq!((c.command(0), c.command(1), c.command(2)), (Some(0.5), Some(0.05), Some(1.0)));
        assert!(c.render().hold_evidence.is_empty());

        c.step(&[None, None, None], &[Some(1.0)]).unwrap();
        let r = c.render();
        assert_eq!((c.command(0), c.command(1), c.command(2)), (Some(0.0), Some(0.05), Some(0.0)));
        assert_eq!(r.verdict, Verdict::Accepted);
        assert_eq!(r.hold_evidence, vec!["HOLD(speed) set to 0: a, c (no command released this round, D103)".to_string()]);
        let held = JointOutcome::Held { reason: "no speed command released this round: set to 0".into() };
        let outcomes: Vec<JointOutcome> = r.outcomes.into_iter().map(|o| o.outcome).collect();
        assert_eq!(outcomes, vec![held.clone(), JointOutcome::Unchanged, held]);

        c.step(&[None, None, None], &[Some(1.0)]).unwrap();
        let r = c.render();
        assert_eq!((c.command(0), c.command(1), c.command(2)), (Some(0.0), Some(0.05), Some(0.0)));
        assert!(r.hold_evidence.is_empty(), "{r:?}");
        assert!(r.outcomes.iter().all(|o| o.outcome == JointOutcome::Unchanged), "{r:?}");
    }

    /// D103: the last bit of the masks. Joint 63 stops when it alone gets no
    /// command, and is left alone when it alone gets one.
    #[test]
    fn the_64th_joint_stops_like_the_first() {
        let each = |f: &dyn Fn(usize) -> String, sep: &str| (0..MAX_JOINTS).map(f).collect::<Vec<_>>().join(sep);
        let src = format!(
            "hun 0\nrobot t {{\n  joints: {}\n  limits: {}\n  hold: keep\n  reflex enforce() -> dimensionless {{\n    deadline 0.002s\n{}\n    return 0.0\n  }}\n  think accept() -> dimensionless {{\n    deadline 0.1s\n{}\n    return 0.0\n  }}\n  main {{ print(0) }}\n}}\n",
            each(&|i| format!("j{i}: rad/s"), ", "),
            each(&|i| format!("j{i}: -1.0rad/s..1.0rad/s"), ", "),
            each(&|i| format!("    if present(proposal_j{i}) {{ set j{i} = guard(unwrap_untrusted(proposal_j{i}), j{i}) }}"), "\n"),
            each(&|i| format!("    propose j{i} = ai(\"j{i}\")"), "\n"),
        );
        let fp = FastPolicy::recognize(&src).expect("a 64-joint policy program");
        let mut c = fp.open(&[]).unwrap();
        scripted(&mut c, &[(1, 10); 4]);
        let all = [Some(0.5); MAX_JOINTS];
        let mut all_but_last = all;
        all_but_last[MAX_JOINTS - 1] = None;
        let mut only_last = [None; MAX_JOINTS];
        only_last[MAX_JOINTS - 1] = Some(0.5);

        c.step(&all, &[]).unwrap();
        assert!((0..MAX_JOINTS).all(|i| c.command(i) == Some(0.5)));
        c.step(&all_but_last, &[]).unwrap();
        for i in 0..MAX_JOINTS {
            assert_eq!(c.command(i), Some(if i == MAX_JOINTS - 1 { 0.0 } else { 0.5 }), "joint {i}");
        }
        assert_eq!(c.render().hold_evidence, vec!["HOLD(speed) set to 0: j63 (no command released this round, D103)".to_string()]);
        c.step(&all, &[]).unwrap();
        c.step(&only_last, &[]).unwrap();
        for i in 0..MAX_JOINTS {
            assert_eq!(c.command(i), Some(if i == MAX_JOINTS - 1 { 0.5 } else { 0.0 }), "joint {i}");
        }
    }

    #[test]
    fn late_think_only_counts() {
        let fp = FastPolicy::recognize(P).unwrap();
        let mut c = fp.open(&[("b", 0.0)]).unwrap();
        scripted(&mut c, &[(100_001, 1)]);
        c.step(&[Some(0.3), None, None], &[None]).unwrap();
        let r = c.render();
        assert_eq!(r.verdict, Verdict::Accepted);
        assert_eq!(r.deadline_miss, vec!["think".to_string()]);
        assert_eq!((r.overruns_total, r.think_overruns_total), (1, 1));
        assert_eq!(c.command(0), Some(0.3));
    }

    #[test]
    fn wrong_input_shape_is_refused_and_changes_nothing() {
        let fp = FastPolicy::recognize(P).unwrap();
        let mut c = fp.open(&[("b", 0.0)]).unwrap();
        assert!(c.step(&[Some(0.1), None], &[Some(1.0)]).is_err());
        assert!(c.step(&[Some(0.1), None, None], &[]).is_err());
        assert_eq!(c.command(0), None);
        assert_eq!(c.render().rejects_total, 0);
    }

    #[test]
    fn step_does_not_allocate() {
        // Capacity is set at open; a step only writes into it.
        let fp = FastPolicy::recognize(P).unwrap();
        let mut c = fp.open(&[("b", 0.0)]).unwrap();
        let caps = (c.s.report.rejects.capacity(), c.s.report.holds.capacity());
        for k in 0..100 {
            let x = if k % 3 == 0 { f64::NAN } else { 0.05 };
            c.step(&[Some(x), Some(x), Some(x)], &[if k % 2 == 0 { None } else { Some(1.0) }]).unwrap();
        }
        assert_eq!((c.s.report.rejects.capacity(), c.s.report.holds.capacity()), caps);
    }
}

#[cfg(test)]
mod keepout_guard {
    /// D102: a robot with zones is refused even when the program text is
    /// one the fast path would take. `from_program` is given the zone-free
    /// text with the zone robot, as a byte check that ignored zone lines
    /// would see it: the zone guard alone refuses it.
    #[test]
    fn a_robot_with_zones_is_refused_whatever_the_text() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let zones = std::fs::read_to_string(dir.join("tests/keepout_fixtures/example_arm6_policy.hun")).unwrap();
        let plain: String = zones
            .lines()
            .filter(|l| !["  chain:", "  body:", "  keepout:", "  keepin:"].iter().any(|k| l.starts_with(k)))
            .map(|l| format!("{l}\n"))
            .collect();
        let robot_plain = crate::compile_gate(&plain).unwrap().robot;
        let robot_zones = crate::compile_gate(&zones).unwrap().robot;
        assert!(robot_zones.zones.is_some() && robot_plain.zones.is_none());
        assert!(super::FastPolicy::from_program(&plain, &robot_plain).is_some(), "control: the zone-free program is a policy program");
        assert!(super::FastPolicy::from_program(&plain, &robot_zones).is_none(), "the zone robot must be refused");
        assert!(super::FastPolicy::from_program(&zones, &robot_zones).is_none());
    }
}
