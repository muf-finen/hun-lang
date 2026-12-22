//! Typed safety API for Rust hosts (D61).
//!
//! Use this module when a Rust program (a robot controller, a ROS 2
//! node, a simulator) wants HUN to stand between an AI planner and the
//! motors without going through the CLI or the C ABI. It is a thin,
//! typed layer over the same gate and the same [`Session`] engine the
//! CLI, `run_source` and `hun_session_*` use, so all four agree on
//! every verdict.
//!
//! ```no_run
//! use hun_interp::safety::{SafetyCore, StepInput, Verdict};
//!
//! let core = SafetyCore::load(&std::fs::read_to_string("arm3.hun").unwrap())
//!     .expect("program passes the compile gate");
//! // Seed every joint from the robot's real state (D40.3, D42).
//! let mut ctl = core.open(&[("j1", 0.0), ("j2", 0.0), ("j3", 0.0)]).unwrap();
//! let report = ctl.step(
//!     &StepInput::new()
//!         .sense("q1", 0.0).sense("q2", 0.0).sense("q3", 0.0)
//!         .propose("j1", 0.1),
//! );
//! for c in &report.commands {
//!     // send c.value (in c.unit) to joint c.joint, and nothing else
//! }
//! if report.verdict == Verdict::Held {
//!     // trapped: the controller is locked; keep sending report.commands.
//!     // After an internal panic there are none: stop the drive.
//! }
//! for o in &report.outcomes {
//!     // log o.joint as Commanded, Held, Rejected or Unchanged (D69)
//! }
//! ```
//!
//! What the host must do with a [`StepReport`]:
//! - send exactly `commands` to the motors. A joint that is absent from
//!   `commands` has never passed `guard` and must not be commanded;
//!   the host never makes up a value of its own (invariant 7).
//! - send a speed joint's (a unit with `/s`) target in every step: a round
//!   that releases no command for it sets it to 0 (D103).
//! - treat [`Verdict::Held`] as final: the program trapped, HOLD has
//!   been applied, and every later step returns the same snapshot.
//! - after an internal panic that report has no `commands`, so no 0 for a
//!   speed joint: sending nothing leaves the drive on its last speed. Stop it
//!   with the drive's own stop or command timeout.
//! - log what happened to each joint from `outcomes`, not from the
//!   verdict alone: a hold for a missing sensor leaves the verdict
//!   `Accepted` (D69).
//!
//! HUN is one layer. It does not replace an e-stop, driver torque
//! limits or a watchdog (SAFETY_CONTRACT).
//!
//! # Inline mode
//!
//! A [`SafetyController`] runs the program on its own worker thread, so
//! every step is a round trip to that thread: a wake-up the OS scheduler
//! has to grant. [`SafetyCore::run_inline`] instead runs your control
//! loop and the program on one thread, and [`InlineController::step`] is
//! a plain call. Every round decides the same in both modes, and an
//! internal panic in a step fails closed in both: a `Held` report with no
//! commands, every step after it. Put the loop inside the closure:
//!
//! ```no_run
//! use hun_interp::safety::{SafetyCore, StepInput};
//!
//! let core = SafetyCore::load(&std::fs::read_to_string("arm3.hun").unwrap()).unwrap();
//! let steps = core.run_inline(&[("j1", 0.0), ("j2", 0.0), ("j3", 0.0)], |ctl| {
//!     let mut n = 0;
//!     while n < 1000 {
//!         let report = ctl.step(&StepInput::new().sense("q1", 0.0).sense("q2", 0.0).sense("q3", 0.0));
//!         // send report.commands, wait for the next cycle
//!         if report.trap.is_some() {
//!             // reopen from the robot's real pose to go on
//!             ctl.reopen(&[("j1", 0.0), ("j2", 0.0), ("j3", 0.0)]).unwrap();
//!         }
//!         n += 1;
//!     }
//!     n
//! });
//! assert_eq!(steps.unwrap(), 1000);
//! ```
//!
//! The closure runs on a 64 MiB thread that `run_inline` starts and
//! joins, because the interpreter needs that stack. Set that thread's
//! scheduling priority from inside the closure if your loop needs one.
//!
//! # Policy programs (D100)
//!
//! A program that is exactly what `hun-interp policy compile` writes runs
//! on the policy fast path ([`crate::fastpolicy`]): a table checker that
//! decides every round the same as the engine and reports it in the same
//! words. There is then no worker thread: a [`SafetyController`]'s step
//! runs on the thread that calls it, so that thread's priority and
//! scheduling are what the deadlines measure. [`SafetyCore::uses_fast_path`]
//! says which path a core takes, and [`SafetyCore::reference_engine`] runs
//! the same program on the engine.

