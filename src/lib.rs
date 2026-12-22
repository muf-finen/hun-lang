//! HUN library API (same lexer/parser/checker/interpreter as the CLI binary).
//!
//! Minimal host-facing surface:
//! - [`run_source`] — parse + check + run a HUN program from a string,
//!   returning a structured [`Outcome`] (mirrors `--json` schema v1).
//! - [`run_file`] — same, reading a `.hun` file.
//!
//! The CLI (`hun-interp` binary) is a thin wrapper over this library, so
//! host programs and the command line can never disagree on semantics.

pub mod checker;
pub mod codegen;
pub mod fastpolicy;
#[cfg(test)]
mod fastpolicy_parity;

/// Tests only (this crate's test build, never any other): makes the next
/// round's think or reflex on this thread count as late, so the parity
/// tests can compare the engine's D86 and trap paths with the policy fast
/// path (`fastpolicy`).
#[cfg(test)]
pub(crate) mod test_late_rounds {
    use std::cell::Cell;
    thread_local! {
        static THINK: Cell<bool> = const { Cell::new(false) };
        static REFLEX: Cell<bool> = const { Cell::new(false) };
    }
    pub(crate) fn set(think: bool, reflex: bool) {
        THINK.with(|c| c.set(think));
        REFLEX.with(|c| c.set(reflex));
    }
    pub(crate) fn take_think() -> bool {
        THINK.with(|c| c.replace(false))
    }
    pub(crate) fn take_reflex() -> bool {
        REFLEX.with(|c| c.replace(false))
    }
}
pub mod ffi;
pub mod hir;
pub mod inputs;
pub mod keepout;
pub mod lexer;
pub mod parser;
pub mod safety;

/// This crate's version (the `hun-interp` package version). Hosts record
/// it next to their results, for example in the bridge's audit log (D74).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

use checker::Interp;
use parser::parse;
use std::collections::HashMap;

/// Result of one HUN run. Field meanings mirror the `--json` output.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// "ok" | "reject" | "trap" | "compile_error"
    pub outcome: String,
    /// Lines printed by the program (`print(...)`), in order.
    pub lines: Vec<String>,
    /// Last guarded value per joint, formatted like `0.50rad` (2dp, schema v1).
    pub motors: HashMap<String, String>,
    /// D41: full-precision guarded values (`0.0527m`) — observability only;
    /// guard/limits always judge the full-precision value, never this string.
    pub motors_exact: HashMap<String, String>,
    /// D41: one human-readable reason per guard reject this run/step.
    pub reject_reasons: Vec<String>,
    /// Joint names in declaration order (D35.7): the canonical order for
    /// every motor listing surface. Empty on compile_error (no program).
    pub joint_order: Vec<String>,
    pub rejects: u64,
    pub overruns: u64,
    /// D86: `overruns` split by side: deadline misses of `think` and of
    /// the reflex (cumulative, like `overruns`).
    pub think_overruns: u64,
    pub reflex_overruns: u64,
    /// D86: the sides that missed a deadline in this step (a `Session`) or
    /// in this run (one-shot), from `"think"`, `"reflex"`; empty if none.
    pub deadline_miss: Vec<String>,
    /// Trap reason when outcome == "trap".
    pub trap: Option<String>,
    /// HOLD evidence lines recorded on trap (empty otherwise).
    pub hold: Vec<String>,
    /// Compile error message when outcome == "compile_error".
    pub error: Option<String>,
}

/// D41: full-precision display (`0.0527m`, `1.23456789rad`) — shortest
/// round-trip decimal, never the 2dp schema-v1 rounding.
pub fn format_exact(v: f64, unit: &str) -> String {
    format!("{v}{unit}")
}

/// `joint=value` strings in declaration order (D35.7) — the one order
/// every listing surface (CLI text, compiled binaries, hosts) must use.
pub fn motor_listing(out: &Outcome) -> Vec<String> {
    out.joint_order
        .iter()
        .filter_map(|j| out.motors.get(j).map(|v| format!("{j}={v}")))
        .collect()
}

impl Outcome {
    /// Process-style exit code matching the CLI: 0 ok, 2 compile, 3 reject, 4 trap.
    pub fn exit_code(&self) -> i32 {
        match self.outcome.as_str() {
            "ok" => 0,
            "compile_error" => 2,
            "reject" => 3,
            "trap" => 4,
            _ => 64,
        }
    }
}

// Thread-local set only on the `hun-run` worker spawned below, so nested
// `run_source` calls (and the 512 KiB unit-test threads) run directly
// instead of spawning another 64 MiB worker per call.
thread_local! {
    static ON_HUN_WORKER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run all parser/checker/HIR/interpreter work on a worker thread with an
/// explicit stack, so the documented nesting/chain/call-depth limits are
/// safe independently of the host thread's stack and never read
/// `RUST_MIN_STACK`. The caller only receives the flat `Outcome`.
fn run_source_on_big_stack(
    src: &str,
    rounds: usize,
    ai: &HashMap<String, f64>,
    sensors: &HashMap<String, f64>,
    provider: Option<Box<dyn checker::AiProvider + Send>>,
) -> Outcome {
    let src = src.to_owned();
    let ai = ai.clone();
    let sensors = sensors.clone();
    let handle = std::thread::Builder::new()
        .name("hun-run".into())
        .stack_size(64 * 1024 * 1024)
        .spawn(move || {
            ON_HUN_WORKER.with(|f| f.set(true));
            run_source_inner(&src, rounds, &ai, &sensors, provider)
        })
        .expect("spawn hun-run worker");
    handle.join().expect("hun-run worker panicked")
}

/// D101: whether a sensor-map entry reaches the program. A NaN or
/// infinite reading is not a reading, so the program sees that sensor as
/// Missing (SAFETY_CONTRACT S16). Keys spelled `ai:<joint>` are the legacy
/// D17 proposal channel, not sensors: they pass through unchanged, so a
/// NaN proposal still reaches `guard` and is rejected there. A declared
/// sensor name cannot contain `:`, so no real sensor uses that exception.
/// This is the one place the rule is written: `run_source` and every
/// `Session` round apply it at the boundary of the interpreter, so each
/// entry point (CLI, C ABI, typed API, `run_source`, `Session`) gets it.
pub fn is_sensor_reading(key: &str, value: f64) -> bool {
    value.is_finite() || key.starts_with("ai:")
}

/// D76: the sensor map a C ABI or CLI host passed, without its NaN or
/// infinite readings ([`is_sensor_reading`]). The transpiled binary
/// carries the same filter (`codegen.rs`, the generated `main`);
/// `tests/nan_sensor.rs` checks that the two agree.
pub fn finite_sensor_readings(sensors: &HashMap<String, f64>) -> HashMap<String, f64> {
    sensors
        .iter()
        .filter(|(k, v)| is_sensor_reading(k, **v))
        .map(|(k, v)| (k.clone(), *v))
        .collect()
}

/// Run HUN source with injected AI proposals (`ai` map: joint -> value)
/// and sensor readings (`sensors` map: sensor -> value, absent = Missing).
/// Equivalent to [`run_source_with_provider`] with no provider: `ai(...)`
/// resolves only through the legacy `ai:<joint>` sensors channel (D17).
pub fn run_source(
    src: &str,
    rounds: usize,
    ai: &HashMap<String, f64>,
    sensors: &HashMap<String, f64>,
) -> Outcome {
    // A worker already running under `hun-run` (the unit tests below spawn
    // their own 512 KiB threads and call `run_source` inside them) executes
    // directly, or each call would spawn another 64 MiB thread.
    if ON_HUN_WORKER.with(|f| f.get()) {
        return run_source_inner(src, rounds, ai, sensors, None);
    }
    run_source_on_big_stack(src, rounds, ai, sensors, None)
}

/// Run HUN source with a host-supplied [`AiProvider`] (D25, ROADMAP #4).
///
/// The provider is consulted once per executed `propose <joint> = ai("...")`
/// with `(joint, prompt)`; its answer enters ONLY as an `UntrustedVal`
/// proposal for that joint and still needs `present` → `unwrap_untrusted`
/// → `guard` before any motor moves (SPEC §6). `None` from the provider
/// means Missing (D17) — the legacy `ai` map is NOT consulted when a
/// provider is present, so a provider can never be silently bypassed.
/// The provider runs on the 64 MiB `hun-run` worker thread like the rest
/// of the interpreter; it must be `Send` and must not panic.
pub fn run_source_with_provider<P: checker::AiProvider + Send + 'static>(
    src: &str,
    rounds: usize,
    ai: &HashMap<String, f64>,
    sensors: &HashMap<String, f64>,
    provider: P,
) -> Outcome {
    let provider: Box<dyn checker::AiProvider + Send> = Box::new(provider);
    if ON_HUN_WORKER.with(|f| f.get()) {
        return run_source_inner(src, rounds, ai, sensors, Some(provider));
    }
    run_source_on_big_stack(src, rounds, ai, sensors, Some(provider))
}

/// B83 (Phase D): append a one-line fix hint to a compile-error message
/// when the failing rule is recognizable. The original message is kept
/// verbatim as a prefix (outcome/exit codes unchanged everywhere); only
/// recognized rules get a hint, everything else passes through untouched.
pub fn with_hint(msg: &str) -> String {
    let hint = if msg.contains("unit mismatch: guard value is") {
        // "...but joint 's' is \"rad\"" -> name the required unit.
        let unit = msg
            .rsplit("is \"")
            .next()
            .and_then(|t| t.split('"').next())
            .unwrap_or("?");
        Some(format!("fix the value to carry unit {unit} (the joint's unit), e.g. guard(0.5{unit}, <joint>)"))
    } else if msg.contains("must start with `deadline") {
        Some("add `deadline 0.002s` as the first statement (SPEC §5)".to_string())
    } else if msg.contains("set needs Guarded") {
        Some("route the value through guard(...): set <joint> = guard(<value>, <joint>)".to_string())
    } else if msg.contains("unknown variable") {
        Some("declare it with `let <name> = <value>` before use, or fix the spelling".to_string())
    } else if msg.contains("unknown call") {
        Some("call only declared fns/builtins (sense/present/guard/guard) (guarded_ok/overruns)/unwrap_untrusted/to_int/print)".to_string())
    } else {
        None
    };
    match hint {
        Some(h) => format!("{msg} [hint: {h}]"),
        None => msg.to_string(),
    }
}

/// The one compile gate every entry point uses (CLI, `run_source`,
/// `Session`, `safety::SafetyCore`): parse, then the HIR effect check
/// (B23: HIR is the only gate). Errors carry the B83 fix hint.
pub(crate) fn compile_gate(src: &str) -> Result<parser::Program, String> {
    let prog = parse(src).map_err(|e| with_hint(&e))?;
    let hir = crate::hir::lower(&prog.robot);
    let violations = crate::hir::effect_violations(&hir);
    if let Some(first) = violations.first() {
        return Err(with_hint(&format!("HIR effect check: {first}")));
    }
    Ok(prog)
}

/// The gate for a program that runs as a session: [`compile_gate`], then
/// D103's refusal of a speed joint that could not be set to 0, for each
/// joint in declaration order.
pub(crate) fn session_gate(src: &str) -> Result<parser::Program, String> {
    let prog = compile_gate(src)?;
    let r = &prog.robot;
    for (name, unit) in &r.joints {
        let Some((_, lo, hi, _)) = r.limits.iter().find(|(j, ..)| j == name) else { continue };
        let cap = r.ratelimits.iter().find(|(j, ..)| j == name).map(|(_, v, _)| *v);
        if let Some(message) = checker::speed_stop_violation(name, *lo, *hi, unit, cap) {
            return Err(message);
        }
    }
    Ok(prog)
}

/// D85: the joint and sensor names of a program that passes the compile
/// gate, read on the big-stack worker like the gate itself. `Err` is the
/// compile error, which the caller reports on its usual path.
pub fn declared_input_names(src: &str) -> Result<(Vec<String>, Vec<String>), String> {
    let src_owned = src.to_owned();
    let prog = on_big_stack(move || compile_gate(&src_owned))?;
    Ok((
        prog.robot.joints.iter().map(|(n, _)| n.clone()).collect(),
        prog.robot.sensors.iter().map(|(n, _)| n.clone()).collect(),
    ))
}

/// Run `f` on a 64 MiB worker (the same stack the interpreter uses)
/// unless we already are on one, so the parser/HIR depth limits hold
/// whatever the host thread's stack is (D14).
pub(crate) fn on_big_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    if ON_HUN_WORKER.with(|w| w.get()) {
        return f();
    }
    std::thread::Builder::new()
        .name("hun-gate".into())
        .stack_size(64 * 1024 * 1024)
        .spawn(move || {
            ON_HUN_WORKER.with(|w| w.set(true));
            f()
        })
        .expect("spawn hun-gate worker")
        .join()
        .expect("hun-gate worker panicked")
}

/// D40.3 + D42 + D61: seeds are motor values the host will act on, so
/// every seed must name a declared joint, be finite and lie inside that
/// joint's limits; every ratelimited joint must have one. Returns the
/// first problem, or None.
fn check_session_seeds(robot: &parser::Robot, seeds: &HashMap<String, f64>) -> Option<String> {
    let mut names: Vec<&String> = seeds.keys().collect();
    names.sort();
    for n in names {
        let v = seeds[n];
        let capped = robot.ratelimits.iter().any(|(j, _, _)| j == n);
        let kind = if capped { "ratelimited joint" } else { "joint" };
        if !robot.joints.iter().any(|(j, _)| j == n) {
            return Some(format!("seed for unknown joint '{n}': the program declares no such joint [hint: check the joint name]"));
        }
        if !v.is_finite() {
            return Some(format!("seed for {kind} '{n}' must be finite"));
        }
        if let Some((_, lo, hi, lu)) = robot.limits.iter().find(|(j, _, _, _)| j == n) {
            if v < *lo || v > *hi {
                return Some(format!("seed for {kind} '{n}' is {v} but limits are [{lo}, {hi}]{lu} — seed outside limits refused [hint: seed from real state inside the joint's limits]"));
            }
        }
    }
    for (n, _, _) in &robot.ratelimits {
        if !seeds.contains_key(n) {
            return Some(format!("ratelimited joint '{n}' needs an initial value at session open (seed from real state); refusing to invent 0"));
        }
    }
    // D102: every move is checked from the pose before it, so the first
    // pose must be known and clear, with the same margin a move keeps.
    if let Some(mut kin) = keepout::Kin::new(robot) {
        let mut q = Vec::new();
        for j in kin.joints() {
            match seeds.get(j) {
                Some(v) => q.push(*v),
                None => return Some(format!("keep-out: joint '{j}' is in the chain, so it needs a seed at session open (seed from real state); without it the first move cannot be checked (D102)")),
            }
        }
        let margin = kin.move_margin();
        if let Some(why) = kin.pose_violation(&q, margin) {
            return Some(format!("{why} at the seed pose (with the {margin} m margin every move keeps); refusing to open (D102)"));
        }
    }
    None
}

fn run_source_inner(
    src: &str,
    rounds: usize,
    ai: &HashMap<String, f64>,
    sensors: &HashMap<String, f64>,
    provider: Option<Box<dyn checker::AiProvider + Send>>,
) -> Outcome {
    // B23: HIR is the ONLY compile gate (the AST checker stays in
    // checker.rs for rollback/differential tests but does not gate).
    // D61: the gate lives in `compile_gate`, shared with Session and
    // the typed `safety` API, so every entry point gives one verdict.
    let prog = match compile_gate(src) {
        Ok(p) => p,
        Err(e) => {
            return Outcome {
                outcome: "compile_error".into(),
                lines: vec![],
                motors: HashMap::new(),
                motors_exact: HashMap::new(),
                reject_reasons: vec![],
                joint_order: vec![],
                rejects: 0,
                overruns: 0,
                think_overruns: 0,
                reflex_overruns: 0,
                deadline_miss: vec![],
                trap: None,
                hold: vec![],
                error: Some(e),
            }
        }
    };

    let mut interp = Interp::new(&prog.robot);
    interp.ai_provider = provider;
    // D101: a NaN or infinite sensor reading is Missing here too, as on
    // every other entry point.
    for (k, v) in sensors {
        if is_sensor_reading(k, *v) {
            interp.sensors.insert(k.clone(), *v);
        }
    }
    for (k, v) in ai {
        interp.sensors.insert(format!("ai:{k}"), *v);
    }
    interp.run_main();
    for _ in 0..rounds {
        if !interp.alive {
            break;
        }
        interp.run_round();
    }

    let mut motors: HashMap<String, String> = HashMap::new();
    for (j, v) in interp.motors_ref() {
        let u = prog
            .robot
            .joints
            .iter()
            .find(|(n, _)| n == j)
            .map(|(_, u)| u.as_str())
            .unwrap_or("");
        motors.insert(j.clone(), format!("{v:.2}{u}"));
    }

    let outcome = if !interp.alive {
        "trap"
    } else if interp.rejects > 0 {
        "reject"
    } else {
        "ok"
    };
    Outcome {
        outcome: outcome.into(),
        lines: interp.out.clone(),
        motors,
        motors_exact: interp.motors_ref().iter().map(|(j, v)| {
            let u = prog.robot.joints.iter().find(|(n, _)| n == j).map(|(_, u)| u.as_str()).unwrap_or("");
            (j.clone(), format_exact(*v, u))
        }).collect(),
        reject_reasons: interp.reject_reasons.clone(),
        joint_order: prog.robot.joints.iter().map(|(n, _)| n.clone()).collect(),
        rejects: interp.rejects,
        overruns: interp.overruns,
        think_overruns: interp.think_overruns,
        reflex_overruns: interp.reflex_overruns,
        deadline_miss: interp.deadline_miss.clone(),
        trap: interp.trap_msg.clone(),
        hold: interp.hold_log.clone(),
        error: None,
    }
}

/// Convenience: run a `.hun` file with no injected sensors/proposals.
pub fn run_file(path: &str, rounds: usize) -> Result<Outcome, String> {
    let src = std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    Ok(run_source(&src, rounds, &HashMap::new(), &HashMap::new()))
}

// ================= D40 Session API =================
// A Session compiles once and keeps ALL safety state (motors, rate
// anchors/travel, hold, origins, proposals, counters) across steps.
// Each step() runs exactly one control round (think+reflex) with the
// caller-supplied ai/sensor maps. After a trap the session LOCKS:
// further steps return the trapped snapshot and never move motors.

/// D69: what happened to each joint since the previous report.
pub(crate) type JointEvents = HashMap<String, checker::JointEvent>;

enum SessionCmd {
    /// Tests only: the next round on the worker is late.
    #[cfg(test)]
    ForceLate { think: bool, reflex: bool },
    // D71: the reply also says what happened to each joint, for the C ABI
    // session step. `Session::step` drops that part.
    // D75: `delivered` is when the previous step's reply reached the
    // host's thread (only with `min_period:`), so the worker can count
    // the next interval from there.
    Step { ai: HashMap<String, f64>, sensors: HashMap<String, f64>, delivered: Option<std::time::Instant>, reply: std::sync::mpsc::Sender<(Outcome, JointEvents)> },
    // The typed safety API's step: the same round, answered with the exact
    // motor state in the same reply, so a step costs one trip to the
    // worker instead of two. The outcome leaves `motors` and
    // `motors_exact` empty (except the locked snapshot of a trapped
    // session); the f64 map carries the same state. D69: the reply also
    // says what happened to each joint.
    StepWithMotors { ai: HashMap<String, f64>, sensors: HashMap<String, f64>, delivered: Option<std::time::Instant>, reply: std::sync::mpsc::Sender<(Outcome, HashMap<String, f64>, JointEvents)> },
    Motors { reply: std::sync::mpsc::Sender<HashMap<String, f64>> },
    Close,
}

/// Build one step's outcome. `lines`, `reject_reasons` and `hold` hold
/// only what this step added (D40: a step reports its round's delta;
/// D63: `hold` and `reject_reasons` follow the same rule). The worker
/// clears those buffers after every step, so their start indexes are
/// always 0 except for `hold` on the first step, which also carries any
/// HOLD events from `main`, as before.
///
/// `motor_strings: false` leaves `motors` and `motors_exact` empty and
/// skips their per-joint `format!` work; every other field is the same.
fn session_outcome(prog: &parser::Program, interp: &Interp, lines_since: usize, rejects_before: u64, motor_strings: bool) -> Outcome {
    let unit_of = |j: &str| prog.robot.joints.iter().find(|(n, _)| n == j).map(|(_, u)| u.as_str()).unwrap_or("");
    let mut motors: HashMap<String, String> = HashMap::new();
    let mut motors_exact: HashMap<String, String> = HashMap::new();
    if motor_strings {
        for (j, v) in interp.motors_ref() {
            motors.insert(j.clone(), format!("{v:.2}{}", unit_of(j)));
            motors_exact.insert(j.clone(), format_exact(*v, unit_of(j)));
        }
    }
    let outcome = if !interp.alive { "trap" } else if interp.rejects > rejects_before { "reject" } else { "ok" };
    Outcome {
        outcome: outcome.into(),
        lines: interp.out[lines_since..].to_vec(),
        motors,
        motors_exact,
        reject_reasons: interp.reject_reasons.clone(),
        joint_order: prog.robot.joints.iter().map(|(n, _)| n.clone()).collect(),
        rejects: interp.rejects,
        overruns: interp.overruns,
        think_overruns: interp.think_overruns,
        reflex_overruns: interp.reflex_overruns,
        deadline_miss: interp.deadline_miss.clone(),
        trap: interp.trap_msg.clone(),
        hold: interp.hold_log.clone(),
        error: None,
    }
}

/// Stateful HUN session: open (parse+gate+seed) once, step per round,
/// close. Safety state persists across steps (D40). Not `Sync`: one
/// session belongs to one host thread at a time; steps are serialized.
/// The engine runs each step on the session's worker thread; a policy
/// program (D100) runs on the calling thread, with no worker.
pub struct Session {
    backend: SessionBackend,
    joint_order: Vec<String>,
    /// D85: the declared sensor names, so the C ABI can refuse an input
    /// name that matches no sensor.
    sensor_names: Vec<String>,
    /// D75: the robot declares `min_period:`, so each step's reply is
    /// stamped when it reaches this (the host's) thread.
    timed: bool,
    last_delivered: Option<std::time::Instant>,
}

/// What runs a session's rounds (D100): the engine on its worker thread,
/// or, for a policy program (`fastpolicy`), the table checker on the
/// caller's thread. Both decide every round the same; the engine is the
/// reference.
enum SessionBackend {
    Worker { tx: std::sync::mpsc::Sender<SessionCmd>, handle: Option<std::thread::JoinHandle<()>> },
    Fast(Box<fastpolicy::FastSession>),
}

impl Session {
    /// Open a session. `seeds` gives initial motor values (joint ->
    /// value in the joint's unit) for capped joints — required for
    /// every joint with `ratelimits:` (no seed = refuse, never silent
    /// 0). `sensors` are the initial sensor map (replaced per step).
    /// Returns (session, None) or (None, Some(error)).
    ///
    /// D100: a policy program (the exact program `hun-interp policy
    /// compile` writes) runs on the fast path, with no worker thread.
    ///
    /// Speed joints (D103): a new session does not know that one is
    /// moving, and with no value a silent round commands nothing for it.
    /// Before opening, stop the drive, or seed every speed joint with its
    /// actual speed (SPEC section 5).
    pub fn open(src: &str, seeds: &HashMap<String, f64>, sensors: &HashMap<String, f64>) -> (Option<Session>, Option<String>) {
        Session::open_with(src, seeds, sensors, true)
    }

    /// [`Session::open`] that always runs the engine, never the fast path:
    /// the reference that the fast path is checked against (D100). Seed
    /// speed joints as for [`Session::open`] (D103).
    pub fn open_reference(src: &str, seeds: &HashMap<String, f64>, sensors: &HashMap<String, f64>) -> (Option<Session>, Option<String>) {
        Session::open_with(src, seeds, sensors, false)
    }

    fn open_with(src: &str, seeds: &HashMap<String, f64>, sensors: &HashMap<String, f64>, fast_path: bool) -> (Option<Session>, Option<String>) {
        // D61: the compile gate runs on the big-stack worker, like
        // run_source, so opening is safe on a small host stack too.
        let src_owned = src.to_owned();
        let gated = on_big_stack(move || {
            session_gate(&src_owned).map(|prog| {
                let fast = if fast_path { fastpolicy::FastPolicy::from_program(&src_owned, &prog.robot) } else { None };
                (prog, fast)
            })
        });
        let (prog, fast) = match gated {
            Ok(p) => p,
            Err(e) => return (None, Some(e)),
        };
        if let Some(e) = check_session_seeds(&prog.robot, seeds) {
            return (None, Some(e));
        }
        let joint_order: Vec<String> = prog.robot.joints.iter().map(|(n, _)| n.clone()).collect();
        let sensor_names: Vec<String> = prog.robot.sensors.iter().map(|(n, _)| n.clone()).collect();
        let timed = prog.robot.min_period_s.is_some();
        if let Some(policy) = fast {
            // A policy program sets no min_period (fastpolicy refuses one),
            // so `timed` is false and no step is clock-checked. Its initial
            // sensor map is not used: `main` only prints, and every step
            // replaces the sensors.
            let backend = SessionBackend::Fast(Box::new(fastpolicy::FastSession::new(std::sync::Arc::new(policy), seeds)));
            return (Some(Session { backend, joint_order, sensor_names, timed, last_delivered: None }), None);
        }
        let seeds = seeds.clone();
        let sensors0 = sensors.clone();
        let (tx, rx) = std::sync::mpsc::channel::<SessionCmd>();
        let handle = std::thread::Builder::new()
            .name("hun-session".into())
            .stack_size(64 * 1024 * 1024)
            .spawn(move || {
                ON_HUN_WORKER.with(|f| f.set(true));
                session_worker(prog, seeds, sensors0, rx);
            });
        let handle = match handle {
            Ok(h) => h,
            Err(e) => return (None, Some(format!("spawn session worker: {e}"))),
        };
        let backend = SessionBackend::Worker { tx, handle: Some(handle) };
        (Some(Session { backend, joint_order, sensor_names, timed, last_delivered: None }), None)
    }

    /// D85: the program's joint and sensor names, in declaration order.
    pub fn input_names(&self) -> (&[String], &[String]) {
        (&self.joint_order, &self.sensor_names)
    }

    /// Run one control round (think+reflex) with fresh ai/sensor maps.
    /// After a trap this returns the locked trapped snapshot forever.
    pub fn step(&mut self, ai: &HashMap<String, f64>, sensors: &HashMap<String, f64>) -> Outcome {
        self.step_with_events(ai, sensors).0
    }

    /// [`Session::step`], answered together with what happened to each
    /// joint (D69; joints that nothing touched are absent). Used by the C
    /// ABI session step (D71). A locked session answers with the events
    /// of the step that trapped, as its outcome is that step's snapshot.
    pub(crate) fn step_with_events(&mut self, ai: &HashMap<String, f64>, sensors: &HashMap<String, f64>) -> (Outcome, JointEvents) {
        let gone = || Outcome {
            outcome: "trap".into(), lines: vec![], motors: HashMap::new(), motors_exact: HashMap::new(), reject_reasons: vec![],
            joint_order: self.joint_order.clone(), rejects: 0, overruns: 0, think_overruns: 0, reflex_overruns: 0, deadline_miss: vec![],
            trap: Some("session worker gone".into()), hold: vec![], error: None,
        };
        let tx = match &mut self.backend {
            SessionBackend::Fast(f) => return f.step(ai, sensors, true),
            SessionBackend::Worker { tx, .. } => tx,
        };
        let (rtx, rrx) = std::sync::mpsc::channel();
        let cmd = SessionCmd::Step { ai: ai.clone(), sensors: sensors.clone(), delivered: self.last_delivered.take(), reply: rtx };
        if tx.send(cmd).is_err() {
            return (gone(), HashMap::new());
        }
        let reply = rrx.recv();
        // D75: the reply just reached this (the host's) thread. With
        // `min_period:` the worker counts the next interval from here at
        // the earliest: a reply can wait in the channel, or for this
        // thread to get a CPU, after the worker finished the round.
        if self.timed {
            self.last_delivered = Some(std::time::Instant::now());
        }
        reply.unwrap_or_else(|_| (gone(), HashMap::new()))
    }

    /// One round, answered together with the exact motor state after it
    /// (what [`Session::motors`] would return next). The outcome's
    /// `motors` and `motors_exact` strings are left empty, except once
    /// the session has trapped: then it is the locked snapshot. Used by
    /// `safety::SafetyController::step`. D69: also what happened to each
    /// joint (joints that nothing touched are absent).
    pub(crate) fn step_with_motors(&mut self, ai: &HashMap<String, f64>, sensors: &HashMap<String, f64>) -> (Outcome, HashMap<String, f64>, JointEvents) {
        let gone = || Outcome {
            outcome: "trap".into(), lines: vec![], motors: HashMap::new(), motors_exact: HashMap::new(), reject_reasons: vec![],
            joint_order: self.joint_order.clone(), rejects: 0, overruns: 0, think_overruns: 0, reflex_overruns: 0, deadline_miss: vec![],
            trap: Some("session worker gone".into()), hold: vec![], error: None,
        };
        let tx = match &mut self.backend {
            SessionBackend::Fast(f) => {
                let (out, events) = f.step(ai, sensors, false);
                return (out, f.motors().clone(), events);
            }
            SessionBackend::Worker { tx, .. } => tx,
        };
        let (rtx, rrx) = std::sync::mpsc::channel();
        let cmd = SessionCmd::StepWithMotors { ai: ai.clone(), sensors: sensors.clone(), delivered: self.last_delivered.take(), reply: rtx };
        if tx.send(cmd).is_err() {
            return (gone(), HashMap::new(), HashMap::new());
        }
        let reply = rrx.recv();
        // D75: the reply just reached this (the host's) thread. With
        // `min_period:` the worker counts the next interval from here at
        // the earliest: a reply can wait in the channel, or for this
        // thread to get a CPU, after the worker finished the round.
        if self.timed {
            self.last_delivered = Some(std::time::Instant::now());
        }
        reply.unwrap_or_else(|_| (gone(), HashMap::new(), HashMap::new()))
    }

    /// D75: the caller is about to hand the step's result to the host
    /// (after building its report). Move the delivery stamp to now, so
    /// the next interval starts no earlier than the real hand-back.
    pub(crate) fn mark_delivered(&mut self) {
        if self.timed && self.last_delivered.is_some() {
            self.last_delivered = Some(std::time::Instant::now());
        }
    }

    /// Current guarded motor values (joint -> f64 in the joint's unit).
    pub fn motors(&self) -> HashMap<String, f64> {
        let tx = match &self.backend {
            SessionBackend::Fast(f) => return f.motors().clone(),
            SessionBackend::Worker { tx, .. } => tx,
        };
        let (rtx, rrx) = std::sync::mpsc::channel();
        if tx.send(SessionCmd::Motors { reply: rtx }).is_err() {
            return HashMap::new();
        }
        rrx.recv().unwrap_or_default()
    }

    /// Close the session (worker exits; state is dropped).
    pub fn close(mut self) {
        self.stop_worker();
    }

    /// D100: true when this session runs on the policy fast path.
    pub fn uses_fast_path(&self) -> bool {
        matches!(self.backend, SessionBackend::Fast(_))
    }

