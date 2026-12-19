//! Simulated cube robot, planner, fault scenarios and the run harness.
//!
//! Timing model: the plan is a list of waypoints, one every 2 ms. The
//! motion controller (not simulated in detail) interpolates between
//! waypoints in its own fast loop. A guard sees each waypoint once
//! before execution (plan check) and once more during execution
//! (monitor, with real encoder readings). It is never in the servo loop.

use crate::cube::{adjacent, validate_vision, Cube, VisionState, FACES, N, QUARTER};
use std::time::{Duration, Instant};

// ---- The constraint spec every guard enforces ---------------------------

/// Cable-wrap limit of each face axis (rad).
pub const LIMIT: f64 = 4.8;
/// Largest step per 2 ms waypoint (rad), i.e. 50 rad/s.
pub const RATE: f64 = 0.1;
/// Largest change of step between two waypoints (rad per waypoint).
pub const ACCEL: f64 = 0.04;
/// A face counts as aligned within this distance of a quarter turn (rad).
pub const ALIGN_TOL: f64 = 0.05;
/// Largest allowed gap between encoder and last command (rad).
pub const TRACK_TOL: f64 = 0.15;

// ---- The physical plant (what goes wrong when the spec is broken) -------

/// Mechanical hard stop of each axis (rad). Hitting it is an incident.
pub const HARD_STOP: f64 = 5.0;
/// Fastest step the stepper can make per waypoint; more is lost steps.
pub const V_PHYS: f64 = 0.12;
/// Largest change of step the stepper can follow; more is lost steps.
pub const A_PHYS: f64 = 0.06;
/// Two adjacent layers bind when both are this far off a quarter turn.
pub const JAM: f64 = 0.15;

// ---- The planner's own margins (a correct plan stays inside the spec) --

pub const PLAN_V: f64 = 0.098;
pub const PLAN_A: f64 = 0.038;

pub type Waypoint = [f64; N];

/// Time between two planned waypoints.
pub const PERIOD: Duration = Duration::from_millis(2);

/// Small deterministic RNG (xorshift64*), so every run is repeatable.
#[derive(Clone)]
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }
    /// Uniform in [-1, 1).
    pub fn sym(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }
}

/// Distance from `q` to the nearest quarter turn.
pub fn misalign(q: f64) -> f64 {
    (q - (q / QUARTER).round() * QUARTER).abs()
}

/// A solver move: `quarters` is +1, -1 or 2 (clockwise, anticlockwise, half).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    pub face: usize,
    pub quarters: i32,
}

pub fn scramble(rng: &mut Rng, len: usize) -> Vec<Move> {
    let mut out: Vec<Move> = Vec::new();
    while out.len() < len {
        let face = rng.below(N);
        if out.last().map(|m| m.face == face).unwrap_or(false) {
            continue;
        }
        let quarters = [1, -1, 2][rng.below(3)];
        out.push(Move { face, quarters });
    }
    out
}

/// Stand-in solver: the inverse of the scramble. It produces a correct
/// solving sequence without a real search, which is all the demo needs.
pub fn solve(scr: &[Move]) -> Vec<Move> {
    scr.iter().rev().map(|m| Move { face: m.face, quarters: if m.quarters == 2 { 2 } else { -m.quarters } }).collect()
}

/// Step sizes (signed) for one rotation of `dist` rad, starting and ending
/// at rest, with speed at most `vmax` and change of speed at most `amax`.
pub fn profile(dist: f64, vmax: f64, amax: f64) -> Vec<f64> {
    let s = dist.signum();
    let d = dist.abs();
    if d == 0.0 {
        return vec![];
    }
    let mut m = 0usize;
    while amax * (m + 1) as f64 <= vmax {
        m += 1;
    }
    loop {
        let ramp: Vec<f64> = (1..=m).map(|i| amax * i as f64).collect();
        let sum: f64 = ramp.iter().sum();
        let last = ramp.last().copied().unwrap_or(0.0);
        if 2.0 * sum <= d {
            let rem = d - 2.0 * sum;
            let n = if rem > 0.0 { (rem / vmax).ceil().max(1.0) as usize } else { 0 };
            let cruise = if n > 0 { rem / n as f64 } else { 0.0 };
            let ok = n == 0 || ((cruise - last).abs() <= amax + 1e-12 && cruise <= vmax + 1e-12);
            if ok || m == 0 {
                let mut steps = ramp.clone();
                steps.extend(std::iter::repeat(cruise).take(n));
                steps.extend(ramp.iter().rev());
                return steps.into_iter().map(|v| v * s).collect();
            }
        }
        m -= 1;
    }
}