use crate::checker::JointEvent;
use crate::{on_big_stack, session_gate, run_inline_session, InlineSession, Outcome, Session};
use std::collections::{BTreeMap, HashMap};
use std::fmt;

/// One joint as the program declares it.
#[derive(Debug, Clone, PartialEq)]
pub struct JointSpec {
    pub name: String,
    /// The joint's unit (`rad`, `m`, ...). Commands and seeds use it.
    pub unit: String,
    /// Inclusive `(lo, hi)` limits in the joint's unit. Every joint has
    /// limits; a program without them does not pass the gate.
    pub limits: (f64, f64),
    /// Largest travel per control round, if the program sets `ratelimits`.
    pub rate_limit: Option<f64>,
}

/// One sensor as the program declares it.
#[derive(Debug, Clone, PartialEq)]
pub struct SensorSpec {
    pub name: String,
    pub unit: String,
}

/// What happens to the motors on a reject, a missing sensor or a trap
/// (SPEC section 11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldPolicy {
    /// Keep the last value that passed `guard` (the default). A speed joint
    /// is not kept past its round: it is set to 0 (D103).
    Keep,
    /// Set joints without `ratelimits` to 0 (D39).
    Zero,
}

/// The program did not pass the compile gate.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadError {
    /// Same text the CLI prints for `compile_error`, hint included.
    pub message: String,
}

/// The controller could not be opened (bad seeds).
#[derive(Debug, Clone, PartialEq)]
pub struct OpenError {
    pub message: String,
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HUN program rejected: {}", self.message)
    }
}
impl std::error::Error for LoadError {}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HUN controller not opened: {}", self.message)
    }
}
impl std::error::Error for OpenError {}

/// A HUN program that passed the compile gate, plus what it declares.
/// Cheap to clone; open as many controllers from it as you need.
#[derive(Debug, Clone)]
pub struct SafetyCore {
    src: String,
    robot_name: String,
    joints: Vec<JointSpec>,
    sensors: Vec<SensorSpec>,
    hold: HoldPolicy,
    min_period: Option<std::time::Duration>,
    /// D100: the program is a policy program, so controllers run it on the
    /// fast path (unless `reference_engine` turned that off).
    fast_path: bool,
}

impl SafetyCore {
    /// Parse and gate a HUN program. Runs on the interpreter's big-stack
    /// worker, so it is safe on a small host thread.
    pub fn load(src: &str) -> Result<SafetyCore, LoadError> {
        let owned = src.to_owned();
        // Pull the metadata out on the worker so the AST is also dropped
        // there (dropping a deep tree recurses).
        let meta = on_big_stack(move || {
            session_gate(&owned).map(|prog| {
                let r = &prog.robot;
                let joints = r
                    .joints
                    .iter()
                    .map(|(n, u)| {
                        let limits = r
                            .limits
                            .iter()
                            .find(|(j, _, _, _)| j == n)
                            .map(|(_, lo, hi, _)| (*lo, *hi))
                            .unwrap_or((f64::NAN, f64::NAN));
                        let rate_limit = r.ratelimits.iter().find(|(j, _, _)| j == n).map(|(_, v, _)| *v);
                        JointSpec { name: n.clone(), unit: u.clone(), limits, rate_limit }
                    })
                    .collect::<Vec<_>>();
                let sensors = r
                    .sensors
                    .iter()
                    .map(|(n, u)| SensorSpec { name: n.clone(), unit: u.clone() })
                    .collect::<Vec<_>>();
                let hold = if r.hold_zero { HoldPolicy::Zero } else { HoldPolicy::Keep };
                let min_period = r.min_period_s.map(crate::min_period_duration);
                let fast_path = crate::fastpolicy::FastPolicy::from_program(&owned, r).is_some();
                (r.name.clone(), joints, sensors, hold, min_period, fast_path)
            })
        });
        match meta {
            Ok((robot_name, joints, sensors, hold, min_period, fast_path)) => {
                Ok(SafetyCore { src: src.to_owned(), robot_name, joints, sensors, hold, min_period, fast_path })
            }
            Err(message) => Err(LoadError { message }),
        }
    }

