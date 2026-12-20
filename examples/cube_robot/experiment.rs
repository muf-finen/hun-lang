//! The comparison itself: arms, mutants and the summary numbers.

use crate::cube::FACES;
use crate::hun_guard::{HunGuard, InlineHunGuard, CUBE6};
use crate::rust_guard::{RustGuard, Variant};
use crate::sim::{build_case, run, Guard, Outcome, RunResult, Scenario};

use std::collections::BTreeMap;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Arm {
    NoGuard,
    RustGuard,
    Hun,
}

impl Arm {
    pub const ALL: [Arm; 3] = [Arm::NoGuard, Arm::RustGuard, Arm::Hun];
    pub fn name(self) -> &'static str {
        match self {
            Arm::NoGuard => "no_guard",
            Arm::RustGuard => "rust_guard",
            Arm::Hun => "hun",
        }
    }
}

/// Totals for one arm on one scenario.
#[derive(Clone, Debug, Default)]
pub struct Cell {
    pub runs: usize,
    pub outcomes: BTreeMap<&'static str, usize>,
    pub sent: usize,
    pub bad_sent: usize,
    pub off_plan: usize,
    pub overruns: u64,
    pub plan_len: usize,
    pub lost_steps: usize,
    pub times: Vec<Duration>,
}

impl Cell {
    pub fn add(&mut self, r: &RunResult) {
        self.runs += 1;
        *self.outcomes.entry(r.outcome.label()).or_default() += 1;
        self.sent += r.sent;
        self.bad_sent += r.bad_sent;
        self.off_plan += r.off_plan;
        self.overruns += r.overruns;
        self.lost_steps += r.lost_steps as usize;
        self.times.extend(r.check_times.iter().copied());
    }
    pub fn count(&self, label: &str) -> usize {
        self.outcomes.get(label).copied().unwrap_or(0)
    }
    /// Runs where the guard stopped the job (refused, blocked or stopped).
    pub fn guard_acted(&self) -> usize {
        self.count("start_blocked") + self.count("plan_refused") + self.count("safe_stop")
    }
    pub fn incidents(&self) -> usize {
        self.outcomes.iter().filter(|(k, _)| k.starts_with("incident")).map(|(_, v)| v).sum()
    }
}

pub fn run_arm(arm: Arm, scenario: Scenario, seed: u64) -> RunResult {
    let case = build_case(scenario, seed);
    match arm {
        Arm::NoGuard => run(&case, None),
        Arm::RustGuard => {
            let mut g = RustGuard::new(Variant::Correct);
            run(&case, Some(&mut g as &mut dyn Guard))
        }
        Arm::Hun => {
            let mut g = HunGuard::load("hun", CUBE6).expect("cube6.hun passes the gate");
            run(&case, Some(&mut g as &mut dyn Guard))
        }
    }
}

/// Run every scenario with seeds 0..seeds through every arm. With
/// `inline`, the HUN arm runs each case inside `SafetyCore::run_inline`
/// (one thread, no hop); otherwise through the worker controller.
pub fn run_all(seeds: u64, inline: bool) -> BTreeMap<(Arm, Scenario), Cell> {
    let mut out: BTreeMap<(Arm, Scenario), Cell> = BTreeMap::new();
    let core = hun_interp::safety::SafetyCore::load(CUBE6).expect("cube6.hun passes the gate");
    for &scenario in &Scenario::ALL {
        for seed in 0..seeds {
            let case = build_case(scenario, seed);
            for &arm in &Arm::ALL {
                out.entry((arm, scenario)).or_default().plan_len += case.plan.len();
                let r = match arm {
                    Arm::NoGuard => run(&case, None),
                    Arm::RustGuard => {
                        let mut g = RustGuard::new(Variant::Correct);
                        run(&case, Some(&mut g as &mut dyn Guard))
                    }
                    Arm::Hun if inline => {
                        let zero: Vec<(&str, f64)> = FACES.iter().map(|f| (*f, 0.0)).collect();
                        core.run_inline(&zero, |ctl| {
                            let mut g = InlineHunGuard::new(ctl);
                            run(&case, Some(&mut g as &mut dyn Guard))
                        })
                        .expect("cube6.hun opens at the zero pose")
                    }
                    Arm::Hun => {
                        let mut g = HunGuard::new("hun", core.clone());
                        run(&case, Some(&mut g as &mut dyn Guard))
                    }
                };
                out.entry((arm, scenario)).or_default().add(&r);
            }
        }
    }
    out
}

// ---- Side experiment: one-line mistakes in the guard itself ----------------

/// A HUN mutant: a name and the edited program source.
// One push per mutant keeps each entry a separate block to review.
#[allow(clippy::vec_init_then_push)]
pub fn hun_mutants() -> Vec<(&'static str, &'static str, String)> {
    let src = CUBE6.to_string();
    let mut out = Vec::new();
    out.push((
        "skip_guard",
        "send the AI waypoint to the motor without guard()",
        src.replacen("set up = guard(r_up, up)", "set up = r_up", 1),
    ));
    out.push((
        "wrong_face",
        "copy-paste: the up waypoint commands the right face",
        src.replacen("set up = guard(r_up, up)", "set right = guard(r_up, right)", 1),
    ));
    out.push((
        "drop_limits",
        "delete the limits line",
        src.lines().filter(|l| !l.trim_start().starts_with("limits:")).collect::<Vec<_>>().join("\n"),
    ));
    out.push((
        "drop_ratelimits",
        "delete the ratelimits line (no speed cap)",
        src.lines().filter(|l| !l.trim_start().starts_with("ratelimits:")).collect::<Vec<_>>().join("\n"),
    ));
    // The neighbour check reads the moving face's own encoder.
    let mut cur = "";
    let mut lines = Vec::new();
    for l in src.lines() {
        if let Some(f) = FACES.iter().find(|f| l.contains(&format!("let r_{f} ="))) {
            cur = f;
        }
        if l.trim_start().starts_with("if aligned(") {
            let indent = &l[..l.len() - l.trim_start().len()];
            let cond = vec![format!("aligned(sense e_{cur})"); 4].join(" && ");
            lines.push(format!("{indent}if {cond} {{"));
        } else {
            lines.push(l.to_string());
        }
    }
    out.push(("neighbour_typo", "copy-paste: the neighbour check reads the face's own encoder", lines.join("\n")));
    out
}