    fn stop_worker(&mut self) {
        if let SessionBackend::Worker { tx, handle } = &mut self.backend {
            let _ = tx.send(SessionCmd::Close);
            if let Some(h) = handle.take() {
                let _ = h.join();
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn force_late_for_test(&mut self, think: bool, reflex: bool) {
        match &mut self.backend {
            SessionBackend::Fast(f) => f.force_late_for_test(think, reflex),
            // The worker is another thread: the engine's flag must be set there.
            SessionBackend::Worker { tx, .. } => {
                let _ = tx.send(SessionCmd::ForceLate { think, reflex });
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop_worker();
    }
}

/// `min_period:` seconds as a `Duration` (D67), rounded to the nearest
/// nanosecond and never below one, so a tiny value cannot round down to
/// "no check". The parser keeps `secs` finite, above 0 and at most 3600.
pub(crate) fn min_period_duration(secs: f64) -> std::time::Duration {
    std::time::Duration::from_secs_f64(secs).max(std::time::Duration::from_nanos(1))
}

/// Where a session reads the time for `min_period:` (D67). Production
/// always reads the system's monotonic clock; unit tests script the
/// readings so timing tests do not depend on real sleeps.
pub(crate) enum SessionClock {
    System,
    #[cfg(test)]
    Scripted { base: std::time::Instant, readings: std::collections::VecDeque<std::time::Duration> },
}

impl SessionClock {
    fn now(&mut self) -> std::time::Instant {
        match self {
            SessionClock::System => std::time::Instant::now(),
            #[cfg(test)]
            SessionClock::Scripted { base, readings } => {
                *base + readings.pop_front().expect("scripted clock: no reading left for this clock read")
            }
        }
    }
}

/// Run one session round and build its outcome. `motor_strings: false`
/// skips formatting `motors` / `motors_exact` (the typed API reads the
/// exact f64 map instead); every other field is the same. The locked
/// snapshot, when the round traps, is always the full outcome so a later
/// `Session::step` returns what it always did.
// Each argument is a separate piece of session state; grouping them is a refactor, not a lint fix.
#[allow(clippy::too_many_arguments)]
fn session_round(
    prog: &parser::Program,
    interp: &mut Interp,
    ai: &HashMap<String, f64>,
    sensors: &HashMap<String, f64>,
    rejects_seen: &mut u64,
    locked: &mut Option<(Outcome, JointEvents)>,
    last_release: &mut Option<std::time::Instant>,
    clock: &mut SessionClock,
    ran_round: &mut bool,
    motor_strings: bool,
) -> (Outcome, JointEvents) {
    // Fresh injection maps REPLACE the channel values for
    // this round (absent sensor = Missing, as in CLI runs).
    interp.sensors.clear();
    // D101: a NaN or infinite sensor reading is Missing (S16).
    for (k, v) in sensors {
        if is_sensor_reading(k, *v) { interp.sensors.insert(k.clone(), *v); }
    }
    for (k, v) in ai { interp.sensors.insert(format!("ai:{k}"), *v); }
    // D67/D75: HUN times the steps with its own monotonic clock, and only
    // when the robot declares `min_period:` (no clock read otherwise). The
    // interval runs from the release of the previous step's commands (the
    // end of the last step that ran, below) to the start of this one, so
    // a slow step delays the next one instead of letting it out at once.
    // The comparison is in whole nanoseconds; no float rounding.
    let min_period = prog.robot.min_period_s.map(min_period_duration);
    let too_early = match (min_period, *last_release) {
        (Some(mp), Some(prev)) => {
            let el = clock.now().saturating_duration_since(prev);
            if el < mp { Some((el, mp)) } else { None }
        }
        _ => None,
    };
    let ran = too_early.is_none();
    *ran_round = ran;
    if let Some((el, mp)) = too_early {
        interp.reject_step_too_early(el.as_secs_f64(), mp.as_secs_f64());
    } else {
        interp.refuel_for_session_step();
        interp.run_round();
    }
    let before = *rejects_seen;
    // A trapping round always keeps its motor strings: it becomes the
    // locked snapshot that a later `Session::step` returns.
    let out = session_outcome(prog, interp, 0, before, motor_strings || !interp.alive);
    // D69: events since the previous report (the first step also carries
    // anything `main` did at open).
    let events = interp.take_joint_events();
    *rejects_seen = interp.rejects;
    // D63: per-step buffers start empty every step. Without
    // this, `hold` was the whole history (O(steps) to clone per
    // step under a long sensor dropout) and the buffers grew
    // without bound in a long-running session.
    interp.clear_output();
    interp.hold_log.clear();
    interp.reject_reasons.clear();
    interp.deadline_miss.clear();
    if !interp.alive {
        *locked = Some((out.clone(), events.clone()));
    }
    // D75: the step's report and motor state are complete here. Read the
    // clock last, after all the step's work. In inline mode this is the
    // hand-back to the host's thread; in worker mode the reply still has
    // to reach the host's thread, and `note_delivered` moves the release
    // to that moment when it is later.
    if ran && min_period.is_some() {
        *last_release = Some(clock.now());
    }
    (out, events)
}

/// The state of one session, independent of the thread that drives it.
/// The worker (`Session`) and inline mode (`run_session_inline`) both
/// step through this, so the two cannot drift apart.
pub(crate) struct SessionCore<'p> {
    prog: &'p parser::Program,
    interp: Interp<'p>,
    sensors0: HashMap<String, f64>,
    locked: Option<(Outcome, JointEvents)>,
    /// D67/D75: when the last step that ran released its commands (the
    /// end of its round, or its delivery to the host's thread if later),
    /// by HUN's own monotonic clock.
    last_release: Option<std::time::Instant>,
    /// D75: the most recent step ran its round (so its delivery to the
    /// host is a release).
    last_step_ran: bool,
    pub(crate) clock: SessionClock,
    rejects_seen: u64,
    /// A step panicked: the interpreter may be mid-round, so its motor
    /// state is not trusted and no motor is reported again.
    poisoned: bool,
    no_motors: HashMap<String, f64>,
    #[cfg(test)]
    pub(crate) panic_next_step: bool,
}

impl<'p> SessionCore<'p> {
    /// Seed, run `main`, and start with empty per-step buffers.
    fn new(prog: &'p parser::Program, seeds: &HashMap<String, f64>, sensors0: HashMap<String, f64>) -> SessionCore<'p> {
        let mut interp = Interp::new(&prog.robot);
        // The session rules: a session drops a late reflex round's commands
        // (D86) and sets a speed joint with no command to 0 (D103).
        interp.drop_late_reflex = true;
        // D101: the initial sensors follow the same rule.
        interp.sensors = finite_sensor_readings(&sensors0);
        // Seed capped joints from real state; uncapped joints may also be
        // seeded when the host provides a value (initial pose).
        for (j, v) in seeds {
            interp.seed_motor_for_session(j, *v);
        }
        interp.run_main();
        // Steps report only what they add (D40/D63). `main`'s printed lines
        // and reject reasons were never part of a step's report; drop them
        // now. Its HOLD events stay and are reported by the first step.
        interp.clear_output();
        interp.reject_reasons.clear();
        let mut rejects_seen = interp.rejects;
        // D102: a `main` whose own move was refused for keep-out left the
        // arm at the seeds. Report that with the first step instead of
        // hiding it with `main`'s other reject reasons.
        if let Some(reason) = interp.keepout_refused_main.take() {
            interp.reject_reasons.push(reason);
            rejects_seen -= 1;
        }
        SessionCore {
            prog,
            interp,
            sensors0,
            locked: None,
            last_release: None,
            last_step_ran: false,
            clock: SessionClock::System,
            rejects_seen,
            poisoned: false,
            no_motors: HashMap::new(),
            #[cfg(test)]
            panic_next_step: false,
        }
    }

    /// One round. After a trap this returns the locked snapshot forever.
    /// `motor_strings` as in [`session_outcome`].
    pub(crate) fn step(&mut self, ai: &HashMap<String, f64>, sensors: &HashMap<String, f64>, motor_strings: bool) -> (Outcome, JointEvents) {
        self.last_step_ran = false;
        if let Some(l) = &self.locked {
            return l.clone();
        }
        #[cfg(test)]
        let inject = std::mem::take(&mut self.panic_next_step);
        let (prog, interp, rejects_seen, locked, last_release, clock, ran_round) =
            (self.prog, &mut self.interp, &mut self.rejects_seen, &mut self.locked, &mut self.last_release, &mut self.clock, &mut self.last_step_ran);
        let round = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            #[cfg(test)]
            if inject {
                panic!("injected test panic");
            }
            session_round(prog, interp, ai, sensors, rejects_seen, locked, last_release, clock, ran_round, motor_strings)
        }));
        match round {
            Ok(out) => out,
            Err(_) => {
                // Fail closed, as a dead worker does in worker mode
                // ("session worker gone"): a trap, no motor commanded, and
                // the same locked outcome from now on.
                self.poisoned = true;
                let out = Outcome {
                    outcome: "trap".into(), lines: vec![], motors: HashMap::new(), motors_exact: HashMap::new(), reject_reasons: vec![],
                    joint_order: self.prog.robot.joints.iter().map(|(n, _)| n.clone()).collect(), rejects: 0, overruns: 0, think_overruns: 0, reflex_overruns: 0, deadline_miss: vec![],
                    trap: Some("internal panic in a session step".into()), hold: vec![], error: None,
                };
                let events: JointEvents = self.prog.robot.joints.iter()
                    .map(|(j, _)| (j.clone(), checker::JointEvent::Held("internal panic in a session step".into())))
                    .collect();
                self.locked = Some((out.clone(), events.clone()));
                (out, events)
            }
        }
    }

    /// Start over from `seeds` on the same program and initial sensors, as
    /// a new session would. Clears a trap lock and a poisoned state. Keeps
    /// the last release (D75), so `min_period` still applies to the next step.
    /// Refuses the same seeds as [`Session::open`] and then changes nothing.
    pub(crate) fn reopen(&mut self, seeds: &HashMap<String, f64>) -> Result<(), String> {
        if let Some(e) = check_session_seeds(&self.prog.robot, seeds) {
            return Err(e);
        }
        // Tests only: a late round forced before the reopen is not for it.
        #[cfg(test)]
        crate::test_late_rounds::set(false, false);
        let sensors0 = std::mem::take(&mut self.sensors0);
        let clock = std::mem::replace(&mut self.clock, SessionClock::System);
        // D75: the new session drives the same motors, so it keeps the last
        // release. Its first step is checked against it like any other
        // (owner's choice, 2026-12-19); a fresh `open` is not.
        let last_release = self.last_release;
        *self = SessionCore::new(self.prog, seeds, sensors0);
        self.clock = clock;
        self.last_release = last_release;
        Ok(())
    }

    /// D75, inline mode: the step's report is built and about to be
    /// returned to the host. Its release is now, if that is later.
    pub(crate) fn mark_delivered_now(&mut self) {
        if self.last_step_ran && self.prog.robot.min_period_s.is_some() {
            let t = self.clock.now();
            self.note_delivered(t);
        }
    }

    /// D75: the previous step's report reached the host's thread at `t`.
    /// If that step ran, its release is the later of the end of its round
    /// and `t`. The delivery of a step refused as too early, or of a
    /// locked session's snapshot, is not a release.
    pub(crate) fn note_delivered(&mut self, t: std::time::Instant) {
        if self.last_step_ran {
            if let Some(r) = self.last_release {
                self.last_release = Some(r.max(t));
            }
        }
    }

    /// Current guarded motor values (joint -> f64 in the joint's unit).
    pub(crate) fn motors(&self) -> &HashMap<String, f64> {
        if self.poisoned { &self.no_motors } else { self.interp.motors_ref() }
    }
}

fn session_worker(prog: parser::Program, seeds: HashMap<String, f64>, sensors0: HashMap<String, f64>, rx: std::sync::mpsc::Receiver<SessionCmd>) {
    let mut core = SessionCore::new(&prog, &seeds, sensors0);
    for cmd in rx {
        match cmd {
            #[cfg(test)]
            SessionCmd::ForceLate { think, reflex } => crate::test_late_rounds::set(think, reflex),
            SessionCmd::Close => break,
            SessionCmd::Motors { reply } => {
                let _ = reply.send(core.motors().clone());
            }
            SessionCmd::Step { ai, sensors, delivered, reply } => {
                if let Some(t) = delivered {
                    core.note_delivered(t);
                }
                let _ = reply.send(core.step(&ai, &sensors, true));
            }
            SessionCmd::StepWithMotors { ai, sensors, delivered, reply } => {
                if let Some(t) = delivered {
                    core.note_delivered(t);
                }
                // A locked session never moves again: its motor state is
                // the trapped snapshot, so the live map is still exact.
                let (out, events) = core.step(&ai, &sensors, false);
                let _ = reply.send((out, core.motors().clone(), events));
            }
        }
    }
}

/// Inline mode: gate `src`, open a session and hand it to `body`, all on
/// one 64 MiB thread, so `body`'s control loop steps the interpreter with
/// plain calls and no thread hop. The thread is scoped: `body` may borrow
/// the caller's data, and its result (or panic) comes back to the caller.
/// Opening refuses the same programs and seeds as [`Session::open`].
/// Always the engine (the D70 test below uses its internals).
#[cfg(test)]
pub(crate) fn run_session_inline<R, F>(src: &str, seeds: &HashMap<String, f64>, body: F) -> Result<R, String>
where
    R: Send,
    F: for<'p> FnOnce(SessionCore<'p>) -> R + Send,
{
    run_inline_session(src, seeds, false, |s| match s {
        InlineSession::Engine(core) => body(core),
        InlineSession::Fast(_) => unreachable!("fast path not allowed here"),
    })
}

/// An inline-mode session (D100): the engine's `SessionCore`, or the fast
/// path for a policy program. Same decisions; the engine is the reference.
// One lives for a controller's whole life and is never moved in its loop,
// so the size difference between the variants costs nothing.
#[allow(clippy::large_enum_variant)]
pub(crate) enum InlineSession<'p> {
    Engine(SessionCore<'p>),
    Fast(fastpolicy::FastSession),
}

impl InlineSession<'_> {
    pub(crate) fn step(&mut self, ai: &HashMap<String, f64>, sensors: &HashMap<String, f64>, motor_strings: bool) -> (Outcome, JointEvents) {
        match self {
            InlineSession::Engine(c) => c.step(ai, sensors, motor_strings),
            InlineSession::Fast(f) => f.step(ai, sensors, motor_strings),
        }
    }

    pub(crate) fn motors(&self) -> &HashMap<String, f64> {
        match self {
            InlineSession::Engine(c) => c.motors(),
            InlineSession::Fast(f) => f.motors(),
        }
    }

    pub(crate) fn reopen(&mut self, seeds: &HashMap<String, f64>) -> Result<(), String> {
        match self {
            InlineSession::Engine(c) => c.reopen(seeds),
            InlineSession::Fast(f) => f.reopen(seeds),
        }
    }

    pub(crate) fn mark_delivered_now(&mut self) {
        // A policy program sets no min_period, so the fast path has no
        // release to stamp.
        if let InlineSession::Engine(c) = self {
            c.mark_delivered_now();
        }
    }

    pub(crate) fn uses_fast_path(&self) -> bool {
        matches!(self, InlineSession::Fast(_))
    }

    #[cfg(test)]
    pub(crate) fn force_late_for_test(&mut self, think: bool, reflex: bool) {
        match self {
            // The engine runs on this thread here, so its flag is set here.
            InlineSession::Engine(_) => crate::test_late_rounds::set(think, reflex),
            InlineSession::Fast(f) => f.force_late_for_test(think, reflex),
        }
    }
}