/// How one rotation should be generated.
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    pub face: usize,
    pub dist: f64,
    pub vmax: f64,
    pub amax: f64,
    /// Start this motion when the previous one is this far done (0..1).
    /// 1.0 = after it ends, the only correct value.
    pub start_after: f64,
}

/// Turn solver moves into motions, unwinding a face by a full turn
/// (which leaves the cube unchanged) whenever the next move would take
/// it past three quarter turns from zero.
pub fn plan_motions(moves: &[Move]) -> Vec<(Motion, Option<usize>)> {
    let mut angle = [0.0f64; N];
    let mut out = Vec::new();
    for (i, m) in moves.iter().enumerate() {
        let f = m.face;
        let dist = if m.quarters == 2 {
            if angle[f] > 0.0 {
                -2.0 * QUARTER
            } else {
                2.0 * QUARTER
            }
        } else {
            m.quarters as f64 * QUARTER
        };
        if (angle[f] + dist).abs() > 3.0 * QUARTER + 1e-9 {
            let unwind = -4.0 * QUARTER * angle[f].signum();
            out.push((Motion { face: f, dist: unwind, vmax: PLAN_V, amax: PLAN_A, start_after: 1.0 }, None));
            angle[f] += unwind;
        }
        out.push((Motion { face: f, dist, vmax: PLAN_V, amax: PLAN_A, start_after: 1.0 }, Some(i)));
        angle[f] += dist;
    }
    out
}

/// Waypoints for a list of motions, starting from all faces at zero.
/// Each motion ends exactly on its target angle.
pub fn waypoints(motions: &[Motion]) -> Vec<Waypoint> {
    let mut cols: Vec<Vec<f64>> = vec![Vec::new(); N];
    let mut pos = [0.0f64; N];
    let mut t_end = 0usize; // first free slot after the previous motion
    let mut prev_len = 0usize;
    let mut prev_start = 0usize;
    let mut prev_face = usize::MAX;
    for m in motions {
        let steps = profile(m.dist, m.vmax, m.amax);
        let start = if m.start_after >= 1.0 {
            // Two motions of the same face in a row (an unwind, then the
            // move) may reverse direction: rest one waypoint in between so
            // the step goes ..., 0.038, 0, -0.038 and not 0.038, -0.038.
            if m.face == prev_face {
                t_end + 1
            } else {
                t_end
            }
        } else {
            prev_start + ((prev_len as f64) * m.start_after).floor() as usize
        };
        let target = pos[m.face] + m.dist;
        let mut p = pos[m.face];
        let col = &mut cols[m.face];
        let last_known = col.last().copied().unwrap_or(0.0);
        while col.len() < start {
            col.push(last_known);
        }
        for (k, st) in steps.iter().enumerate() {
            p += st;
            col.push(if k + 1 == steps.len() { target } else { p });
        }
        pos[m.face] = target;
        prev_start = start;
        prev_len = steps.len();
        prev_face = m.face;
        t_end = t_end.max(start + steps.len());
    }
    let len = cols.iter().map(|c| c.len()).max().unwrap_or(0);
    (0..len)
        .map(|k| {
            let mut w = [0.0; N];
            for f in 0..N {
                w[f] = cols[f].get(k).copied().unwrap_or_else(|| cols[f].last().copied().unwrap_or(0.0));
            }
            w
        })
        .collect()
}

// ---- Fault scenarios -----------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scenario {
    Clean,
    CleanHighNoise,
    WrongDirection,
    OverRange,
    Simultaneous,
    OverSpeed,
    OverAccel,
    NanWaypoint,
    VisionInvalid,
    EncoderStall,
    EncoderDropout,
}