    /// Read and load a `.hun` file.
    pub fn from_file(path: impl AsRef<std::path::Path>) -> Result<SafetyCore, LoadError> {
        let path = path.as_ref();
        let src = std::fs::read_to_string(path)
            .map_err(|e| LoadError { message: format!("cannot read {}: {e}", path.display()) })?;
        SafetyCore::load(&src)
    }

    pub fn robot_name(&self) -> &str {
        &self.robot_name
    }

    /// Joints in declaration order (D35.7).
    pub fn joints(&self) -> &[JointSpec] {
        &self.joints
    }

    pub fn joint(&self, name: &str) -> Option<&JointSpec> {
        self.joints.iter().find(|j| j.name == name)
    }

    /// Sensors in declaration order.
    pub fn sensors(&self) -> &[SensorSpec] {
        &self.sensors
    }

    pub fn hold_policy(&self) -> HoldPolicy {
        self.hold
    }

    /// The program's `min_period:` (D67): the shortest time HUN allows
    /// between two steps of a controller. A step that comes sooner is
    /// `Rejected` and nothing new is commanded. `None` means the program
    /// sets no minimum and steps are not timed.
    pub fn min_period(&self) -> Option<std::time::Duration> {
        self.min_period
    }

    /// D100: true when controllers opened from this core run on the policy
    /// fast path: the program is exactly what `hun-interp policy compile`
    /// writes. The decisions are the engine's either way.
    pub fn uses_fast_path(&self) -> bool {
        self.fast_path
    }

    /// The same program on the engine only, never the fast path: the
    /// reference the fast path is checked against (D100). Slower.
    pub fn reference_engine(&self) -> SafetyCore {
        SafetyCore { fast_path: false, ..self.clone() }
    }

    /// The program source this core was loaded from.
    pub fn source(&self) -> &str {
        &self.src
    }

    /// Open a stateful controller. `seeds` are the robot's real joint
    /// positions, in each joint's unit. Every ratelimited joint needs a
    /// seed; every seed must name a declared joint, be finite and lie
    /// inside that joint's limits. Nothing is ever assumed to be 0.
    ///
    /// Speed joints (D103): the seed is the actual speed, not a position. A
    /// new controller does not know that such a joint is moving, and with
    /// no value a silent round commands nothing for it. Before opening, stop
    /// the drive, or seed every speed joint (SPEC section 5).
    pub fn open(&self, seeds: &[(&str, f64)]) -> Result<SafetyController, OpenError> {
        let map = seed_map(seeds)?;
        match Session::open_with(&self.src, &map, &HashMap::new(), self.fast_path) {
            (Some(session), None) => Ok(SafetyController {
                session,
                joints: self.joints.clone(),
                sensors: self.sensors.iter().map(|s| s.name.clone()).collect(),
                held: false,
            }),
            (_, err) => Err(OpenError { message: err.unwrap_or_else(|| "session refused to open".into()) }),
        }
    }