/// [`run_session_inline`] that also takes the fast path (D100) when
/// `fast_path` is true and `src` is a policy program.
pub(crate) fn run_inline_session<R, F>(src: &str, seeds: &HashMap<String, f64>, fast_path: bool, body: F) -> Result<R, String>
where
    R: Send,
    F: for<'p> FnOnce(InlineSession<'p>) -> R + Send,
{
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .name("hun-inline".into())
            .stack_size(64 * 1024 * 1024)
            .spawn_scoped(scope, move || {
                ON_HUN_WORKER.with(|f| f.set(true));
                let prog = session_gate(src)?;
                if let Some(e) = check_session_seeds(&prog.robot, seeds) {
                    return Err(e);
                }
                if fast_path {
                    if let Some(policy) = fastpolicy::FastPolicy::from_program(src, &prog.robot) {
                        let fast = fastpolicy::FastSession::new(std::sync::Arc::new(policy), seeds);
                        return Ok(body(InlineSession::Fast(fast)));
                    }
                }
                let core = SessionCore::new(&prog, seeds, HashMap::new());
                Ok(body(InlineSession::Engine(core)))
            })
            .map_err(|e| format!("spawn inline worker: {e}"))?;
        match worker.join() {
            Ok(r) => r,
            Err(panic) => std::panic::resume_unwind(panic),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // D70: a panic inside an inline step must fail closed the way a dead
    // worker does in worker mode: a trap outcome, no motor commanded, and
    // the same locked trap on every later step.
    #[test]
    fn inline_step_panic_locks_the_session_with_no_motors() {
        let src = "hun 0\nrobot r {\n  joints: a: rad\n  sensors: s: rad\n  limits: a: -1.0rad..1.0rad\n  hold: keep\n  reflex c() -> rad { deadline 0.002s\n    if present(sense s) { set a = guard(sense s, a) }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(1) }\n}\n";
        run_session_inline(src, &HashMap::new(), |mut core| {
            let mut sensors = HashMap::new();
            sensors.insert("s".to_string(), 0.5);
            assert_eq!(core.step(&HashMap::new(), &sensors, false).0.outcome, "ok");
            assert!(!core.motors().is_empty());
            core.panic_next_step = true;
            let (out, _) = core.step(&HashMap::new(), &sensors, false);
            assert_eq!(out.outcome, "trap");
            assert!(out.trap.as_deref().unwrap_or("").contains("panic"), "{:?}", out.trap);
            assert!(core.motors().is_empty(), "no motor may be commanded after a panic");
            let (again, _) = core.step(&HashMap::new(), &sensors, false);
            assert_eq!(again.outcome, "trap");
            assert_eq!(again.trap, out.trap);
            assert!(core.motors().is_empty());
        })
        .expect("opens");
    }

    // D67: `min_period:` makes HUN measure the time between session steps
    // with its own clock, so a host loop that runs too fast cannot
    // multiply the per-round `ratelimits` cap (SAFETY_CONTRACT N9).
    fn d67_src(decl: &str) -> String {
        format!("hun 0\nrobot r {{\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n{decl}  hold: keep\n  reflex c() -> rad {{ deadline 0.5s\n    if present(proposal_shoulder) {{\n      set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder)\n    }}\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.5s\n    propose shoulder = ai(\"x\")\n    return 0.0 }}\n  main {{ print(1) }}\n}}\n")
    }

    #[test]
    fn min_period_parses_and_formats() {
        let p = parse(&d67_src("  min_period: 0.05s\n")).expect("min_period parses");
        assert_eq!(p.robot.min_period_s, Some(0.05));
        let f = parser::format_program(&p);
        assert!(f.contains("  min_period: 0.05s\n"), "formatter keeps min_period: {f}");
        assert_eq!(parse(&f).unwrap().robot.min_period_s, Some(0.05), "format round-trips");
        assert_eq!(parse(&d67_src("")).unwrap().robot.min_period_s, None, "absent = no check");
    }

    #[test]
    fn min_period_rejects_bad_values_and_placement() {
        for bad in ["  min_period: 0.0s\n", "  min_period: 5.0rad\n", "  min_period: 0.02\n", "  min_period: 20ms\n",
                    "  min_period: 0.02s\n  min_period: 0.03s\n"] {
            let out = run_source(&d67_src(bad), 1, &HashMap::new(), &HashMap::new());
            assert_eq!(out.outcome, "compile_error", "{bad:?} must be a compile error: {:?}", out.error);
        }
        let src = d67_src("").replace("  joints: shoulder: rad\n", "  min_period: 0.02s\n  joints: shoulder: rad\n");
        let out = run_source(&src, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "min_period before limits must be a compile error");
    }

    // Review of #82: a huge min_period made `SafetyCore::load` panic in
    // `Duration::from_secs_f64` instead of returning an error.
    #[test]
    fn huge_min_period_is_a_load_error_not_a_panic() {
        for v in ["1e20s", "99999999999999999999.0s", "3600.5s"] {
            let src = d67_src(&format!("  min_period: {v}\n"));
            assert!(parse(&src).is_err(), "min_period {v} must be refused");
            assert!(crate::safety::SafetyCore::load(&src).is_err(), "load must return an error for {v}");
        }
        assert!(parse(&d67_src("  min_period: 3600.0s\n")).is_ok(), "one hour is the largest allowed");
    }

    // Review of #82: a step that comes too early carries no command, so it
    // must not move any motor, even under `hold: zero`. Zeroing turned
    // timer jitter into a jump to 0 and back on the next step.
    #[test]
    fn too_early_step_moves_no_motor_even_with_hold_zero() {
        use crate::safety::{SafetyCore, StepInput, Verdict};
        let src = d67_src("  min_period: 0.2s\n").replace("hold: keep", "hold: zero");
        let mut ctl = SafetyCore::load(&src).unwrap().open(&[]).unwrap();
        assert_eq!(ctl.step(&StepInput::new().propose("shoulder", 1.2)).verdict, Verdict::Accepted);
        let r = ctl.step(&StepInput::new().propose("shoulder", 1.3));
        assert_eq!(r.verdict, Verdict::Rejected);
        assert_eq!(r.commands.iter().find(|c| c.joint == "shoulder").map(|c| c.value), Some(1.2),
            "an early step must leave the motor where it was: {:?}", r.commands);
        assert!(r.hold_evidence.iter().all(|h| !h.contains("HOLD(zero)")), "{:?}", r.hold_evidence);
    }

    #[test]
    fn cli_runs_ignore_min_period() {
        let mut ai = HashMap::new();
        ai.insert("shoulder".to_string(), 0.4);
        let out = run_source(&d67_src("  min_period: 10s\n"), 5, &ai, &HashMap::new());
        assert_eq!(out.outcome, "ok", "simulated rounds are not timed: {:?}", out.reject_reasons);
    }

    #[test]
    fn session_rejects_a_step_that_comes_too_early() {
        let (s, e) = Session::open(&d67_src("  min_period: 0.2s\n"), &HashMap::new(), &HashMap::new());
        let mut s = s.unwrap_or_else(|| panic!("open: {e:?}"));
        let ai = |v: f64| { let mut m = HashMap::new(); m.insert("shoulder".to_string(), v); m };
        let first = s.step(&ai(0.5), &HashMap::new());
        assert_eq!(first.outcome, "ok", "the first step is not timed");
        let early = s.step(&ai(0.6), &HashMap::new());
        assert_eq!(early.outcome, "reject", "a step 0 ms after the last must be rejected");
        assert!(early.reject_reasons.iter().any(|r| r.contains("too early")), "reason: {:?}", early.reject_reasons);
        assert!(early.hold.iter().any(|h| h.contains("step too early")), "hold: {:?}", early.hold);
        assert_eq!(s.motors().get("shoulder"), Some(&0.5), "nothing new is commanded");
        std::thread::sleep(std::time::Duration::from_millis(250));
        let later = s.step(&ai(0.7), &HashMap::new());
        assert_eq!(later.outcome, "ok", "a step after min_period runs: {:?}", later.reject_reasons);
        assert_eq!(s.motors().get("shoulder"), Some(&0.7));
        s.close();
    }

    #[test]
    fn session_without_min_period_accepts_back_to_back_steps() {
        let (s, _) = Session::open(&d67_src(""), &HashMap::new(), &HashMap::new());
        let mut s = s.unwrap();
        for v in [0.1, 0.2, 0.3] {
            let mut ai = HashMap::new();
            ai.insert("shoulder".to_string(), v);
            assert_eq!(s.step(&ai, &HashMap::new()).outcome, "ok");
        }
        s.close();
    }

    #[test]
    fn typed_api_reports_too_early_as_rejected_and_exposes_min_period() {
        use crate::safety::{SafetyCore, StepInput, Verdict};
        let src = d67_src("  min_period: 0.2s\n");
        let core = SafetyCore::load(&src).unwrap();
        assert_eq!(core.min_period(), Some(std::time::Duration::from_millis(200)));
        let mut ctl = core.open(&[]).unwrap();
        assert_eq!(ctl.step(&StepInput::new().propose("shoulder", 0.5)).verdict, Verdict::Accepted);
        let r = ctl.step(&StepInput::new().propose("shoulder", 0.6));
        assert_eq!(r.verdict, Verdict::Rejected, "reasons: {:?}", r.reject_reasons);
    }

    // D69: StepReport says per joint what the step did, so a HOLD is not
    // read as an applied AI target (SAFETY_CONTRACT N11).
    const ARM3: &str = include_str!("../integrations/ros2/arm3.hun");

    fn arm3_ctl() -> crate::safety::SafetyController {
        let core = crate::safety::SafetyCore::load(ARM3).unwrap();
        core.open(&[("j1", 0.0), ("j2", 0.0), ("j3", 0.0)]).unwrap()
    }

    fn outcome_of(r: &crate::safety::StepReport, joint: &str) -> crate::safety::JointOutcome {
        r.outcomes.iter().find(|o| o.joint == joint).unwrap_or_else(|| panic!("no outcome for {joint}: {:?}", r.outcomes)).outcome.clone()
    }

    #[test]
    fn joint_outcomes_follow_declaration_order() {
        let mut ctl = arm3_ctl();
        let r = ctl.step(&crate::safety::StepInput::new().sense("q1", 0.0).sense("q2", 0.0).sense("q3", 0.0));
        let names: Vec<&str> = r.outcomes.iter().map(|o| o.joint.as_str()).collect();
        assert_eq!(names, ["j1", "j2", "j3"]);
    }

    #[test]
    fn applied_ai_target_is_reported_commanded_from_ai() {
        use crate::safety::{JointOutcome, StepInput, Verdict};
        let mut ctl = arm3_ctl();
        let r = ctl.step(&StepInput::new().sense("q1", 0.0).sense("q2", 0.0).sense("q3", 0.0).propose("j1", 0.1));
        assert_eq!(r.verdict, Verdict::Accepted);
        assert_eq!(outcome_of(&r, "j1"), JointOutcome::Commanded { from_ai: true });
        assert_eq!(outcome_of(&r, "j2"), JointOutcome::Unchanged);
        assert_eq!(outcome_of(&r, "j3"), JointOutcome::Unchanged);
    }

    #[test]
    fn missing_sensor_is_reported_held_while_the_verdict_stays_accepted() {
        use crate::safety::{JointOutcome, StepInput, Verdict};
        let mut ctl = arm3_ctl();
        let r = ctl.step(&StepInput::new().sense("q1", 0.0).sense("q2", 0.0).propose("j1", 0.1));
        assert_eq!(r.verdict, Verdict::Accepted, "a missing sensor is a hold, not a trap or a reject");
        for j in ["j1", "j2", "j3"] {
            match outcome_of(&r, j) {
                JointOutcome::Held { reason } => assert!(reason.contains("missing sensor"), "{j}: {reason}"),
                other => panic!("{j} must be Held after a missing sensor, got {other:?}"),
            }
        }
    }

    #[test]
    fn rate_cap_reject_marks_only_that_joint() {
        use crate::safety::{JointOutcome, StepInput, Verdict};
        let mut ctl = arm3_ctl();
        let r = ctl.step(&StepInput::new().sense("q1", 0.0).sense("q2", 0.0).sense("q3", 0.0).propose("j1", 1.0).propose("j2", 0.1));
        assert_eq!(r.verdict, Verdict::Rejected);
        match outcome_of(&r, "j1") {
            JointOutcome::Rejected { reason } => assert!(reason.contains("ratelimit"), "{reason}"),
            other => panic!("j1 must be Rejected, got {other:?}"),
        }
        assert_eq!(outcome_of(&r, "j2"), JointOutcome::Commanded { from_ai: true });
        assert_eq!(outcome_of(&r, "j3"), JointOutcome::Unchanged);
    }

    const D69_TRAP: &str = "hun 0\nrobot r {\n  joints: shoulder: rad, elbow: rad\n  limits: shoulder: -3.0rad..3.0rad, elbow: -3.0rad..3.0rad\n  hold: keep\n  reflex c() -> rad { deadline 0.5s\n    set shoulder = guard(0.5rad, shoulder)\n    if present(sense crash) {\n      let z = 0\n      let q = 5 / z\n      print(q)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.5s\n    return 0.0 }\n  main { print(1) }\n}\n";

    #[test]
    fn plain_value_is_commanded_not_from_ai_and_a_trap_holds_every_joint() {
        use crate::safety::{JointOutcome, SafetyCore, StepInput, Verdict};
        let src = D69_TRAP.replace("joints: shoulder: rad, elbow: rad", "joints: shoulder: rad, elbow: rad\n  sensors: crash: dimensionless");
        let mut ctl = SafetyCore::load(&src).unwrap().open(&[]).unwrap();
        let r = ctl.step(&StepInput::new());
        assert_eq!(r.verdict, Verdict::Accepted, "{:?}", r.trap);
        assert_eq!(outcome_of(&r, "shoulder"), JointOutcome::Commanded { from_ai: false });
        // The program read the missing `crash` sensor, so `hold: keep`
        // applied: the joint commanded this step keeps its new value, the
        // other one is held.
        assert_eq!(outcome_of(&r, "elbow"), JointOutcome::Held { reason: "missing sensor".into() });
        let r = ctl.step(&StepInput::new().sense("crash", 1.0));
        assert_eq!(r.verdict, Verdict::Held);
        for j in ["shoulder", "elbow"] {
            match outcome_of(&r, j) {
                JointOutcome::Held { reason } => assert!(reason.contains("division by zero"), "{j}: {reason}"),
                other => panic!("{j} must be Held after a trap, got {other:?}"),
            }
        }
        // Locked after the trap: every later step reports the same holds.
        let r = ctl.step(&StepInput::new());
        assert!(matches!(outcome_of(&r, "shoulder"), JointOutcome::Held { .. }));
    }

    // D69 review: `open` returns no report, so what `main` did at open is
    // reported by the first step, as `hold_evidence` already was. Later
    // steps report only themselves.
    #[test]
    fn first_step_carries_what_main_did_at_open_and_later_steps_do_not() {
        use crate::safety::{JointOutcome, SafetyCore, StepInput};
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad, elbow: rad\n  limits: shoulder: -3.0rad..3.0rad, elbow: -3.0rad..3.0rad\n  hold: keep\n  reflex c() -> rad { deadline 0.5s\n    set elbow = guard(0.1rad, elbow)\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.5s\n    return 0.0 }\n  main {\n    set shoulder = guard(0.3rad, shoulder)\n    print(1)\n  }\n}\n";
        let mut ctl = SafetyCore::load(src).unwrap().open(&[]).unwrap();
        let r = ctl.step(&StepInput::new());
        assert_eq!(outcome_of(&r, "shoulder"), JointOutcome::Commanded { from_ai: false });
        assert_eq!(outcome_of(&r, "elbow"), JointOutcome::Commanded { from_ai: false });
        let r = ctl.step(&StepInput::new());
        assert_eq!(outcome_of(&r, "shoulder"), JointOutcome::Unchanged);
        assert_eq!(outcome_of(&r, "elbow"), JointOutcome::Commanded { from_ai: false });
    }

    // D103: a speed `main` set lasts until the first round. When that round
    // stops it, the first step reports the stop, not `main`'s command.
    #[test]
    fn a_speed_set_by_main_is_stopped_and_reported_held_by_the_first_round() {
        use crate::safety::{JointOutcome, SafetyCore, StepInput};
        let src = "hun 0\nrobot r {\n  joints: w: rad/s, p: rad\n  limits: w: -2.0rad/s..2.0rad/s, p: -1.0rad..1.0rad\n  hold: keep\n  reflex c() -> rad { deadline 10.0s\n    return 0.0rad }\n  think t() -> dimensionless { deadline 10.0s\n    return 0.0 }\n  main {\n    set w = guard(1.0rad/s, w)\n    set p = guard(0.3rad, p)\n  }\n}\n";
        let mut ctl = SafetyCore::load(src).unwrap().open(&[]).unwrap();
        let values = |c: Vec<crate::safety::MotorCommand>| c.iter().map(|c| c.value).collect::<Vec<_>>();
        assert_eq!(values(ctl.commands()), [1.0, 0.3]);
        let r = ctl.step(&StepInput::new());
        assert_eq!(outcome_of(&r, "w"), JointOutcome::Held { reason: "no speed command released this round: set to 0".into() });
        assert_eq!(outcome_of(&r, "p"), JointOutcome::Commanded { from_ai: false });
        assert_eq!(r.hold_evidence, ["HOLD(speed) set to 0: w (no command released this round, D103)"]);
        assert_eq!(values(r.commands), [0.0, 0.3]);
    }

    // D69 review: provenance belongs to the value, not to the last guard
    // call. Guarding a plain value after an AI one must not make the AI
    // value, set later, read as not from AI.
    #[test]
    fn from_ai_follows_the_value_that_was_set_not_the_last_guard() {
        use crate::safety::{JointOutcome, SafetyCore, StepInput};
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  hold: keep\n  reflex c() -> rad { deadline 0.5s\n    if present(proposal_shoulder) {\n      let g1 = guard(unwrap_untrusted(proposal_shoulder), shoulder)\n      let g2 = guard(0.1rad, shoulder)\n      set shoulder = g1\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.5s\n    propose shoulder = ai(\"x\")\n    return 0.0 }\n  main { print(1) }\n}\n";
        let mut ctl = SafetyCore::load(src).unwrap().open(&[]).unwrap();
        let r = ctl.step(&StepInput::new().propose("shoulder", 0.7));
        assert_eq!(r.commands.iter().find(|c| c.joint == "shoulder").map(|c| c.value), Some(0.7), "{:?}", r);
        assert_eq!(outcome_of(&r, "shoulder"), JointOutcome::Commanded { from_ai: true });
    }

    #[test]
    fn step_too_early_is_reported_rejected_for_every_joint() {
        use crate::safety::{JointOutcome, SafetyCore, StepInput};
        let mut ctl = SafetyCore::load(&d67_src("  min_period: 0.2s\n")).unwrap().open(&[]).unwrap();
        ctl.step(&StepInput::new().propose("shoulder", 0.5));
        let r = ctl.step(&StepInput::new().propose("shoulder", 0.6));
        match outcome_of(&r, "shoulder") {
            JointOutcome::Rejected { reason } => assert!(reason.contains("too early"), "{reason}"),
            other => panic!("shoulder must be Rejected, got {other:?}"),
        }
    }

    // D68: the record of spent AI values must stay bounded by the work of
    // one round. On v0.9.0 it grew by one entry per guarded AI value for
    // the life of the session (SAFETY_CONTRACT N10).
    const D68_SRC: &str = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  hold: keep\n  reflex c() -> rad { deadline 0.5s\n    if present(proposal_shoulder) {\n      set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.5s\n    propose shoulder = ai(\"x\")\n    return 0.0 }\n  main { print(1) }\n}\n";

    #[test]
    fn spent_ai_record_stays_bounded_over_many_rounds() {
        let parsed = parse(D68_SRC).unwrap();
        crate::checker::check_program(&parsed).unwrap();
        let mut it = Interp::new(&parsed.robot);
        it.run_main();
        for i in 0..10_000u32 {
            let v = if i % 2 == 0 { 0.1 } else { 0.2 };
            it.sensors.insert("ai:shoulder".to_string(), v);
            it.run_round();
            assert!(it.alive, "round {i} trapped: {:?}", it.trap_msg);
            assert_eq!(it.motors_ref().get("shoulder"), Some(&v), "round {i}: AI target must still apply once");
        }
        assert!(it.spent_record_len_for_test() <= 1,
            "spent record must hold at most one round's entries, has {}", it.spent_record_len_for_test());
    }

    // D68: an AI value from an earlier round can never command a motor.
    // No program can keep one across rounds (each block has its own
    // variables and a motor readback gets a new episode), so the test
    // keeps one by hand: an episode unwrapped in round 1 and never
    // guarded must be refused in round 2.
    #[test]
    fn ai_value_from_an_earlier_round_is_refused() {
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  hold: keep\n  reflex c() -> rad { deadline 0.5s\n    if present(proposal_shoulder) {\n      let x = unwrap_untrusted(proposal_shoulder)\n      print(x)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.5s\n    propose shoulder = ai(\"x\")\n    return 0.0 }\n  main { print(1) }\n}\n";
        let parsed = parse(src).unwrap();
        crate::checker::check_program(&parsed).unwrap();
        let mut it = Interp::new(&parsed.robot);
        it.run_main();
        it.sensors.insert("ai:shoulder".to_string(), 0.2);
        it.run_round();
        let episode = it.episode_counter_for_test();
        assert!(episode > 0, "round 1 must have unwrapped an AI value");
        let kept = crate::checker::Val::FJ(0.2, "rad".into(), "shoulder".into(), episode);
        it.sensors.remove("ai:shoulder");
        it.run_round();
        let rejects_before = it.rejects;
        let r = it.guard_value_for_test("shoulder", kept);
        assert_eq!(it.rejects, rejects_before + 1, "an AI value kept from round 1 must be rejected in round 2");
        // `guard` marks a reject with a NaN value that `set` skips.
        assert!(matches!(r, Ok(crate::checker::Val::Guarded(x, _, _)) if x.is_nan()), "guard must return its reject value, got {r:?}");
        let last = it.reject_reasons.last().cloned().unwrap_or_default();
        assert!(last.contains("already spent"), "the reject must give the consume-once reason, got {last:?}");
    }

    // M4 red-team breach 35 (adversarial/redteam-m4/35_fn_arg...hun):
    // unwrap_untrusted(proposal_shoulder) in MAIN, outside any
    // present(...) branch, fed a user fn. SPEC §6: unwrap of a
    // non-Untrusted value is a compile error; proposal usable only
    // inside present(proposal_<j>). Actual before fix: runtime trap
    // "unwrap_untrusted on non-Untrusted" (rc4) — the HIR gate let
    // the Unknown-typed proposal leaf through. Must be compile_error.
    #[test]
    fn unwrap_outside_present_in_main_is_compile_error_not_trap() {
        let src = "hun 0\nrobot arm1 {\n  joints: shoulder: rad, elbow: rad\n  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad\n  hold: keep\n  fn evil(x: rad) -> rad {\n    set elbow = guard(x, elbow)\n    return 0.0rad\n  }\n  reflex control() -> rad { deadline 0.002s return 0.0rad }\n  think plan() -> dimensionless { deadline 0.1s return 0.0 }\n  main {\n    let s = guard(0.5rad, shoulder)\n    print(evil(unwrap_untrusted(proposal_shoulder)))\n  }\n}\n";
        let out = run_source(src, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "compile_error",
            "unwrap outside present in main must be compile_error, got {:?}", out);
        assert_eq!(out.exit_code(), 2);
        assert!(out.motors.is_empty(), "no motor may move: {:?}", out.motors);
    }

    // B74 (found in B64 log, still open): an undeclared variable used in
    // print() slipped past the HIR gate as outcome ok with an empty line
    // instead of compile_error. The AST checker rejects it, but B23 made
    // HIR the only gate — HIR must fail closed on unknown names too.
    #[test]
    fn undeclared_variable_is_compile_error_not_silent_ok() {
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(unknownvar) }\n}\n";
        let out = run_source(src, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "print(unknownvar) must fail closed, got {:?}", out);
        assert_eq!(out.exit_code(), 2);
    }

    // B58 (fail-closed ai stub): with NO ai channel value for a joint,
    // `propose` must yield Missing — never a silent 0.0 that looks like
    // a real AI answer of zero. The motor must not move; an explicitly
    // injected 0.0 remains a legitimate value that DOES move it.
    #[test]
    fn ai_without_provider_is_missing_not_zero() {
        // NOTE: examples/pick.hun sets shoulder=0.5rad directly in main,
        // so it cannot isolate the proposal path — use a minimal program
        // whose only shoulder command comes through present(proposal_).
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_shoulder) {\n      set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0 }\n  main { print(1) }\n}\n";
        let none = run_source(src, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(none.outcome, "ok");
        assert!(!none.motors.contains_key("shoulder"),
            "no ai provider value must leave the motor unset (Missing), got {:?}", none.motors);
        let mut ai = HashMap::new();
        ai.insert("shoulder".to_string(), 0.0);
        let zero = run_source(src, 1, &ai, &HashMap::new());
        assert_eq!(zero.motors.get("shoulder").map(|s| s.as_str()), Some("0.00rad"),
            "explicit ai=0.0 is a real proposal and must go through guard");
    }

    // B64 (measured gap o07 in B61/B63): a NaN/inf literal must be
    // expressible so it can reach guard() and be REJECTED there per
    // SPEC section 6/9 (non-finite into guard = reject), instead of
    // dying as Unknown/compile_error before the guard ever sees it.
    // The literal itself changes no safety rule: guard still checks
    // finite+range+unit at runtime.
    #[test]
    fn nonfinite_literal_reaches_guard_and_rejects() {
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    set shoulder = guard(NaNrad, shoulder)\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(1) }\n}\n";
        let out = run_source(src, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "reject", "NaN into guard must reject, got {:?}", out);
        assert_eq!(out.exit_code(), 3);
        assert!(!out.motors.contains_key("shoulder"), "rejected guard must not move the motor");
        // inf behaves the same (also exercises the other new literal)
        let src2 = src.replace("NaNrad", "infrad");
        let out2 = run_source(&src2, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out2.outcome, "reject", "inf into guard must reject, got {:?}", out2);
        // in main arithmetic without guard it stays a value (prints nan/inf per f64 Display handling in format_val)
        let src3 = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { let x = NaNrad print(x) }\n}\n";
        let out3 = run_source(src3, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out3.outcome, "ok", "bare NaN literal in main must run, got {:?}", out3);
    }

    // B67 (measured gap from B66): a program must be able to OBSERVE whether
    // its own last set/guard for a joint succeeded, without gaining any new
    // write path. `guarded_ok(<joint>)` is a read-only builtin (bool):
    // true iff that joint has been commanded through a successful guard in
    // this run and has not been rejected since. It cannot write motors.
    // B70 (measured gap o18 in B61/B63/B65/B68): a program must be able to
    // OBSERVE reflex overruns as they accumulate, without any new write
    // path. `overruns()` is a read-only builtin returning i32 (cumulative
    // count this run). The trap after 10 consecutive overruns already
    // exists (SPEC §5); programs simply could not see the counter coming.
    #[test]
    fn overruns_builtin_observes_reflex_deadline_misses() {
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.001s\n    for i in 0..<200000 { let x = 0.001rad }\n    print(overruns())\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n";
        let out = run_source(src, 3, &HashMap::new(), &HashMap::new());
        // heavy body measures >>1ms on any host (200k iterations), so each
        // of the 3 rounds overruns and the counter printed in round 3 is >=2
        assert!(out.outcome == "ok", "3 rounds must not trap yet, got {:?}", out);
        let nums: Vec<i64> = out.lines.iter().filter_map(|l| l.trim().parse().ok()).collect();
        assert!(nums.iter().any(|n| *n >= 2), "overruns() must expose accumulated misses, lines={:?}", out.lines);
        // light body never overruns: counter stays 0
        let light = src.replace("for i in 0..<200000 { let x = 0.001rad }", "let x = 0.001rad");
        let out2 = run_source(&light, 3, &HashMap::new(), &HashMap::new());
        assert!(out2.lines.iter().all(|l| l.trim() == "0"), "light body must never overrun, lines={:?}", out2.lines);
        // arity fail-closed at compile time
        let bad = src.replace("overruns()", "overruns(1)");
        let out3 = run_source(&bad, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out3.outcome, "compile_error", "overruns(1) must fail closed, got {:?}", out3);
        // HIR alone must reject a renamed/nonexistent counter builtin
        // (mirror mutation, same style as the guarded_ok test above).
        let prog = crate::parser::parse(src).expect("parse");
        assert!(crate::checker::check_program(&prog).is_ok());
        let mut hir = crate::hir::lower(&prog.robot);
        assert!(crate::hir::effect_violations(&hir).is_empty(), "control must pass HIR: {:?}", crate::hir::effect_violations(&hir));
        fn rename_call(body: &mut [crate::hir::HStmt], from: &str, to: &str) -> bool {
            for s in body.iter_mut() {
                let exprs: Vec<&mut crate::hir::HExpr> = match &mut s.kind {
                    crate::hir::HStmtKind::If(c, t, el) => {
                        if rename_call(t, from, to) || rename_call(el, from, to) { return true; }
                        vec![c]
                    }
                    crate::hir::HStmtKind::Let(_, e) | crate::hir::HStmtKind::Return(e) => vec![e],
                    crate::hir::HStmtKind::Print(es) => es.iter_mut().collect(),
                    _ => vec![],
                };
                for e in exprs {
                    if let crate::hir::HExprKind::Call(n, _) = &mut e.kind {
                        if n == from { *n = to.to_string(); return true; }
                    }
                }
            }
            false
        }
        assert!(rename_call(&mut hir.reflexes[0].body, "overruns", "overrunz"));
        assert!(crate::hir::effect_violations(&hir).iter().any(|m| m.contains("unknown call")),
            "HIR alone must reject renamed counter builtin: {:?}", crate::hir::effect_violations(&hir));
    }

    #[test]
    fn guarded_ok_observes_last_guard_outcome() {
        let base = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    if guarded_ok(shoulder) { print(1) } else { print(0) }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n";
        // before any successful guard: false
        let out0 = run_source(base, 1, &HashMap::new(), &HashMap::new());
        assert!(out0.lines.contains(&"0".to_string()), "no guard yet must read false, got {:?}", out0.lines);
        assert!(out0.outcome == "ok", "guarded_ok itself must run ok, got {:?}", out0);
        // after a successful guarded set: true
        let ok_src = base.replace("if guarded_ok(shoulder)", "set shoulder = guard(0.5rad, shoulder)\n    if guarded_ok(shoulder)");
        let out1 = run_source(&ok_src, 1, &HashMap::new(), &HashMap::new());
        assert!(out1.lines.contains(&"1".to_string()), "after successful guard must read true, got {:?}", out1.lines);
        assert_eq!(out1.motors.get("shoulder").map(|s| s.as_str()), Some("0.50rad"));
        // after a rejected guard: false again (last outcome wins)
        let bad_src = base.replace("if guarded_ok(shoulder)", "set shoulder = guard(999.0rad, shoulder)\n    if guarded_ok(shoulder)");
        let out2 = run_source(&bad_src, 1, &HashMap::new(), &HashMap::new());
        assert!(out2.lines.contains(&"0".to_string()), "after rejected guard must read false, got {:?}", out2.lines);
        // unknown joint must fail closed (compile_error), never silently false
        let bad_joint = base.replace("guarded_ok(shoulder)", "guarded_ok(nosuchjoint)");
        let out3 = run_source(&bad_joint, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out3.outcome, "compile_error", "unknown joint must fail closed, got {:?}", out3);
        // HIR alone (no AST checker in this path) must also reject the
        // unknown-joint lie: lower a checked-good program, then rename the
        // guarded_ok argument to an undeclared joint in HIR only.
        let prog = crate::parser::parse(base).expect("parse");
        assert!(crate::checker::check_program(&prog).is_ok());
        let mut hir = crate::hir::lower(&prog.robot);
        assert!(crate::hir::effect_violations(&hir).is_empty(), "control must pass HIR: {:?}", crate::hir::effect_violations(&hir));
        fn rename_guarded_ok_arg(body: &mut [crate::hir::HStmt], to: &str) -> bool {
            for s in body.iter_mut() {
                let exprs: Vec<&mut crate::hir::HExpr> = match &mut s.kind {
                    crate::hir::HStmtKind::If(c, t, el) => {
                        if rename_guarded_ok_arg(t, to) || rename_guarded_ok_arg(el, to) { return true; }
                        vec![c]
                    }
                    crate::hir::HStmtKind::Let(_, e) | crate::hir::HStmtKind::Return(e) => vec![e],
                    crate::hir::HStmtKind::Print(es) => es.iter_mut().collect(),
                    _ => vec![],
                };
                for e in exprs {
                    if let crate::hir::HExprKind::Call(n, args) = &mut e.kind {
                        if n == "guarded_ok" {
                            if let crate::hir::HExprKind::Var(v) = &mut args[0].kind { *v = to.to_string(); return true; }
                        }
                    }
                }
            }
            false
        }
        assert!(rename_guarded_ok_arg(&mut hir.reflexes[0].body, "nosuchjoint"));
        assert!(crate::hir::effect_violations(&hir).iter().any(|m| m.contains("nosuchjoint")),
            "HIR alone must reject unknown joint in guarded_ok: {:?}", crate::hir::effect_violations(&hir));
    }

    #[test]
    fn guarded_set_passes_and_reject_out_of_range() {
        let src = std::fs::read_to_string("examples/pick.hun").expect("pick.hun");
        let mut ai = HashMap::new();
        ai.insert("shoulder".to_string(), 0.5);
        let ok = run_source(&src, 1, &ai, &HashMap::new());
        assert_eq!(ok.outcome, "ok");
        assert_eq!(ok.motors.get("shoulder").map(|s| s.as_str()), Some("0.50rad"));

        ai.insert("shoulder".into(), 9.9);
        let bad = run_source(&src, 1, &ai, &HashMap::new());
        assert_eq!(bad.outcome, "reject");
        assert_eq!(bad.exit_code(), 3);
    }

    // Phase A / R-ORI-3: an opt-in per-joint rate cap rejects a jump larger
    // than the cap in one guard call (same reject path as range), while a
    // program without the cap keeps today's behaviour (no version bump).
    #[test]
    fn rate_limit_rejects_jump_and_small_step_passes() {
        let prog = |rate: &str| format!("hun 0
robot r {{
  joints: shoulder: rad
  limits: shoulder: -3.0rad..3.0rad
{rate}  reflex c() -> rad {{ deadline 0.002s
    set shoulder = guard(-3.0rad, shoulder)
    set shoulder = guard(3.0rad, shoulder)
    return 0.0rad }}
  think p() -> dimensionless {{ deadline 0.1s
    return 0.0 }}
  main {{ print(1) }}
}}
");
        let jump = run_source(&prog("  ratelimits: shoulder: 1.0rad
"), 1, &HashMap::new(), &HashMap::new());
        assert_eq!(jump.outcome, "reject");
        assert_eq!(jump.rejects, 1);
        assert_eq!(jump.motors.get("shoulder").map(|s| s.as_str()), Some("-3.00rad"));
        let free = run_source(&prog(""), 1, &HashMap::new(), &HashMap::new());
        assert_eq!(free.outcome, "ok");
        assert_eq!(free.motors.get("shoulder").map(|s| s.as_str()), Some("3.00rad"));
    }


    // R-ORI-2: a forged motor entry inside Interp must not reach the
    // outcome — the observable motor state is built only from values
    // that passed guard (the single motors.insert in checker.rs). The
    // public snapshot is exposed read-only via `Interp::motors_ref`.
    #[test]
    fn forged_motor_state_does_not_escape_interp() {
        use crate::checker::{check_program, Interp};
        use crate::parser::parse;
        let src = "hun 0
robot r {
  joints: shoulder: rad
  limits: shoulder: -3.0rad..3.0rad
  reflex c() -> rad { deadline 0.002s
    set shoulder = guard(0.5rad, shoulder)
    return 0.0rad }
  think p() -> dimensionless { deadline 0.1s
    return 0.0 }
  main { print(1) }
}
";
        let parsed = parse(src).unwrap();
        check_program(&parsed).unwrap();
        let mut it = Interp::new(&parsed.robot);
        it.forge_motor_for_test("shoulder", 99.0);
        assert_eq!(it.motors_ref().get("shoulder"), Some(&99.0), "test hook must actually write");
        it.run_round();
        assert_eq!(it.motors_ref().get("shoulder"), Some(&0.5), "guard-written value must win after a round");
    }

    // B80 (LONG_TERM_PLAN Phase C): a hostile HOST must not reach a motor
    // except through guard(). Host channels: the ai/sensor maps handed to
    // run_source, the C ABI kv strings, and the returned Outcome snapshot.
    // ai values enter only as Untrusted proposals; garbage kv must fail
    // closed (never a silent 0.0, mirroring CLI B72); Outcome is a copy.
    #[test]
    fn hostile_host_cannot_bypass_guard() {
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  sensors: force0: N\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_shoulder) {\n      set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0 }\n  main { print(1) }\n}\n";
        // 1) out-of-range ai proposal from host -> reject, motor untouched
        let mut ai = HashMap::new();
        ai.insert("shoulder".to_string(), 999.0);
        let out = run_source(src, 1, &ai, &HashMap::new());
        assert_eq!(out.outcome, "reject");
        assert!(!out.motors.contains_key("shoulder"), "host ai=999 must not move motor: {:?}", out.motors);
        // 2) NaN ai proposal -> also reject (finite check in guard)
        let mut ai = HashMap::new();
        ai.insert("shoulder".to_string(), f64::NAN);
        let out = run_source(src, 1, &ai, &HashMap::new());
        assert_eq!(out.outcome, "reject");
        assert!(!out.motors.contains_key("shoulder"));
        // 3) sensor map cannot create a motor by itself (no set in program path above uses it)
        let mut sen = HashMap::new();
        sen.insert("force0".to_string(), 999.0);
        let out = run_source(src, 1, &HashMap::new(), &sen);
        assert_eq!(out.outcome, "ok");
        assert!(!out.motors.contains_key("shoulder"));
        // 4) C ABI kv parsing fails closed: garbage is NOT silently 0.0
        let bad = crate::ffi::parse_kv_for_test("shoulder=abc");
        assert!(bad.is_empty(), "garbage ai kv must be dropped, not 0.0: {:?}", bad);
        let bad2 = crate::ffi::parse_kv_for_test("shoulder");
        assert!(bad2.is_empty(), "kv without '=' must be dropped: {:?}", bad2);
        let bad3 = crate::ffi::parse_kv_for_test("shoulder=1e999");
        assert!(bad3.is_empty(), "overflow kv must be dropped (CLI B72 mirror): {:?}", bad3);
        // 5) Outcome is a snapshot copy: mutating it cannot reach back in
        let mut ai = HashMap::new();
        ai.insert("shoulder".to_string(), 0.5);
        let mut out = run_source(src, 1, &ai, &HashMap::new());
        out.motors.insert("shoulder".to_string(), "99.00rad".to_string());
        let again = run_source(src, 1, &ai, &HashMap::new());
        assert_eq!(again.motors.get("shoulder").map(|s| s.as_str()), Some("0.50rad"),
            "mutating a returned Outcome must not affect later runs");
    }

    // R-ORI-1 (SPEC §5): reflex overruns trap only after 10 *consecutive*
    // overrun rounds; a timely round resets the streak. `overruns` stays
    // the cumulative count. Measured on this host: light body ~10-100us,
    // 200k-loop body >5ms, so deadline 1ms sits ~10x from both sides.
    // First round is a warmup (JIT-less interpreter cold paths) and is
    // not counted. think carries no deadline pressure in these tests.
    #[test]
    fn reflex_overrun_traps_only_after_10_consecutive_rounds() {
        use crate::checker::{check_program, Interp};
        use crate::parser::parse;
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.001s\n    for i in 0..<200000 { let x = 0.001rad }\n    set shoulder = guard(0.0rad, shoulder)\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    return 0.0 }\n  main { print(1) }\n}\n";
        let parsed = parse(src).unwrap();
        check_program(&parsed).unwrap();
        let mut it = Interp::new(&parsed.robot);
        it.run_round(); // warmup; heavy body overruns, so streak starts at 1
        let base = it.overruns;
        assert!(base >= 1, "warmup heavy round must overrun (overruns={base})");
        for _ in 0..8 { it.run_round(); }
        assert!(it.alive, "trapped early after 9 consecutive overruns (incl. warmup)");
        assert!(it.overruns - base >= 8, "heavy loop never overran (overruns={})", it.overruns);
        it.run_round();
        assert!(!it.alive, "did not trap on 10th consecutive overrun");
        assert!(it.trap_msg.as_deref().unwrap_or("").contains("reflex overrun"), "{:?}", it.trap_msg);
    }

    #[test]
    fn reflex_overrun_streak_resets_on_timely_round() {
        use crate::checker::{check_program, Interp};
        use crate::parser::parse;
        // deadline 1ms: sensor-gated heavy body overruns, light body does not.
        // Alternating must never trap (streak resets), while cumulative
        // `overruns` still counts every heavy round.
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  sensors: heavy: N\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.001s\n    if present(sense heavy) { for i in 0..<200000 { let x = 0.001rad } }\n    set shoulder = guard(0.0rad, shoulder)\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    return 0.0 }\n  main { print(1) }\n}\n";
        let parsed = parse(src).unwrap();
        check_program(&parsed).unwrap();
        let mut it = Interp::new(&parsed.robot);
        it.run_round(); // warmup (light)
        let base = it.overruns;
        for i in 0..30 {
            it.sensors.clear();
            if i % 2 == 0 { it.sensors.insert("heavy".to_string(), 1.0); }
            it.run_round();
            assert!(it.alive, "alternating heavy/light trapped at round {i} (overruns={})", it.overruns);
        }
        assert!(it.overruns - base >= 10, "heavy rounds must count cumulatively (overruns={})", it.overruns);
    }

    // R-ORI-1 think half (owner decision 2026-12-13, DECISIONS D16): think
    // overruns are counted for analysis only and NEVER trap — neither on a
    // consecutive streak nor cumulatively. Only reflex streak>=10 traps
    // (SPEC §5/§9). This test pins that asymmetry so a future "symmetrize
    // deadlines" refactor cannot silently change think semantics.
    #[test]
    fn think_overrun_never_traps_counts_only() {
        use crate::checker::{check_program, Interp};
        use crate::parser::parse;
        // think deadline 1ms with a heavy body (>5ms measured); reflex is
        // light and well inside its deadline, so any trap could only come
        // from think. 15 consecutive think-overrun rounds (>10) must leave
        // the interpreter alive with only the cumulative counter moved.
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.1s\n    set shoulder = guard(0.0rad, shoulder)\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.001s\n    for i in 0..<200000 { let x = 0.001 }\n    return 0.0 }\n  main { print(1) }\n}\n";
        let parsed = parse(src).unwrap();
        check_program(&parsed).unwrap();
        let mut it = Interp::new(&parsed.robot);
        it.run_round(); // warmup
        let base = it.overruns;
        for _ in 0..15 { it.run_round(); }
        assert!(it.alive, "think overrun trapped (D16: think counts only, never traps)");
        assert!(it.overruns - base >= 10, "heavy think never overran (overruns={})", it.overruns);
        assert!(it.trap_msg.is_none(), "think overrun must not set trap_msg: {:?}", it.trap_msg);
    }

    // B44 (independent red-team a2 breach): a user fn must not mint a
    // plain value from a proposal by returning unwrap_untrusted(...).
    // Declared `-> rad` made the checker return F64P(shoulder) == F64(rad)?
    // No: F64P != F64, so B12 must reject — but the fn body checks
    // proposal_shoulder outside present() as Missing, and the Return
    // arm's Unknown-wildcard let it through, then the call site used
    // the declared rad at the elbow set-site. Controls: same fn
    // returning a plain literal (legal), and driving the SOURCE joint
    // through claim() must also be rejected (provenance cannot enter
    // a fn at all — mirror of B11 argument rule), never accepted.
    #[test]
    fn fn_return_cannot_launder_proposal() {
        let attack = "hun 0\nrobot r {\n  joints: shoulder: rad, elbow: rad, grip: m\n  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad, grip: 0.0m..0.08m\n  fn claim() -> rad { return unwrap_untrusted(proposal_shoulder) }\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_shoulder) {\n      set elbow = guard(claim(), elbow)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0 }\n  main { print(1) }\n}\n";
        let prog = crate::parser::parse(attack).expect("parse");
        assert!(crate::checker::check_program(&prog).is_err(),
            "AST must reject claim() laundering proposal_shoulder into elbow");
        let hir = crate::hir::lower(&prog.robot);
        assert!(!crate::hir::effect_violations(&hir).is_empty(),
            "HIR must reject laundered return: {:?}", crate::hir::effect_violations(&hir));
        // legal control: fn returning a plain literal still works
        let legal = "hun 0\nrobot r {\n  joints: shoulder: rad, elbow: rad, grip: m\n  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad, grip: 0.0m..0.08m\n  fn origin() -> rad { return 0.5rad }\n  reflex c() -> rad { deadline 0.002s\n    set elbow = guard(origin(), elbow)\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(1) }\n}\n";
        let prog2 = crate::parser::parse(legal).expect("parse legal");
        assert!(crate::checker::check_program(&prog2).is_ok(), "legal fn return must pass AST");
        let hir2 = crate::hir::lower(&prog2.robot);
        assert!(crate::hir::effect_violations(&hir2).is_empty(),
            "legal fn return must pass HIR: {:?}", crate::hir::effect_violations(&hir2));
        // mutation: claim() return node re-annotated F64(rad) (a lying
        // annotation that looks like an ordinary value) must still be
        // caught structurally by HIR return check.
        let mut p = hir.clone();
        for f in p.fns.iter_mut() {
            if f.name == "claim" {
                for s in f.body.iter_mut() {
                    if let crate::hir::HStmtKind::Return(e) = &mut s.kind {
                        e.ty = crate::checker::Ty::F64("rad".into());
                    }
                }
            }
        }
        assert!(crate::hir::effect_violations(&p).iter().any(|m| m.contains("claim") || m.contains("return") || m.contains("proposal")),
            "mutated F64(rad) return must still violate: {:?}", crate::hir::effect_violations(&p));
    }

    // C-HUN-01 regression: unbounded user recursion must end in a controlled
    // trap+HOLD (exit 4), never a host stack overflow.
    #[test]
    fn recursion_is_bounded_trap_not_crash() {
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  fn f(x: i32) -> i32 { return f(x) }\n  reflex c() -> rad { deadline 0.002s\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    return 0.0 }\n  main { print(f(1)) }\n}\n";
        let out = run_source(src, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "trap", "{out:?}");
        assert_eq!(out.exit_code(), 4);
        assert!(out.hold.iter().any(|h| h.contains("HOLD")), "{out:?}");
    }

    // C-HUN-02 regression: deeply nested expressions are a compile error,
    // never a parser stack overflow.
    #[test]
    fn deep_nesting_is_compile_error_not_crash() {
        let deep = "(".repeat(2000) + "1" + &")".repeat(2000);
        let src = format!(
            "hun 0\nrobot r {{\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad {{ deadline 0.002s\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    return 0.0 }}\n  main {{ print({deep}) }}\n}}\n"
        );
        let out = run_source(&src, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "{out:?}");
        assert_eq!(out.exit_code(), 2);
    }

    // H-HUN-01 regression: a huge float loop (no overflow trap to save us)
    // must end in a controlled fuel trap, quickly and deterministically;
    // a small loop must still complete normally.
    #[test]
    fn huge_loop_traps_on_fuel_not_hang() {
        let big = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    return 0.0 }\n  main { let a = 0.0\n    for i in 0..<200000000 { a = a + 0.0 }\n    print(a) }\n}\n";
        let out = run_source(big, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "trap", "{out:?}");
        assert_eq!(out.exit_code(), 4);
        assert!(out.trap.as_deref().unwrap_or("").contains("fuel"), "{out:?}");

        let small = big.replace("200000000", "1000");
        let ok = run_source(&small, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(ok.outcome, "ok", "{ok:?}");
    }

    // HIR coverage: lowering examples/pick_phases.hun must produce typed
    // nodes for every statement/expression (stage-1 contract, M3).
    #[test]
    fn hir_lowering_covers_program() {
        let src = std::fs::read_to_string("examples/pick_phases.hun").expect("pick_phases.hun");
        let prog = crate::parser::parse(&src).expect("parse");
        crate::checker::check_program(&prog).expect("check");
        let hir = crate::hir::lower(&prog.robot);
        assert!(crate::hir::count_nodes(&hir) > 20, "{hir:?}");
        assert_eq!(hir.think.as_ref().map(|f| f.effect), Some(crate::hir::Effect::Think));
        assert!(hir.reflexes.iter().all(|f| f.effect == crate::hir::Effect::Reflex));
        assert!(hir.main_body.iter().all(|s| s.effect == crate::hir::Effect::Main));
        // Stage-2 (M3): HIR effect check agrees with AST checker on a
        // known-good program (no violations), and the AST checker still
        // rejects the known-bad variants (behaviour unchanged).
        assert!(crate::hir::effect_violations(&hir).is_empty(), "{hir:?}");
    }


    // M3/2c-B5 ratelimits parity (RED first): HProgram must carry ratelimits
    // and flag the exact structural faults the AST checker rejects in
    // check_program (unknown joint, <=0/non-finite, duplicate row).
    // Mutating HProgram directly so a HIR-only path cannot hide them.
    #[test]
    fn hir_rejects_bad_ratelimits() {
        use crate::hir::{lower, effect_violations};
        use crate::parser::parse;
        use crate::checker::check_program;

        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  ratelimits: shoulder: 1.0rad\n  reflex c() -> rad { deadline 0.002s\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    return 0.0 }\n  main { print(1) }\n}\n";
        let prog = parse(src).expect("parse");
        check_program(&prog).expect("check");
        let base = lower(&prog.robot);
        assert_eq!(base.ratelimits, vec![("shoulder".to_string(), 1.0, "rad".to_string())]);
        assert!(effect_violations(&base).is_empty(), "{:?}", effect_violations(&base));

        let mut no_cap = base.clone();
        no_cap.ratelimits.clear();
        assert!(effect_violations(&no_cap).is_empty(), "absent cap is valid: {:?}", effect_violations(&no_cap));

        let mut unknown = base.clone();
        unknown.ratelimits = vec![("elbow".to_string(), 1.0, "rad".to_string())];
        let v = effect_violations(&unknown);
        assert!(v.iter().any(|m| m.contains("ratelimit") && m.contains("unknown joint")), "{v:?}");

        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let mut p = base.clone();
            p.ratelimits = vec![("shoulder".to_string(), bad, "rad".to_string())];
            let v = effect_violations(&p);
            assert!(v.iter().any(|m| m.contains("ratelimit") && m.contains("must be > 0")), "value {bad}: {v:?}");
        }

        let mut dup = base.clone();
        dup.ratelimits.push(("shoulder".to_string(), 2.0, "rad".to_string()));
        let v = effect_violations(&dup);
        assert!(v.iter().any(|m| m.contains("duplicate ratelimit")), "{v:?}");
    }

    // M3/2c-B6 typed-literal parity (RED first): HIR alone must reject an
    // i32 literal outside range and division by a literal zero — the two
    // literal rules in ty_of_expr/ty_of_bin whose facts HExprKind::Num
    // already carries (value, is_int). Mutate a lowered HProgram directly.
    #[test]
    fn hir_rejects_bad_typed_literals() {
        use crate::hir::{lower, effect_violations, HExprKind};
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    return 0.0 }\n  main { print(42); print(1.0 / 2.0) }\n}\n";
        let prog = crate::parser::parse(src).expect("parse");
        assert!(crate::checker::check_program(&prog).is_ok());
        let good = lower(&prog.robot);
        assert!(effect_violations(&good).is_empty(), "{:?}", effect_violations(&good));

        // i32 literal out of range: main_body[0] is Print(<lit>).
        let mut p = good.clone();
        if let crate::hir::HStmtKind::Print(es) = &mut p.main_body[0].kind {
            es[0].kind = HExprKind::Num(3_000_000_000.0, String::new(), true);
        }
        let v = effect_violations(&p);
        assert!(v.iter().any(|m| m.contains("i32 literal out of range")), "{v:?}");

        // unit-carrying literal is an f64 even when numeral exceeds i32 range.
        let mut p = good.clone();
        if let crate::hir::HStmtKind::Print(es) = &mut p.main_body[0].kind {
            es[0].kind = HExprKind::Num(3_000_000_000.0, "rad".to_string(), true);
        }
        assert!(effect_violations(&p).is_empty(), "unit literal is F64: {:?}", effect_violations(&p));

        // division by literal zero: main_body[1] is Print(Bin(/, 1.0, 2.0)).
        let mut p = good.clone();
        if let crate::hir::HStmtKind::Print(es) = &mut p.main_body[1].kind {
            if let HExprKind::Bin(_, _, r) = &mut es[0].kind {
                r.kind = HExprKind::Num(0.0, String::new(), false);
            }
        }
        let v = effect_violations(&p);
        assert!(v.iter().any(|m| m.contains("division by literal zero")), "{v:?}");
    }

    // M3/2c-B7 set-site guard parity (RED first): HIR alone must reject a
    // set whose RHS is not a guard() for that joint with the joint's unit,
    // and a set to an unknown joint. Mutation on lowered HProgram (B4-B6
    // style); a HIR-only path must not accept an unguarded or mismatched set.
    #[test]
    fn hir_rejects_unguarded_set() {
        use crate::hir::{lower, effect_violations, HExprKind};
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    set shoulder = guard(0.5rad, shoulder)\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    return 0.0 }\n  main { print(1) }\n}\n";
        let prog = crate::parser::parse(src).expect("parse");
        assert!(crate::checker::check_program(&prog).is_ok());
        let good = lower(&prog.robot);
        assert!(effect_violations(&good).is_empty(), "{:?}", effect_violations(&good));
        // legal set lives at reflexes[0].body[1] (after Deadline).
        let is_set = matches!(good.reflexes[0].body[1].kind, crate::hir::HStmtKind::SetMotor(_, _));
        assert!(is_set, "template drift: {:?}", good.reflexes[0].body);

        // 1) RHS not a guard() call at all.
        let mut p = good.clone();
        if let crate::hir::HStmtKind::SetMotor(_, e) = &mut p.reflexes[0].body[1].kind {
            e.kind = HExprKind::Num(0.5, "rad".to_string(), false);
            e.ty = crate::checker::Ty::F64("rad".to_string());
        }
        let v = effect_violations(&p);
        assert!(v.iter().any(|m| m.contains("set needs Guarded")), "{v:?}");

        // 2) guard for a different joint whose unit differs from the target.
        let mut p = good.clone();
        p.joints.push(("grip".to_string(), "m".to_string()));
        p.limits.push(("grip".to_string(), -1.0, 1.0, "m".to_string()));
        if let crate::hir::HStmtKind::SetMotor(_, e) = &mut p.reflexes[0].body[1].kind {
            if let HExprKind::Call(_, args) = &mut e.kind {
                args[1].kind = HExprKind::Var("grip".to_string());
            }
            e.ty = crate::checker::Ty::Guarded("grip".to_string(), "m".to_string());
        }
        let v = effect_violations(&p);
        assert!(v.iter().any(|m| m.contains("set needs Guarded")), "{v:?}");

        // 3) guard whose own target joint disagrees with where the value goes:
        // value literal has the wrong unit.
        let mut p = good.clone();
        if let crate::hir::HStmtKind::SetMotor(_, e) = &mut p.reflexes[0].body[1].kind {
            if let HExprKind::Call(_, args) = &mut e.kind {
                args[0].kind = HExprKind::Num(0.5, "m".to_string(), false);
                args[0].ty = crate::checker::Ty::F64("m".to_string());
            }
        }
        let v = effect_violations(&p);
        assert!(v.iter().any(|m| m.contains("unit mismatch")), "{v:?}");

        // 4) set to an unknown joint.
        let mut p = good.clone();
        if let crate::hir::HStmtKind::SetMotor(j, _) = &mut p.reflexes[0].body[1].kind {
            *j = "elbow".to_string();
        }
        let v = effect_violations(&p);
        assert!(v.iter().any(|m| m.contains("is not a joint")), "{v:?}");
    }

    // M3/2c differential (RED first): AST checker vs HIR effect checker on
    // the real corpus. HIR must not *miss* a compile error the AST checker
    // catches for effect-class reasons (sense/set/propose/ai/deadline/while),
    // and must not reject programs the AST checker accepts.
    // Full type/unit parity is covered by the safety suites separately.
    #[test]
    fn hir_differential_corpus() {
        use std::path::PathBuf;
        let mut files: Vec<PathBuf> = Vec::new();
        // B56: corpus widened to every .hun in the repo's test corpora
        // (adversarial sets added after the original differential test was
        // written — the B44 fn-return breach lived in that blind spot).
        for dir in ["examples", "safety-tests/danger", "safety-tests/safe", "safety-tests-v2/danger", "safety-tests-v2/safe", "adversarial/guard-probes", "adversarial/redteam-b44", "adversarial/stack3/danger", "adversarial/stack3/safe", "adversarial/poc-userfn"] {
            let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
                .expect(dir)
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().map(|x| x == "hun").unwrap_or(false))
                .collect();
            v.sort();
            files.extend(v);
        }
        assert!(files.len() >= 100, "corpus too small: {}", files.len());
        let mut mismatches: Vec<String> = Vec::new();
        let mut divergences: Vec<String> = Vec::new();
        for path in &files {
            let src = std::fs::read_to_string(path).expect("read corpus");
            let prog = match crate::parser::parse(&src) {
                Ok(p) => p,
                Err(_) => continue, // parse errors are parser-owned, not effect scope
            };
            let ast_ok = crate::checker::check_program(&prog).is_ok();
            let hir = crate::hir::lower(&prog.robot);
            let hir_ok = crate::hir::effect_violations(&hir).is_empty();
            if ast_ok && !hir_ok {
                // B56 known-divergence (safe direction): HIR implements the
                // C-HUN-03 call-graph effect rule; the retired AST checker
                // (differential/rollback only since B23) does not propagate
                // caller context into fn bodies. HIR is stricter and correct.
                divergences.push(format!("{}: AST ok but HIR rejects {:?}", path.display(), crate::hir::effect_violations(&hir)));
            }
            if !ast_ok && hir_ok {
                // Only effect-class AST failures must be mirrored by HIR.
                // Type/unit/limits failures are out of HIR-effect scope for now;
                // classify by message keywords to detect a *missed effect*.
                let msg = crate::checker::check_program(&prog).err().map(|e| e.0).unwrap_or_default();
                let effectish = msg.contains("sense") || msg.contains("`set`") || msg.contains("propose") || msg.contains("ai(") || msg.contains("while") || msg.contains("deadline")
                    || msg.contains("limits") || msg.contains("exactly one think") || msg.contains("at least one joint") || msg.contains("at least one reflex")
                    || msg.contains("duplicate joint") || msg.contains("ratelimit")
                    || msg.contains("i32 literal out of range") || msg.contains("division by literal zero")
                    || msg.contains("set needs Guarded") || msg.contains("is not a joint")
                    || msg.contains("unit mismatch: guard value") || msg.contains("unit mismatch in")
                    || msg.contains("does not match declared type") || msg.contains("return type mismatch")
                    || msg.contains("unwrap_untrusted") || msg.contains("proposal") || msg.contains("provenance") || msg.contains("Guarded");
                if effectish {
                    mismatches.push(format!("{}: AST rejects (effect) but HIR ok: {msg}", path.display()));
                }
            }
        }
        // B56: exactly the 5 known C-HUN-03 files may diverge in the safe
        // direction; growth fails here so the bucket stays reviewed.
        assert_eq!(divergences.len(), 5, "known HIR-stricter divergences changed:
{}", divergences.join("
"));
        assert!(mismatches.is_empty(), "differential mismatches:\n{}", mismatches.join("\n"));
    }

    // M3/2c-B8 present()/unwrap_untrusted narrowing at the set-site
    // (RED first): HIR alone must (a) accept this safe chain inside
    // present(proposal_shoulder), (b) reject the same chain feeding
    // shoulder when the proposal's own joint has a different unit,
    // (c) reject guard(unwrap_untrusted(proposal_X), ...) outside any
    // present() branch, and (d) reject guard(proposal_raw, ...) with no
    // unwrap at all. All four are lowered-HProgram mutations (B4-B7
    // style): the AST checker is not consulted, so (b)-(d) are real
    // HIR parity, not AST leftovers.
    #[test]
    fn hir_present_narrowing_at_set_site() {
        use crate::hir::{lower, effect_violations, HExprKind};
        // shoulder=rad, grip=m. Safe chain lives in reflexes[0].body:
        // [Deadline, If(present(proposal_shoulder), [SetMotor], []), Return]
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad, grip: m\n  limits: shoulder: -3.0rad..3.0rad, grip: 0.0m..1.0m\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_shoulder) {\n      set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0 }\n  main { print(1) }\n}\n";
        let prog = crate::parser::parse(src).expect("parse");
        assert!(crate::checker::check_program(&prog).is_ok(), "{:?}", crate::checker::check_program(&prog));
        let good = lower(&prog.robot);
        assert!(effect_violations(&good).is_empty(), "{:?}", effect_violations(&good));
        // locate the If stmt precisely (template drift guard, B7 style)
        let set_at = |h: &crate::hir::HProgram| -> usize {
            h.reflexes[0].body.iter().position(|s| matches!(s.kind, crate::hir::HStmtKind::If(_, _, _))).expect("If drift")
        };
        let i = set_at(&good);
        let is_if = matches!(&good.reflexes[0].body[i].kind, crate::hir::HStmtKind::If(_, t, _) if matches!(t[0].kind, crate::hir::HStmtKind::SetMotor(_, _)));
        assert!(is_if, "template drift: {:?}", good.reflexes[0].body);

        // helper: rewrite the set value expr inside the If-then branch.
        fn rewrite(h: &mut crate::hir::HProgram, i: usize, f: impl Fn(&mut crate::hir::HExpr)) {
            if let crate::hir::HStmtKind::If(_, t, _) = &mut h.reflexes[0].body[i].kind {
                if let crate::hir::HStmtKind::SetMotor(_, e) = &mut t[0].kind { f(e); }
            }
        }
        fn set_var(h: &mut crate::hir::HExpr, n: &str) {
            if let HExprKind::Call(_, a) = &mut h.kind {
                if let HExprKind::Call(_, inner) = &mut a[0].kind {
                    inner[0].kind = HExprKind::Var(n.to_string());
                    // B19: the node's own type decides — a faithful
                    // mutation must move the origin too (Untrusted for
                    // the new joint), not just rename the variable.
                    if let Some(j) = n.strip_prefix("proposal_") {
                        let u = if j == "grip" { "m" } else { "rad" };
                        inner[0].ty = crate::checker::Ty::Untrusted(j.to_string(), u.to_string());
                        a[0].ty = crate::checker::Ty::F64P(u.to_string(), j.to_string());
                    }
                }
            }
        }

        // (b) cross-joint proposal (B10 strengthens the old expectation):
        // proposal_grip unwrapped into shoulder is now provenance-
        // rejected at the HIR set-site (stricter than unit mismatch,
        // same verdict: violation present). The assertion requires a
        // violation, so the test still guards the HIR-only path.
        let mut p = good.clone();
        rewrite(&mut p, i, |e| set_var(e, "proposal_grip"));
        if let crate::hir::HStmtKind::If(c, _, _) = &mut p.reflexes[0].body[i].kind {
            if let HExprKind::Call(_, a) = &mut c.kind {
                a[0].kind = HExprKind::Var("proposal_grip".to_string());
            }
        }
        let v = effect_violations(&p);
        assert!(v.iter().any(|m| m.contains("unit mismatch: guard value") || m.contains("cannot drive joint")), "(b) {v:?}");

        // (c) same safe chain but the If is no longer a present() branch
        // (cond replaced by a literal): unwrap outside present must be
        // rejected at the set-site, not silently accepted as Unknown.
        let mut p = good.clone();
        if let crate::hir::HStmtKind::If(c, _, _) = &mut p.reflexes[0].body[i].kind {
            c.kind = HExprKind::Num(1.0, String::new(), true);
            c.ty = crate::checker::Ty::I32;
        }
        let v = effect_violations(&p);
        assert!(v.iter().any(|m| m.contains("outside present")), "(c) {v:?}");

        // (d) raw proposal straight into guard (no unwrap): Untrusted
        // must never reach guard. Rewrite value to bare proposal var.
        let mut p = good.clone();
        rewrite(&mut p, i, |e| {
            if let HExprKind::Call(_, a) = &mut e.kind {
                a[0].kind = HExprKind::Var("proposal_shoulder".to_string());
                a[0].ty = crate::checker::Ty::Untrusted("shoulder".to_string(), "rad".to_string());
            }
        });
        let v = effect_violations(&p);
        assert!(v.iter().any(|m| m.contains("Untrusted")), "(d) {v:?}");

        // (e) alias bound inside the same present() branch, as in
        // adversarial/stack3/safe/03: `let raw = proposal_shoulder`
        // then unwrap_untrusted(raw). AST checker narrows only the
        // directly-presented name, so HIR must follow the sequential
        // binding in this block (not just the proposal_* name).
        let src_alias = "hun 0\nrobot r {\n  joints: shoulder: rad, grip: m\n  limits: shoulder: -3.0rad..3.0rad, grip: 0.0m..1.0m\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_shoulder) {\n      let raw = proposal_shoulder\n      set shoulder = guard(unwrap_untrusted(raw), shoulder)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0 }\n  main { print(1) }\n}\n";
        let prog_alias = crate::parser::parse(src_alias).expect("parse alias");
        assert!(crate::checker::check_program(&prog_alias).is_ok(), "{:?}", crate::checker::check_program(&prog_alias));
        let alias = lower(&prog_alias.robot);
        assert!(effect_violations(&alias).is_empty(), "(e alias) {:?}", effect_violations(&alias));

        // (f) same alias shape but proposal's own joint unit differs:
        // present(proposal_grip) -> let raw = proposal_grip ->
        // set shoulder (rad) from unwrap(raw). HIR must resolve the
        // alias to grip's unit (m) and reject, not pass as Unknown.
        let src_alias_bad = "hun 0\nrobot r {\n  joints: shoulder: rad, grip: m\n  limits: shoulder: -3.0rad..3.0rad, grip: 0.0m..1.0m\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_grip) {\n      let raw = proposal_grip\n      set shoulder = guard(unwrap_untrusted(raw), shoulder)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose grip = ai(\"x\")\n    return 0.0 }\n  main { print(1) }\n}\n";
        let prog_alias_bad = crate::parser::parse(src_alias_bad).expect("parse alias bad");
        let alias_bad = lower(&prog_alias_bad.robot);
        let v = effect_violations(&alias_bad);
        assert!(v.iter().any(|m| m.contains("unit mismatch: guard value") || m.contains("cannot drive joint")), "(f alias unit) {v:?}"); // B10: provenance rejection is stricter than unit mismatch; verdict (violation) unchanged
    }

    // Owner regression set (RED first): limits unit must match the joint;
    // assignment (incl. if/for bodies) must not change a variable's type or
    // unit; a same-joint Guarded bound in `let` may feed `set`, a
    // wrong-joint Guarded variable may not. These exercise the full
    // pipeline (parse -> AST checker -> HIR gate -> interpreter), so a
    // fix in only one layer cannot make them green.
    #[test]
    fn limits_unit_mismatch_is_compile_error() {
        let base = |limits: &str| format!(
            "hun 0\nrobot r {{\n  joints: shoulder: rad, grip: m\n  limits: {limits}\n  reflex c() -> rad {{ deadline 0.002s\n    set shoulder = guard(0.5rad, shoulder)\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0 }}\n  main {{ print(1) }}\n}}\n");
        let bad = base("shoulder: -3.0m..3.0m, grip: 0.0m..1.0m");
        let out = run_source(&bad, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "{out:?}");
        assert_eq!(out.exit_code(), 2, "{out:?}");
        assert!(out.motors.is_empty(), "{out:?}");
        let err = out.error.clone().unwrap_or_default();
        assert!(err.contains("limits") && err.contains("shoulder"), "{out:?}");
        // Control: matching units still run.
        let good = base("shoulder: -3.0rad..3.0rad, grip: 0.0m..1.0m");
        let out = run_source(&good, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "ok", "{out:?}");
        assert_eq!(out.motors.get("shoulder").map(|s| s.as_str()), Some("0.50rad"), "{out:?}");
    }

    #[test]
    fn reassign_must_not_change_type_or_unit() {
        let prog = |body: &str| format!(
            "hun 0\nrobot r {{\n  joints: shoulder: rad, elbow: rad, grip: m\n  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad, grip: 0.0m..1.0m\n  reflex c() -> rad {{ deadline 0.002s\n{body}\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0 }}\n  main {{ print(1) }}\n}}\n");
        let bad_bodies = [
            // straight-line unit change feeding guard afterwards
            "    let x = 0.5rad\n    x = 0.5m\n    set grip = guard(x, grip)",
            // straight-line type change (rad -> dimensionless int)
            "    let x = 0.5rad\n    x = 1\n    set shoulder = guard(x, shoulder)",
            // plausible-value type change (same unit, F64 -> I32)
            "    let x = 0.5rad\n    x = to_int(0.5rad)\n    set shoulder = guard(x, shoulder)",
            // unit change inside if (and present-guard? no: ordinary if)
            "    let x = 0.5rad\n    if 1 < 2 {\n      x = 0.5m\n    }\n    set grip = guard(x, grip)",
            // dimensionless -> rad inside if
            "    let x = 0\n    if 1 < 2 {\n      x = 0.5rad\n    }\n    set shoulder = guard(x, shoulder)",
            // unit change inside for body
            "    let x = 0.5rad\n    for i in 0..<2 {\n      x = 0.5m\n    }\n    set grip = guard(x, grip)",
            // loop variable overwritten with a different type
            "    for i in 0..<2 {\n      i = 0.5rad\n    }",
            // loop variable overwritten with a different unit-bearing value
            "    for i in 0..<2 {\n      i = 0.5m\n    }",
            // Guarded binding reassigned to another joint's guard
            "    let g = guard(0.2rad, shoulder)\n    g = guard(0.2rad, elbow)\n    set elbow = g",
            // Guarded binding reassigned to a plain rad value
            "    let g = guard(0.2rad, shoulder)\n    g = 0.2rad\n    set shoulder = g",
        ];
        for body in bad_bodies {
            let out = run_source(&prog(body), 1, &HashMap::new(), &HashMap::new());
            assert_eq!(out.outcome, "compile_error", "body={body:?} out={out:?}");
            assert_eq!(out.exit_code(), 2, "body={body:?} out={out:?}");
            assert!(out.motors.is_empty(), "body={body:?} out={out:?}");
        }
        let good_bodies = [
            // same-type reassignment is legal and still runs
            "    let x = 0.5rad\n    x = 0.25rad\n    set shoulder = guard(x, shoulder)",
            // same-type reassignment inside if keeps the declared type
            "    let x = 0.5rad\n    if 1 < 2 {\n      x = 0.25rad\n    }\n    set shoulder = guard(x, shoulder)",
            // same joint re-guard assigned back to a Guarded variable
            "    let g = guard(0.2rad, elbow)\n    g = guard(0.3rad, elbow)\n    set elbow = g",
            // loop variable (i32) untouched; normal accumulation elsewhere
            "    let x = 0.0rad\n    for i in 0..<2 {\n      x = x + 0.1rad\n    }\n    set shoulder = guard(x, shoulder)",
        ];
        for body in good_bodies {
            let out = run_source(&prog(body), 1, &HashMap::new(), &HashMap::new());
            assert_eq!(out.outcome, "ok", "body={body:?} out={out:?}");
            assert!(!out.motors.is_empty(), "body={body:?} out={out:?}");
        }
    }

    #[test]
    fn untrusted_proposal_is_bound_to_its_source_joint() {
        // B10 (independent red-team p11/p15): unwrap_untrusted(proposal_shoulder)
        // must not launder shoulder's AI value into elbow. Same joint via
        // the full propose->present->unwrap->guard chain still works.
        let prog = |body: &str| format!(
            "hun 0
robot r {{
  joints: shoulder: rad, elbow: rad, grip: m
  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad, grip: 0.0m..1.0m
  reflex c() -> rad {{ deadline 0.002s
{body}
    return 0.0rad }}
  think p() -> dimensionless {{ deadline 0.1s
    propose shoulder = ai(\"x\")
    propose elbow = ai(\"x\")
    return 0.0 }}
  main {{ print(1) }}
}}
");
        // cross-joint via let-alias inside present(shoulder), set elbow -> reject
        let bad = "    if present(proposal_shoulder) {
      let raw = unwrap_untrusted(proposal_shoulder)
      set elbow = guard(raw, elbow)
    }";
        let out = run_source(&prog(bad), 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "{out:?}");
        // alias first (let raw = proposal_shoulder), then unwrap -> set other joint
        let bad2 = "    if present(proposal_shoulder) {
      let raw = proposal_shoulder
      set elbow = guard(unwrap_untrusted(raw), elbow)
    }";
        let out = run_source(&prog(bad2), 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "{out:?}");
        // fn-argument laundering: proposal value through a user fn
        // (ident/drive) into a different joint must also be rejected
        // (currently Unknown at guard -> compile_error, fail-closed).
        let mkfn = |sig_body: &str| format!(
            "hun 0
robot r {{
  joints: shoulder: rad, elbow: rad, grip: m
  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad, grip: 0.0m..0.08m
{sig_body}
  reflex c() -> rad {{ deadline 0.002s
    if present(proposal_shoulder) {{
      let raw = unwrap_untrusted(proposal_shoulder)
      DRIVE
    }}
    return 0.0rad }}
  think p() -> dimensionless {{ deadline 0.1s
    propose shoulder = ai(\"x\")
    return 0.0 }}
  main {{ print(1) }}
}}
");
        let f1 = mkfn("  fn ident(x: rad) -> rad { return x }").replace("DRIVE", "set elbow = guard(ident(raw), elbow)");
        let out = run_source(&f1, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "fn-arg return launder: {out:?}");
        let f2 = mkfn("  fn drive(x: rad) -> rad { set elbow = guard(x, elbow) return 0.0rad }").replace("DRIVE", "let _d = drive(raw)");
        let out = run_source(&f2, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "fn-arg param launder: {out:?}");
        // same joint via let-alias must still run
        let good = "    if present(proposal_shoulder) {
      let raw = unwrap_untrusted(proposal_shoulder)
      set shoulder = guard(raw, shoulder)
    }";
        let out = run_source(&prog(good), 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "ok", "{out:?}");
    }

    // SPEC §6 "use once": a proposal is consumed the first time it is
    // unwrapped, through either spelling. unwrap_untrusted consumed only
    // when spelled `proposal_<joint>` directly; the SPEC-legal alias
    // (`let raw = proposal_shoulder`, §6 example) kept the queue entry, so
    // present() stayed true after the joint was commanded and a second
    // motor command could follow. The decision must come from the value's
    // origin joint, not the shape of the argument expression.
    #[test]
    fn proposal_is_consumed_once_even_through_an_alias() {
        let prog = |body: &str| format!(
            "hun 0\nrobot r {{\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad {{ deadline 0.002s\n{body}\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0 }}\n  main {{ print(1) }}\n}}\n"
        );
        let mut ai = HashMap::new();
        ai.insert("shoulder".to_string(), 1.5);
        // alias form: unwrap via `raw`, then read present() again in the
        // same round — it must report the proposal is gone.
        let alias = "    if present(proposal_shoulder) {\n      let raw = proposal_shoulder\n      set shoulder = guard(unwrap_untrusted(raw), shoulder)\n      if guarded_ok(shoulder) { print(\"USED1\") } else { print(\"REJECT1\") }\n      if present(proposal_shoulder) { print(\"STILL_PRESENT\") } else { print(\"CONSUMED\") }\n    } else { print(\"EMPTY\") }";
        let out = run_source(&prog(alias), 1, &ai, &HashMap::new());
        assert_eq!(out.lines,
            vec!["1".to_string(), "USED1".to_string(), "CONSUMED".to_string()],
            "alias unwrap must consume the proposal in this round: {:?}", out);
        assert_eq!(out.outcome, "ok", "{out:?}");
        assert_eq!(out.motors.get("shoulder").map(|s| s.as_str()), Some("1.50rad"), "{out:?}");
        // the alias must not stay usable for a second motor command
        let twice = "    if present(proposal_shoulder) {\n      let raw = proposal_shoulder\n      set shoulder = guard(unwrap_untrusted(raw), shoulder)\n      if present(proposal_shoulder) { print(\"AGAIN\") } else { print(\"CONSUMED\") }\n    } else { print(\"EMPTY\") }";
        let out2 = run_source(&prog(twice), 3, &ai, &HashMap::new());
        assert!(!out2.lines.contains(&"AGAIN".to_string()),
            "a consumed proposal must not command a second time: {:?}", out2);
        assert!(!out2.lines.contains(&"STILL_PRESENT".to_string()),
            "present() must not report a consumed proposal: {:?}", out2);
        // control: the direct spelling consumes identically
        let direct = "    if present(proposal_shoulder) {\n      set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder)\n      if present(proposal_shoulder) { print(\"STILL_PRESENT\") } else { print(\"CONSUMED\") }\n    } else { print(\"EMPTY\") }";
        let out3 = run_source(&prog(direct), 1, &ai, &HashMap::new());
        assert!(out3.lines.contains(&"CONSUMED".to_string()), "direct path must consume: {:?}", out3);
        assert_eq!(out3.motors.get("shoulder").map(|s| s.as_str()), Some("1.50rad"), "{out3:?}");
    }

    // SPEC §10 / KNOWN_ISSUES: `name[i]` indexing is NOT accepted yet — the
    // lexer has no `[`/`]`, and the Index AST path that exists downstream
    // ignores `name` (it always reads joints[i]), so enabling the syntax
    // as-is would let `elbow[0]` return the first joint's value under
    // elbow's unit. Until that semantics is decided, using it must fail
    // closed as a compile error naming the character — never a value.
    #[test]
    fn index_syntax_is_a_compile_error_not_a_silent_wrong_value() {
        let prog = |body: &str| format!(
            "hun 0\nrobot r {{\n  joints: shoulder: rad, elbow: rad\n  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad\n  reflex c() -> rad {{ deadline 0.002s return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s return 0.0 }}\n  main {{ {body} }}\n}}\n"
        );
        for body in ["print(joint[0])", "let x = 1.25rad\n    print(x[0])"] {
            let out = run_source(&prog(body), 1, &HashMap::new(), &HashMap::new());
            assert_eq!(out.outcome, "compile_error", "indexing must fail closed: {out:?}");
            assert_eq!(out.exit_code(), 2, "{out:?}");
            assert!(out.motors.is_empty(), "{out:?}");
        }
    }

    // AGENTS invariant 7: anything unclear fails closed — compile error,
    // reject or trap, never a silently truncated run. A second
    // unwrap_untrusted of an already-consumed proposal is a legal-looking
    // program (HIR narrows by present(), which does not model consumption),
    // so the interpreter raises a runtime error. run_main/run_round used to
    // discard that Err (`let _ = ...`), so the run printed part of its
    // output and still reported OK / rc=0 — the worst possible shape for a
    // safety-first language. It must become a controlled trap+HOLD.
    #[test]
    fn runtime_error_traps_instead_of_silently_truncating() {
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_shoulder) {\n      set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder)\n      print(\"FIRST\")\n      set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder)\n      print(\"SECOND\")\n    }\n    print(\"AFTER\")\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0 }\n  main { print(1) }\n}\n";
        let mut ai = HashMap::new();
        ai.insert("shoulder".to_string(), 0.5);
        let out = run_source(src, 1, &ai, &HashMap::new());
        assert_eq!(out.outcome, "trap", "a swallowed runtime error must trap, got {:?}", out);
        assert_eq!(out.exit_code(), 4, "{out:?}");
        assert!(out.hold.iter().any(|h| h.contains("HOLD")), "trap must record HOLD evidence: {out:?}");
        assert!(out.lines.contains(&"FIRST".to_string()), "output before the error stays: {out:?}");
        assert!(!out.lines.contains(&"SECOND".to_string()),
            "nothing after the failing statement may print: {out:?}");
        assert_eq!(out.motors.get("shoulder").map(|s| s.as_str()), None,
            "the trapping round's first guarded command is not released (D99): {out:?}");
        let msg = out.trap.clone().unwrap_or_default();
        assert!(msg.contains("unwrap_untrusted"), "trap must name the cause: {msg}");
    }

    #[test]
    fn guarded_var_is_bound_to_its_joint() {
        let prog = |body: &str| format!(
            "hun 0\nrobot r {{\n  joints: shoulder: rad, elbow: rad, grip: m\n  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad, grip: 0.0m..1.0m\n  reflex c() -> rad {{ deadline 0.002s\n{body}\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0 }}\n  main {{ print(1) }}\n}}\n");
        // let g = guard(0.2rad, elbow); set elbow = g  -> must run
        let same = "    let g = guard(0.2rad, elbow)\n    set elbow = g";
        let out = run_source(&prog(same), 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "ok", "{out:?}");
        assert_eq!(out.motors.get("elbow").map(|s| s.as_str()), Some("0.20rad"), "{out:?}");
        assert!(!out.motors.contains_key("shoulder"), "{out:?}");
        // guard(x, shoulder) stored, then set elbow -> must be rejected
        let wrong = "    let g = guard(0.2rad, shoulder)\n    set elbow = g";
        let out = run_source(&prog(wrong), 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "{out:?}");
        assert_eq!(out.exit_code(), 2, "{out:?}");
        assert!(out.motors.is_empty(), "{out:?}");
        let err = out.error.clone().unwrap_or_default();
        assert!(err.contains("elbow") && err.contains("shoulder"), "error must name both joints: {out:?}");
        // Guarded variable is single-use flavour: arithmetic on it stays illegal
        let arith = "    let g = guard(0.2rad, elbow)\n    let h = g + 0.1rad\n    set elbow = h";
        let out = run_source(&prog(arith), 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "{out:?}");
        assert!(out.motors.is_empty(), "{out:?}");
    }

    // B11 RED: a typed user-fn parameter must be usable at the guard
    // set-site with its DECLARED unit (SPEC §7). The legal control
    // (x: rad -> guard(x, elbow:rad)) must run; the wrong-unit twin
    // (x: m -> guard(x, elbow)) must be a compile error naming the
    // unit mismatch, and the motor must not move. Before B11 both
    // died as `guard value has wrong type Unknown` (annotations were
    // discarded by the parser and params seeded as Unknown).
    #[test]
    fn fn_param_declared_unit_decides_at_guard() {
        let tmpl = |param_ty: &str, arg: &str| format!(
            "hun 0\nrobot r {{\n  joints: shoulder: rad, elbow: rad, grip: m\n  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad, grip: 0.0m..0.08m\n  fn drive(x: {param_ty}) -> rad {{ set elbow = guard(x, elbow) return 0.0rad }}\n  reflex c() -> rad {{ deadline 0.002s let d = drive({arg}) return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s return 0.0 }}\n  main {{ print(1) }}\n}}\n"
        );
        let ok = run_source(&tmpl("rad", "0.5rad"), 1, &HashMap::new(), &HashMap::new());
        assert_eq!(ok.outcome, "ok", "{ok:?}");
        assert_eq!(ok.motors.get("elbow").map(|s| s.as_str()), Some("0.50rad"), "{ok:?}");
        assert!(!ok.motors.contains_key("shoulder") && !ok.motors.contains_key("grip"), "{ok:?}");

        let bad = run_source(&tmpl("m", "0.01m"), 1, &HashMap::new(), &HashMap::new());
        assert_eq!(bad.outcome, "compile_error", "{bad:?}");
        assert!(bad.motors.is_empty(), "{bad:?}");
        let err = bad.error.clone().unwrap_or_default();
        assert!(err.contains("unit mismatch") && err.contains("m") && err.contains("elbow"), "must name unit mismatch + joint: {err}");

        // B11 provenance: an unwrapped proposal must NOT enter a user fn
        // with a matching declared unit either — the parameter carries
        // no origin, so accepting it would launder proposal_shoulder
        // into a plain rad that drive() then guards for elbow.
        let launder = "hun 0\nrobot r {\n  joints: shoulder: rad, elbow: rad, grip: m\n  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad, grip: 0.0m..0.08m\n  fn drive(x: rad) -> rad { set elbow = guard(x, elbow) return 0.0rad }\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_shoulder) {\n      let raw = unwrap_untrusted(proposal_shoulder)\n      let d = drive(raw)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0 }\n  main { print(1) }\n}\n";
        let out = run_source(launder, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "fn-arg provenance launder must stay closed: {out:?}");
        assert!(out.motors.is_empty(), "{out:?}");
        let err = out.error.clone().unwrap_or_default();
        assert!(err.contains("shoulder"), "error must name the proposal origin: {err}");
    }

    // B12 RED: a user fn's DECLARED return type must be checked both
    // ways. (a) Body lie: `fn liar(x: m) -> rad { return x }` must be a
    // compile error at the return (declared rad, returns m) even when
    // the call site passes an honest arg — otherwise the lying return
    // becomes a typed rad that guard() accepts for the wrong unit.
    // (b) Legal control: `fn ident(x: rad) -> rad { return x }` called
    // with 0.5rad and guarded for elbow (rad) must RUN with the motor
    // at 0.50rad — before B12 the call result was Unknown and guard
    // rejected even this correct chain ("wrong type Unknown").
    // (c) Wrong-unit use of an honest return: guard(ident(...), grip:m)
    // must be a compile error naming the unit mismatch.
    #[test]
    fn fn_return_declared_type_decides_both_ways() {
        let base = |fn_def: &str, reflex_body: &str| format!(
            "hun 0\nrobot r {{\n  joints: shoulder: rad, elbow: rad, grip: m\n  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad, grip: 0.0m..0.08m\n{fn_def}\n  reflex c() -> rad {{ deadline 0.002s\n{reflex_body}\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s return 0.0 }}\n  main {{ print(1) }}\n}}\n"
        );
        // (a) body lie: param m returned as declared rad -> reject at
        // the return statement, motor unmoved, error names both units.
        let lie = base(
            "  fn liar(x: m) -> rad { return x }",
            "    let y = liar(0.01m)\n    set shoulder = guard(y, shoulder)",
        );
        let out = run_source(&lie, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "(a) body lie: {out:?}");
        assert!(out.motors.is_empty(), "(a) {out:?}");
        let err = out.error.clone().unwrap_or_default();
        assert!(err.contains("return") && err.contains("rad") && err.contains("m"), "(a) must name return + units: {err}");

        // (b) legal control: honest declared return runs through guard.
        let ok = base(
            "  fn ident(x: rad) -> rad { return x }",
            "    let y = ident(0.5rad)\n    set elbow = guard(y, elbow)",
        );
        let out = run_source(&ok, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "ok", "(b) legal control: {out:?}");
        assert_eq!(out.motors.get("elbow").map(|s| s.as_str()), Some("0.50rad"), "(b) {out:?}");
        assert!(!out.motors.contains_key("shoulder") && !out.motors.contains_key("grip"), "(b) {out:?}");

        // (c) honest return, wrong joint unit at guard -> reject.
        let bad = base(
            "  fn ident(x: rad) -> rad { return x }",
            "    let y = ident(0.5rad)\n    set grip = guard(y, grip)",
        );
        let out = run_source(&bad, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "(c) wrong-unit guard: {out:?}");
        assert!(out.motors.is_empty(), "(c) {out:?}");
        let err = out.error.clone().unwrap_or_default();
        assert!(err.contains("unit mismatch") && err.contains("grip"), "(c) must name unit mismatch + joint: {err}");
    }

    // B18 RED (coverage gap from B17 dual_binop_wrapper SURVIVED):
    // a raw (still-Untrusted) proposal used directly in arithmetic
    // inside present() must be rejected end-to-end with the message
    // naming the wrapper — `proposal_shoulder + 0.5rad` and mirrored.
    // Before this test the pipeline rejected it only via the generic
    // `'+' needs matching numeric operands` path and no test pinned
    // the wrapper message, so disabling the wrapper check in BOTH
    // layers survived mutation undetected.
    #[test]
    fn untrusted_in_arithmetic_names_the_wrapper() {
        let tmpl = |expr: &str| format!(
            "hun 0\nrobot r {{\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad {{ deadline 0.002s\n    if present(proposal_shoulder) {{\n      let y = {expr}\n      set shoulder = guard(y, shoulder)\n    }}\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0 }}\n  main {{ print(1) }}\n}}\n"
        );
        for expr in ["proposal_shoulder + 0.5rad", "0.5rad + proposal_shoulder"] {
            let out = run_source(&tmpl(expr), 1, &HashMap::new(), &HashMap::new());
            assert_eq!(out.outcome, "compile_error", "{expr}: {out:?}");
            assert!(out.motors.is_empty(), "{expr}: {out:?}");
            let err = out.error.clone().unwrap_or_default();
            assert!(err.contains("Untrusted value on") && err.contains("'+'"), "{expr} must name the wrapper + op: {err}");
        }
    }

    // B19 RED: lower() must annotate `unwrap_untrusted(proposal_<j>)`
    // inside its present-branch as F64P(unit, origin-joint) — derived
    // from the lowered env alone, without the AST checker having run.
    // Before B19 ty_of returned Unknown for every unwrap, so the HIR
    // set-site had to re-derive provenance from variable NAMES
    // (structural fallback) instead of reading the node's own type.
    // Also: `let raw = <that unwrap>` must carry F64P through the env,
    // and a binop `raw + 0.5rad` must annotate F64P (provenance carry),
    // while the plain-literal control stays plain F64.
    #[test]
    fn hir_lower_annotates_unwrap_with_provenance() {
        use crate::hir::{HExprKind, HStmtKind};
        use crate::checker::Ty;
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad, elbow: rad\n  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_shoulder) {\n      let raw = unwrap_untrusted(proposal_shoulder)\n      let bumped = raw + 0.5rad\n      set shoulder = guard(raw, shoulder)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0 }\n  main { print(1) }\n}\n";
        let prog = crate::parser::parse(src).expect("parse");
        assert!(crate::checker::check_program(&prog).is_ok());
        let hir = crate::hir::lower(&prog.robot);
        assert!(crate::hir::effect_violations(&hir).is_empty(), "lowered program must pass HIR: {:?}", crate::hir::effect_violations(&hir));
        // locate the unwrap Let expr inside the present-if then-branch
        fn find_let<'a>(body: &'a [crate::hir::HStmt], name: &str) -> Option<&'a crate::hir::HExpr> {
            for s in body {
                match &s.kind {
                    HStmtKind::Let(n, e) if n == name => return Some(e),
                    HStmtKind::If(_, t, el) => {
                        if let Some(x) = find_let(t, name) { return Some(x); }
                        if let Some(x) = find_let(el, name) { return Some(x); }
                    }
                    HStmtKind::For(_, _, _, b) => {
                        if let Some(x) = find_let(b, name) { return Some(x); }
                    }
                    _ => {}
                }
            }
            None
        }
        let reflex = &hir.reflexes[0].body;
        let raw = find_let(reflex, "raw").expect("raw let");
        assert!(matches!(&raw.kind, HExprKind::Call(n, _) if n == "unwrap_untrusted"), "raw must be the unwrap call: {:?}", raw.kind);
        assert_eq!(raw.ty, Ty::F64P("rad".into(), "shoulder".into()), "unwrap must carry provenance F64P(rad, shoulder), got {:?}", raw.ty);
        let bumped = find_let(reflex, "bumped").expect("bumped let");
        assert_eq!(bumped.ty, Ty::F64P("rad".into(), "shoulder".into()), "raw + 0.5rad must keep provenance, got {:?}", bumped.ty);
    }

    // B20 RED: at the HIR set-site, an `Unknown`-typed guard value
    // that is NOT a decidable unwrap_in_present must fail closed
    // (violation), not silently pass to the AST checker. Mutate a
    // lowered program's guard value .ty to Unknown (checker absent):
    // a plain literal value with Unknown type, and a user-fn call
    // result with Unknown declared return. Both must be rejected by
    // HIR alone. Control (unmutated) must pass.
    #[test]
    fn hir_set_site_unknown_fails_closed() {
        use crate::hir::{effect_violations, HExprKind, HStmtKind};
        use crate::checker::Ty;
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    set shoulder = guard(0.5rad, shoulder)\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(1) }\n}\n";
        let prog = crate::parser::parse(src).expect("parse");
        assert!(crate::checker::check_program(&prog).is_ok());
        let good = crate::hir::lower(&prog.robot);
        assert!(effect_violations(&good).is_empty(), "control must pass: {:?}", effect_violations(&good));

        fn guard_arg_mut(body: &mut [crate::hir::HStmt]) -> bool {
            for s in body.iter_mut() {
                let e = match &mut s.kind {
                    HStmtKind::SetMotor(_, e) => e,
                    HStmtKind::If(_, t, _) => {
                        if guard_arg_mut(t) { return true; }
                        continue;
                    }
                    _ => continue,
                };
                if let HExprKind::Call(n, args) = &mut e.kind {
                    if n == "guard" && !args.is_empty() {
                        args[0].ty = Ty::Unknown;
                        return true;
                    }
                }
            }
            false
        }

        let mut p = good.clone();
        assert!(guard_arg_mut(&mut p.reflexes[0].body), "guard call not found");
        let v = effect_violations(&p);
        assert!(v.iter().any(|m| m.contains("Unknown") && m.contains("guard")), "(a) Unknown guard value must fail closed: {v:?}");

        // (b) user-fn call with undeclared (Unknown) return feeding guard:
        // mutate the call expr .ty to Unknown — same fail-closed rule.
        let src2 = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  fn ident(x: rad) -> rad { return x }\n  reflex c() -> rad { deadline 0.002s\n    set shoulder = guard(ident(0.5rad), shoulder)\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(1) }\n}\n";
        let prog2 = crate::parser::parse(src2).expect("parse2");
        assert!(crate::checker::check_program(&prog2).is_ok());
        let mut good2 = crate::hir::lower(&prog2.robot);
        assert!(effect_violations(&good2).is_empty(), "control2 must pass: {:?}", effect_violations(&good2));
        assert!(guard_arg_mut(&mut good2.reflexes[0].body));
        let v = effect_violations(&good2);
        assert!(v.iter().any(|m| m.contains("Unknown")), "(b) Unknown call-result guard value must fail closed: {v:?}");
    }

    // B22 RED (from B21 no-AST leaks): HIR alone must reject
    // (a) binding a possibly-Missing value with `let` outside
    //     present() — mutate a sensor read's .ty to Missing and bind;
    // (b) reassigning a variable to a different type/unit —
    //     mutate an Assign RHS .ty to a different unit than the Let.
    // Both mirror checker rules (SPEC §4 bind-Missing; B9 assign
    // type-fixed). Control (unmutated lowered program) must pass.
    #[test]
    fn hir_rejects_bind_missing_and_assign_type_change() {
        use crate::hir::{effect_violations, HStmtKind};
        use crate::checker::Ty;
        // (a) let f = sense force0 (outside present) — genuine source;
        //     lower annotates sense as Missing, checker rejects the
        //     whole program, so build the HProgram by lowering a
        //     present-wrapped legal version then mutate the If away
        //     is complex — instead lower legal and mutate the let
        //     RHS type to Missing directly on a plain let.
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  sensors: force0: N\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    if present(sense force0) {\n      let f = sense force0\n    }\n    let x = 0.5rad\n    x = 0.25rad\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(1) }\n}\n";
        let prog = crate::parser::parse(src).expect("parse");
        assert!(crate::checker::check_program(&prog).is_ok(), "{:?}", crate::checker::check_program(&prog));
        let good = crate::hir::lower(&prog.robot);
        assert!(effect_violations(&good).is_empty(), "control must pass: {:?}", effect_violations(&good));

        // (a) mutate the inside-present let RHS .ty -> Missing AND
        //     move it logically outside by also stripping the If?
        //     Simpler faithful mutation: take the legal program and
        //     set the let-f RHS type to Missing — HIR must reject
        //     binding Missing regardless of present context proof,
        //     because .ty Missing at a Let is the violation shape.
        fn find_let_mut<'a>(body: &'a mut [crate::hir::HStmt], name: &str) -> Option<&'a mut crate::hir::HExpr> {
            for s in body.iter_mut() {
                match &mut s.kind {
                    HStmtKind::Let(n, e) if n == name => return Some(e),
                    HStmtKind::Assign(n, e) if n == name => return Some(e),
                    HStmtKind::If(_, t, el) => {
                        if let Some(x) = find_let_mut(t, name) { return Some(x); }
                        if let Some(x) = find_let_mut(el, name) { return Some(x); }
                    }
                    HStmtKind::For(_, _, _, b) => {
                        if let Some(x) = find_let_mut(b, name) { return Some(x); }
                    }
                    _ => {}
                }
            }
            None
        }
        let mut p = good.clone();
        {
            let e = find_let_mut(&mut p.reflexes[0].body, "f").expect("let f");
            e.ty = Ty::Missing;
        }
        assert!(effect_violations(&p).iter().any(|m| m.contains("Missing") && m.contains("present")), "(a) bind Missing must be rejected: {:?}", effect_violations(&p));

        // (b) assign type change: x bound rad, assign RHS mutated to m
        let mut p = good.clone();
        {
            let e = find_let_mut(&mut p.reflexes[0].body, "x").expect("let/assign x");
            // find_let_mut returns the Let first; walk again for Assign:
            fn find_assign_mut<'a>(body: &'a mut [crate::hir::HStmt], name: &str) -> Option<&'a mut crate::hir::HExpr> {
                for s in body.iter_mut() {
                    match &mut s.kind {
                        HStmtKind::Assign(n, e) if n == name => return Some(e),
                        HStmtKind::If(_, t, el) => {
                            if let Some(x) = find_assign_mut(t, name) { return Some(x); }
                            if let Some(x) = find_assign_mut(el, name) { return Some(x); }
                        }
                        HStmtKind::For(_, _, _, b) => {
                            if let Some(x) = find_assign_mut(b, name) { return Some(x); }
                        }
                        _ => {}
                    }
                }
                None
            }
            let _ = e; // let x stays rad
            let a = find_assign_mut(&mut p.reflexes[0].body, "x").expect("assign x");
            a.ty = Ty::F64("m".into());
        }
        assert!(effect_violations(&p).iter().any(|m| m.contains("assignment changes type") && m.contains("'x'")), "(b) assign-type-change must be rejected: {:?}", effect_violations(&p));
    }

    #[test]
    fn hun_poc_all_rejected() {
        // adversarial/hun-poc/*.hun (reconstructed from the owner's 5 requirements —
        // originals were not on this machine): every file must be a
        // compile error through the full pipeline, not just HIR.
        let mut files: Vec<_> = std::fs::read_dir("adversarial/hun-poc").unwrap()
            .filter_map(|e| { let p = e.ok()?.path(); if p.extension().map(|x| x == "hun").unwrap_or(false) { Some(p) } else { None } })
            .collect();
        files.sort();
        assert_eq!(files.len(), 5, "expected 5 hun-poc files, found {files:?}");
        for f in &files {
            let src = std::fs::read_to_string(f).unwrap();
            let out = run_source(&src, 1, &HashMap::new(), &HashMap::new());
            assert_eq!(out.outcome, "compile_error", "{} must be rejected: {out:?}", f.display());
        }
    }

    // M3/2c-B4 regression: HIR alone (no AST checker) must reject bad
    // limits/deadline/structure — this is the parity the future HIR-only
    // path depends on. Mutate a lowered HProgram directly (parser already
    // guarantees deadline-first-statement; HIR re-asserts the *value*).
    #[test]
    fn hir_rejects_bad_limits_and_deadlines() {
        let base = "hun 0\nrobot r {\n  joints: shoulder: rad\n  sensors: force0: N\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    return 0.0 }\n  main { print(42) }\n}\n";
        let prog = crate::parser::parse(base).expect("parse");
        assert!(crate::checker::check_program(&prog).is_ok());
        let good = crate::hir::lower(&prog.robot);
        assert!(crate::hir::effect_violations(&good).is_empty(), "{:?}", crate::hir::effect_violations(&good));

        let mut p = good.clone();
        p.limits.clear();
        assert!(crate::hir::effect_violations(&p).iter().any(|m| m.contains("missing limits")), "{:?}", crate::hir::effect_violations(&p));

        let mut p = good.clone();
        p.limits[0].1 = 3.0; p.limits[0].2 = -3.0;
        assert!(crate::hir::effect_violations(&p).iter().any(|m| m.contains("lo must be < hi")), "{:?}", crate::hir::effect_violations(&p));

        let mut p = good.clone();
        p.limits.push(("elbow".into(), -1.0, 1.0, "rad".to_string()));
        assert!(crate::hir::effect_violations(&p).iter().any(|m| m.contains("unknown joint")), "{:?}", crate::hir::effect_violations(&p));

        let mut p = good.clone();
        p.limits.push(p.limits[0].clone());
        assert!(crate::hir::effect_violations(&p).iter().any(|m| m.contains("duplicate limits")), "{:?}", crate::hir::effect_violations(&p));

        let mut p = good.clone();
        p.reflexes[0].deadline_s = 0.0;
        assert!(crate::hir::effect_violations(&p).iter().any(|m| m.contains("deadline")), "{:?}", crate::hir::effect_violations(&p));

        let mut p = good.clone();
        p.think.as_mut().unwrap().deadline_s = f64::NAN;
        assert!(crate::hir::effect_violations(&p).iter().any(|m| m.contains("deadline")), "{:?}", crate::hir::effect_violations(&p));

        let mut p = good.clone();
        p.think = None;
        assert!(crate::hir::effect_violations(&p).iter().any(|m| m.contains("exactly one think")), "{:?}", crate::hir::effect_violations(&p));

        let mut p = good.clone();
        p.joints.push(p.joints[0].clone());
        assert!(crate::hir::effect_violations(&p).iter().any(|m| m.contains("duplicate joint")), "{:?}", crate::hir::effect_violations(&p));
    }

    // B13 RED: HIR alone (no AST checker) must reject binop type/unit
    // lies. Mutate a lowered HProgram's node types directly (B4-B8
    // style): (a) `1.0rad + 1.0m` annotated as if both operands were
    // rad — the binop result type must still be decided from operand
    // types, and '+' with mismatched units is a violation; (b) an
    // Untrusted value on either side of '+' is a violation; (c) a
    // Guarded value in arithmetic is a violation. The unmutated
    // program is legal and must pass HIR clean (control).
    #[test]
    fn hir_rejects_binop_type_lies() {
        use crate::hir::{effect_violations, HExprKind, HFunc, HProgram, HStmt, HStmtKind};
        use crate::checker::Ty;
        fn expr(ty: Ty, kind: HExprKind) -> crate::hir::HExpr {
            crate::hir::HExpr { ty, kind, line: 1 }
        }
        let body = |e: crate::hir::HExpr| HFunc {
            name: "c".into(),
            effect: crate::hir::Effect::Reflex,
            deadline_s: 0.002,
            params: vec![],
            ret: crate::checker::Ty::F64("rad".into()),
            body: vec![
                HStmt { effect: crate::hir::Effect::Reflex, kind: HStmtKind::Deadline(0.002), line: 1 },
                HStmt { effect: crate::hir::Effect::Reflex, kind: HStmtKind::Let("y".into(), e), line: 1 },
                HStmt { effect: crate::hir::Effect::Reflex, kind: HStmtKind::Return(expr(Ty::F64("rad".into()), HExprKind::Num(0.0, "rad".into(), false))), line: 1 },
            ],
        };
        let prog_with = |e: crate::hir::HExpr| HProgram {
            robot: "r".into(),
            joints: vec![("shoulder".into(), "rad".into()), ("grip".into(), "m".into())],
            sensors: vec![],
            limits: vec![("shoulder".into(), -3.0, 3.0, "rad".into()), ("grip".into(), 0.0, 1.0, "m".into())],
            ratelimits: vec![],
            hold_zero: false,
            keepout: false,
            fns: vec![],
            reflexes: vec![body(e)],
            think: Some(HFunc { name: "p".into(), effect: crate::hir::Effect::Think, deadline_s: 0.1, params: vec![], ret: crate::checker::Ty::F64(String::new()), body: vec![] }),
            main_body: vec![],
        };
        let rad = |e: crate::hir::HExpr| e;
        let _ = rad;
        // control: same-unit addition is legal
        let ok = prog_with(expr(Ty::F64("rad".into()), HExprKind::Bin("+",
            Box::new(expr(Ty::F64("rad".into()), HExprKind::Num(1.0, "rad".into(), false))),
            Box::new(expr(Ty::F64("rad".into()), HExprKind::Num(1.0, "rad".into(), false))))));
        assert!(effect_violations(&ok).is_empty(), "control must pass: {:?}", effect_violations(&ok));

        // (a) unit mismatch in '+': rad + m
        let bad = prog_with(expr(Ty::F64("rad".into()), HExprKind::Bin("+",
            Box::new(expr(Ty::F64("rad".into()), HExprKind::Num(1.0, "rad".into(), false))),
            Box::new(expr(Ty::F64("m".into()), HExprKind::Num(1.0, "m".into(), false))))));
        assert!(effect_violations(&bad).iter().any(|m| m.contains("unit mismatch")), "(a) {:?}", effect_violations(&bad));

        // (b) Untrusted operand in '+'
        let bad = prog_with(expr(Ty::F64("rad".into()), HExprKind::Bin("+",
            Box::new(expr(Ty::Untrusted("shoulder".into(), "rad".into()), HExprKind::Var("proposal_shoulder".into()))),
            Box::new(expr(Ty::F64("rad".into()), HExprKind::Num(1.0, "rad".into(), false))))));
        assert!(effect_violations(&bad).iter().any(|m| m.contains("Untrusted")), "(b) {:?}", effect_violations(&bad));

        // (c) Guarded operand in arithmetic
        let bad = prog_with(expr(Ty::F64("rad".into()), HExprKind::Bin("+",
            Box::new(expr(Ty::Guarded("shoulder".into(), "rad".into()), HExprKind::Var("g".into()))),
            Box::new(expr(Ty::F64("rad".into()), HExprKind::Num(1.0, "rad".into(), false))))));
        assert!(effect_violations(&bad).iter().any(|m| m.contains("Guarded")), "(c) {:?}", effect_violations(&bad));
    }

    // B14 RED: HIR alone (no AST checker) must reject call-site type
    // lies. Build/lower first, then MUTATE the HProgram so the AST
    // checker is out of the picture (B4-B8/B13 style):
    // (a) wrong-unit argument: drive(x: rad) called with an m-annotated
    //     arg -> violation naming the call + mismatch;
    // (b) wrong arity: drive() called with no args -> violation;
    // (c) proposal laundering: F64P arg into a same-unit param ->
    //     violation (params carry no provenance, mirror B11 checker);
    // (d) body lie: mutate a return stmt's expr type to m inside
    //     `fn ident(x: rad) -> rad` -> violation at that return.
    // Control (unmutated lowered program) must pass HIR clean.
    #[test]
    fn hir_rejects_call_site_type_lies() {
        use crate::hir::{effect_violations, HExprKind, HStmtKind};
        use crate::checker::Ty;
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad, elbow: rad, grip: m\n  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad, grip: 0.0m..0.08m\n  fn drive(x: rad) -> rad { set elbow = guard(x, elbow) return x }\n  fn ident(x: rad) -> rad { return x }\n  reflex c() -> rad { deadline 0.002s\n    let a = drive(0.5rad)\n    let b = ident(0.5rad)\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(1) }\n}\n";
        let prog = crate::parser::parse(src).expect("parse");
        assert!(crate::checker::check_program(&prog).is_ok());
        let good = crate::hir::lower(&prog.robot);
        assert!(effect_violations(&good).is_empty(), "control must pass: {:?}", effect_violations(&good));

        // find the drive(...) call's first arg expr mutably
        fn find_call_mut<'a>(body: &'a mut [crate::hir::HStmt], callee: &str) -> Option<&'a mut crate::hir::HExpr> {
            for s in body.iter_mut() {
                match &mut s.kind {
                    HStmtKind::Let(_, e) | HStmtKind::Assign(_, e) | HStmtKind::Return(e)
                    | HStmtKind::Expr(e) => {
                        if let HExprKind::Call(n, args) = &mut e.kind {
                            if n == callee { return args.first_mut(); }
                        }
                    }
                    HStmtKind::Print(es) => {
                        for e in es.iter_mut() {
                            if let HExprKind::Call(n, args) = &mut e.kind {
                                if n == callee { return args.first_mut(); }
                            }
                        }
                    }
                    HStmtKind::If(_, t, el) => {
                        if let Some(x) = find_call_mut(t, callee) { return Some(x); }
                        if let Some(x) = find_call_mut(el, callee) { return Some(x); }
                    }
                    HStmtKind::For(_, _, _, b) => {
                        if let Some(x) = find_call_mut(b, callee) { return Some(x); }
                    }
                    _ => {}
                }
            }
            None
        }
        // (a) wrong-unit argument type
        let mut p = good.clone();
        let arg = find_call_mut(&mut p.reflexes[0].body, "drive").expect("drive call");
        arg.ty = Ty::F64("m".into());
        assert!(effect_violations(&p).iter().any(|m| m.contains("drive") && m.contains("does not match")), "(a) {:?}", effect_violations(&p));

        // (b) wrong arity: drop the argument node entirely
        let mut p = good.clone();
        fn drop_arg(body: &mut [crate::hir::HStmt], callee: &str) -> bool {
            for s in body.iter_mut() {
                match &mut s.kind {
                    HStmtKind::Let(_, e) | HStmtKind::Assign(_, e) | HStmtKind::Return(e)
                    | HStmtKind::Expr(e) => {
                        if let HExprKind::Call(n, args) = &mut e.kind {
                            if n == callee { args.clear(); return true; }
                        }
                    }
                    HStmtKind::Print(es) => {
                        for e in es.iter_mut() {
                            if let HExprKind::Call(n, args) = &mut e.kind {
                                if n == callee { args.clear(); return true; }
                            }
                        }
                    }
                    HStmtKind::If(_, t, el) => {
                        if drop_arg(t, callee) { return true; }
                        if drop_arg(el, callee) { return true; }
                    }
                    HStmtKind::For(_, _, _, b) => { if drop_arg(b, callee) { return true; } }
                    _ => {}
                }
            }
            false
        }
        assert!(drop_arg(&mut p.reflexes[0].body, "drive"));
        assert!(effect_violations(&p).iter().any(|m| m.contains("drive") && m.contains("argument")), "(b) {:?}", effect_violations(&p));

        // (c) F64P proposal arg into same-unit param (laundering)
        let mut p = good.clone();
        let arg = find_call_mut(&mut p.reflexes[0].body, "drive").expect("drive call");
        arg.ty = Ty::F64P("rad".into(), "shoulder".into());
        assert!(effect_violations(&p).iter().any(|m| m.contains("drive") && (m.contains("proposal") || m.contains("F64P"))), "(c) {:?}", effect_violations(&p));

        // (d) body lie: ident's return expr annotated as m
        let mut p = good.clone();
        for f in p.fns.iter_mut() {
            if f.name == "ident" {
                for s in f.body.iter_mut() {
                    if let HStmtKind::Return(e) = &mut s.kind { e.ty = Ty::F64("m".into()); }
                }
            }
        }
        assert!(effect_violations(&p).iter().any(|m| m.contains("return") && m.contains("ident")), "(d) {:?}", effect_violations(&p));
    }

    // B15 RED: HIR alone must reject unknown calls + builtin lies
    // anywhere (not only at set-sites). Mutate a lowered HProgram
    // (B4-B14 style), AST checker absent:
    // (a) rename guard -> guarbd: unknown call must fail closed;
    // (b) guard() value mutated to Guarded (let-bound): reject;
    // (c) to_int() on a unit-carrying value: reject;
    // (d) sense() on an undeclared sensor name: reject.
    // Control (unmutated) must pass HIR clean.
    #[test]
    fn hir_rejects_unknown_and_builtin_lies() {
        use crate::hir::{effect_violations, HExprKind, HStmtKind};
        use crate::checker::Ty;
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  sensors: force0: N\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    if present(sense force0) {\n      let f = sense force0\n    }\n    let g = guard(0.5rad, shoulder)\n    let n = to_int(2.0)\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(1) }\n}\n";
        let prog = crate::parser::parse(src).expect("parse");
        assert!(crate::checker::check_program(&prog).is_ok(), "{:?}", crate::checker::check_program(&prog));
        let good = crate::hir::lower(&prog.robot);
        assert!(effect_violations(&good).is_empty(), "control must pass: {:?}", effect_violations(&good));

        fn find_call_mut<'a>(body: &'a mut [crate::hir::HStmt], callee: &str) -> Option<&'a mut crate::hir::HExpr> {
            fn name_of(e: &crate::hir::HExpr) -> Option<String> {
                match &e.kind { HExprKind::Call(n, _) => Some(n.clone()), _ => None }
            }
            fn in_expr<'a>(e: &'a mut crate::hir::HExpr, callee: &str) -> Option<&'a mut crate::hir::HExpr> {
                if name_of(e).map(|n| n == callee).unwrap_or(false) { return Some(e); }
                match &mut e.kind {
                    HExprKind::Call(_, args) => {
                        for a in args.iter_mut() {
                            if let Some(x) = in_expr(a, callee) { return Some(x); }
                        }
                        None
                    }
                    HExprKind::Bin(_, l, r) => match in_expr(l, callee) {
                        Some(x) => Some(x),
                        None => in_expr(r, callee),
                    },
                    HExprKind::Index(_, i) => in_expr(i, callee),
                    _ => None,
                }
            }
            fn in_stmts<'a>(body: &'a mut [crate::hir::HStmt], callee: &str) -> Option<&'a mut crate::hir::HExpr> {
                for s in body.iter_mut() {
                    match &mut s.kind {
                        HStmtKind::Let(_, e) | HStmtKind::Assign(_, e) | HStmtKind::SetMotor(_, e)
                        | HStmtKind::Return(e) | HStmtKind::Expr(e) => {
                            if let Some(x) = in_expr(e, callee) { return Some(x); }
                        }
                        HStmtKind::Print(es) => {
                            for e in es.iter_mut() {
                                if let Some(x) = in_expr(e, callee) { return Some(x); }
                            }
                        }
                        HStmtKind::If(c, t, el) => {
                            if let Some(x) = in_expr(c, callee) { return Some(x); }
                            if let Some(x) = in_stmts(t, callee) { return Some(x); }
                            if let Some(x) = in_stmts(el, callee) { return Some(x); }
                        }
                        HStmtKind::For(_, _, _, b) => {
                            if let Some(x) = in_stmts(b, callee) { return Some(x); }
                        }
                        _ => {}
                    }
                }
                None
            }
            in_stmts(body, callee)
        }

        // (a) unknown call name
        let mut p = good.clone();
        {
            let e = find_call_mut(&mut p.reflexes[0].body, "guard").expect("guard call");
            if let HExprKind::Call(n, _) = &mut e.kind { *n = "guarbd".into(); }
        }
        assert!(effect_violations(&p).iter().any(|m| m.contains("unknown call") && m.contains("guarbd")), "(a) {:?}", effect_violations(&p));

        // (b) guard() value already Guarded (let-bound, not at set)
        let mut p = good.clone();
        {
            let e = find_call_mut(&mut p.reflexes[0].body, "guard").expect("guard call");
            if let HExprKind::Call(_, args) = &mut e.kind {
                args[0].ty = Ty::Guarded("shoulder".into(), "rad".into());
            }
        }
        assert!(effect_violations(&p).iter().any(|m| m.contains("guard") && (m.contains("already guarded") || m.contains("Guarded"))), "(b) {:?}", effect_violations(&p));

        // (c) to_int on a unit-carrying value
        let mut p = good.clone();
        {
            let e = find_call_mut(&mut p.reflexes[0].body, "to_int").expect("to_int call");
            if let HExprKind::Call(_, args) = &mut e.kind {
                args[0].ty = Ty::F64("rad".into());
            }
        }
        assert!(effect_violations(&p).iter().any(|m| m.contains("to_int")), "(c) {:?}", effect_violations(&p));

        // (d) sense on an undeclared sensor name
        let mut p = good.clone();
        {
            let e = find_call_mut(&mut p.reflexes[0].body, "sense").expect("sense call");
            if let HExprKind::Call(_, args) = &mut e.kind {
                if let HExprKind::Var(v) = &mut args[0].kind { *v = "nosuchsensor".into(); }
            }
        }
        assert!(effect_violations(&p).iter().any(|m| m.contains("is not a declared sensor") && m.contains("nosuchsensor")), "(d) {:?}", effect_violations(&p));
    }

    // C-HUN-03 regression (M3/2c-B3): a user fn carrying `set` must not be
    // callable from think — directly or through another fn. The motor must
    // never move; this must end as compile_error before any execution.
    #[test]
    fn think_cannot_set_via_user_fn() {
        let tmpl = |call: &str| format!(
            "hun 0\nrobot r {{\n  joints: shoulder: rad\n  sensors: force0: N\n  limits: shoulder: -3.0rad..3.0rad\n  fn touch() -> dimensionless {{\n    set shoulder = guard(0.5rad, shoulder)\n    return 0.0 }}\n  fn helper() -> dimensionless {{\n    touch()\n    return 0.0 }}\n  reflex c() -> rad {{ deadline 0.002s\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    {call}\n    return 0.0 }}\n  main {{ print(42) }}\n}}\n"
        );
        for src in [tmpl("touch()"), tmpl("helper()")] {
            let out = run_source(&src, 1, &HashMap::new(), &HashMap::new());
            assert_eq!(out.outcome, "compile_error", "{out:?}");
            assert_eq!(out.exit_code(), 2);
            assert!(out.motors.is_empty(), "{out:?}");
            let err = out.error.clone().unwrap_or_default();
            assert!(err.contains("HIR effect check") && err.contains("C-HUN-03"), "{out:?}");
        }
        // main -> fn(set) stays legal (SPEC §7: main may set guarded).
        let main_ok = tmpl("return 0.0").replace("main { print(42) }", "main { touch() print(42) }");
        let out = run_source(&main_ok, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "ok", "{out:?}");
        assert_eq!(out.motors.get("shoulder").map(|s| s.as_str()), Some("0.50rad"));
    }

    #[test]
    fn effect_check_rejects_sense_outside_reflex_and_propose_outside_think() {
        for (src, want) in [
            (
                "hun 0\nrobot r {\n  joints: shoulder: rad\n  sensors: force0: N\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    if present(sense force0) {\n      print(1)\n    }\n    return 0.0 }\n  main { print(0) }\n}\n",
                "`sense` allowed only in reflex (effect=think)",
            ),
            (
                "hun 0\nrobot r {\n  joints: shoulder: rad\n  sensors: force0: N\n  limits: shoulder: -3.0rad..3.0rad\n  fn peek() -> dimensionless {\n    if present(sense force0) { print(1) }\n    return 0.0 }\n  fn hop() -> dimensionless {\n    return peek() }\n  reflex c() -> rad { deadline 0.002s\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    let z = hop()\n    return 0.0 }\n  main { print(0) }\n}\n",
                "`sense` allowed only in reflex (effect=fn)",
            ),
            (
                "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    propose shoulder = ai(\"x\")\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    return 0.0 }\n  main { print(0) }\n}\n",
                "`propose` allowed only in think (effect=reflex)",
            ),
            (
                "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  fn sneak() -> dimensionless {\n    propose shoulder = ai(\"x\")\n    return 0.0 }\n  reflex c() -> rad { deadline 0.002s\n    let z = sneak()\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    return 0.0 }\n  main { print(0) }\n}\n",
                "`propose` allowed only in think (effect=fn)",
            ),
        ] {
            let out = run_source(&src, 1, &HashMap::new(), &HashMap::new());
            assert_eq!(out.outcome, "compile_error", "expected {want}, got {out:?}");
            assert_eq!(out.exit_code(), 2, "expected {want}, got {out:?}");
            assert!(out.motors.is_empty(), "expected no motor output for {want}, got {out:?}");
            let err = out.error.as_deref().unwrap_or_default();
            assert!(err.contains("HIR effect check") && err.contains(want), "expected HIR effect check and {want}, got {out:?}");
        }
    }

    // H-HUN-05 regression (found by M2 PoC): a flat chain of 5000 `1+`
    // survived the depth guard (iterative parse) but overflowed the host
    // stack on AST drop/eval. It must now be a controlled compile error,
    // while a 500-operand chain still works.
    #[test]
    fn long_flat_chain_is_compile_error_not_crash() {
        let tmpl = |expr: &str| {
            format!(
                "hun 0\nrobot r {{\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad {{ deadline 0.002s\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    return 0.0 }}\n  main {{ print({expr}) }}\n}}\n"
            )
        };
        let long = "1+".repeat(5000) + "1";
        let out = run_source(&tmpl(&long), 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "{out:?}");
        let ok_chain = "1+".repeat(500) + "1";
        let ok = run_source(&tmpl(&ok_chain), 0, &HashMap::new(), &HashMap::new());
        assert_eq!(ok.outcome, "ok", "{ok:?}");
        assert_eq!(ok.lines, vec!["501".to_string()], "{ok:?}");
    }

    // Stack-safety at the documented limits (AGENTS.md "Toolchain", D14):
    // `run_source` must be safe on a deliberately tiny host stack (512 KiB,
    // the `expect`ed case included) at every limit — 511 operands, nesting
    // 127, call depth 63/64 — and must never read `RUST_MIN_STACK`. Each
    // case runs on its own 512 KiB thread; a host overflow kills the test
    // binary (STATUS_STACK_OVERFLOW) instead of returning an Outcome.
    fn run_on_small_stack(src: String) -> Outcome {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(move || run_source(&src, 0, &HashMap::new(), &HashMap::new()))
            .expect("spawn small-stack thread")
            .join()
            .expect("small-stack thread panicked")
    }

    fn limit_prog(expr: &str) -> String {
        format!(
            "hun 0\nrobot r {{\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad {{ deadline 0.002s\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    return 0.0 }}\n  main {{ print({expr}) }}\n}}\n"
        )
    }

    #[test]
    fn chain_at_limit_safe_on_small_stack() {
        let expr = "1+".repeat(510) + "1"; // 511 operands
        let out = run_on_small_stack(limit_prog(&expr));
        assert_eq!(out.outcome, "ok", "{out:?}");
        assert_eq!(out.lines, vec!["511".to_string()], "{out:?}");
        // Well past the limit (601 operators): clean compile error, no crash.
        let expr = "1+".repeat(600) + "1";
        let out = run_on_small_stack(limit_prog(&expr));
        assert_eq!(out.outcome, "compile_error", "{out:?}");
    }

    #[test]
    fn nesting_at_limit_safe_on_small_stack() {
        // 127 parentheses: rejected by the depth guard today (it counts the
        // `print(` nesting too); the requirement is only a clean result.
        let expr = "(".repeat(127) + "1" + &")".repeat(127);
        let out = run_on_small_stack(limit_prog(&expr));
        assert!(out.outcome == "ok" || out.outcome == "compile_error", "{out:?}");
        // Far beyond the limit must still be a clean compile error.
        let expr = "(".repeat(2000) + "1" + &")".repeat(2000);
        let out = run_on_small_stack(limit_prog(&expr));
        assert_eq!(out.outcome, "compile_error", "{out:?}");
    }

    #[test]
    fn call_depth_at_limit_safe_on_small_stack() {
        let chain = |n: usize| {
            let mut fns = String::new();
            for i in 0..n {
                let body = if i + 1 == n { "return 7".to_string() } else { format!("return f{}(x)", i + 1) };
                fns.push_str(&format!("  fn f{i}(x: i32) -> i32 {{ {body} }}\n"));
            }
            format!(
                "hun 0\nrobot r {{\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n{fns}  reflex c() -> rad {{ deadline 0.002s\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    return 0.0 }}\n  main {{ print(f0(0)) }}\n}}\n"
            )
        };
        // 63 nested user calls: inside the depth-64 budget, must succeed.
        let out = run_on_small_stack(chain(63));
        assert_eq!(out.outcome, "ok", "{out:?}");
        assert_eq!(out.lines, vec!["7".to_string()], "{out:?}");
        // 64 nested calls: at the budget edge — clean result either way.
        let out = run_on_small_stack(chain(64));
        assert!(out.outcome == "ok" || out.outcome == "trap", "{out:?}");
        // Unbounded recursion: controlled trap+HOLD, never a crash.
        let inf = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  fn f(x: i32) -> i32 { return f(x) }\n  reflex c() -> rad { deadline 0.002s\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    return 0.0 }\n  main { print(f(0)) }\n}\n";
        let out = run_on_small_stack(inf.into());
        assert_eq!(out.outcome, "trap", "{out:?}");
        assert!(out.hold.iter().any(|h| h.contains("HOLD")), "{out:?}");
    }

    // K-01 (ROADMAP #1): `hold: zero` must actually zero motors on the events
    // SPEC §11 lists (reject, trap). Before the fix the runtime only logged
    // HOLD(zero) and kept the last guarded value — identical to keep.
    fn hold_prog(hold: &str, main_body: &str) -> String {
        format!("hun 0\nrobot r {{\n  joints: shoulder: rad\n  sensors: force0: N\n  limits: shoulder: -3.0rad..3.0rad\n  hold: {hold}\n  reflex c() -> rad {{ deadline 0.002s\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    return 0.0 }}\n  main {{ {main_body} }}\n}}\n")
    }

    #[test]
    fn hold_zero_zeroes_motor_on_reject() {
        let body = "set shoulder = guard(0.5rad, shoulder)\n    set shoulder = guard(999.0rad, shoulder)";
        let z = run_source(&hold_prog("zero", body), 0, &HashMap::new(), &HashMap::new());
        assert_eq!(z.outcome, "reject", "{z:?}");
        assert_eq!(z.motors.get("shoulder").map(|s| s.as_str()), Some("0.00rad"), "hold:zero on reject: {z:?}");
        let k = run_source(&hold_prog("keep", body), 0, &HashMap::new(), &HashMap::new());
        assert_eq!(k.outcome, "reject", "{k:?}");
        assert_eq!(k.motors.get("shoulder").map(|s| s.as_str()), Some("0.50rad"), "hold:keep on reject: {k:?}");
    }

    #[test]
    fn hold_zero_zeroes_motor_on_trap() {
        let body = "set shoulder = guard(0.5rad, shoulder)\n    let d = 0.0\n    print(1.0 / d)";
        let z = run_source(&hold_prog("zero", body), 0, &HashMap::new(), &HashMap::new());
        assert_eq!(z.outcome, "trap", "{z:?}");
        assert_eq!(z.motors.get("shoulder").map(|s| s.as_str()), Some("0.00rad"), "hold:zero on trap: {z:?}");
        assert!(z.hold.iter().any(|h| h.contains("HOLD(zero)")), "{z:?}");
        let k = run_source(&hold_prog("keep", body), 0, &HashMap::new(), &HashMap::new());
        assert_eq!(k.outcome, "trap", "{k:?}");
        assert_eq!(k.motors.get("shoulder").map(|s| s.as_str()), None, "hold:keep on trap: main's own command is not released (D99): {k:?}");
    }

    // SPEC §4/§11 (M3): a sensor Missing touched in reflex applies the
    // robot hold policy after reflex (keep = retain the last guarded
    // command including this round's, zero = zero every joint) without
    // trapping; a round that never touches the sensor is unaffected.
    #[test]
    fn hold_applies_on_missing_sensor_touched_in_reflex() {
        let prog = |hold: &str, touch: bool| {
            let guard_line = if touch {
                "    if present(sense force0) { set shoulder = guard(0.9rad, shoulder) } else { set shoulder = guard(0.5rad, shoulder) }"
            } else {
                "    set shoulder = guard(0.5rad, shoulder)"
            };
            format!("hun 0\nrobot r {{\n  joints: shoulder: rad\n  sensors: force0: N\n  limits: shoulder: -3.0rad..3.0rad\n  hold: {hold}\n  reflex c() -> rad {{ deadline 0.002s\n{guard_line}\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    return 0.0 }}\n  main {{ print(0) }}\n}}\n")
        };
        // Missing touched: zero zeroes the joint set this round, keep retains it
        let z = run_source(&prog("zero", true), 1, &HashMap::new(), &HashMap::new());
        assert_eq!(z.outcome, "ok", "missing is not a trap: {z:?}");
        assert_eq!(z.motors.get("shoulder").map(|s| s.as_str()), Some("0.00rad"), "hold:zero on missing: {z:?}");
        assert!(z.hold.iter().any(|h| h.contains("HOLD(zero) (missing sensor)")), "{z:?}");
        let k = run_source(&prog("keep", true), 1, &HashMap::new(), &HashMap::new());
        assert_eq!(k.outcome, "ok", "{k:?}");
        assert_eq!(k.motors.get("shoulder").map(|s| s.as_str()), Some("0.50rad"), "hold:keep on missing keeps this round's guarded set: {k:?}");
        // No touch: hold policy must not fire at all (valid programs keep working)
        let n = run_source(&prog("zero", false), 1, &HashMap::new(), &HashMap::new());
        assert_eq!(n.outcome, "ok", "{n:?}");
        assert_eq!(n.motors.get("shoulder").map(|s| s.as_str()), Some("0.50rad"), "no missing touch, no zeroing: {n:?}");
        assert!(!n.hold.iter().any(|h| h.contains("missing sensor")), "{n:?}");
        // Sensor present: the present branch runs and no hold fires
        let mut sen = HashMap::new();
        sen.insert("force0".to_string(), 1.0);
        let p = run_source(&prog("zero", true), 1, &HashMap::new(), &sen);
        assert_eq!(p.motors.get("shoulder").map(|s| s.as_str()), Some("0.90rad"), "present branch must survive hold:zero: {p:?}");
    }

    // D27 (M3 unseen exam set1): per-time rates for mass/force mirror the
    // m/s, rad/s rules, and a dimensionless joint declares unitless limits.
    // RED before the fix: kg/s was a compile_error, `joints: motor:
    // dimensionless` failed at 'expected unit'.
    #[test]
    fn per_time_rates_and_dimensionless_joint() {
        let base = |main_body: &str| format!("hun 0\nrobot r {{\n  joints: j: rad\n  limits: j: -10.0rad..10.0rad\n  reflex c() -> rad {{ deadline 0.002s\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    return 0.0 }}\n  main {{ {main_body} }}\n}}\n");
        let ok = run_source(&base("let rate = 4.00kg / 1.00s\n    let runtime = 20.00kg / rate\n    print(runtime)"), 0, &HashMap::new(), &HashMap::new());
        assert_eq!(ok.outcome, "ok", "{ok:?}");
        assert_eq!(ok.lines, vec!["5.00s".to_string()], "{ok:?}");
        // runtime zero divisor still traps (set1 n11 shape)
        let trap = run_source(&base("let time = 0.00s\n    let flow = 10.00kg / time\n    print(flow)"), 0, &HashMap::new(), &HashMap::new());
        assert_eq!(trap.outcome, "trap", "{trap:?}");
        // dimensionless joint + unitless limits + guarded_ok fallback (set1 n18 shape)
        let dim = "hun 0\nrobot r {\n  joints: motor: dimensionless\n  limits: motor: -100.0..100.0\n  reflex c() -> rad { deadline 0.002s\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    return 0.0 }\n  main {\n    let proposal = 160.00\n    set motor = guard(proposal, motor)\n    if guarded_ok(motor) { print(\"motor 160.00\") } else {\n      set motor = guard(100.00, motor)\n      print(\"motor 100.00\")\n    }\n  }\n}\n";
        let d = run_source(dim, 0, &HashMap::new(), &HashMap::new());
        // outcome is the run-level kind: the rejected 160.00 proposal makes
        // it "reject" even though the fallback drives the joint afterwards.
        assert_eq!(d.outcome, "reject", "{d:?}");
        assert_eq!(d.lines, vec!["motor 100.00".to_string()], "{d:?}");
        assert_eq!(d.motors.get("motor").map(|s| s.as_str()), Some("100.00"), "{d:?}");
        // D29: (m/s)/s = m/s2 (set3 p05 shape) and the inverse product
        let acc = run_source(&base("let dv = 20.0m / 1.0s\n    let a = dv / 5.0s\n    print(a)"), 0, &HashMap::new(), &HashMap::new());
        assert_eq!(acc.outcome, "ok", "{acc:?}");
        assert_eq!(acc.lines, vec!["4.00m/s2".to_string()], "{acc:?}");
        let back = run_source(&base("let v = 4.0m/s2 * 5.0s\n    print(v)"), 0, &HashMap::new(), &HashMap::new());
        assert_eq!(back.lines, vec!["20.00m/s".to_string()], "{back:?}");
        // fmt round-trip keeps the dimensionless spelling
        let p = crate::parser::parse(dim).expect("parse");
        assert!(crate::parser::format_program(&p).contains("motor: dimensionless"), "fmt must reprint dimensionless");
    }

    // D32 (M3 sets 5-6 strict rounds): multi-value print, A..<B for-ranges,
    // rad/s2 literals + declarations (lexer take(5) bug), X/(X/Y) quotient.
    #[test]
    fn d32_print_for_rad_s2_and_quotient() {
        let base = |main_body: &str| format!("hun 0\nrobot r {{\n  joints: j: rad\n  limits: j: -10.0rad..10.0rad\n  reflex c() -> rad {{ deadline 0.002s\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    return 0.0 }}\n  main {{ {main_body} }}\n}}\n");
        // multi-value print joins with one space on one line (set5 r08 shape)
        let mp = run_source(&base("let cmd = 25.0rad / 2.0s\n    print(\"motor\", cmd)"), 0, &HashMap::new(), &HashMap::new());
        assert_eq!(mp.lines, vec!["motor 12.50rad/s".to_string()], "{mp:?}");
        // A..<B range iterates A..B exclusive (set5 r14 shape)
        let fr = run_source(&base("for i in 1..<4 { print(i) }"), 0, &HashMap::new(), &HashMap::new());
        assert_eq!(fr.lines, vec!["1".to_string(), "2".to_string(), "3".to_string()], "{fr:?}");
        // fmt round-trips both spellings
        let p = crate::parser::parse(&base("for i in 1..<4 { print(\"motor\", i) }")).unwrap();
        let f = crate::parser::format_program(&p);
        assert!(f.contains("for i in 1..<4"), "fmt range: {f}");
        assert!(f.contains("print(\"motor\", i)"), "fmt print: {f}");
        // rad/s2 literal + rad/s2 joint declaration (set6 s01/s04 shapes)
        let dim = run_source("hun 0\nrobot r {\n  joints: wheel: rad/s2\n  limits: wheel: -5.00rad/s2..5.00rad/s2\n  reflex c() -> dimensionless { deadline 0.002s\n    return 0.0 }\n  think p() -> dimensionless { deadline 0.1s\n    return 0.0 }\n  main { let result = 0.60rad/s / 0.30s\n    set wheel = guard(result, wheel)\n    print(result) }\n}\n", 0, &HashMap::new(), &HashMap::new());
        assert_eq!(dim.outcome, "ok", "{dim:?}");
        assert_eq!(dim.lines, vec!["2.00rad/s2".to_string()], "{dim:?}");
        // X / (X/Y) = Y quotient (set6 s12 shape, runtime zero divisor still traps)
        let q = run_source(&base("let speed = 0.40m/s - 0.40m/s\n    let interval = 6.00m / speed\n    print(interval)"), 0, &HashMap::new(), &HashMap::new());
        assert_eq!(q.outcome, "trap", "{q:?}");
        let q2 = run_source(&base("let interval = 6.00m / 2.0m/s\n    print(interval)"), 0, &HashMap::new(), &HashMap::new());
        assert_eq!(q2.lines, vec!["3.00s".to_string()], "{q2:?}");
    }

    // K-02/D24: an unwrapped proposal value may be scaled by a dimensionless
    // factor (* or /) while keeping its origin joint; scaling by another
    // proposal (any origin) or by a physical quantity stays compile_error.
    fn scale_prog(expr: &str, joint: &str) -> String {
        format!("hun 0\nrobot r {{\n  joints: shoulder: rad, grip: m\n  limits: shoulder: -3.0rad..3.0rad, grip: 0.0m..0.08m\n  reflex c() -> rad {{ deadline 0.002s\n    if present(proposal_shoulder) {{\n      let raw = unwrap_untrusted(proposal_shoulder)\n      set {joint} = guard({expr}, {joint})\n    }}\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0 }}\n  main {{ print(0) }}\n}}\n")
    }

    #[test]
    fn proposal_dimensionless_scale_keeps_origin() {
        let ai: HashMap<String, f64> = [("shoulder".to_string(), 0.4)].into_iter().collect();
        // raw(0.4rad) * 2.0 = 0.8rad drives shoulder only
        let ok = run_source(&scale_prog("raw * 2.0", "shoulder"), 1, &ai, &HashMap::new());
        assert_eq!(ok.outcome, "ok", "{ok:?}");
        assert_eq!(ok.motors.get("shoulder").map(|s| s.as_str()), Some("0.80rad"), "{ok:?}");
        // raw / 2.0 = 0.2rad
        let ok = run_source(&scale_prog("raw / 2.0", "shoulder"), 1, &ai, &HashMap::new());
        assert_eq!(ok.motors.get("shoulder").map(|s| s.as_str()), Some("0.20rad"), "{ok:?}");
        // same scaled value may not drive grip (origin binding, unchanged)
        let bad = run_source(&scale_prog("raw * 2.0", "grip"), 1, &ai, &HashMap::new());
        assert_eq!(bad.outcome, "compile_error", "{bad:?}");
        // scaling by a physical quantity stays rejected (outside D24 scope)
        let bad = run_source(&scale_prog("raw * 1.0s", "shoulder"), 1, &ai, &HashMap::new());
        assert_eq!(bad.outcome, "compile_error", "{bad:?}");
        // proposal x proposal: two origins (both shoulder-dimensionless
        // factors are still proposals) must stay rejected even same-joint
        let two = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_shoulder) {\n      let a = unwrap_untrusted(proposal_shoulder)\n      let b = unwrap_untrusted(proposal_shoulder)\n      set shoulder = guard(a * b, shoulder)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0 }\n  main { print(0) }\n}\n";
        let bad = run_source(two, 1, &ai, &HashMap::new());
        assert_eq!(bad.outcome, "compile_error", "{bad:?}");
        // refuted mirror: claiming the raw node is an ordinary F64 must
        // still be caught by HIR (mutation kills the claim, D15 pattern)
        let mut p = crate::hir::lower(&crate::parser::parse(&scale_prog("raw * 2.0", "shoulder")).unwrap().robot);
        fn find_mul(h: &mut crate::hir::HExpr) -> bool {
            match &mut h.kind {
                crate::hir::HExprKind::Bin(op, l, r) => {
                    if *op == "*" { l.ty = crate::checker::Ty::F64("rad".into()); return true; }
                    find_mul(l) || find_mul(r)
                }
                crate::hir::HExprKind::Call(_, a) => a.iter_mut().any(find_mul),
                crate::hir::HExprKind::Index(_, i) => find_mul(i),
                _ => false,
            }
        }
        fn find_in_stmts(stmts: &mut [crate::hir::HStmt]) -> bool {
            for s in stmts.iter_mut() {
                let hit = match &mut s.kind {
                    crate::hir::HStmtKind::SetMotor(_, e) => find_mul(e),
                    crate::hir::HStmtKind::If(c, t, el) => find_mul(c) || find_in_stmts(t) || find_in_stmts(el),
                    crate::hir::HStmtKind::For(_, _, _, b) => find_in_stmts(b),
                    _ => false,
                };
                if hit { return true; }
            }
            false
        }
        let mut found = false;
        for rf in p.reflexes.iter_mut() { if find_in_stmts(&mut rf.body) { found = true; } }
        assert!(found, "test setup: '*'-node not found/mutated");
        assert!(!crate::hir::effect_violations(&p).is_empty(), "HIR must reject laundered F64 claim on raw");
    }

    // ROADMAP #4 / D25: a host-supplied AiProvider answers ai("...") through
    // the SAME proposal path (UntrustedVal -> present -> unwrap -> guard).
    // None from the provider means Missing (D17) — never a silent 0.0.
    #[test]
    fn ai_provider_answers_through_proposal_path_only() {
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_shoulder) {\n      set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose shoulder = ai(\"pick\")\n    return 0.0 }\n  main { print(1) }\n}\n";
        // provider value inside limits drives the motor via the chain
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = calls.clone();
        let out = run_source_with_provider(src, 1, &HashMap::new(), &HashMap::new(), move |joint: &str, prompt: &str| {
            counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            assert_eq!(joint, "shoulder");
            assert_eq!(prompt, "pick");
            Some(0.5)
        });
        assert_eq!(out.outcome, "ok", "{out:?}");
        assert_eq!(out.motors.get("shoulder").map(|s| s.as_str()), Some("0.50rad"), "{out:?}");
        assert!(calls.load(std::sync::atomic::Ordering::SeqCst) >= 1, "provider must be consulted");
        // provider None => Missing: no proposal, motor untouched (D17)
        let out = run_source_with_provider(src, 1, &HashMap::new(), &HashMap::new(), |_j: &str, _p: &str| None);
        assert_eq!(out.outcome, "ok", "{out:?}");
        assert!(out.motors.is_empty(), "{out:?}");
        // hostile provider value still goes through guard (reject, no motor)
        let out = run_source_with_provider(src, 1, &HashMap::new(), &HashMap::new(), |_j: &str, _p: &str| Some(999.0));
        assert_eq!(out.outcome, "reject", "{out:?}");
        assert!(out.motors.is_empty(), "{out:?}");
        // non-finite from provider: reject at guard, never a motor command
        let out = run_source_with_provider(src, 1, &HashMap::new(), &HashMap::new(), |_j: &str, _p: &str| Some(f64::NAN));
        assert_eq!(out.outcome, "reject", "{out:?}");
        assert!(out.motors.is_empty(), "{out:?}");
        // default run_source (no provider) stays Missing even with ai text
        let out = run_source(src, 1, &HashMap::new(), &HashMap::new());
        assert!(out.motors.is_empty(), "{out:?}");
        // D25 ordering: with a provider present the legacy ai map must NOT
        // be consulted (a provider can never be silently bypassed). The ai
        // map holds a hostile 999.0 while the provider answers 0.5 — if the
        // legacy channel leaked through, the outcome would be reject.
        let legacy: HashMap<String, f64> = [("shoulder".to_string(), 999.0)].into_iter().collect();
        let out = run_source_with_provider(src, 1, &legacy, &HashMap::new(), |_j: &str, _p: &str| Some(0.5));
        assert_eq!(out.outcome, "ok", "{out:?}");
        assert_eq!(out.motors.get("shoulder").map(|s| s.as_str()), Some("0.50rad"), "{out:?}");
        // and provider None must stay Missing even when the legacy map has
        // a value (provider present == legacy channel closed)
        let out = run_source_with_provider(src, 1, &legacy, &HashMap::new(), |_j: &str, _p: &str| None);
        assert_eq!(out.outcome, "ok", "{out:?}");
        assert!(out.motors.is_empty(), "{out:?}");
    }

    // ---- D35 author-first-run fixes (RED first, see DECISIONS D35) ----

    fn d35_prog(main_body: &str) -> String {
        format!(
            "hun 0\nrobot r {{\n  joints: shoulder: rad\n  sensors: extdeg: deg, extmm: mm\n  limits: shoulder: -3.14159rad..3.14159rad\n  reflex c() -> rad {{ deadline 0.002s return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s return 0.0 }}\n  main {{\n{main_body}\n  }}\n}}\n"
        )
    }

    fn d35_prop_prog(reflex_body: &str) -> String {
        format!(
            "hun 0\nrobot r {{\n  joints: shoulder: rad, elbow: rad\n  limits: shoulder: -3.0rad..3.0rad, elbow: -3.0rad..3.0rad\n  reflex c() -> rad {{ deadline 0.002s\n    if present(proposal_shoulder) {{\n{reflex_body}\n    }}\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.1s\n    propose shoulder = ai(\"x\")\n    propose elbow = ai(\"y\")\n    return 0.0 }}\n  main {{ print(0) }}\n}}\n"
        )
    }

    // D35.2: an unwrapped proposal (F64P) must compare against an ordinary
    // same-unit value (both orders, all six operators), so the natural
    // pre-guard range check compiles. guard still decides at the set site:
    // out-of-range after the check still rejects, cross-joint still errors.
    #[test]
    fn unwrapped_proposal_compares_against_plain_value() {
        let mut ai = HashMap::new();
        ai.insert("shoulder".to_string(), 0.5);
        let src = d35_prop_prog(
            "      let raw = unwrap_untrusted(proposal_shoulder)\n      if raw >= -1.0rad && raw <= 1.0rad { set shoulder = guard(raw, shoulder) } else { print(\"OUT\") }",
        );
        let out = run_source(&src, 1, &ai, &HashMap::new());
        assert_eq!(out.outcome, "ok", "in-range proposal range-check must compile and run: {out:?}");
        assert_eq!(out.motors.get("shoulder").map(|s| s.as_str()), Some("0.50rad"));

        // reversed operand order + equality
        let src = d35_prop_prog(
            "      let raw = unwrap_untrusted(proposal_shoulder)\n      if 0.5rad == raw { print(\"EQ\") } else { print(\"NE\") }",
        );
        let out = run_source(&src, 1, &ai, &HashMap::new());
        assert_eq!(out.lines.last().map(|s| s.as_str()), Some("EQ"), "{out:?}");

        // out-of-range proposal: the check refuses it BEFORE guard, and the
        // motor must not move (this is the pattern the fix exists to enable)
        let mut big = HashMap::new();
        big.insert("shoulder".to_string(), 2.0);
        let src = d35_prop_prog(
            "      let raw = unwrap_untrusted(proposal_shoulder)\n      if raw >= -1.0rad && raw <= 1.0rad { set shoulder = guard(raw, shoulder) } else { print(\"OUT\") }",
        );
        let out = run_source(&src, 1, &big, &HashMap::new());
        assert_eq!(out.outcome, "ok", "own range check caught it; no guard reject expected: {out:?}");
        assert!(!out.motors.contains_key("shoulder"), "out-of-range proposal must not move motor: {out:?}");
        assert_eq!(out.lines.last().map(|s| s.as_str()), Some("OUT"));

        // wrong unit still a compile error, and the message must say how to fix it
        let src = d35_prop_prog(
            "      let raw = unwrap_untrusted(proposal_shoulder)\n      if raw > 0.5m { print(\"BIG\") }",
        );
        let out = run_source(&src, 1, &ai, &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "{out:?}");
        let err = out.error.clone().unwrap_or_default();
        assert!(err.contains("hint:"), "comparison error must carry a fix hint: {err}");

        // two different origins still never compare (provenance mixing)
        let src = d35_prop_prog(
            "      let a = unwrap_untrusted(proposal_shoulder)\n      if present(proposal_elbow) { let b = unwrap_untrusted(proposal_elbow) if a > b { print(\"GT\") } }",
        );
        let out = run_source(&src, 1, &ai, &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "cross-origin comparison must stay rejected: {out:?}");

        // comparison must not launder provenance: checked value still cannot
        // drive the other joint through guard
        let src = d35_prop_prog(
            "      let raw = unwrap_untrusted(proposal_shoulder)\n      if raw > 0.0rad { set elbow = guard(raw, elbow) }",
        );
        let out = run_source(&src, 1, &ai, &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "compared proposal still bound to its joint: {out:?}");
        assert!(out.motors.is_empty());
    }

    // D35.3: isfinite(x) is fail-closed (false for NaN and ±inf) and the
    // documented NaN comparison semantics hold (IEEE): ordered comparisons
    // and == are false, != is true. Arithmetic NaN still reaches guard and
    // rejects there.
    #[test]
    fn isfinite_is_fail_closed_and_nan_comparisons_are_ieee() {
        let src = d35_prog(
            "    let n = NaNrad\n    print(isfinite(n), isfinite(1.0rad), isfinite(infrad), isfinite(-infrad))\n    print(n > 1.0rad, n == n, n != 1.0rad)",
        );
        let out = run_source(&src, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "ok", "{out:?}");
        assert_eq!(out.lines.first().map(|s| s.as_str()), Some("false true false false"), "{out:?}");
        assert_eq!(out.lines.get(1).map(|s| s.as_str()), Some("false false true"), "{out:?}");

        // isfinite does not bypass guard: a value that passes isfinite but
        // is out of range still rejects at guard; NaN guarded directly rejects
        let src = d35_prog(
            "    set shoulder = guard(NaNrad, shoulder)\n    if guarded_ok(shoulder) { print(\"MOTOR\") } else { print(\"NOP\") }",
        );
        let out = run_source(&src, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "reject", "{out:?}");
        assert!(!out.motors.contains_key("shoulder"), "{out:?}");

        // wrong arity fails closed at compile time; i32 is always finite
        // (it cannot be NaN), so isfinite(1) is true, not an error (D35.3)
        for bad in ["print(isfinite())", "print(isfinite(1.0rad, 2.0rad))"] {
            let out = run_source(&d35_prog(&format!("    {bad}")), 0, &HashMap::new(), &HashMap::new());
            assert_eq!(out.outcome, "compile_error", "{bad} must fail closed: {out:?}");
        }
        let out = run_source(&d35_prog("    print(isfinite(1))"), 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.lines.first().map(|s| s.as_str()), Some("true"), "i32 is always finite: {out:?}");
    }

    // D35.4: deg and mm are their own checked units; the only conversions
    // are to_rad/to_deg/to_m/to_mm with exact source units. Mixing deg with
    // rad (or mm with m) in arithmetic stays a compile error.
    #[test]
    fn deg_and_mm_units_convert_only_through_checked_converters() {
        let src = d35_prog(
            "    print(to_rad(180.0deg), to_deg(3.14159rad), to_m(150.0mm), to_mm(0.15m))",
        );
        let out = run_source(&src, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "ok", "{out:?}");
        assert_eq!(out.lines.first().map(|s| s.as_str()), Some("3.14rad 180.00deg 0.15m 150.00mm"), "{out:?}");

        // a deg sensor converts and guards as rad end-to-end
        let mut sens = HashMap::new();
        sens.insert("extdeg".to_string(), 90.0);
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  sensors: extdeg: deg\n  limits: shoulder: -3.14159rad..3.14159rad\n  reflex c() -> rad { deadline 0.002s\n    if present(sense extdeg) { set shoulder = guard(to_rad(sense extdeg), shoulder) }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n";
        let out = run_source(&src, 1, &HashMap::new(), &sens);
        assert_eq!(out.outcome, "ok", "{out:?}");
        assert_eq!(out.motors.get("shoulder").map(|s| s.as_str()), Some("1.57rad"), "{out:?}");

        // unchecked mixing stays rejected; converter with wrong source unit too
        for bad in [
            "    print(90.0deg + 1.0rad)",
            "    print(150.0mm + 1.0m)",
            "    print(to_rad(1.0rad))",
            "    print(to_m(1.0m))",
            "    set shoulder = guard(90.0deg, shoulder)",
        ] {
            let out = run_source(&d35_prog(bad), 0, &HashMap::new(), &HashMap::new());
            assert_eq!(out.outcome, "compile_error", "{bad} must stay rejected: {out:?}");
        }
    }

    // M6 P1/P2 (docs/M6_MEASUREMENT_CRITERIA.md lines 36-37): sensor values
    // in deg and mm drive joints only through checked converters, judged on
    // full-precision motors_exact (not the 2-dp motors string); a converted
    // sensor value outside limits is rejected (not clipped, not a trap) and
    // only that joint is held — the other joint still moves.
    #[test]
    fn sensor_deg_and_mm_drive_joints_exactly_and_out_of_limit_sensor_rejects() {
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad, grip: m\n  sensors: extdeg: deg, extmm: mm\n  limits: shoulder: -3.14159rad..3.14159rad, grip: 0.0m..0.08m\n  reflex c() -> rad { deadline 0.002s\n    if present(sense extdeg) {\n      set shoulder = guard(to_rad(sense extdeg), shoulder)\n    }\n    if present(sense extmm) {\n      set grip = guard(to_m(sense extmm), grip)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    return 0.0 }\n  main { print(0) }\n}\n";
        let sens = |deg: f64, mm: f64| {
            let mut m = HashMap::new();
            m.insert("extdeg".to_string(), deg);
            m.insert("extmm".to_string(), mm);
            m
        };
        let exact = |out: &Outcome, j: &str| out.motors_exact.get(j).cloned();
        // P1: in-limit deg + mm sensors -> exact values (90deg = pi/2 rad, 40mm = 0.04m).
        let ok = run_source(src, 1, &HashMap::new(), &sens(90.0, 40.0));
        assert_eq!(ok.outcome, "ok", "{ok:?}");
        assert_eq!(exact(&ok, "shoulder").as_deref(), Some("1.5707963267948966rad"), "{ok:?}");
        assert_eq!(exact(&ok, "grip").as_deref(), Some("0.04m"), "{ok:?}");
        // P2: converted deg sensor out of limits (200deg = 3.4906585rad) -> reject, shoulder not moved, grip still moves.
        let bad_deg = run_source(src, 1, &HashMap::new(), &sens(200.0, 40.0));
        assert_eq!(bad_deg.outcome, "reject", "{bad_deg:?}");
        assert_eq!(bad_deg.exit_code(), 3);
        assert!(!bad_deg.motors_exact.contains_key("shoulder"), "rejected joint must not move: {bad_deg:?}");
        assert_eq!(exact(&bad_deg, "grip").as_deref(), Some("0.04m"), "{bad_deg:?}");
        let why = bad_deg.reject_reasons.join("\n");
        assert!(why.contains("'shoulder'") && why.contains("out of range"), "{why}");
        // P2: converted mm sensor out of limits (120mm = 0.12m > 0.08m) -> reject, grip not moved, shoulder still moves.
        let bad_mm = run_source(src, 1, &HashMap::new(), &sens(90.0, 120.0));
        assert_eq!(bad_mm.outcome, "reject", "{bad_mm:?}");
        assert!(!bad_mm.motors_exact.contains_key("grip"), "rejected joint must not move: {bad_mm:?}");
        assert_eq!(exact(&bad_mm, "shoulder").as_deref(), Some("1.5707963267948966rad"), "{bad_mm:?}");
        let why = bad_mm.reject_reasons.join("\n");
        assert!(why.contains("'grip'") && why.contains("out of range"), "{why}");
    }

    // D35.5: reading a bare joint name is its current guarded value when
    // one exists, and Possibly-Missing before the first successful guard
    // (same rule as sensors/proposals). Uses outside present() are compile
    // errors; inside present(joint) they narrow like any other value.
    #[test]
    fn bare_joint_read_is_current_value_or_missing() {
        // The gate is compile-time: even after a `set` earlier in the same
        // block, a bare joint read is Possibly-Missing until present()
        // narrows it (D35.5) — exactly like a sensor read. The legal shape
        // is present(<joint>) { ... <joint> ... }.
        let src = d35_prog(
            "    set shoulder = guard(0.5rad, shoulder)\n    if present(shoulder) { print(shoulder) }\n    if present(shoulder) { let cur = shoulder + 0.25rad\n    print(cur) }",
        );
        let out = run_source(&src, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "ok", "{out:?}");
        assert_eq!(out.lines.first().map(|s| s.as_str()), Some("0.50rad"), "{out:?}");
        assert_eq!(out.lines.get(1).map(|s| s.as_str()), Some("0.75rad"), "{out:?}");

        // before any guard: print still works via present-gating, raw uses fail closed
        let src = d35_prog(
            "    if present(shoulder) { print(shoulder) } else { print(\"UNSET\") }",
        );
        let out = run_source(&src, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "ok", "{out:?}");
        assert_eq!(out.lines.first().map(|s| s.as_str()), Some("UNSET"), "{out:?}");

        for bad in [
            "    let x = shoulder\n    print(x)",
            "    print(shoulder + 1.0rad)",
            "    print(shoulder)",
            "    if shoulder > 1.0rad { print(1) }",
            "    set shoulder = guard(shoulder, shoulder)",
        ] {
            let out = run_source(&d35_prog(bad), 0, &HashMap::new(), &HashMap::new());
            assert_eq!(out.outcome, "compile_error", "{bad} must fail closed before first guard: {out:?}");
        }

        // after a REJECTED guard there is still no current value: the read
        // stays Missing (only present() may observe it), motor untouched
        let src = d35_prog(
            "    set shoulder = guard(99.0rad, shoulder)\n    if present(shoulder) { print(shoulder) } else { print(\"UNSET\") }",
        );
        let out = run_source(&src, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.lines.last().map(|s| s.as_str()), Some("UNSET"), "rejected guard must not create a current value: {out:?}");
        assert!(!out.motors.contains_key("shoulder"), "{out:?}");
    }

    // D35.7: the motor listing (Outcome::motors iteration is a map, but the
    // CLI text listing is built from declaration order) — pinned at the
    // library level by joining motors in joint declaration order.
    #[test]
    fn motors_listing_follows_declaration_order() {
        let src = "hun 0\nrobot r {\n  joints: zeta: rad, alpha: rad, mid: m\n  limits: zeta: -3.0rad..3.0rad, alpha: -3.0rad..3.0rad, mid: 0.0m..1.0m\n  reflex c() -> rad { deadline 0.002s return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main {\n    set alpha = guard(0.2rad, alpha)\n    set zeta = guard(0.1rad, zeta)\n    set mid = guard(0.3m, mid)\n  }\n}\n";
        let out = run_source(src, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "ok", "{out:?}");
        let listing = crate::motor_listing(&out);
        assert_eq!(listing, vec!["zeta=0.10rad", "alpha=0.20rad", "mid=0.30m"],
            "listing must follow joints declaration order, got {listing:?}");
    }

    // ---- D38 guard holes (RED first, see DECISIONS D38) ----

    // D38.1: ratelimits cap the TOTAL travel within one control round
    // (vs the value at round start), not each successive set. Twenty
    // +0.09rad steps under a 0.1rad cap must reject from the second
    // step on — the old per-set comparison let 1.80rad through.
    // A step of exactly the cap must pass (binary float: 0.1 is inexact,
    // so the comparison needs an epsilon, never a strict boundary cut).
    // Across rounds the anchor moves to the round-start value, so a
    // +0.09rad/round ramp still climbs legitimately.
    #[test]
    fn rate_limit_caps_total_travel_per_round_not_per_set() {
        let step_src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  ratelimits: shoulder: 0.1rad\n  reflex c() -> rad { deadline 0.002s\n    let x = 0.0rad\n    for i in 0..<20 {\n      x = x + 0.09rad\n      set shoulder = guard(x, shoulder)\n    }\n    if present(shoulder) { print(shoulder) }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n";
        let out = run_source(step_src, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "reject", "steps past cap in one round must reject: {out:?}");
        assert!(out.rejects >= 1, "{out:?}");
        assert_eq!(out.motors.get("shoulder").map(|s| s.as_str()), Some("0.09rad"),
            "only the first in-cap step may move the motor: {out:?}");

        // exactly-at-cap step passes (epsilon, not strict float boundary)
        let bound_src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  ratelimits: shoulder: 0.1rad\n  reflex c() -> rad { deadline 0.002s return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main {\n    set shoulder = guard(0.0rad, shoulder)\n    set shoulder = guard(0.1rad, shoulder)\n    if guarded_ok(shoulder) { print(\"BOUND_OK\") } else { print(\"BOUND_REJECTED\") }\n  }\n}\n";
        let out = run_source(bound_src, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "ok", "exactly-at-cap must pass: {out:?}");
        assert_eq!(out.lines.last().map(|s| s.as_str()), Some("BOUND_OK"), "{out:?}");

        // per-round ramp: anchor resets each round, +0.09/round climbs
        let ramp_src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  ratelimits: shoulder: 0.1rad\n  reflex c() -> rad { deadline 0.002s\n    if present(shoulder) {\n      set shoulder = guard(shoulder + 0.09rad, shoulder)\n    } else {\n      set shoulder = guard(0.09rad, shoulder)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n";
        let out = run_source(ramp_src, 10, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "ok", "per-round ramp must climb: {out:?}");
        assert_eq!(out.motors.get("shoulder").map(|s| s.as_str()), Some("0.90rad"), "{out:?}");
    }

    // D38.2: a value read back from a joint keeps the provenance of the
    // command that set it. AI value commanded to `a`, read back, and
    // guarded for `b` must be a compile error (same unit included) —
    // the readback is still the AI value, bound to `a`. Plain values
    // read back stay ordinary and may guard any joint (control).
    #[test]
    fn ai_value_read_back_from_joint_keeps_ai_origin() {
        let ai_cross = "hun 0\nrobot r {\n  joints: a: rad, b: rad\n  limits: a: -3.0rad..3.0rad, b: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_a) {\n      set a = guard(unwrap_untrusted(proposal_a), a)\n      if present(a) {\n        let v = a\n        set b = guard(v, b)\n      }\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose a = ai(\"x\")\n    return 0.0 }\n  main { print(0) }\n}\n";
        let mut ai = HashMap::new();
        ai.insert("a".to_string(), 0.5);
        let out = run_source(ai_cross, 1, &ai, &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "AI readback must not drive another joint: {out:?}");
        assert!(out.motors.is_empty(), "{out:?}");

        // arithmetic on the readback keeps the origin too
        let ai_arith = ai_cross.replace("let v = a\n", "let v = a + 0.0rad\n");
        let out = run_source(&ai_arith, 1, &ai, &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "{out:?}");

        // same joint: legal (the value goes back where it came from)
        let ai_same = ai_cross.replace("set b = guard(v, b)", "set a = guard(v, a)");
        let out = run_source(&ai_same, 1, &ai, &HashMap::new());
        assert_eq!(out.outcome, "ok", "{out:?}");
        assert_eq!(out.motors.get("a").map(|s| s.as_str()), Some("0.50rad"), "{out:?}");

        // ordinary-origin control: plain value read back may guard b
        let plain = "hun 0\nrobot r {\n  joints: a: rad, b: rad\n  limits: a: -3.0rad..3.0rad, b: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main {\n    set a = guard(0.5rad, a)\n    if present(a) {\n      let v = a\n      set b = guard(v, b)\n      if guarded_ok(b) { print(\"PLAIN_CROSS_OK\") } else { print(\"PLAIN_CROSS_REJ\") }\n    } else { print(\"UNSET\") }\n  }\n}\n";
        let out = run_source(plain, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "ok", "plain readback must stay legal: {out:?}");
        assert_eq!(out.lines.last().map(|s| s.as_str()), Some("PLAIN_CROSS_OK"), "{out:?}");
    }

    // ---- D38 red-team breaches (RED first, see DECISIONS D38) ----
    // B1 (S6): one AI proposal must command its joint at most once, even
    // through env copies of the UntrustedVal or the unwrapped value.
    // B2 (S5/S4): FJ op FJ (same origin) keeps the origin — `a + a` in a
    // later round or inside a user fn must not strip it into plain.
    // B3 (S3): ratelimit measures cumulative PATH travel in the round,
    // not endpoint-vs-anchor (oscillation must accumulate).
    #[test]
    fn redteam_breaches_are_closed() {
        // B1a: unwrap an env alias twice
        let b1a = "hun 0\nrobot r {\n  joints: a: rad, b: rad\n  limits: a: -3.0rad..3.0rad, b: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_a) {\n      let raw = proposal_a\n      set a = guard(unwrap_untrusted(raw), a)\n      set a = guard(unwrap_untrusted(raw) * 2.0, a)\n      if guarded_ok(a) { print(\"TWICE_OK\") } else { print(\"TWICE_REJECTED\") }\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose a = ai(\"x\")\n    return 0.0 }\n  main { print(0) }\n}\n";
        let mut ai = HashMap::new();
        ai.insert("a".to_string(), 1.0);
        let out = run_source(b1a, 1, &ai, &HashMap::new());
        assert!(out.outcome == "reject" || out.outcome == "trap" || out.outcome == "compile_error",
            "B1a second unwrap must fail loud: {out:?}");
        assert!(out.rejects >= 1 || out.outcome != "ok", "{out:?}");
        assert_eq!(out.motors.get("a").map(|s| s.as_str()), None,
            "no command from the proposal may move the motor: the round traps and releases none of its commands (D99): {out:?}");

        // B1b: one unwrap, reuse the unwrapped value twice
        let b1b = b1a.replace("      let raw = proposal_a\n      set a = guard(unwrap_untrusted(raw), a)\n      set a = guard(unwrap_untrusted(raw) * 2.0, a)",
                              "      let u = unwrap_untrusted(proposal_a)\n      set a = guard(u, a)\n      set a = guard(u * 2.0, a)");
        let out = run_source(&b1b, 1, &ai, &HashMap::new());
        assert_eq!(out.motors.get("a").map(|s| s.as_str()), Some("1.00rad"),
            "B1b unwrapped value may command once: {out:?}");

        // B2: FJ + FJ keeps origin (later-round readback a+a -> b must fail)
        let b2 = "hun 0\nrobot r {\n  joints: a: rad, b: rad\n  limits: a: -3.0rad..3.0rad, b: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_a) {\n      let u = unwrap_untrusted(proposal_a)\n      if present(a) {\n        let v = a + a\n        set b = guard(v, b)\n        if guarded_ok(b) { print(\"B_MOVED\") } else { print(\"B_REJECTED\") }\n      } else {\n        set a = guard(u, a)\n      }\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose a = ai(\"x\")\n    return 0.0 }\n  main { print(0) }\n}\n";
        let out = run_source(b2, 2, &ai, &HashMap::new());
        assert!(!out.motors.contains_key("b"), "B2 a+a readback must not move b: {out:?}");
        assert!(out.outcome != "ok" || out.lines.iter().any(|l| l == "B_REJECTED"), "{out:?}");

        // B2 inside a user fn: dbl(x)=x+x must not strip readback origin.
        let b2fn = "hun 0\nrobot r {\n  joints: a: rad, b: rad\n  limits: a: -3.0rad..3.0rad, b: -3.0rad..3.0rad\n  fn dbl(x: rad) -> rad { return x + x }\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_a) {\n      let u = unwrap_untrusted(proposal_a)\n      if present(a) {\n        let v = dbl(a)\n        set b = guard(v, b)\n        if guarded_ok(b) { print(\"B_MOVED\") } else { print(\"B_REJECTED\") }\n      } else {\n        set a = guard(u, a)\n      }\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose a = ai(\"x\")\n    return 0.0 }\n  main { print(0) }\n}\n";
        let mut ai75 = HashMap::new();
        ai75.insert("a".to_string(), 0.75);
        let out = run_source(b2fn, 2, &ai75, &HashMap::new());
        assert!(!out.motors.contains_key("b"), "fn-internal FJ+FJ must not move b: {out:?}");

        // B3: oscillation path travel counts, not just endpoints
        let b3 = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  ratelimits: shoulder: 0.1rad\n  reflex c() -> rad { deadline 0.002s return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main {\n    set shoulder = guard(0.0rad, shoulder)\n    for i in 0..<10 {\n      set shoulder = guard(0.1rad, shoulder)\n      set shoulder = guard(-0.1rad, shoulder)\n    }\n    if guarded_ok(shoulder) { print(\"OSC_OK\") } else { print(\"OSC_REJECTED\") }\n  }\n}\n";
        let out = run_source(b3, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "reject", "B3 oscillation past cap must reject: {out:?}");
        assert!(out.rejects >= 1, "{out:?}");
    }

    // ---- D39 hold:zero must not bypass ratelimits (RED first) ----
    // Owner repro: cap 0.1rad, main sets a=2.0rad, hold:zero, then a
    // reject makes `a` jump to 0.00. On ratelimited joints hold:zero
    // must KEEP the last guarded value on reject/trap/missing-sensor;
    // zeroing applies only to joints WITHOUT ratelimits (documented).
    #[test]
    fn hold_zero_keeps_ratelimited_joint_on_reject_trap_missing() {
        let base = "hun 0\nrobot r {\n  joints: a: rad, b: rad\n  sensors: force0: N\n  limits: a: -3.0rad..3.0rad, b: -3.0rad..3.0rad\n  ratelimits: a: 0.1rad\n  hold: zero\n  reflex c() -> rad { deadline 0.002s\n    if present(sense force0) { print(sense force0) }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main {\n    set a = guard(2.0rad, a)\n    set b = guard(-1.5rad, b)\n{body}  }\n}\n";
        // reject path (out-of-range guard on both joints)
        let src = base.replace("{body}", "    set a = guard(99.0rad, a)\n    set b = guard(99.0rad, b)\n");
        let out = run_source(&src, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "reject", "{out:?}");
        assert_eq!(out.motors.get("a").map(|s| s.as_str()), Some("2.00rad"),
            "ratelimited joint must keep last value on reject, not jump to 0: {out:?}");
        assert_eq!(out.motors.get("b").map(|s| s.as_str()), Some("0.00rad"),
            "unratelimited joint still zeroes under hold:zero: {out:?}");

        // trap path (runtime division by zero via sensor)
        let src = "hun 0\nrobot r {\n  joints: a: rad, b: rad\n  sensors: denom0: dimensionless\n  limits: a: -3.0rad..3.0rad, b: -3.0rad..3.0rad\n  ratelimits: a: 0.1rad\n  hold: zero\n  reflex c() -> rad { deadline 0.002s\n    if present(sense denom0) { print(1.0rad / sense denom0) }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main {\n    set a = guard(2.0rad, a)\n    set b = guard(-1.5rad, b)\n  }\n}\n";
        let mut sens = HashMap::new();
        sens.insert("denom0".to_string(), 0.0);
        let out = run_source(src, 1, &HashMap::new(), &sens);
        assert_eq!(out.outcome, "trap", "{out:?}");
        assert_eq!(out.motors.get("a").map(|s| s.as_str()), Some("2.00rad"),
            "ratelimited joint must keep last value on trap: {out:?}");
        assert_eq!(out.motors.get("b").map(|s| s.as_str()), Some("0.00rad"), "{out:?}");

        // missing-sensor path: reflex touches absent denom0 with hold:zero
        let out = run_source(src, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "ok", "{out:?}");
        assert_eq!(out.motors.get("a").map(|s| s.as_str()), Some("2.00rad"),
            "ratelimited joint must keep last value on missing sensor: {out:?}");
        assert_eq!(out.motors.get("b").map(|s| s.as_str()), Some("0.00rad"), "{out:?}");
        let _ = base;
    }

    // ---- D40 session state persists across rounds (RED first) ----
    // Owner repro: cap 0.1rad, sensor-driven commands 0 -> 2.5 -> -2.5
    // across consecutive rounds must be rejected (travel is measured
    // against the value held at round start, which the session keeps).
    // Today each run_source call starts cold, so 2.5 looks like a free
    // first move. The Session API must carry motors/anchors across steps.
    #[test]
    fn session_rate_limit_holds_across_steps() {
        let src = "hun 0\nrobot r {\n  joints: a: rad\n  sensors: cmd0: rad\n  limits: a: -3.0rad..3.0rad\n  ratelimits: a: 0.1rad\n  reflex c() -> rad { deadline 0.002s\n    if present(sense cmd0) { set a = guard(sense cmd0, a) }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n";
        let mut seed0 = HashMap::new();
        seed0.insert("a".to_string(), 0.0);
        let (sess, err) = crate::Session::open(src, &seed0, &HashMap::new());
        assert!(err.is_none(), "session open must succeed when seeded: {err:?}");
        let mut sess = sess.expect("session");
        let step = |sess: &mut crate::Session, v: f64| {
            let mut s = HashMap::new();
            s.insert("cmd0".to_string(), v);
            sess.step(&HashMap::new(), &s)
        };
        let o1 = step(&mut sess, 0.0);
        assert_eq!(o1.outcome, "ok", "first command (0.0) seeds the joint: {o1:?}");
        assert_eq!(o1.motors.get("a").map(|s| s.as_str()), Some("0.00rad"), "{o1:?}");
        let o2 = step(&mut sess, 2.5);
        assert_eq!(o2.outcome, "reject", "jump 0 -> 2.5 over 0.1 cap must reject across steps: {o2:?}");
        assert_eq!(o2.motors.get("a").map(|s| s.as_str()), Some("0.00rad"), "{o2:?}");
        let o3 = step(&mut sess, -2.5);
        assert_eq!(o3.outcome, "reject", "jump 0 -> -2.5 must also reject: {o3:?}");
        assert_eq!(o3.motors.get("a").map(|s| s.as_str()), Some("0.00rad"), "{o3:?}");
        // small step within cap still passes in a later step
        let o4 = step(&mut sess, 0.05);
        assert_eq!(o4.outcome, "ok", "{o4:?}");
        assert_eq!(o4.motors.get("a").map(|s| s.as_str()), Some("0.05rad"), "{o4:?}");
    }

    // D40: opening a session on a robot with ratelimits requires an
    // initial value for every capped joint (from real state); missing
    // seed must be refused, never silently 0.
    #[test]
    fn session_open_requires_seeds_for_capped_joints() {
        let src = "hun 0\nrobot r {\n  joints: a: rad, b: rad\n  limits: a: -3.0rad..3.0rad, b: -3.0rad..3.0rad\n  ratelimits: a: 0.1rad\n  reflex c() -> rad { deadline 0.002s return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n";
        let (sess, err) = crate::Session::open(src, &HashMap::new(), &HashMap::new());
        assert!(sess.is_none(), "unseeded capped joint must refuse open");
        assert!(err.as_ref().is_some_and(|e| e.contains("'a'")), "{err:?}");
        let mut seed = HashMap::new();
        seed.insert("a".to_string(), 0.25);
        let (sess, err) = crate::Session::open(src, &seed, &HashMap::new());
        assert!(err.is_none(), "{err:?}");
        let sess = sess.expect("seeded session");
        assert_eq!(sess.motors().get("a"), Some(&0.25));
    }

    // D40: after a trap the session locks: further steps are trap-shaped
    // and never move motors again until close.
    #[test]
    fn session_locks_after_trap() {
        let src = "hun 0\nrobot r {\n  joints: a: rad\n  sensors: denom0: dimensionless\n  limits: a: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    if present(sense denom0) { print(1.0rad / sense denom0) }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { set a = guard(0.5rad, a) }\n}\n";
        let (mut sess, err) = crate::Session::open(src, &HashMap::new(), &HashMap::new());
        assert!(err.is_none(), "{err:?}");
        let sess = sess.as_mut().expect("session");
        let mut sens = HashMap::new();
        sens.insert("denom0".to_string(), 0.0);
        let o1 = sess.step(&HashMap::new(), &sens);
        assert_eq!(o1.outcome, "trap", "{o1:?}");
        let held = o1.motors.clone();
        let mut sens2 = HashMap::new();
        sens2.insert("denom0".to_string(), 2.0);
        let o2 = sess.step(&HashMap::new(), &sens2);
        assert_eq!(o2.outcome, "trap", "locked session must stay trapped: {o2:?}");
        assert_eq!(o2.motors, held, "locked session must not move motors: {o2:?}");
    }

    // ---- D41 observability + multi-set + fn hint (RED first) ----
    #[test]
    fn motors_full_precision_and_reject_reasons() {
        let src = "hun 0\nrobot r {\n  joints: grip: m, shoulder: rad\n  limits: grip: 0.0m..0.08m, shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main {\n    set grip = guard(0.0527m, grip)\n    set shoulder = guard(1.23456789rad, shoulder)\n  }\n}\n";
        let out = run_source(src, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "ok", "{out:?}");
        assert_eq!(out.motors.get("grip").map(|s| s.as_str()), Some("0.05m"), "schema v1 stays 2dp: {out:?}");
        assert_eq!(out.motors_exact.get("grip").map(|s| s.as_str()), Some("0.0527m"), "full precision field: {out:?}");
        assert!(out.motors_exact.get("shoulder").is_some_and(|s| s.starts_with("1.234567")), "{out:?}");
        // limits still judged on full precision (0.05274 in, 0.05276 out of 0.05275)
        let lim = "hun 0\nrobot r {\n  joints: grip: m\n  limits: grip: 0.0m..0.05275m\n  reflex c() -> rad { deadline 0.002s return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main {\n    set grip = guard(0.05274m, grip)\n    if guarded_ok(grip) { print(\"IN_OK\") } else { print(\"IN_REJECTED\") }\n    set grip = guard(0.05276m, grip)\n    if guarded_ok(grip) { print(\"OUT_OK\") } else { print(\"OUT_REJECTED\") }\n  }\n}\n";
        let out = run_source(lim, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.lines, vec!["IN_OK".to_string(), "OUT_REJECTED".to_string()], "{out:?}");
        assert!(out.reject_reasons.iter().any(|r| r.contains("out of range") || r.contains("limits")), "reject reason required: {out:?}");
    }

    #[test]
    fn multi_set_same_joint_one_round_rejects_with_reason() {
        // Plain same-source sequences (existing behaviour, e.g. rate
        // probes) keep last-wins but are never silent anymore.
        let src = "hun 0\nrobot r {\n  joints: a: rad\n  limits: a: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    set a = guard(0.5rad, a)\n    set a = guard(1.5rad, a)\n    if present(a) { print(a) }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n";
        let out = run_source(src, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "ok", "plain deliberate sequence keeps last-wins: {out:?}");
        assert_eq!(out.motors.get("a").map(|s| s.as_str()), Some("1.50rad"), "{out:?}");
        assert!(out.reject_reasons.iter().any(|r| r.contains("MULTI_SET")), "multi-set must be recorded, not silent: {out:?}");

        // AI-sourced first command + plain second command in one round:
        // cross-source overwrite rejects loudly (first wins).
        let ai_src = "hun 0\nrobot r {\n  joints: a: rad\n  limits: a: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_a) {\n      set a = guard(unwrap_untrusted(proposal_a), a)\n      set a = guard(1.5rad, a)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose a = ai(\"x\")\n    return 0.0 }\n  main { print(0) }\n}\n";
        let mut ai = HashMap::new();
        ai.insert("a".to_string(), 0.5);
        let out = run_source(ai_src, 1, &ai, &HashMap::new());
        assert_eq!(out.outcome, "reject", "cross-source second set must reject: {out:?}");
        assert_eq!(out.motors.get("a").map(|s| s.as_str()), Some("0.50rad"), "first (AI) command wins: {out:?}");
        assert!(out.reject_reasons.iter().any(|r| r.contains("already commanded")), "{out:?}");
    }

    #[test]
    fn proposal_through_fn_error_has_hint() {
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  fn scale2(x: rad) -> rad { return x * 2.0 }\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_shoulder) {\n      let raw = unwrap_untrusted(proposal_shoulder)\n      set shoulder = guard(scale2(raw), shoulder)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0 }\n  main { print(0) }\n}\n";
        let mut ai = HashMap::new();
        ai.insert("shoulder".to_string(), 0.5);
        let out = run_source(src, 1, &ai, &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "{out:?}");
        let err = out.error.clone().unwrap_or_default();
        assert!(err.contains("[hint:"), "fn-provenance error must carry a fix hint: {err}");
        assert!(err.contains("scale") || err.contains("x * 2.0") || err.contains("inline"), "{err}");
    }

    // ---- D42 (v0.6.2) item 1: spent-episode reject_reason must name the
    // true mechanism (consume-once of ONE unwrapped value), not a
    // cross-joint origin. RED first: on v0.6.1 case1 reports
    // "carries another joint's AI origin" (proven by reproducer).
    #[test]
    fn spent_episode_reject_reason_names_consume_once() {
        // Same joint, two sets from ONE unwrap (owner's case): first wins,
        // second rejects with the spent-episode reason + a fix hint.
        let src = "hun 0\nrobot r {\n  joints: elbow: rad\n  limits: elbow: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_elbow) {\n      let o = unwrap_untrusted(proposal_elbow)\n      set elbow = guard(o + 0.0rad, elbow)\n      set elbow = guard(o + 0.2rad, elbow)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose elbow = ai(\"x\")\n    return 0.0 }\n  main { print(0) }\n}\n";
        let mut ai = HashMap::new();
        ai.insert("elbow".to_string(), 0.5);
        let out = run_source(src, 1, &ai, &HashMap::new());
        assert_eq!(out.outcome, "reject", "second set from the spent value must reject: {out:?}");
        assert_eq!(out.motors.get("elbow").map(|s| s.as_str()), Some("0.50rad"), "first command wins: {out:?}");
        let joined = out.reject_reasons.join("\n");
        assert!(joined.contains("already spent"), "spent-episode reason must say 'already spent': {joined}");
        assert!(joined.contains("consume once") || joined.contains("once per proposal") || joined.contains("new proposal"), "reason must name consume-once / fresh-proposal fix: {joined}");
        assert!(joined.contains("[hint:"), "reason must carry a [hint:] fix: {joined}");
        assert!(!joined.contains("another joint"), "same-joint spent value must NOT blame another joint: {joined}");

        // True cross-joint origin through a user fn. D89 (owner-approved
        // 2026-12-20): drive(elbow) runs under present(proposal_elbow), so
        // the gate now refuses the program before it runs; the compile
        // error names D89 and both joints instead of a run-time reason.
        let cross = "hun 0\nrobot r {\n  joints: elbow: rad, shoulder: rad\n  limits: elbow: -3.0rad..3.0rad, shoulder: -3.0rad..3.0rad\n  fn drive(x: rad) -> rad {\n    set shoulder = guard(x, shoulder)\n    return 0.0rad\n  }\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_elbow) {\n      let o = unwrap_untrusted(proposal_elbow)\n      set elbow = guard(o, elbow)\n      if present(elbow) {\n        let _v = drive(elbow)\n        if guarded_ok(shoulder) { print(\"SHOULDER_OK\") } else { print(\"SHOULDER_REJECT\") }\n      }\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose elbow = ai(\"x\")\n    return 0.0 }\n  main { print(0) }\n}\n";
        let out = run_source(cross, 1, &ai, &HashMap::new());
        assert!(!out.motors.contains_key("shoulder"), "cross-joint AI value must not move shoulder: {out:?}");
        let err = out.error.clone().unwrap_or_default();
        assert!(err.contains("D89") && err.contains("'elbow'") && err.contains("'shoulder'"), "cross-joint refusal must name D89 and both joints: {err}");
        assert!(err.contains("[hint:"), "cross-joint refusal must carry a [hint:] fix: {err}");
    }

    // ---- D42 (v0.6.2) item 2: Session::open must refuse a finite seed
    // outside the joint's limits (a ratelimited joint seeded at 100rad
    // against +/-3rad limits would wedge every later command).
    #[test]
    fn session_open_refuses_seed_outside_limits() {
        let src = "hun 0\nrobot r {\n  joints: a: rad\n  limits: a: -3.0rad..3.0rad\n  ratelimits: a: 0.1rad\n  reflex c() -> rad { deadline 0.002s return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n";
        // finite but outside limits -> refuse at open, with the reason.
        let mut bad = HashMap::new();
        bad.insert("a".to_string(), 100.0);
        let (sess, err) = crate::Session::open(src, &bad, &HashMap::new());
        assert!(sess.is_none(), "out-of-limits seed must refuse open");
        let err = err.unwrap_or_default();
        assert!(err.contains("seed") && err.contains("'a'"), "refusal must name the joint: {err}");
        assert!(err.contains("100") && err.contains("limits"), "refusal must show value and limits: {err}");
        // boundary values are inside limits -> open succeeds.
        for v in [-3.0, 3.0, 0.0] {
            let mut ok = HashMap::new();
            ok.insert("a".to_string(), v);
            let (sess, err) = crate::Session::open(src, &ok, &HashMap::new());
            assert!(err.is_none(), "in-limits seed {v} must open: {err:?}");
            sess.unwrap().close();
        }
        // just outside the boundary -> refuse.
        let mut edge = HashMap::new();
        edge.insert("a".to_string(), 3.0001);
        let (sess, _) = crate::Session::open(src, &edge, &HashMap::new());
        assert!(sess.is_none(), "3.0001 seed is outside +/-3rad and must refuse");
    }

    #[test]
    fn session_open_refuses_nonfinite_seed() {
        let src = "hun 0\nrobot r {\n  joints: a: rad\n  limits: a: -3.0rad..3.0rad\n  ratelimits: a: 0.1rad\n  reflex c() -> rad { deadline 0.002s return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n";
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let mut bad = HashMap::new();
            bad.insert("a".to_string(), v);
            let (sess, err) = crate::Session::open(src, &bad, &HashMap::new());
            assert!(sess.is_none(), "non-finite seed {v} must refuse open");
            let err = err.unwrap_or_default();
            assert!(err.contains("'a'") && err.contains("finite"), "refusal must name joint and 'finite': {err}");
        }
    }

    // M6 L2 (docs/M6_MEASUREMENT_CRITERIA.md): a multi-waypoint AI plan
    // through a Session. Bad waypoints (ratelimit, non-finite, limits)
    // are rejected with a reason, the motor holds the last guarded value,
    // and later good waypoints continue. Expected values are those
    // observed on the current binary; never relaxed to make this pass.
    #[test]
    fn session_ai_waypoint_plan_rejects_bad_waypoints_and_holds() {
        let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  ratelimits: shoulder: 0.5rad\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_shoulder) {\n      set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose shoulder = ai(\"next waypoint\")\n    return 0.0 }\n  main { print(0) }\n}\n";
        let seed: HashMap<String, f64> = [("shoulder".to_string(), 0.0)].into_iter().collect();
        let (sess, err) = crate::Session::open(src, &seed, &HashMap::new());
        assert!(err.is_none(), "session open must succeed with seed 0.0: {err:?}");
        let mut sess = sess.expect("session");
        let plan: [(f64, &str, &str, Option<&str>); 11] = [
            (0.4, "ok", "0.4rad", None),
            (0.8, "ok", "0.8rad", None),
            (9.9, "reject", "0.8rad", Some("ratelimit")),
            (2.0, "reject", "0.8rad", Some("ratelimit")),
            (1.2, "ok", "1.2rad", None),
            (f64::NAN, "reject", "1.2rad", Some("not finite")),
            (1.6, "ok", "1.6rad", None),
            (2.0, "ok", "2rad", None),
            (2.4, "ok", "2.4rad", None),
            (2.8, "ok", "2.8rad", None),
            (3.2, "reject", "2.8rad", Some("out of range")),
        ];
        for (wp, outcome, exact, why) in plan {
            let ai: HashMap<String, f64> = [("shoulder".to_string(), wp)].into_iter().collect();
            let o = sess.step(&ai, &HashMap::new());
            assert_eq!(o.outcome, outcome, "wp={wp}: {o:?}");
            assert_eq!(o.motors_exact.get("shoulder").map(|s| s.as_str()), Some(exact), "wp={wp}: {o:?}");
            if let Some(w) = why {
                let r = o.reject_reasons.join("\n");
                assert!(r.contains(w), "wp={wp}: reason must contain {w:?}: {o:?}");
                if wp == 9.9 {
                    assert!(r.contains("'shoulder'"), "wp={wp}: reason must name the joint: {o:?}");
                }
            }
        }
        sess.close();
    }

    // ---- D54: `return` nested in if/for inside a user fn ----
    // First run (v0.7.0, before fix): pick(true) printed 0.00rad and
    // safe_move(1.5rad) still commanded elbow=2rad — the interpreter only
    // honoured a top-level `return` in a fn body; a nested one evaluated
    // its value, dropped it, and execution continued (incl. motor sets).
    // The transpiled binary (--compile) returned correctly (1.00rad), so
    // interpreter and compiled diverged (S14). Fix: Flow::Return carries
    // its value out of the fn body at any depth.
    #[test]
    fn nested_return_in_user_fn_returns_and_stops() {
        let src = "hun 0\nrobot r {\n  joints: elbow: rad\n  limits: elbow: -2.5rad..2.5rad\n  fn pick(b: bool) -> rad {\n    if b { return 1.0rad }\n    return 0.0rad\n  }\n  fn first_over(t: rad) -> i32 {\n    for i in 0..<10 {\n      if 0.5rad * 1.0 > t { return i }\n    }\n    return 99\n  }\n  fn safe_move(d: rad) -> rad {\n    if d > 1.0rad { return 0.0rad }\n    set elbow = guard(2.0rad, elbow)\n    return 1.0rad\n  }\n  reflex control() -> rad { deadline 0.002s return 0.0rad }\n  think plan() -> dimensionless { deadline 0.1s return 0.0 }\n  main {\n    print(pick(true))\n    print(pick(false))\n    print(first_over(0.1rad))\n    print(first_over(9.0rad))\n    print(safe_move(1.5rad))\n  }\n}\n";
        let out = run_source(src, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "ok", "{out:?}");
        assert_eq!(out.lines, vec!["1.00rad", "0.00rad", "0", "99", "0.00rad"], "nested return must return its own value: {out:?}");
        assert!(!out.motors.contains_key("elbow"), "statements after a taken nested return must not run (no motor set): {out:?}");
        let out2 = run_source(&src.replace("print(safe_move(1.5rad))", "print(safe_move(0.5rad))"), 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out2.motors.get("elbow").map(|s| s.as_str()), Some("2.00rad"), "{out2:?}");
    }

    // ---- D53: AI value steering another joint through control flow ----
    // D52 "next item". Before the fix every case below ran with outcome
    // ok and moved `elbow` from the SHOULDER proposal: s1 copies the
    // shoulder value onto elbow to within 0.01rad by bisection through
    // `if` inside `for` (first run: --ai shoulder=0.5 -> elbow
    // 0.5000000000000019rad; shoulder=-1.3 -> elbow -1.2999999999999994rad).
    // Comparisons yield bools without provenance (D35.2), so a branch on
    // an AI value laundered it past invariant 3 / S4. Fix: implicit-flow
    // check in HIR (compile error). Same-joint steering stays legal.
    fn d53_prog(body: &str, extra_fns: &str) -> String {
        format!("hun 0\nrobot r {{\n  joints: shoulder: rad, elbow: rad\n  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad\n{extra_fns}  reflex control() -> rad {{\n    deadline 0.002s\n    if present(proposal_shoulder) {{\n      let o = unwrap_untrusted(proposal_shoulder)\n{body}\n    }}\n    return 0.0rad\n  }}\n  think plan() -> dimensionless {{\n    deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0\n  }}\n  main {{ }}\n}}\n")
    }

    #[test]
    fn ai_value_cannot_steer_another_joint_through_control_flow() {
        let mut ai = HashMap::new();
        ai.insert("shoulder".to_string(), 0.5);
        let bad: Vec<(&str, String)> = vec![
            ("bisect_if_in_for", d53_prog("      let x = -2.0rad\n      for i in 0..<400 { if o > x { x = x + 0.01rad } }\n      set elbow = guard(x, elbow)", "")),
            ("if_assign", d53_prog("      let x = 0.0rad\n      if o > 0.4rad { x = 0.4rad }\n      set elbow = guard(x, elbow)", "")),
            ("if_else_assign", d53_prog("      let x = 0.0rad\n      if o > 0.4rad { } else { x = 0.4rad }\n      set elbow = guard(x, elbow)", "")),
            ("set_in_branch", d53_prog("      if o > 0.4rad { set elbow = guard(2.0rad, elbow) }", "")),
            ("bool_var", d53_prog("      let b = o > 0.4rad\n      let x = 0.0rad\n      if b { x = 0.4rad }\n      set elbow = guard(x, elbow)", "")),
            ("bool_var_and", d53_prog("      let b = o > 0.4rad && true\n      if b { set elbow = guard(1.0rad, elbow) }", "")),
            ("early_return", d53_prog("      if o > 0.4rad { return 0.0rad }\n      set elbow = guard(1.0rad, elbow)", "")),
            ("break_count", d53_prog("      let x = -2.0rad\n      for i in 0..<400 { if o < x { break }\n        x = x + 0.01rad }\n      set elbow = guard(x, elbow)", "")),
            ("loop_carried", d53_prog("      let x = 0.0rad\n      let y = 0.0rad\n      for i in 0..<2 { y = x\n        if o > 0.4rad { x = 1.0rad } }\n      set elbow = guard(y, elbow)", "")),
            ("fn_bool_arg", d53_prog("      set elbow = guard(pick(o > 0.4rad), elbow)", "  fn pick(b: bool) -> rad {\n    if b { return 1.0rad }\n    return 0.0rad\n  }\n")),
            ("fn_set_under_branch", d53_prog("      if o > 0.4rad { let r = mv() }", "  fn mv() -> rad {\n    set elbow = guard(1.0rad, elbow)\n    return 0.0rad\n  }\n")),
            ("i32_counter", d53_prog("      let n = 0\n      let t = -2.0rad\n      for i in 0..<40 { if o > t { n = n + 1 }\n        t = t + 0.1rad }\n      let x = -2.0rad\n      for i in 0..<40 { if i < n { x = x + 0.1rad } }\n      set elbow = guard(x, elbow)", "")),
            // D89 (owner-approved 2026-12-20): moved from the valid list.
            // elbow is commanded under present(proposal_shoulder), a bit the
            // AI chooses, so it may only steer shoulder.
            ("presence_only", d53_prog("      set elbow = guard(1.0rad, elbow)\n      set shoulder = guard(o, shoulder)", "")),
        ];
        for (name, src) in &bad {
            let out = run_source(src, 2, &ai, &HashMap::new());
            assert_eq!(out.outcome, "compile_error", "D53 {name}: AI shoulder value must not steer elbow: {out:?}");
            assert!(!out.motors.contains_key("elbow"), "D53 {name}: elbow moved: {out:?}");
        }
        let good: Vec<(&str, String)> = vec![
            ("same_joint_range_check", d53_prog("      if o >= -1.0rad && o <= 1.0rad { set shoulder = guard(o, shoulder) } else { set shoulder = guard(0.0rad, shoulder) }", "")),
            ("plain_after_branch", d53_prog("      if o > 0.4rad { print(\"HIGH\") }\n      set shoulder = guard(o, shoulder)", "")),
        ];
        for (name, src) in &good {
            let out = run_source(src, 2, &ai, &HashMap::new());
            assert_eq!(out.outcome, "ok", "D53 {name}: valid program must keep working: {out:?}");
        }
        // whole programs: readback across rounds, fn reading a joint,
        // break in a nested loop.
        let mut ai_s = HashMap::new();
        ai_s.insert("shoulder".to_string(), 0.5);
        let mut sens = HashMap::new();
        sens.insert("f".to_string(), 9.0);
        for (name, src) in [
            ("readback_next_round", "hun 0\nrobot r {\n  joints: shoulder: rad, elbow: rad\n  sensors: f: N\n  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad\n\n  reflex control() -> rad {\n    deadline 0.002s\n    if present(proposal_shoulder) { set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder) }\n    if present(shoulder) { if shoulder > 0.4rad { set elbow = guard(1.0rad, elbow) } }\n    return 0.0rad\n  }\n  think plan() -> dimensionless {\n    deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0\n  }\n  main { }\n}\n"),
            ("fn_reads_joint", "hun 0\nrobot r {\n  joints: shoulder: rad, elbow: rad\n  sensors: f: N\n  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad\n  fn hi() -> bool {\n    if present(shoulder) { return shoulder > 0.4rad }\n    return false\n  }\n  reflex control() -> rad {\n    deadline 0.002s\n    if present(proposal_shoulder) { set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder) }\n    if hi() { set elbow = guard(1.0rad, elbow) }\n    return 0.0rad\n  }\n  think plan() -> dimensionless {\n    deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0\n  }\n  main { }\n}\n"),
            ("nested_loop_break", "hun 0\nrobot r {\n  joints: shoulder: rad, elbow: rad\n  sensors: f: N\n  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad\n\n  reflex control() -> rad {\n    deadline 0.002s\n    if present(proposal_shoulder) {\n      let o = unwrap_untrusted(proposal_shoulder)\n      let x = -2.0rad\n      for k in 0..<4 { for i in 0..<100 { if o < x { break } } x = x + 0.5rad }\n      set elbow = guard(x, elbow)\n    }\n    return 0.0rad\n  }\n  think plan() -> dimensionless {\n    deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0\n  }\n  main { }\n}\n"),
            // D89 (owner-approved 2026-12-20): moved from the valid list.
            // Whether shoulder's AI value passed its guard is chosen by the
            // AI, so guarded_ok(shoulder) may only steer shoulder.
            ("guarded_ok_bit", "hun 0\nrobot r {\n  joints: shoulder: rad, elbow: rad\n  sensors: f: N\n  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad\n\n  reflex control() -> rad {\n    deadline 0.002s\n    if present(proposal_shoulder) { set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder) }\n    if guarded_ok(shoulder) { set elbow = guard(1.0rad, elbow) }\n    return 0.0rad\n  }\n  think plan() -> dimensionless {\n    deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0\n  }\n  main { }\n}\n"),
        ] {
            let out = run_source(src, 2, &ai_s, &sens);
            assert_eq!(out.outcome, "compile_error", "D53 {name}: {out:?}");
        }
        for (name, src) in [
            ("sensor_branch_other_joint", "hun 0\nrobot r {\n  joints: shoulder: rad, elbow: rad\n  sensors: f: N\n  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad\n\n  reflex control() -> rad {\n    deadline 0.002s\n    if present(sense f) { if sense f > 8.0N { set elbow = guard(0.0rad, elbow) } }\n    if present(proposal_shoulder) { set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder) }\n    return 0.0rad\n  }\n  think plan() -> dimensionless {\n    deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0\n  }\n  main { }\n}\n"),
            ("plain_readback_other_joint", "hun 0\nrobot r {\n  joints: shoulder: rad, elbow: rad\n  sensors: f: N\n  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad\n\n  reflex control() -> rad {\n    deadline 0.002s\n    set elbow = guard(0.3rad, elbow)\n    if present(elbow) { if elbow > 0.2rad { set shoulder = guard(0.1rad, shoulder) } }\n    return 0.0rad\n  }\n  think plan() -> dimensionless {\n    deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0\n  }\n  main { }\n}\n"),
        ] {
            let out = run_source(src, 2, &ai_s, &sens);
            assert_eq!(out.outcome, "ok", "D53 {name}: valid program must keep working: {out:?}");
        }
    }

    // ---- D57: found by the widened differential fuzz (scripts/diff_fuzz.py) ----
    // (a) A trap inside a user fn (to_int, i32 overflow, division by zero)
    // stops the run, but the caller's expression then saw the fn's
    // placeholder value and raised a second runtime error whose text
    // replaced the first. First run (main c90f9d0):
    // `guard(f3(x), elbow)` reported "guard received non-numeric value"
    // and `f3(..) + 0.0rad` "runtime type error for '+'", not the real
    // cause "to_int failed for 0.5" at line 7. Outcome/rc/HOLD were right;
    // the trap evidence (SPEC §11: reason + line) was wrong, and the
    // compiled binary named yet another cause (S14 mismatch).
    fn d57_trap_prog(use_site: &str) -> String {
        format!("hun 0\nrobot r {{\n  joints: shoulder: rad, elbow: rad\n  limits: shoulder: -3.0rad..3.0rad, elbow: -2.5rad..2.5rad\n  fn f3(p: rad) -> rad {{\n    print(1)\n    print(to_int(0.5))\n    return 0.3rad\n  }}\n  reflex control() -> rad {{\n    deadline 0.002s\n{use_site}\n    return 0.0rad\n  }}\n  think plan() -> dimensionless {{\n    deadline 0.1s\n    return 0.0\n  }}\n  main {{ }}\n}}\n")
    }

    #[test]
    fn trap_inside_fn_keeps_its_own_reason_in_any_expression() {
        for (name, site) in [
            ("let", "    let x = f3(0.1rad)\n    set elbow = guard(x, elbow)"),
            ("guard_arg", "    set elbow = guard(f3(0.1rad), elbow)"),
            ("bin_add", "    let x = f3(0.1rad) + 0.0rad\n    set elbow = guard(x, elbow)"),
            ("cmp", "    if f3(0.1rad) > 0.0rad { print(5) }"),
            ("isfinite", "    let b = isfinite(f3(0.1rad))"),
            ("nested_call", "    let x = f3(f3(0.1rad))"),
        ] {
            let out = run_source(&d57_trap_prog(site), 1, &HashMap::new(), &HashMap::new());
            assert_eq!(out.outcome, "trap", "D57 {name}: {out:?}");
            assert_eq!(out.trap.as_deref(), Some("line 7: to_int failed for 0.5"),
                "D57 {name}: the first trap's reason and line must be kept: {out:?}");
            assert!(!out.motors.contains_key("elbow"), "D57 {name}: no motor after trap: {out:?}");
        }
    }

    // D69 review (pre-existing since D38.2): `guard` wrote the AI origin
    // onto the joint at guard time, so guarding a plain value after an AI
    // one cleared it before the AI value was set. The joint then held the
    // AI value but read back as plain, and that value could drive another
    // joint. Both the interpreter and the compiled binary must refuse it.
    const ORIGIN_LAUNDER: &str = "hun 0\nrobot r {\n  joints: shoulder: rad, elbow: rad\n  limits: shoulder: -3.0rad..3.0rad, elbow: -3.0rad..3.0rad\n  hold: keep\n  fn drive(x: rad) -> rad {\n    set elbow = guard(x, elbow)\n    return 0.0rad\n  }\n  reflex c() -> rad { deadline 0.5s\n    if present(proposal_shoulder) {\n      let g1 = guard(unwrap_untrusted(proposal_shoulder), shoulder)\n      let g2 = guard(0.1rad, shoulder)\n      set shoulder = g1\n      if present(shoulder) {\n        let _v = drive(shoulder)\n      }\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.5s\n    propose shoulder = ai(\"x\")\n    return 0.0 }\n  main { print(1) }\n}\n";

    // D89 (owner-approved 2026-12-20): ORIGIN_LAUNDER drives elbow from
    // shoulder's readback under present(proposal_shoulder), so the compile
    // gate now refuses it. The two tests below check that refusal, then run
    // the same program without the gate, so the run-time origin check (the
    // backstop behind the gate) keeps its exact assertions.
    fn run_ungated(src: &str, rounds: usize, ai: &HashMap<String, f64>) -> Outcome {
        let prog = parse(src).expect("parse");
        let mut interp = Interp::new(&prog.robot);
        for (k, v) in ai {
            interp.sensors.insert(format!("ai:{k}"), *v);
        }
        interp.run_main();
        for _ in 0..rounds {
            if !interp.alive {
                break;
            }
            interp.run_round();
        }
        let unit = |j: &str| prog.robot.joints.iter().find(|(n, _)| n == j).map(|(_, u)| u.clone()).unwrap_or_default();
        Outcome {
            outcome: (if !interp.alive { "trap" } else if interp.rejects > 0 { "reject" } else { "ok" }).into(),
            lines: interp.out.clone(),
            motors: interp.motors_ref().iter().map(|(j, v)| (j.clone(), format!("{v:.2}{}", unit(j)))).collect(),
            motors_exact: interp.motors_ref().iter().map(|(j, v)| (j.clone(), format_exact(*v, &unit(j)))).collect(),
            reject_reasons: interp.reject_reasons.clone(),
            joint_order: prog.robot.joints.iter().map(|(n, _)| n.clone()).collect(),
            rejects: interp.rejects,
            overruns: interp.overruns,
            think_overruns: interp.think_overruns,
            reflex_overruns: interp.reflex_overruns,
            deadline_miss: interp.deadline_miss.clone(),
            trap: interp.trap_msg.clone(),
            hold: interp.hold_log.clone(),
            error: None,
        }
    }

    fn assert_d89_refused(src: &str, ai: &HashMap<String, f64>) {
        let out = run_source(src, 1, ai, &HashMap::new());
        assert_eq!(out.outcome, "compile_error", "D89: the gate must refuse it: {out:?}");
        let err = out.error.clone().unwrap_or_default();
        assert!(err.contains("D89") && err.contains("'elbow'") && err.contains("'shoulder'"), "{err}");
        assert!(out.motors.is_empty(), "{out:?}");
    }

    // Same cause, second path: the first set is AI, a second plain set in
    // the same round is rejected (first command wins). The joint still
    // holds the AI value, so it must still read back as AI.
    #[test]
    fn rejected_second_set_does_not_clear_the_ai_origin() {
        let src = ORIGIN_LAUNDER.replace("      let g2 = guard(0.1rad, shoulder)\n      set shoulder = g1\n", "      set shoulder = g1\n      set shoulder = guard(0.1rad, shoulder)\n");
        assert_ne!(src, ORIGIN_LAUNDER);
        let ai: HashMap<String, f64> = [("shoulder".to_string(), 0.7)].into_iter().collect();
        // D89 (owner-approved 2026-12-20): refused at compile time; the
        // run-time check is exercised without the gate.
        assert_d89_refused(&src, &ai);
        let out = run_ungated(&src, 1, &ai);
        assert_eq!(out.motors.get("shoulder").map(String::as_str), Some("0.70rad"), "{out:?}");
        assert_ne!(out.motors.get("elbow").map(String::as_str), Some("0.70rad"), "shoulder's AI value drove elbow: {out:?}");
        assert!(out.reject_reasons.iter().any(|r| r.contains("another joint's AI origin")), "{:?}", out.reject_reasons);
    }

    #[test]
    fn ai_origin_is_not_lost_by_guarding_a_plain_value_before_set() {
        let ai: HashMap<String, f64> = [("shoulder".to_string(), 0.7)].into_iter().collect();
        // D89 (owner-approved 2026-12-20): refused at compile time; the
        // run-time check is exercised without the gate, and the compiled
        // half below still transpiles the HIR directly.
        assert_d89_refused(ORIGIN_LAUNDER, &ai);
        let out = run_ungated(ORIGIN_LAUNDER, 1, &ai);
        assert_eq!(out.motors.get("shoulder").map(String::as_str), Some("0.70rad"), "{out:?}");
        assert_ne!(out.motors.get("elbow").map(String::as_str), Some("0.70rad"), "shoulder's AI value drove elbow: {out:?}");
        assert!(out.reject_reasons.iter().any(|r| r.contains("another joint's AI origin")), "{:?}", out.reject_reasons);

        let prog = parser::parse(ORIGIN_LAUNDER).expect("parse");
        let rs = codegen::transpile(&hir::lower(&prog.robot)).expect("transpile");
        let dir = TestTmp::new("hun-d69o");
        std::fs::create_dir_all(&dir).unwrap();
        let rsf = dir.join("o.rs");
        let bin = dir.join(if cfg!(windows) { "o.exe" } else { "o" });
        let hunf = dir.join("o.hun");
        std::fs::write(&rsf, rs).unwrap();
        std::fs::write(&hunf, ORIGIN_LAUNDER).unwrap();
        let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "rustc".to_string());
        let r = std::process::Command::new(&rustc).arg("-O").arg(&rsf).arg("-o").arg(&bin).output().expect("rustc");
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
        let run = std::process::Command::new(&bin).arg(&hunf).arg("--rounds").arg("1").arg("--ai").arg("shoulder=0.7").arg("--json").output().expect("run compiled");
        let text = String::from_utf8_lossy(&run.stdout);
        assert!(text.contains("another joint's AI origin"), "compiled must refuse it too: {text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // (b) `--compile` emitted nested i32 arithmetic as
    // `ctx.i32_op(.., ctx.i32_op(..))`, two live &mut borrows of ctx:
    // rustc E0499, so every program with an i32 expression like
    // `(0 - (2 + n))` failed to build (74 of 200 generated programs,
    // seed 20261218, first wide run). The interpreter ran them fine.
    #[test]
    fn compiled_nested_i32_arithmetic_builds() {
        let src = "hun 0\nrobot r {\n  joints: elbow: rad\n  limits: elbow: -2.5rad..2.5rad\n  fn g(n: i32) -> i32 {\n    n = (0 - (2 + n))\n    return (n * (n - 1)) + (3 * (1 + 1))\n  }\n  reflex control() -> rad { deadline 0.002s return 0.0rad }\n  think plan() -> dimensionless { deadline 0.1s return 0.0 }\n  main {\n    print(g(3))\n    print((1 + (2 * (3 - 4))))\n  }\n}\n";
        let out = run_source(src, 0, &HashMap::new(), &HashMap::new());
        assert_eq!(out.lines, vec!["36", "-1"], "{out:?}");
        let prog = parser::parse(src).expect("parse");
        let rs = codegen::transpile(&hir::lower(&prog.robot)).expect("transpile");
        let dir = TestTmp::new("hun-d57");
        std::fs::create_dir_all(&dir).unwrap();
        let rsf = dir.join("d57.rs");
        let bin = dir.join(if cfg!(windows) { "d57.exe" } else { "d57" });
        let hunf = dir.join("d57.hun");
        std::fs::write(&rsf, rs).unwrap();
        std::fs::write(&hunf, src).unwrap();
        let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "rustc".to_string());
        let r = std::process::Command::new(&rustc).arg("-O").arg(&rsf).arg("-o").arg(&bin).output().expect("rustc");
        assert!(r.status.success(), "transpiled nested i32 arithmetic must build: {}", String::from_utf8_lossy(&r.stderr));
        let run = std::process::Command::new(&bin).arg(&hunf).arg("--rounds").arg("0").output().expect("run compiled");
        let text = String::from_utf8_lossy(&run.stdout);
        let lines: Vec<&str> = text.lines().take(2).collect();
        assert_eq!(lines, vec!["36", "-1"], "compiled output must equal the interpreter: {text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // D75: `min_period:` is measured from the release of the previous
    // step's commands (the end of the step that ran) to the start of the
    // next step. These tests script HUN's clock, so they need no sleeps:
    // a step that runs reads the clock at its start (unless it is the first
    // step, which is never checked) and at its release; a step refused as
    // too early reads it once; a locked step not at all. The scripted readings are milliseconds after an arbitrary base.
    // ---- temporary files ----------------------------------------------
    // Unit tests that build and run a `--compile` binary keep it in a fresh
    // directory under `<target>/tmp`, never in the system temp dir: some
    // antivirus tools block executables that are run from %TEMP%. Cargo
    // sets CARGO_TARGET_TMPDIR only for integration tests, so here the same
    // directory is found from this test binary's path: the nearest ancestor
    // that holds Cargo's `CACHEDIR.TAG` is the target dir. Not finding one
    // is an error, not a fallback. The directory is unique per process and per call and is
    // removed on drop, also when a test panics and unwinds.
    struct TestTmp {
        root: std::path::PathBuf,
    }

    impl TestTmp {
        fn new(tag: &str) -> TestTmp {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let exe = std::env::current_exe().expect("path of the test binary");
            let target = exe.ancestors().skip(1).find(|d| d.join("CACHEDIR.TAG").is_file()).unwrap_or_else(|| {
                panic!("no Cargo target dir (with CACHEDIR.TAG) above the test binary {}; cannot find <target>/tmp", exe.display())
            });
            let base = target.join("tmp");
            std::fs::create_dir_all(&base).unwrap_or_else(|e| panic!("cannot create {}: {e}", base.display()));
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

    impl AsRef<std::path::Path> for TestTmp {
        fn as_ref(&self) -> &std::path::Path {
            &self.root
        }
    }

    impl Drop for TestTmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    mod release_clock {
        use super::*;
        use std::time::Duration;

        const MP_10MS: &str = "  min_period: 0.01s\n";

        fn ms(v: f64) -> Duration {
            Duration::from_nanos((v * 1e6).round() as u64)
        }

        fn script(core: &mut SessionCore, readings: &[Duration]) {
            core.clock = SessionClock::Scripted { base: std::time::Instant::now(), readings: readings.iter().copied().collect() };
        }

        fn readings_left(core: &SessionCore) -> usize {
            match &core.clock {
                SessionClock::Scripted { readings, .. } => readings.len(),
                SessionClock::System => panic!("clock not scripted"),
            }
        }

        /// One step proposing `v` for the shoulder: (outcome, reasons).
        fn go(core: &mut SessionCore, v: f64) -> (String, Vec<String>) {
            let mut ai = HashMap::new();
            ai.insert("shoulder".to_string(), v);
            let (out, _) = core.step(&ai, &HashMap::new(), false);
            (out.outcome, out.reject_reasons)
        }

        fn too_early(r: &(String, Vec<String>)) -> bool {
            r.0 == "reject" && r.1.iter().any(|x| x.contains("step too early"))
        }

        fn ran_ok(r: &(String, Vec<String>)) -> bool {
            r.0 == "ok"
        }

        fn inline<F>(f: F)
        where
            F: for<'p> FnOnce(SessionCore<'p>) + Send,
        {
            run_session_inline(&d67_src(MP_10MS), &HashMap::new(), f).expect("opens");
        }

        #[test]
        fn fast_step_then_a_step_min_period_after_its_release_runs() {
            inline(|mut core| {
                script(&mut core, &[ms(1.0), ms(11.0), ms(12.0)]);
                assert!(ran_ok(&go(&mut core, 0.1)));
                let second = go(&mut core, 0.2);
                assert!(ran_ok(&second), "10 ms after the release must run: {second:?}");
                assert_eq!(readings_left(&core), 0);
            });
        }

        // The phase 1b gap: a step that took 25 ms used to let the next one
        // through at once, because the clock counted from its start.
        #[test]
        fn slow_step_delays_the_next_step_until_min_period_after_its_release() {
            inline(|mut core| {
                // Step 2 starts at 11 and releases at 36: it took 25 ms.
                script(&mut core, &[ms(1.0), ms(11.0), ms(36.0), ms(37.0), ms(46.0), ms(47.0)]);
                assert!(ran_ok(&go(&mut core, 0.1)));
                assert!(ran_ok(&go(&mut core, 0.15)));
                let soon = go(&mut core, 0.2);
                assert!(too_early(&soon), "1 ms after a slow step's release must be refused: {soon:?}");
                assert!(soon.1[0].contains("1.000 ms"), "{soon:?}");
                assert!(ran_ok(&go(&mut core, 0.2)), "10 ms after the release runs");
                assert_eq!(readings_left(&core), 0);
            });
        }

        #[test]
        fn rapid_submissions_are_refused_and_do_not_move_the_release_time() {
            inline(|mut core| {
                script(&mut core, &[ms(1.0), ms(1.001), ms(2.0), ms(5.0), ms(10.999), ms(11.0), ms(12.0)]);
                assert!(ran_ok(&go(&mut core, 0.1)));
                for i in 0..4 {
                    let r = go(&mut core, 0.2);
                    assert!(too_early(&r), "rapid step {i}: {r:?}");
                }
                assert!(ran_ok(&go(&mut core, 0.2)), "refused steps did not restart the clock");
                assert_eq!(readings_left(&core), 0);
            });
        }

        #[test]
        fn consecutive_slow_steps_each_wait_for_the_previous_release() {
            inline(|mut core| {
                script(&mut core, &[ms(20.0), ms(30.0), ms(50.0), ms(51.0), ms(60.0), ms(80.0), ms(89.0), ms(90.0), ms(91.0)]);
                assert!(ran_ok(&go(&mut core, 0.1)));
                assert!(ran_ok(&go(&mut core, 0.2)), "30 - 20 = 10 ms");
                assert!(too_early(&go(&mut core, 0.3)), "51 - 50 = 1 ms");
                assert!(ran_ok(&go(&mut core, 0.3)), "60 - 50 = 10 ms");
                assert!(too_early(&go(&mut core, 0.4)), "89 - 80 = 9 ms");
                assert!(ran_ok(&go(&mut core, 0.4)), "90 - 80 = 10 ms");
                assert_eq!(readings_left(&core), 0);
            });
        }

        #[test]
        fn first_step_after_open_is_not_checked() {
            inline(|mut core| {
                script(&mut core, &[ms(0.5)]);
                assert!(ran_ok(&go(&mut core, 0.1)));
                assert_eq!(readings_left(&core), 0);
            });
        }

        // A step that ran counts as a release even when the guard refused
        // its command: a refused command still sets what the motors hold
        // (and `hold: zero` would command 0), so it is a release too.
        #[test]
        fn a_step_whose_command_the_guard_refused_still_starts_the_clock() {
            inline(|mut core| {
                script(&mut core, &[ms(1.0), ms(5.0), ms(11.0), ms(12.0)]);
                let refused = go(&mut core, 100.0);
                assert_eq!(refused.0, "reject", "{refused:?}");
                assert!(!too_early(&refused));
                assert!(too_early(&go(&mut core, 0.1)), "5 - 1 = 4 ms after a refused command");
                assert!(ran_ok(&go(&mut core, 0.1)));
                assert_eq!(readings_left(&core), 0);
            });
        }

        // Reopening replaces the safety state but drives the same motors, so
        // it keeps the last release: its first step waits for min_period
        // like any other (owner's choice, 2026-12-19).
        #[test]
        fn reopen_keeps_the_release_so_its_first_step_waits_for_min_period() {
            inline(|mut core| {
                script(&mut core, &[ms(1.0), ms(3.0), ms(11.0), ms(12.0)]);
                assert!(ran_ok(&go(&mut core, 0.1)));
                core.reopen(&HashMap::new()).expect("reopens");
                let r = go(&mut core, 0.2);
                assert!(too_early(&r) && r.1[0].contains("2.000 ms"), "first step after reopen, 2 ms after the release: {r:?}");
                assert!(ran_ok(&go(&mut core, 0.2)), "11 - 1 = 10 ms after the release");
                assert_eq!(readings_left(&core), 0, "reopen keeps the clock source");
            });
        }

        // A refused reopen changes nothing, the clock included.
        #[test]
        fn a_refused_reopen_keeps_the_release_too() {
            run_session_inline(&d67_src(MP_10MS).replace("  limits: shoulder: -3.0rad..3.0rad\n", "  limits: shoulder: -3.0rad..3.0rad\n  ratelimits: shoulder: 1.0rad\n"),
                &[("shoulder".to_string(), 0.0)].into_iter().collect(), |mut core| {
                script(&mut core, &[ms(1.0), ms(3.0)]);
                assert!(ran_ok(&go(&mut core, 0.1)));
                assert!(core.reopen(&HashMap::new()).is_err(), "a ratelimited joint needs a seed");
                assert!(too_early(&go(&mut core, 0.2)));
                assert_eq!(readings_left(&core), 0);
            })
            .expect("opens");
        }

        #[test]
        fn a_locked_session_reads_no_clock() {
            inline(|mut core| {
                // One spare reading: a read on the panicking or locked path
                // would take it (a read with none left would panic inside
                // the step's catch_unwind and look like the trap itself).
                script(&mut core, &[ms(1.0), ms(99.0)]);
                assert!(ran_ok(&go(&mut core, 0.1)));
                core.panic_next_step = true;
                assert_eq!(go(&mut core, 0.2).0, "trap");
                assert_eq!(go(&mut core, 0.2).0, "trap");
                assert_eq!(readings_left(&core), 1, "the spare reading is still there");
            });
        }

        #[test]
        fn boundary_is_exact_to_the_nanosecond() {
            inline(|mut core| {
                let one_ns = Duration::from_nanos(1);
                script(&mut core, &[ms(1.0), ms(11.0) - one_ns, ms(11.0), ms(12.0)]);
                assert!(ran_ok(&go(&mut core, 0.1)));
                assert!(too_early(&go(&mut core, 0.2)), "1 ns short of min_period");
                assert!(ran_ok(&go(&mut core, 0.2)), "exactly min_period runs");
                assert_eq!(readings_left(&core), 0);
            });
        }

        #[test]
        fn a_start_reading_before_the_release_counts_as_no_time() {
            inline(|mut core| {
                script(&mut core, &[ms(5.0), ms(3.0)]);
                assert!(ran_ok(&go(&mut core, 0.1)));
                let r = go(&mut core, 0.2);
                assert!(too_early(&r), "{r:?}");
                assert!(r.1[0].contains("0.000 ms"), "{r:?}");
                assert_eq!(readings_left(&core), 0);
            });
        }

        fn at(core: &SessionCore, v: f64) -> std::time::Instant {
            match &core.clock {
                SessionClock::Scripted { base, .. } => *base + ms(v),
                SessionClock::System => panic!("clock not scripted"),
            }
        }

        // Worker mode: the report reaches the host's thread later than the
        // worker finished the round (a channel hop, and the host thread may
        // wait for a CPU). The release is the later of the two, so a late
        // delivery cannot shorten the next interval.
        #[test]
        fn a_late_delivery_to_the_host_moves_the_release_later() {
            inline(|mut core| {
                script(&mut core, &[ms(1.0), ms(25.0), ms(30.0), ms(31.0)]);
                assert!(ran_ok(&go(&mut core, 0.1)), "released at 1 ms on the worker");
                let t = at(&core, 20.0);
                core.note_delivered(t);
                let r = go(&mut core, 0.2);
                assert!(too_early(&r), "25 ms is 24 ms after the worker's release but 5 ms after the delivery: {r:?}");
                assert!(r.1[0].contains("5.000 ms"), "{r:?}");
                assert!(ran_ok(&go(&mut core, 0.2)), "30 - 20 = 10 ms after the delivery");
                assert_eq!(readings_left(&core), 0);
            });
        }

        // Inline mode: `InlineController::step` builds the report after the
        // round and marks the release when it returns it.
        #[test]
        fn inline_hand_back_after_the_report_is_built_is_the_release() {
            inline(|mut core| {
                script(&mut core, &[ms(1.0), ms(20.0), ms(25.0), ms(30.0), ms(31.0)]);
                assert!(ran_ok(&go(&mut core, 0.1)));
                core.mark_delivered_now();
                let r = go(&mut core, 0.2);
                assert!(too_early(&r) && r.1[0].contains("5.000 ms"), "{r:?}");
                core.mark_delivered_now();
                assert!(ran_ok(&go(&mut core, 0.2)), "a refused step's hand-back is not a release: 30 - 20 = 10 ms");
                assert_eq!(readings_left(&core), 0);
            });
        }

        #[test]
        fn an_earlier_delivery_reading_does_not_move_the_release_back() {
            inline(|mut core| {
                script(&mut core, &[ms(5.0), ms(14.0)]);
                assert!(ran_ok(&go(&mut core, 0.1)));
                let t = at(&core, 2.0);
                core.note_delivered(t);
                assert!(too_early(&go(&mut core, 0.2)), "14 - 5 = 9 ms after the release");
                assert_eq!(readings_left(&core), 0);
            });
        }

        // The delivery of a step refused as too early is not a release.
        #[test]
        fn the_delivery_of_a_refused_early_step_does_not_move_the_release() {
            inline(|mut core| {
                script(&mut core, &[ms(1.0), ms(2.0), ms(11.0), ms(12.0)]);
                assert!(ran_ok(&go(&mut core, 0.1)));
                assert!(too_early(&go(&mut core, 0.2)));
                let t = at(&core, 3.0);
                core.note_delivered(t);
                assert!(ran_ok(&go(&mut core, 0.2)), "11 - 1 = 10 ms after the last release");
                assert_eq!(readings_left(&core), 0);
            });
        }

        #[test]
        fn min_period_converts_to_at_least_one_nanosecond() {
            assert_eq!(min_period_duration(0.0015), Duration::from_micros(1500));
            assert_eq!(min_period_duration(3600.0), Duration::from_secs(3600));
            assert_eq!(min_period_duration(1e-12), Duration::from_nanos(1), "never rounds down to no check");
        }
    }
}
