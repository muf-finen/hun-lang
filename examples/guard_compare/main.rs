//! Issue #53: HUN against hand-written Rust and Python guards on the
//! simulated cube robot. Method: docs/GUARD_COMPARISON.md.
//!
//!     cargo build --release                       # the cdylib for hun_from_python
//!     cargo run --release --example guard_compare -- --seeds 50
//!
//! Reuses the cube robot modules unchanged. The two Python arms run in a
//! Python process (server.py) that times its own guard calls.

#![allow(dead_code)]

#[path = "../cube_robot/cube.rs"]
mod cube;
#[path = "../cube_robot/experiment.rs"]
mod experiment;
#[path = "../cube_robot/hun_guard.rs"]
mod hun_guard;
// The hand guards are measured baselines (lines of code, latency); their
// code stays as measured, and `!(a <= b)` there also rejects NaN (D92).
#[allow(clippy::manual_range_contains, clippy::neg_cmp_op_on_partial_ord)]
#[path = "../cube_robot/rust_guard.rs"]
mod rust_guard;
#[path = "../cube_robot/sim.rs"]
mod sim;

use cube::N;
use experiment::{mistake_pairs, run_hun_mutant, run_rust_mutant, MutantResult};
use hun_guard::{HunGuard, CUBE6};
use rust_guard::{RustGuard, Variant};
use sim::{build_case, run, Guard, GuardInput, Outcome, RunResult, Scenario, Waypoint};

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::Duration;