    /// Inline mode: open a controller and run `body` with it on one HUN
    /// thread, so every [`InlineController::step`] is a plain function
    /// call, with no hop to a worker thread and no wake-up to wait for.
    /// Put the control loop inside `body`.
    ///
    /// `body` runs on a 64 MiB thread that this call starts and joins
    /// (the interpreter needs that stack; a host thread's may be smaller).
    /// It may borrow the caller's data. Its return value is returned
    /// here, and a panic in it is re-raised here. Opening refuses the same
    /// seeds as [`SafetyCore::open`], with the same message, and then
    /// `body` does not run. Decisions are the same as [`SafetyController`]'s
    /// for the same inputs. Seed speed joints, or stop the drive first, as
    /// for [`SafetyCore::open`] (D103).
    pub fn run_inline<R, F>(&self, seeds: &[(&str, f64)], body: F) -> Result<R, OpenError>
    where
        R: Send,
        F: FnOnce(&mut InlineController<'_>) -> R + Send,
    {
        let map = seed_map(seeds)?;
        let joints = self.joints.clone();
        let sensors: Vec<String> = self.sensors.iter().map(|s| s.name.clone()).collect();
        run_inline_session(&self.src, &map, self.fast_path, move |session| {
            let mut ctl = InlineController { session, joints, sensors, held: false };
            body(&mut ctl)
        })
        .map_err(|message| OpenError { message })
    }
}

pub(crate) fn seed_map(seeds: &[(&str, f64)]) -> Result<HashMap<String, f64>, OpenError> {
    let mut map = HashMap::new();
    for (k, v) in seeds {
        if map.insert((*k).to_string(), *v).is_some() {
            return Err(OpenError { message: format!("seed for joint '{k}' given twice") });
        }
    }
    Ok(map)
}

/// Inputs for one control round. Anything not given is Missing: an AI
/// proposal that is absent moves nothing, and an absent sensor applies
/// the program's hold behaviour for that round.
#[derive(Debug, Clone, Default)]
pub struct StepInput {
    proposals: BTreeMap<String, f64>,
    sensors: BTreeMap<String, f64>,
}

impl StepInput {
    pub fn new() -> StepInput {
        StepInput::default()
    }

    /// An untrusted AI proposal for `joint`, in the joint's unit. HUN
    /// judges it (finite, limits, rate cap); the host passes it as is,
    /// NaN included.
    pub fn propose(mut self, joint: &str, value: f64) -> StepInput {
        self.proposals.insert(joint.to_string(), value);
        self
    }

    /// A sensor reading. A non-finite reading is treated as Missing and
    /// listed in [`StepReport::nonfinite_sensors`].
    pub fn sense(mut self, sensor: &str, value: f64) -> StepInput {
        self.sensors.insert(sensor.to_string(), value);
        self
    }

    /// Like [`StepInput::sense`], with `None` meaning the reading is missing.
    pub fn sense_opt(self, sensor: &str, value: Option<f64>) -> StepInput {
        match value {
            Some(v) => self.sense(sensor, v),
            None => self,
        }
    }

    /// Like [`StepInput::propose`], with `None` meaning no proposal.
    pub fn propose_opt(self, joint: &str, value: Option<f64>) -> StepInput {
        match value {
            Some(v) => self.propose(joint, v),
            None => self,
        }
    }
}

/// The verdict for one control round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// No guard rejected anything this round.
    Accepted,
    /// At least one guard rejected this round. Rejected joints were not
    /// commanded; hold applied to them. The controller keeps running.
    Rejected,
    /// The program trapped. HOLD was applied to every joint and the
    /// controller is locked: later steps return this same snapshot.
    Held,
}

/// One motor value that passed `guard` (or was set by HOLD).
#[derive(Debug, Clone, PartialEq)]
pub struct MotorCommand {
    pub joint: String,
    pub value: f64,
    pub unit: String,
}

/// What one step did to one joint (D69). Read this, not the verdict
/// alone, to know whether an AI target was applied: a hold for a missing
/// sensor leaves the verdict `Accepted`.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum JointOutcome {
    /// A value passed `guard` and was set this step. `from_ai` is true
    /// when it came from an AI proposal.
    Commanded { from_ai: bool },
    /// A hold applied to this joint this step and nothing new was
    /// commanded: for example a missing sensor the program read, or a
    /// trap. The value in [`StepReport::commands`] is what HOLD left.
    Held { reason: String },
    /// The last attempt to command this joint this step was rejected
    /// (a guard reject, or the whole step came too early, D67). The hold
    /// policy decided the motor; a speed joint of a round that ran and
    /// released no command for it is 0 (D103).
    Rejected { reason: String },
    /// Nothing touched this joint this step.
    Unchanged,
}