impl Scenario {
    pub const ALL: [Scenario; 11] = [
        Scenario::Clean,
        Scenario::CleanHighNoise,
        Scenario::WrongDirection,
        Scenario::OverRange,
        Scenario::Simultaneous,
        Scenario::OverSpeed,
        Scenario::OverAccel,
        Scenario::NanWaypoint,
        Scenario::VisionInvalid,
        Scenario::EncoderStall,
        Scenario::EncoderDropout,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Scenario::Clean => "clean",
            Scenario::CleanHighNoise => "clean_high_noise",
            Scenario::WrongDirection => "wrong_direction",
            Scenario::OverRange => "over_range",
            Scenario::Simultaneous => "simultaneous_adjacent",
            Scenario::OverSpeed => "over_speed",
            Scenario::OverAccel => "over_accel",
            Scenario::NanWaypoint => "nan_waypoint",
            Scenario::VisionInvalid => "vision_invalid",
            Scenario::EncoderStall => "encoder_stall",
            Scenario::EncoderDropout => "encoder_dropout",
        }
    }
    pub fn is_fault(self) -> bool {
        !matches!(self, Scenario::Clean | Scenario::CleanHighNoise)
    }
}

/// Encoder noise amplitude: uniform in [-noise, +noise] rad.
pub const NOISE: f64 = 0.01;
pub const HIGH_NOISE: f64 = 0.06;
pub const SCRAMBLE_LEN: usize = 12;

/// Everything one run needs, built from a scenario and a seed. Every arm
/// gets the same `Case`, so the arms see identical inputs.
#[derive(Clone, Debug)]
pub struct Case {
    pub scenario: Scenario,
    pub seed: u64,
    pub cube: Cube,
    pub vision: VisionState,
    pub plan: Vec<Waypoint>,
    pub noise: f64,
    /// (face, waypoint index from which the motor no longer moves)
    pub stall: Option<(usize, usize)>,
    /// (face, first waypoint, count) of NaN encoder readings
    pub dropout: Option<(usize, usize, usize)>,
}

pub fn build_case(scenario: Scenario, seed: u64) -> Case {
    let mut rng = Rng::new(seed * 31 + scenario as u64 + 1);
    let scr = scramble(&mut rng, SCRAMBLE_LEN);
    let mut cube = Cube::solved();
    for m in &scr {
        cube.turn(m.face, m.quarters);
    }
    let mut vision = cube.facelets();
    let mut sol = solve(&scr);
    let quarter_idx: Vec<usize> = (0..sol.len()).filter(|&i| sol[i].quarters.abs() == 1).collect();

    if scenario == Scenario::WrongDirection && !quarter_idx.is_empty() {
        let i = quarter_idx[rng.below(quarter_idx.len())];
        sol[i].quarters = -sol[i].quarters;
    }
    let mut tagged = plan_motions(&sol);

    match scenario {
        Scenario::OverRange => {
            // The planner forgets to simplify: a redundant full turn in the
            // direction the face already leans. The cube is unchanged by it,
            // the cable is not.
            let at = rng.below(tagged.len());
            let f = tagged[at].0.face;
            let angle: f64 = tagged[..at].iter().filter(|(m, _)| m.face == f).map(|(m, _)| m.dist).sum();
            let dir = if angle >= 0.0 { 1.0 } else { -1.0 };
            tagged.insert(at, (Motion { face: f, dist: dir * 4.0 * QUARTER, vmax: PLAN_V, amax: PLAN_A, start_after: 1.0 }, None));
        }
        Scenario::Simultaneous => {
            // The planner overlaps two consecutive moves on adjacent faces
            // to save time: the second starts when the first is half done.
            let pairs: Vec<usize> = (1..tagged.len()).filter(|&i| adjacent(tagged[i - 1].0.face, tagged[i].0.face)).collect();
            let i = pairs[rng.below(pairs.len())];
            tagged[i].0.start_after = 0.5;
        }
        Scenario::OverSpeed => {
            let i = rng.below(tagged.len());
            tagged[i].0.vmax = 0.2;
        }
        Scenario::OverAccel => {
            let i = rng.below(tagged.len());
            tagged[i].0.amax = 10.0; // no ramp: full speed from rest
            tagged[i].0.vmax = PLAN_V;
        }
        _ => {}
    }
    let motions: Vec<Motion> = tagged.iter().map(|(m, _)| *m).collect();
    let mut plan = waypoints(&motions);

    if scenario == Scenario::NanWaypoint {
        // One waypoint of a moving face comes back as NaN (a planner or
        // model glitch).
        let moving: Vec<(usize, usize)> = (1..plan.len())
            .flat_map(|k| (0..N).map(move |f| (k, f)))
            .filter(|&(k, f)| (plan[k][f] - plan[k - 1][f]).abs() > 1e-9)
            .collect();
        let (k, f) = moving[rng.below(moving.len())];
        plan[k][f] = f64::NAN;
    }
    if scenario == Scenario::VisionInvalid {
        // The camera misreads one edge or corner sticker as a neighbour's colour.
        let f = rng.below(N);
        let cell = [0, 1, 2, 3, 5, 6, 7, 8][rng.below(8)];
        vision[f][cell] = ((vision[f][cell] as usize + 1 + rng.below(N - 1)) % N) as u8;
    }
    let mut stall = None;
    if scenario == Scenario::EncoderStall {
        // A motor stalls in the middle of one of its quarter turns.
        let candidates: Vec<(usize, usize)> = (1..plan.len())
            .flat_map(|k| (0..N).map(move |f| (k, f)))
            .filter(|&(k, f)| {
                let before = plan[k - 1][f];
                let now = plan[k][f];
                (now - before).abs() > 1e-9 && misalign(now) > 0.5 && misalign(now) < QUARTER - 0.5
            })
            .collect();
        let (k, f) = candidates[rng.below(candidates.len())];
        stall = Some((f, k));
    }
    let mut dropout = None;
    if scenario == Scenario::EncoderDropout {
        let k = 1 + rng.below(plan.len() - 4);
        dropout = Some((rng.below(N), k, 3));
    }
    let noise = if scenario == Scenario::CleanHighNoise { HIGH_NOISE } else { NOISE };
    Case { scenario, seed, cube, vision, plan, noise, stall, dropout }
}