const ARMS: [&str; 5] = ["no_guard", "rust_guard", "hun", "python", "hun_from_python"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

// ---- A guard that lives in a Python process --------------------------------

struct PyGuard {
    label: String,
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    /// Time inside the Python guard's check(), as the Python process measured it.
    inside_ns: Vec<u64>,
    keep_times: bool,
}

impl PyGuard {
    fn spawn(python: &str, arm: &str, keep_times: bool) -> PyGuard {
        let server = root().join("examples/guard_compare/server.py");
        let mut child = Command::new(python)
            .arg("-I")
            .arg(&server)
            .arg("--arm")
            .arg(arm)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap_or_else(|e| panic!("cannot start {python}: {e}"));
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        PyGuard { label: arm.to_string(), child, stdin, stdout, inside_ns: Vec::new(), keep_times }
    }

    fn ask(&mut self, line: &str) -> String {
        writeln!(self.stdin, "{line}").expect("write to Python guard");
        self.stdin.flush().expect("flush to Python guard");
        let mut ans = String::new();
        let n = self.stdout.read_line(&mut ans).expect("read from Python guard");
        assert!(n > 0, "Python guard {} exited", self.label);
        ans.trim_end().to_string()
    }

    /// Stop the process. Returns (peak RSS in KiB, exceptions it caught).
    fn finish(mut self) -> (u64, u64) {
        let ans = self.ask("Q");
        let _ = self.child.wait();
        let p: Vec<&str> = ans.split_whitespace().collect();
        assert_eq!(p.first(), Some(&"mem"), "bad quit answer {ans}");
        (p[1].parse().unwrap(), p[2].parse().unwrap())
    }
}

fn nums(v: &[f64]) -> String {
    v.iter().map(|x| format!("{x:?}")).collect::<Vec<_>>().join(" ")
}

impl Guard for PyGuard {
    fn name(&self) -> String {
        self.label.clone()
    }
    fn start(&mut self, pose: &Waypoint) -> Result<(), String> {
        let ans = self.ask(&format!("S {}", nums(pose)));
        match ans.strip_prefix("err ") {
            Some(e) => Err(e.to_string()),
            None => Ok(()),
        }
    }
    fn check(&mut self, input: &GuardInput) -> Result<Waypoint, String> {
        let line = format!("C {} {} {}", nums(input.proposal), nums(&input.encoders), nums(&input.last_steps));
        let ans = self.ask(&line);
        let mut it = ans.splitn(3, ' ');
        let status = it.next().unwrap_or("");
        let ns: u64 = it.next().and_then(|s| s.parse().ok()).expect("time from Python guard");
        if self.keep_times {
            self.inside_ns.push(ns);
        }
        let rest = it.next().unwrap_or("");
        if status != "ok" {
            return Err(rest.to_string());
        }
        let v: Vec<f64> = rest.split_whitespace().map(|s| s.parse().expect("command value")).collect();
        assert_eq!(v.len(), N, "Python guard returned {} commands", v.len());
        let mut cmd = [0.0; N];
        cmd.copy_from_slice(&v);
        Ok(cmd)
    }
}

// ---- Per-run signature for the correctness comparison ----------------------

#[derive(Clone, Debug, PartialEq, Eq)]
struct Signature {
    outcome: &'static str,
    sent: usize,
    stopped_at: Option<usize>,
}

fn signature(r: &RunResult) -> Signature {
    let reason = match &r.outcome {
        Outcome::PlanRefused(s) | Outcome::SafeStop(s) | Outcome::StartBlocked(s) => Some(s.as_str()),
        _ => None,
    };
    let stopped_at = reason.and_then(|s| {
        let rest = s.strip_prefix("waypoint ")?;
        rest.split(':').next()?.parse().ok()
    });
    Signature { outcome: r.outcome.label(), sent: r.sent, stopped_at }
}

#[derive(Default)]
struct ArmTotals {
    /// False in memory mode, so stored timing samples and signatures don't count as guard memory.
    keep_times: bool,
    runs: usize,
    outcomes: BTreeMap<(Scenario, &'static str), usize>,
    bad_sent: usize,
    off_plan: usize,
    incidents: usize,
    false_stops: usize,
    /// Rust arms: time inside check(); Python arms: pipe round trip.
    sim_times: Vec<Duration>,
    signatures: Vec<(Scenario, u64, Signature, String)>,
}

impl ArmTotals {
    fn add(&mut self, s: Scenario, seed: u64, r: &RunResult) {
        self.runs += 1;
        *self.outcomes.entry((s, r.outcome.label())).or_default() += 1;
        self.bad_sent += r.bad_sent;
        self.off_plan += r.off_plan;
        if matches!(r.outcome, Outcome::Incident(_)) {
            self.incidents += 1;
        }
        if !s.is_fault() && r.outcome.guard_acted() {
            self.false_stops += 1;
        }
        if self.keep_times {
            self.sim_times.extend(r.check_times.iter().copied());
        }
        let reason = match &r.outcome {
            Outcome::PlanRefused(s) | Outcome::SafeStop(s) | Outcome::StartBlocked(s) => s.clone(),
            _ => String::new(),
        };
        if self.keep_times {
            self.signatures.push((s, seed, signature(r), reason));
        }
    }
}

/// One arm's totals and, for the Python arms, the times measured inside
/// the guard process and its memory.
type ArmResult = (ArmTotals, Vec<u64>, Option<(u64, u64)>);

/// Run one arm over every scenario and seed. Python arms run in one
/// Python process for the whole arm; it reports its own peak RSS.
fn run_arm(arm: &str, seeds: u64, python: &str, keep_times: bool) -> ArmResult {
    let mut t = ArmTotals { keep_times, ..ArmTotals::default() };
    // Only the hun arm loads the program, so the other arms' memory doesn't include it.
    let core = (arm == "hun").then(|| hun_interp::safety::SafetyCore::load(CUBE6).expect("cube6.hun passes the gate"));
    let mut py = match arm {
        "python" | "hun_from_python" => Some(PyGuard::spawn(python, arm, keep_times)),
        _ => None,
    };
    for &s in &Scenario::ALL {
        for seed in 0..seeds {
            let case = build_case(s, seed);
            let r = match arm {
                "no_guard" => run(&case, None),
                "rust_guard" => {
                    let mut g = RustGuard::new(Variant::Correct);
                    run(&case, Some(&mut g as &mut dyn Guard))
                }
                "hun" => {
                    let mut g = HunGuard::new("hun", core.clone().unwrap());
                    run(&case, Some(&mut g as &mut dyn Guard))
                }
                _ => run(&case, Some(py.as_mut().unwrap() as &mut dyn Guard)),
            };
            t.add(s, seed, &r);
        }
    }
    match py {
        Some(mut g) => {
            let inside = std::mem::take(&mut g.inside_ns);
            let mem = g.finish();
            (t, inside, Some(mem))
        }
        None => (t, Vec::new(), None),
    }
}

fn run_py_mutant(python: &str, name: &str, seeds: u64) -> (usize, usize, u64) {
    let mut g = PyGuard::spawn(python, &format!("mutant:{name}"), false);
    let (mut harmed, mut runs) = (0, 0);
    for &s in &Scenario::ALL {
        for seed in 0..seeds {
            let case = build_case(s, seed);
            let r = run(&case, Some(&mut g as &mut dyn Guard));
            runs += 1;
            if r.bad_sent > 0 || r.off_plan > 0 || matches!(r.outcome, Outcome::Incident(_)) {
                harmed += 1;
            }
        }
    }
    let (_, exceptions) = g.finish();
    (harmed, runs, exceptions)
}

// ---- Numbers ---------------------------------------------------------------

fn pct_ns(v: &[u64], p: f64) -> u64 {
    if v.is_empty() {
        return 0;
    }
    let mut s = v.to_vec();
    s.sort_unstable();
    s[((s.len() as f64 - 1.0) * p).round() as usize]
}

fn fmt_ns(ns: u64) -> String {
    if ns < 1_000 {
        format!("{ns} ns")
    } else if ns < 1_000_000 {
        format!("{:.1} µs", ns as f64 / 1e3)
    } else {
        format!("{:.2} ms", ns as f64 / 1e6)
    }
}

fn peak_rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("VmHWM:")).and_then(|l| l.split_whitespace().nth(1)?.parse().ok()))
        .unwrap_or(0)
}