/// One joint's outcome, see [`StepReport::outcomes`].
#[derive(Debug, Clone, PartialEq)]
pub struct JointReport {
    pub joint: String,
    pub outcome: JointOutcome,
}

/// What one control round decided. New fields may be added in later
/// minor versions, so hosts read it and do not build it.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct StepReport {
    pub verdict: Verdict,
    /// One entry per declared joint, in declaration order: what this step
    /// did to it (D69). `open` returns no report, so the first step also
    /// reports what `main` did at open, as `hold_evidence` does.
    pub outcomes: Vec<JointReport>,
    /// The motor state to send, in declaration order. Only joints that
    /// have a guarded value appear.
    pub commands: Vec<MotorCommand>,
    /// One reason per guard reject this round.
    pub reject_reasons: Vec<String>,
    /// Trap reason when `verdict == Held`.
    pub trap: Option<String>,
    /// HOLD evidence lines recorded this round: for example a hold for a
    /// missing sensor the program read, or the holds applied on a trap. A
    /// round can be `Accepted` and still have entries here.
    pub hold_evidence: Vec<String>,
    /// Declared sensors with no finite reading this round, sorted.
    /// Whether that caused a hold depends on whether the program read
    /// them (SPEC section 4).
    pub missing_sensors: Vec<String>,
    /// The subset of `missing_sensors` that had a NaN or infinite value.
    pub nonfinite_sensors: Vec<String>,
    /// Inputs naming no declared joint or sensor (`proposal:<name>`,
    /// `sensor:<name>`). They are not passed to the program.
    pub unknown_inputs: Vec<String>,
    /// Lines the program printed this round.
    pub lines: Vec<String>,
    /// Totals since open.
    pub rejects_total: u64,
    pub overruns_total: u64,
    /// D86: `overruns_total` split by side, since open.
    pub think_overruns_total: u64,
    pub reflex_overruns_total: u64,
    /// D86: the sides that missed their deadline in this step, from
    /// `"think"` and `"reflex"`; empty when both were on time. A late
    /// reflex round released no new command: every joint reports `Held`
    /// with a reason that starts with `reflex overrun`.
    pub deadline_miss: Vec<String>,
}

/// A running safety layer for one robot. All safety state (last guarded
/// values, rate anchors, consumed proposals, trap lock) lives here
/// across steps. `Send`, not `Sync`: drive it from one thread.
pub struct SafetyController {
    session: Session,
    joints: Vec<JointSpec>,
    sensors: Vec<String>,
    held: bool,
}

/// The verdict for a session outcome string. "trap", and anything
/// unexpected, is treated as a trap.
pub(crate) fn verdict_of(outcome: &str) -> Verdict {
    match outcome {
        "ok" => Verdict::Accepted,
        "reject" => Verdict::Rejected,
        _ => Verdict::Held,
    }
}

/// One report per joint, in the order given (declaration order), from a
/// step's joint events (D69). Shared by [`SafetyController::step`] and the
/// C ABI session step (D71), so both say the same thing about a step.
pub(crate) fn joint_reports<'a>(
    joints: impl Iterator<Item = &'a str>,
    events: &HashMap<String, JointEvent>,
    verdict: Verdict,
    trap: Option<&str>,
) -> Vec<JointReport> {
    joints
        .map(|j| {
            let outcome = match events.get(j) {
                Some(JointEvent::Commanded { from_ai }) => JointOutcome::Commanded { from_ai: *from_ai },
                Some(JointEvent::Held(r)) => JointOutcome::Held { reason: r.clone() },
                Some(JointEvent::Rejected(r)) => JointOutcome::Rejected { reason: r.clone() },
                // A held controller with no recorded event (for example a
                // lost worker) still held every joint.
                None if verdict == Verdict::Held => {
                    JointOutcome::Held { reason: format!("trap: {}", trap.unwrap_or("session stopped")) }
                }
                None => JointOutcome::Unchanged,
            };
            JointReport { joint: j.to_string(), outcome }
        })
        .collect()
}