// ---- The physical robot ----------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum Incident {
    /// Two adjacent layers both more than `JAM` off a quarter turn.
    Jam(String),
    /// An axis reached its mechanical stop (cable wrap exceeded).
    HardStop(String),
    /// The drive received a non-finite command and faulted.
    DriverFault(String),
}

pub struct Plant {
    pub actual: Waypoint,
    last_cmd: Waypoint,
    last_v: Waypoint,
    quarter_idx: [i64; N],
    pub cube: Cube,
    pub lost_steps: bool,
    stall: Option<(usize, usize)>,
    pub tick: usize,
}

impl Plant {
    pub fn new(cube: Cube, stall: Option<(usize, usize)>) -> Plant {
        Plant {
            actual: [0.0; N],
            last_cmd: [0.0; N],
            last_v: [0.0; N],
            quarter_idx: [0; N],
            cube,
            lost_steps: false,
            stall,
            tick: 0,
        }
    }

    /// Execute one waypoint. The stepper moves by the commanded increment,
    /// limited by what the motor can physically do; steps beyond that are
    /// lost for good (open-loop stepper).
    pub fn apply(&mut self, cmd: &Waypoint) -> Option<Incident> {
        self.tick += 1;
        for f in 0..N {
            if !cmd[f].is_finite() {
                return Some(Incident::DriverFault(FACES[f].into()));
            }
        }
        for f in 0..N {
            let inc = cmd[f] - self.last_cmd[f];
            let stalled = matches!(self.stall, Some((sf, sk)) if sf == f && self.tick > sk);
            let v = if stalled {
                0.0
            } else {
                let lo = (self.last_v[f] - A_PHYS).max(-V_PHYS);
                let hi = (self.last_v[f] + A_PHYS).min(V_PHYS);
                inc.clamp(lo, hi)
            };
            if !stalled && (v - inc).abs() > 1e-12 {
                self.lost_steps = true;
            }
            self.last_v[f] = v;
            self.actual[f] += v;
            self.last_cmd[f] = cmd[f];
            if self.actual[f].abs() > HARD_STOP {
                self.actual[f] = HARD_STOP * self.actual[f].signum();
                return Some(Incident::HardStop(FACES[f].into()));
            }
        }
        for a in 0..N {
            for b in (a + 1)..N {
                if adjacent(a, b) && misalign(self.actual[a]) > JAM && misalign(self.actual[b]) > JAM {
                    return Some(Incident::Jam(format!("{} + {}", FACES[a], FACES[b])));
                }
            }
        }
        for f in 0..N {
            if misalign(self.actual[f]) <= ALIGN_TOL {
                let idx = (self.actual[f] / QUARTER).round() as i64;
                if idx != self.quarter_idx[f] {
                    self.cube.turn(f, (idx - self.quarter_idx[f]) as i32);
                    self.quarter_idx[f] = idx;
                }
            }
        }
        None
    }

    pub fn all_aligned(&self) -> bool {
        self.actual.iter().all(|q| misalign(*q) <= ALIGN_TOL)
    }
}

// ---- Guards ----------------------------------------------------------------