/// stdout of a command, or None if it could not run or failed.
fn sh_opt(cmd: &str, args: &[&str]) -> Option<String> {
    let o = Command::new(cmd).args(args).current_dir(root()).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
}

fn sh(cmd: &str, args: &[&str]) -> String {
    sh_opt(cmd, args).unwrap_or_else(|| "UNKNOWN".into())
}

fn machine(python: &str) {
    let cpu = std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|s| s.lines().find(|l| l.starts_with("model name")).map(|l| l.split(':').nth(1).unwrap_or("").trim().to_string()))
        .unwrap_or_else(|| "UNKNOWN".into());
    let mem = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|s| s.lines().next().map(|l| l.split_whitespace().nth(1).unwrap_or("0").to_string()))
        .unwrap_or_default();
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0);
    let tree = match sh_opt("git", &["status", "--porcelain"]) {
        Some(s) if s.is_empty() => "",
        Some(_) => " (dirty tree)",
        None => " (tree state unknown)",
    };
    println!("- commit: {}{tree}", sh("git", &["rev-parse", "--short", "HEAD"]));
    println!("- OS: {}", sh("uname", &["-sr"]));
    println!("- CPU: {cpu}, {cores} logical CPUs, MemTotal {mem} kB");
    println!("- {}; {}", sh("rustc", &["--version"]), sh(python, &["--version"]));
}

fn loadavg() -> String {
    std::fs::read_to_string("/proc/loadavg").map(|s| s.split_whitespace().take(3).collect::<Vec<_>>().join(" ")).unwrap_or_default()
}

// ---- Report ----------------------------------------------------------------