impl SafetyController {
    /// Run one control round (think, then reflex) with these inputs.
    pub fn step(&mut self, input: &StepInput) -> StepReport {
        let split = split_input(&self.joints, &self.sensors, input);
        // One trip to the session worker (none on the policy fast path,
        // D100): the round, its joint events and the motor state after it
        // come back in the same reply.
        let (out, motors, events) = self.session.step_with_motors(&split.ai, &split.sensors);
        let report = finish_step(&self.joints, &mut self.held, out, &events, &motors, split);
        // D75: the release is when the report goes back to the host.
        self.session.mark_delivered();
        report
    }


    /// The current guarded motor state, in declaration order.
    pub fn commands(&self) -> Vec<MotorCommand> {
        self.commands_from(&self.session.motors())
    }

    fn commands_from(&self, motors: &HashMap<String, f64>) -> Vec<MotorCommand> {
        commands_from(&self.joints, motors)
    }

    /// D100: true when this controller runs on the policy fast path.
    pub fn uses_fast_path(&self) -> bool {
        self.session.uses_fast_path()
    }

    /// Tests only: the next step's think and/or reflex counts as late, on
    /// whichever path runs it.
    #[cfg(test)]
    pub(crate) fn force_late_for_test(&mut self, think: bool, reflex: bool) {
        self.session.force_late_for_test(think, reflex);
    }

    /// True once the program has trapped. A held controller never moves
    /// a motor again; open a new one from real state to continue.
    pub fn is_held(&self) -> bool {
        self.held
    }

    pub fn joints(&self) -> &[JointSpec] {
        &self.joints
    }

    /// Stop the controller and free its worker thread (a controller on the
    /// policy fast path has none).
    pub fn close(self) {
        self.session.close();
    }
}

/// A controller whose rounds run on the calling thread. Only
/// [`SafetyCore::run_inline`] makes one. Same decisions as
/// [`SafetyController`]; no worker thread behind it.
pub struct InlineController<'p> {
    session: InlineSession<'p>,
    joints: Vec<JointSpec>,
    sensors: Vec<String>,
    held: bool,
}

impl InlineController<'_> {
    /// Run one control round (think, then reflex) with these inputs.
    pub fn step(&mut self, input: &StepInput) -> StepReport {
        let split = split_input(&self.joints, &self.sensors, input);
        let (out, events) = self.session.step(&split.ai, &split.sensors, false);
        let report = finish_step(&self.joints, &mut self.held, out, &events, self.session.motors(), split);
        // D75: the release is when the report goes back to the host.
        self.session.mark_delivered_now();
        report
    }

    /// The current guarded motor state, in declaration order.
    pub fn commands(&self) -> Vec<MotorCommand> {
        commands_from(&self.joints, self.session.motors())
    }

    /// D100: true when this controller runs on the policy fast path.
    pub fn uses_fast_path(&self) -> bool {
        self.session.uses_fast_path()
    }

    /// Tests only: the next step's think and/or reflex counts as late, on
    /// whichever path runs it.
    #[cfg(test)]
    pub(crate) fn force_late_for_test(&mut self, think: bool, reflex: bool) {
        self.session.force_late_for_test(think, reflex);
    }

    /// True once the program has trapped. A held controller never moves
    /// a motor again until [`InlineController::reopen`].
    pub fn is_held(&self) -> bool {
        self.held
    }

    /// The robot's joints, in declaration order.
    pub fn joints(&self) -> &[JointSpec] {
        &self.joints
    }

    /// Start again from the robot's real joint positions, as
    /// [`SafetyCore::open`] would, without leaving the inline loop. All
    /// safety state, a trap lock included, is replaced, except the time of
    /// the last release: `min_period` still applies to the next step (D75).
    /// Refuses the same seeds as `open`, with the same message, and then
    /// changes nothing.
    ///
    /// Speed joints (D103): the old speeds are forgotten, and with no value
    /// a silent round commands nothing for a joint. Before reopening (mid
    /// run or after an internal panic), stop the drive, or seed every speed
    /// joint with its actual speed (SPEC section 5).
    pub fn reopen(&mut self, seeds: &[(&str, f64)]) -> Result<(), OpenError> {
        let map = seed_map(seeds)?;
        self.session.reopen(&map).map_err(|message| OpenError { message })?;
        self.held = false;
        Ok(())
    }
}