/// The same mistake written in each guard. `None` means the mistake
/// cannot be written in that language (the reason is in `note`).
pub struct MistakePair {
    pub mistake: &'static str,
    pub rust: Variant,
    pub hun: Option<&'static str>,
    pub note: &'static str,
}

pub fn mistake_pairs() -> Vec<MistakePair> {
    vec![
        MistakePair { mistake: "the up face skips the guard", rust: Variant::SkipChecksOnUp, hun: Some("skip_guard"), note: "" },
        MistakePair { mistake: "the up waypoint drives the right face", rust: Variant::WrongFace, hun: Some("wrong_face"), note: "" },
        MistakePair { mistake: "range (cable limit) check deleted", rust: Variant::NoRangeCheck, hun: Some("drop_limits"), note: "" },
        MistakePair { mistake: "speed check deleted", rust: Variant::NoSpeedCheck, hun: Some("drop_ratelimits"), note: "" },
        MistakePair {
            mistake: "range check written so NaN passes",
            rust: Variant::NanSlipsThrough,
            hun: None,
            note: "cannot be written: guard() always rejects non-finite values",
        },
        MistakePair {
            mistake: "speed check ignores negative steps",
            rust: Variant::OneSidedSpeed,
            hun: None,
            note: "cannot be written: ratelimits caps both directions",
        },
        MistakePair { mistake: "neighbour check reads the face's own encoder", rust: Variant::NeighbourTypo, hun: Some("neighbour_typo"), note: "" },
    ]
}

/// How one guard with a mistake did.
#[derive(Clone, Debug)]
pub enum MutantResult {
    /// The mistake does not pass HUN's compile gate, so it never runs.
    Refused(String),
    /// It runs. `harmed` runs had a spec-breaking waypoint reach the
    /// controller or a physical incident, out of `runs` (every scenario).
    Ran { harmed: usize, runs: usize, by_scenario: BTreeMap<Scenario, usize> },
}

fn measure(seeds: u64, make: &mut dyn FnMut() -> Box<dyn Guard>) -> MutantResult {
    let mut harmed = 0;
    let mut runs = 0;
    let mut by_scenario = BTreeMap::new();
    for &s in &Scenario::ALL {
        for seed in 0..seeds {
            let case = build_case(s, seed);
            let mut g = make();
            let r = run(&case, Some(g.as_mut()));
            runs += 1;
            if r.bad_sent > 0 || r.off_plan > 0 || matches!(r.outcome, Outcome::Incident(_)) {
                harmed += 1;
                *by_scenario.entry(s).or_default() += 1;
            }
        }
    }
    MutantResult::Ran { harmed, runs, by_scenario }
}

pub fn run_rust_mutant(v: Variant, seeds: u64) -> MutantResult {
    measure(seeds, &mut || Box::new(RustGuard::new(v)))
}

pub fn run_hun_mutant(name: &str, seeds: u64) -> MutantResult {
    let src = hun_mutants().into_iter().find(|(n, _, _)| *n == name).expect("known mutant").2;
    match hun_interp::safety::SafetyCore::load(&src) {
        Err(e) => MutantResult::Refused(e.message),
        Ok(core) => measure(seeds, &mut || Box::new(HunGuard::new(name, core.clone()))),
    }
}

pub fn percentile(times: &[Duration], p: f64) -> Duration {
    if times.is_empty() {
        return Duration::ZERO;
    }
    let mut t = times.to_vec();
    t.sort();
    let i = ((t.len() as f64 - 1.0) * p).round() as usize;
    t[i]
}

// ---- Machine floors: what the clock shows with no HUN work at all ----------

/// `n` round trips to a waiting thread over a channel, with no work on
/// the other side: the cost of one wake-up and reply on this machine. The
/// worker controller pays this once per check; inline mode does not.
pub fn floor_round_trip(n: usize) -> Vec<Duration> {
    let (tx, rx) = std::sync::mpsc::channel::<std::sync::mpsc::Sender<()>>();
    let echo = std::thread::spawn(move || {
        for reply in rx {
            let _ = reply.send(());
        }
    });
    let mut times = Vec::with_capacity(n);
    for _ in 0..n {
        let (rtx, rrx) = std::sync::mpsc::channel();
        let t = std::time::Instant::now();
        tx.send(rtx).expect("echo thread alive");
        rrx.recv().expect("echo reply");
        times.push(t.elapsed());
    }
    drop(tx);
    let _ = echo.join();
    times
}

/// `n` timings of the same fixed arithmetic on this thread. Its spread is
/// the machine's own jitter (preemption, frequency changes), with no
/// thread hand-off and no allocation.
pub fn floor_busy(n: usize) -> Vec<Duration> {
    let mut times = Vec::with_capacity(n);
    for i in 0..n {
        let t = std::time::Instant::now();
        let mut acc = 0.0f64;
        for k in 0..2000 {
            acc += std::hint::black_box((k + i) as f64).sqrt();
        }
        std::hint::black_box(acc);
        times.push(t.elapsed());
    }
    times
}