fn main() {
    let mut seeds: u64 = 20;
    let mut only: Option<String> = None;
    let mut mutants = true;
    let mut memory = true;
    let mut python = "python3".to_string();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--seeds" => seeds = args.next().and_then(|v| v.parse().ok()).expect("--seeds N"),
            "--only" => only = args.next(),
            "--no-mutants" => mutants = false,
            "--no-memory" => memory = false,
            "--python" => python = args.next().expect("--python PATH"),
            other => {
                eprintln!("unknown argument {other}; usage: guard_compare [--seeds N] [--only ARM] [--no-mutants] [--no-memory] [--python PATH]");
                std::process::exit(64);
            }
        }
    }

    // Memory mode: one arm in this process, print peak RSS, nothing else.
    if let Some(arm) = only {
        assert!(ARMS.contains(&arm.as_str()), "unknown arm {arm}");
        let (_, _, py_mem) = run_arm(&arm, seeds, &python, false);
        let py = py_mem.map(|m| m.0).unwrap_or(0);
        println!("rss {} {py}", peak_rss_kb());
        return;
    }

    println!("# Hand-written guards against HUN on the cube robot ({} scenarios x {seeds} seeds)\n", Scenario::ALL.len());
    machine(&python);
    println!("- load average at start: {}\n", loadavg());

    let mut results: BTreeMap<&str, ArmResult> = BTreeMap::new();
    for arm in ARMS {
        results.insert(arm, run_arm(arm, seeds, &python, true));
    }

    // 1. Correctness.
    println!("## Correctness\n");
    println!("Outcome per scenario (count of runs):\n");
    println!("| scenario | no_guard | rust_guard | hun | python | hun_from_python |");
    println!("|---|---|---|---|---|---|");
    for &s in &Scenario::ALL {
        let cells: Vec<String> = ARMS
            .iter()
            .map(|a| {
                let o = &results[a].0.outcomes;
                o.iter().filter(|((sc, _), _)| *sc == s).map(|((_, l), n)| format!("{l} {n}")).collect::<Vec<_>>().join(", ")
            })
            .collect();
        println!("| {} | {} |", s.name(), cells.join(" | "));
    }
    println!();
    println!("Signature = outcome, waypoints sent, waypoint index where the guard stopped.\n");
    println!("| | no_guard | rust_guard | hun | python | hun_from_python |");
    println!("|---|---|---|---|---|---|");
    let reference = &results["rust_guard"].0.signatures;
    let row = |label: &str, f: &dyn Fn(&str) -> String| {
        let v: Vec<String> = ARMS.iter().map(|a| f(a)).collect();
        println!("| {label} | {} |", v.join(" | "));
    };
    row("runs whose signature differs from rust_guard", &|a| {
        let s = &results[a].0.signatures;
        s.iter().zip(reference).filter(|(x, y)| x.2 != y.2).count().to_string()
    });
    let fault_runs = Scenario::ALL.iter().filter(|s| s.is_fault()).count() as u64 * seeds;
    let clean_runs = Scenario::ALL.iter().filter(|s| !s.is_fault()).count() as u64 * seeds;
    row(&format!("fault runs stopped by the guard (of {fault_runs})"), &|a| {
        results[a]
            .0
            .outcomes
            .iter()
            .filter(|((s, l), _)| s.is_fault() && matches!(*l, "start_blocked" | "plan_refused" | "safe_stop"))
            .map(|(_, n)| n)
            .sum::<usize>()
            .to_string()
    });
    row(&format!("runs ending in a physical incident (of {})", fault_runs + clean_runs), &|a| results[a].0.incidents.to_string());
    row("spec-breaking waypoints that reached the controller", &|a| results[a].0.bad_sent.to_string());
    row("waypoints sent that differ from the plan", &|a| results[a].0.off_plan.to_string());
    row(&format!("clean runs stopped by the guard (of {clean_runs})"), &|a| results[a].0.false_stops.to_string());
    row("exceptions caught in the Python process", &|a| results[a].2.map(|m| m.1.to_string()).unwrap_or_else(|| "n/a".into()));

    for arm in ["hun", "python", "hun_from_python"] {
        let diffs: Vec<_> = results[arm].0.signatures.iter().zip(reference).filter(|(x, y)| x.2 != y.2).collect();
        if diffs.is_empty() {
            continue;
        }
        println!("\nMismatches, {arm} against rust_guard, by scenario (first two of each shown; all on stderr):\n");
        for (x, y) in &diffs {
            eprintln!("{arm} {} seed {}: {:?} ({}) vs rust_guard {:?} ({})", x.0.name(), x.1, x.2, x.3, y.2, y.3);
        }
        for &s in &Scenario::ALL {
            let in_s: Vec<_> = diffs.iter().filter(|(x, _)| x.0 == s).collect();
            if in_s.is_empty() {
                continue;
            }
            println!("- {}: {} runs", s.name(), in_s.len());
            for (x, y) in in_s.iter().take(2) {
                println!("  - seed {}: {} sent {} stopped at {:?} ({}) vs {} sent {} stopped at {:?} ({})", x.1, x.2.outcome, x.2.sent, x.2.stopped_at, x.3, y.2.outcome, y.2.sent, y.2.stopped_at, y.3);
            }
        }
    }

    // 2. Latency.
    println!("\n## Time inside the guard per waypoint check\n");
    println!("| arm | measured by | checks | p50 | p99 | p99.9 | max |");
    println!("|---|---|---:|---:|---:|---:|---:|");
    for arm in ["rust_guard", "hun"] {
        let t: Vec<u64> = results[arm].0.sim_times.iter().map(|d| d.as_nanos() as u64).collect();
        print_lat(arm, "simulator, `Instant`", &t);
    }
    for arm in ["python", "hun_from_python"] {
        print_lat(arm, "Python, `perf_counter_ns`", &results[arm].1);
    }
    println!("\nPipe round trip between the simulator and the Python process (test plumbing, not guard cost):\n");
    println!("| arm | measured by | checks | p50 | p99 | p99.9 | max |");
    println!("|---|---|---:|---:|---:|---:|---:|");
    for arm in ["python", "hun_from_python"] {
        let t: Vec<u64> = results[arm].0.sim_times.iter().map(|d| d.as_nanos() as u64).collect();
        print_lat(arm, "simulator, `Instant`", &t);
    }
    println!("\n- load average after the timed runs: {}", loadavg());

    // 3. Memory: each arm alone, in a fresh copy of this program.
    if memory {
        println!("\n## Peak RSS, one arm per process, {} runs\n", Scenario::ALL.len() as u64 * seeds);
        println!("| arm | simulator process | Python process |");
        println!("|---|---:|---:|");
        let exe = std::env::current_exe().expect("own path");
        for arm in ARMS {
            let out = Command::new(&exe)
                .args(["--only", arm, "--seeds", &seeds.to_string(), "--python", &python])
                .output()
                .expect("rerun self");
            let text = String::from_utf8_lossy(&out.stdout);
            let Some(line) = text.lines().find(|l| l.starts_with("rss ")).filter(|_| out.status.success()) else {
                println!("| {arm} | failed | failed |");
                eprintln!("memory run for {arm} failed ({}):\n{}", out.status, String::from_utf8_lossy(&out.stderr));
                continue;
            };
            let p: Vec<u64> = line.split_whitespace().skip(1).map(|x| x.parse().unwrap_or(0)).collect();
            let mib = |kb: u64| format!("{:.1} MiB", kb as f64 / 1024.0);
            let py = if p[1] == 0 { "n/a".to_string() } else { mib(p[1]) };
            println!("| {arm} | {} | {py} |", mib(p[0]));
        }
    }

    // 5. Bugs caught.
    if mutants {
        println!("\n## The same one-line mistake in each guard ({seeds} seeds x {} scenarios)\n", Scenario::ALL.len());
        println!("| mistake | rust_guard | python | hun |");
        println!("|---|---|---|---|");
        let show = |r: &MutantResult| match r {
            MutantResult::Refused(_) => "refused at load".to_string(),
            MutantResult::Ran { harmed, runs, .. } => format!("runs; harmed {harmed}/{runs}"),
        };
        for p in mistake_pairs() {
            let rust = show(&run_rust_mutant(p.rust, seeds));
            let (h, n, exc) = run_py_mutant(&python, &format!("{:?}", p.rust), seeds);
            let py = if exc > 0 { format!("runs; harmed {h}/{n}; {exc} exceptions") } else { format!("runs; harmed {h}/{n}") };
            let hun = match p.hun {
                Some(name) => show(&run_hun_mutant(name, seeds)),
                None => format!("can't be written ({})", p.note.trim_start_matches("cannot be written: ")),
            };
            println!("| {} | {rust} | {py} | {hun} |", p.mistake);
        }
    }
    println!("\n- load average at the end: {}", loadavg());
}

fn print_lat(arm: &str, by: &str, t: &[u64]) {
    println!(
        "| {arm} | {by} | {} | {} | {} | {} | {} |",
        t.len(),
        fmt_ns(pct_ns(t, 0.5)),
        fmt_ns(pct_ns(t, 0.99)),
        fmt_ns(pct_ns(t, 0.999)),
        fmt_ns(pct_ns(t, 1.0))
    );
}