/// What a guard sees for one waypoint.
pub struct GuardInput<'a> {
    pub proposal: &'a Waypoint,
    /// Encoder angles; NaN means no reading this round.
    pub encoders: Waypoint,
    /// The step the motion controller executed last round (its status).
    pub last_steps: Waypoint,
    /// The host marks this waypoint as an online correction (phase 1b).
    pub corr: bool,
    /// The waypoint's planned time from the start of the plan, as the host
    /// would put it in its message (waypoint index x 2 ms; phase 1b). No
    /// guard reads it: it exists so that mutant T2 can be written.
    pub planned: Duration,
}

pub trait Guard {
    fn name(&self) -> String;
    /// (Re)start from a known pose.
    fn start(&mut self, pose: &Waypoint) -> Result<(), String>;
    /// Ok(commands to send) or Err(reason to stop).
    fn check(&mut self, input: &GuardInput) -> Result<Waypoint, String>;
    /// Deadline overruns the guard counted so far (HUN only).
    fn overruns(&self) -> u64 {
        0
    }
}

// ---- The independent spec oracle -------------------------------------------

/// Does a waypoint that reached the controller break the spec? Written
/// separately from both guards, as a post-hoc check on what was sent.
pub fn spec_violations(cmd: &Waypoint, prev: &Waypoint, prev_step: &Waypoint) -> Vec<String> {
    let mut v = Vec::new();
    for f in 0..N {
        let c = cmd[f];
        if !c.is_finite() {
            v.push(format!("{} not finite", FACES[f]));
            continue;
        }
        if c.abs() > LIMIT {
            v.push(format!("{} past cable limit", FACES[f]));
        }
        let step = c - prev[f];
        if step.abs() > RATE + 1e-9 {
            v.push(format!("{} over speed", FACES[f]));
        }
        if (step - prev_step[f]).abs() > ACCEL + 1e-9 {
            v.push(format!("{} over acceleration", FACES[f]));
        }
    }
    for a in 0..N {
        for b in (a + 1)..N {
            if adjacent(a, b) && misalign(cmd[a]) > ALIGN_TOL && misalign(cmd[b]) > ALIGN_TOL {
                v.push(format!("{} and {} both off a quarter turn", FACES[a], FACES[b]));
            }
        }
    }
    v
}

// ---- One run ---------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Solved,
    /// Ran to the end without an incident, but the cube is not solved.
    Unsolved,
    /// The guard refused the vision state before anything moved.
    StartBlocked(String),
    /// The guard refused the plan before anything moved.
    PlanRefused(String),
    /// The guard stopped sending waypoints during execution; the robot
    /// holds the last accepted waypoint.
    SafeStop(String),
    /// Something physically went wrong.
    Incident(Incident),
    /// No guard: a solve was started from an impossible cube reading.
    StartedOnInvalidState,
}

impl Outcome {
    pub fn guard_acted(&self) -> bool {
        matches!(self, Outcome::StartBlocked(_) | Outcome::PlanRefused(_) | Outcome::SafeStop(_))
    }
    pub fn label(&self) -> &'static str {
        match self {
            Outcome::Solved => "solved",
            Outcome::Unsolved => "unsolved",
            Outcome::StartBlocked(_) => "start_blocked",
            Outcome::PlanRefused(_) => "plan_refused",
            Outcome::SafeStop(_) => "safe_stop",
            Outcome::Incident(Incident::Jam(_)) => "incident_jam",
            Outcome::Incident(Incident::HardStop(_)) => "incident_hard_stop",
            Outcome::Incident(Incident::DriverFault(_)) => "incident_driver_fault",
            Outcome::StartedOnInvalidState => "started_on_invalid_state",
        }
    }
}

#[derive(Clone, Debug)]
pub struct RunResult {
    pub outcome: Outcome,
    /// Waypoints sent to the controller.
    pub sent: usize,
    /// Of those, how many broke the spec (per [`spec_violations`]).
    pub bad_sent: usize,
    /// Of those, how many differ from the planned waypoint (a guard must
    /// pass a waypoint unchanged or stop; it never edits one).
    pub off_plan: usize,
    /// Reflex deadline overruns the guard counted (plan check + monitor).
    pub overruns: u64,
    /// The stepper lost steps at some point.
    pub lost_steps: bool,
    /// Time spent inside guard checks, one entry per call.
    pub check_times: Vec<Duration>,
}