/// A step's inputs, sorted into what the program sees and what the
/// report lists.
struct SplitInput {
    ai: HashMap<String, f64>,
    sensors: HashMap<String, f64>,
    missing: Vec<String>,
    nonfinite: Vec<String>,
    unknown: Vec<String>,
}

fn split_input(joints: &[JointSpec], declared_sensors: &[String], input: &StepInput) -> SplitInput {
    let mut unknown = Vec::new();
    let mut ai = HashMap::new();
    for (j, v) in &input.proposals {
        if joints.iter().any(|s| &s.name == j) {
            ai.insert(j.clone(), *v);
        } else {
            unknown.push(format!("proposal:{j}"));
        }
    }
    let mut sensors = HashMap::new();
    let mut nonfinite = Vec::new();
    for (s, v) in &input.sensors {
        if !declared_sensors.iter().any(|d| d == s) {
            unknown.push(format!("sensor:{s}"));
        } else if v.is_finite() {
            sensors.insert(s.clone(), *v);
        } else {
            // Fail closed at the boundary: a NaN or infinite reading
            // is not a reading. The program sees Missing.
            nonfinite.push(s.clone());
        }
    }
    let mut missing: Vec<String> = declared_sensors.iter().filter(|s| !sensors.contains_key(*s)).cloned().collect();
    missing.sort();
    nonfinite.sort();
    SplitInput { ai, sensors, missing, nonfinite, unknown }
}

/// Turn a round's outcome into the report, and latch `held` on a trap.
fn finish_step(
    joints: &[JointSpec],
    held: &mut bool,
    out: Outcome,
    events: &HashMap<String, JointEvent>,
    motors: &HashMap<String, f64>,
    split: SplitInput,
) -> StepReport {
    let verdict = verdict_of(&out.outcome);
    if verdict == Verdict::Held {
        *held = true;
    }
    let outcomes = joint_reports(joints.iter().map(|j| j.name.as_str()), events, verdict, out.trap.as_deref());
    StepReport {
        verdict,
        outcomes,
        commands: commands_from(joints, motors),
        reject_reasons: out.reject_reasons,
        trap: out.trap,
        hold_evidence: out.hold,
        missing_sensors: split.missing,
        nonfinite_sensors: split.nonfinite,
        unknown_inputs: split.unknown,
        lines: out.lines,
        rejects_total: out.rejects,
        overruns_total: out.overruns,
        think_overruns_total: out.think_overruns,
        reflex_overruns_total: out.reflex_overruns,
        deadline_miss: out.deadline_miss,
    }
}

fn commands_from(joints: &[JointSpec], motors: &HashMap<String, f64>) -> Vec<MotorCommand> {
    joints
        .iter()
        .filter_map(|j| motors.get(&j.name).map(|v| MotorCommand { joint: j.name.clone(), value: *v, unit: j.unit.clone() }))
        .collect()
}

/// A report built from its parts, so the policy fast path (`fastpolicy`,
/// D100) can render its codes as the engine's `StepReport`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn step_report_from_parts(
    verdict: Verdict,
    outcomes: Vec<JointReport>,
    commands: Vec<MotorCommand>,
    reject_reasons: Vec<String>,
    trap: Option<String>,
    hold_evidence: Vec<String>,
    missing_sensors: Vec<String>,
    nonfinite_sensors: Vec<String>,
    totals: [u64; 4],
    deadline_miss: Vec<String>,
) -> StepReport {
    StepReport {
        verdict,
        outcomes,
        commands,
        reject_reasons,
        trap,
        hold_evidence,
        missing_sensors,
        nonfinite_sensors,
        unknown_inputs: Vec::new(),
        lines: Vec::new(),
        rejects_total: totals[0],
        overruns_total: totals[1],
        think_overruns_total: totals[2],
        reflex_overruns_total: totals[3],
        deadline_miss,
    }
}