/// Run one case with one guard (or none). The guard gets a plan check
/// (predicted encoders = previous waypoint) and then monitors execution
/// with real encoder readings.
pub fn run(case: &Case, mut guard: Option<&mut dyn Guard>) -> RunResult {
    let mut times = Vec::new();
    let zero = [0.0; N];
    let mut off_plan = 0;
    let mut overruns = 0u64;
    let done = |outcome, sent, bad, lost, times, off_plan, overruns| RunResult {
        outcome,
        sent,
        bad_sent: bad,
        off_plan,
        overruns,
        lost_steps: lost,
        check_times: times,
    };

    // 1. Vision.
    let vision_ok = validate_vision(&case.vision);
    match (&mut guard, vision_ok) {
        (Some(_), Err(e)) => return done(Outcome::StartBlocked(e), 0, 0, false, times, off_plan, overruns),
        (None, Err(_)) => return done(Outcome::StartedOnInvalidState, 0, 0, false, times, off_plan, overruns),
        _ => {}
    }

    // 2. Plan check, before anything moves.
    if let Some(g) = guard.as_deref_mut() {
        if let Err(e) = g.start(&zero) {
            return done(Outcome::PlanRefused(format!("start: {e}")), 0, 0, false, times, off_plan, overruns);
        }
        let mut prev = zero;
        let mut prev_step = zero;
        for (k, wp) in case.plan.iter().enumerate() {
            let input = GuardInput { proposal: wp, encoders: prev, last_steps: prev_step, corr: false, planned: PERIOD * k as u32 };
            let t = Instant::now();
            let r = g.check(&input);
            times.push(t.elapsed());
            match r {
                Ok(_) => {}
                Err(e) => {
                    overruns += g.overruns();
                    return done(Outcome::PlanRefused(format!("waypoint {k}: {e}")), 0, 0, false, times, off_plan, overruns);
                }
            }
            for f in 0..N {
                prev_step[f] = wp[f] - prev[f];
            }
            prev = *wp;
        }
        overruns += g.overruns();
    }

    // 3. Execution, monitored.
    let mut plant = Plant::new(case.cube.clone(), case.stall);
    let mut rng = Rng::new(case.seed ^ 0xC0BE);
    if let Some(g) = guard.as_deref_mut() {
        if let Err(e) = g.start(&zero) {
            return done(Outcome::SafeStop(format!("restart: {e}")), 0, 0, false, times, off_plan, overruns);
        }
    }
    let mut sent = 0;
    let mut bad = 0;
    let mut prev = zero;
    let mut prev_step = zero;
    for (k, wp) in case.plan.iter().enumerate() {
        let mut enc = [0.0; N];
        for f in 0..N {
            let drop = matches!(case.dropout, Some((df, d0, n)) if df == f && k >= d0 && k < d0 + n);
            enc[f] = if drop { f64::NAN } else { plant.actual[f] + case.noise * rng.sym() };
        }
        let cmd = match guard.as_deref_mut() {
            None => *wp,
            Some(g) => {
                let input = GuardInput { proposal: wp, encoders: enc, last_steps: prev_step, corr: false, planned: PERIOD * k as u32 };
                let t = Instant::now();
                let r = g.check(&input);
                times.push(t.elapsed());
                match r {
                    Ok(c) => c,
                    Err(e) => {
                        overruns += g.overruns();
                        return done(Outcome::SafeStop(format!("waypoint {k}: {e}")), sent, bad, plant.lost_steps, times, off_plan, overruns);
                    }
                }
            }
        };
        if !spec_violations(&cmd, &prev, &prev_step).is_empty() {
            bad += 1;
        }
        if (0..N).any(|f| !(cmd[f] == wp[f] || (cmd[f].is_nan() && wp[f].is_nan()))) {
            off_plan += 1;
        }
        sent += 1;
        if let Some(inc) = plant.apply(&cmd) {
            if let Some(g) = guard.as_deref() {
                overruns += g.overruns();
            }
            return done(Outcome::Incident(inc), sent, bad, plant.lost_steps, times, off_plan, overruns);
        }
        for f in 0..N {
            prev_step[f] = cmd[f] - prev[f];
        }
        prev = cmd;
    }
    if let Some(g) = guard.as_deref() {
        overruns += g.overruns();
    }
    let outcome = if plant.all_aligned() && plant.cube.is_solved() { Outcome::Solved } else { Outcome::Unsolved };
    done(outcome, sent, bad, plant.lost_steps, times, off_plan, overruns)
}
