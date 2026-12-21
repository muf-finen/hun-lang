//! Latency of one policy check, D1 style (D100). The same inputs go to
//! every arm, and each arm's time per check includes building that arm's
//! input from the host's raw arrays.
//!   rust_guard     the same policy written by hand in Rust (fixed arrays)
//!   fast           fastpolicy::FastController::step (slots in, codes out)
//!   fast_render    fast + render() to the engine's StepReport (strings)
//!   engine_inline  the engine, safety::InlineController (reference_engine)
//!   engine_worker  the engine, safety::SafetyController (reference_engine)
//!   typed_inline   SafetyCore::run_inline, which takes the fast path
//!   typed_worker   SafetyCore::open, which takes the fast path
//!
//!   target/release/hun-interp policy compile measure/latency/arm6.toml -o arm6.hun
//!   cargo run --release --example policy_latency -- arm6.hun --sessions 20 --rounds 5000 --reps 3
//!
//! ARMS=fast,engine_inline (comma list) runs only those arms. A counting
//! allocator reports heap allocations per check.

use hun_interp::fastpolicy::FastPolicy;
use hun_interp::safety::{SafetyCore, StepInput};
use std::time::Instant;

mod count_alloc {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    pub static ALLOCS: AtomicU64 = AtomicU64::new(0);
    pub struct Counting;
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            ALLOCS.fetch_add(1, Relaxed);
            unsafe { System.alloc(l) }
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            unsafe { System.dealloc(p, l) }
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
            ALLOCS.fetch_add(1, Relaxed);
            unsafe { System.realloc(p, l, n) }
        }
    }
    #[global_allocator]
    static A: Counting = Counting;
}
fn allocs() -> u64 {
    count_alloc::ALLOCS.load(std::sync::atomic::Ordering::Relaxed)
}

struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[derive(Clone)]
struct Spec {
    names: Vec<String>,
    lo: Vec<f64>,
    hi: Vec<f64>,
    cap: Vec<Option<f64>>,
    requires: Vec<Vec<usize>>,
    sensors: Vec<String>,
    seeds: Vec<f64>,
}

/// One round of raw host input: a value per joint (NaN = no proposal is
/// not used; absent proposals are `None`), a reading per sensor.
struct Round {
    proposals: Vec<Option<f64>>,
    sensors: Vec<Option<f64>>,
}

fn workload(spec: &Spec, rounds: usize, seed: u64) -> Vec<Round> {
    let mut rng = Rng(seed * 2 + 1);
    let n = spec.names.len();
    let mut pos = spec.seeds.clone();
    (0..rounds)
        .map(|_| {
            let mut proposals = vec![None; n];
            for i in 0..n {
                let r = rng.f();
                let cap = spec.cap[i].unwrap_or((spec.hi[i] - spec.lo[i]) * 0.05);
                let x = if r < 0.02 {
                    f64::NAN
                } else if r < 0.05 {
                    spec.hi[i] + 1.0
                } else if r < 0.06 {
                    pos[i] + cap * 3.0
                } else {
                    (pos[i] + (rng.f() * 2.0 - 1.0) * cap * 0.9).clamp(spec.lo[i], spec.hi[i])
                };
                if x.is_finite() && x >= spec.lo[i] && x <= spec.hi[i] && (x - pos[i]).abs() <= cap {
                    pos[i] = x;
                }
                proposals[i] = Some(x);
            }
            let sensors = spec.sensors.iter().map(|_| if rng.f() < 0.01 { None } else { Some(rng.f()) }).collect();
            Round { proposals, sensors }
        })
        .collect()
}

/// The policy by hand: what a careful engineer writes in Rust.
struct RustGuard<'a> {
    s: &'a Spec,
    pos: [f64; 64],
}
impl RustGuard<'_> {
    #[inline(never)]
    fn check(&mut self, proposals: &[Option<f64>], sensors: &[Option<f64>]) -> u32 {
        let mut rejects = 0;
        for i in 0..self.s.names.len() {
            if self.s.requires[i].iter().any(|&k| !sensors[k].is_some_and(f64::is_finite)) {
                continue;
            }
            let Some(x) = proposals[i] else { continue };
            let ok = x.is_finite()
                && x >= self.s.lo[i]
                && x <= self.s.hi[i]
                && self.s.cap[i].is_none_or(|c| (x - self.pos[i]).abs() <= c + c.abs() * 1e-9 + 1e-12);
            if ok {
                self.pos[i] = x;
            } else {
                rejects += 1;
            }
        }
        rejects
    }
}

fn pct(s: &[u64], p: f64) -> u64 {
    s[((s.len() as f64 - 1.0) * p).round() as usize]
}
fn fmt(ns: u64) -> String {
    if ns < 1_000 {
        format!("{ns} ns")
    } else if ns < 1_000_000 {
        format!("{:.1} µs", ns as f64 / 1e3)
    } else {
        format!("{:.2} ms", ns as f64 / 1e6)
    }
}
fn loadavg() -> String {
    std::fs::read_to_string("/proc/loadavg").map(|s| s.split_whitespace().take(3).collect::<Vec<_>>().join(" ")).unwrap_or_default()
}

fn step_input(spec: &Spec, r: &Round) -> StepInput {
    let mut input = StepInput::new();
    for (i, p) in r.proposals.iter().enumerate() {
        input = input.propose_opt(&spec.names[i], *p);
    }
    for (i, v) in r.sensors.iter().enumerate() {
        input = input.sense_opt(&spec.sensors[i], *v);
    }
    input
}

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("policy .hun path");
    let (mut sessions, mut rounds, mut reps) = (20usize, 5000usize, 3usize);
    while let Some(a) = args.next() {
        let v: usize = args.next().unwrap().parse().unwrap();
        match a.as_str() {
            "--sessions" => sessions = v,
            "--rounds" => rounds = v,
            "--reps" => reps = v,
            o => panic!("unknown {o}"),
        }
    }
    let src = std::fs::read_to_string(&path).unwrap();
    let fp = FastPolicy::recognize(&src).expect("a policy program");
    let core = SafetyCore::load(&src).unwrap();
    let reference = core.reference_engine();
    assert!(core.uses_fast_path() && !reference.uses_fast_path());
    let spec = Spec {
        names: fp.joints().iter().map(|j| j.name().to_string()).collect(),
        lo: fp.joints().iter().map(|j| j.lo()).collect(),
        hi: fp.joints().iter().map(|j| j.hi()).collect(),
        cap: fp.joints().iter().map(|j| j.cap()).collect(),
        requires: fp.joints().iter().map(|j| j.requires().to_vec()).collect(),
        sensors: fp.sensors().iter().map(|s| s.0.clone()).collect(),
        seeds: fp.joints().iter().map(|j| (j.lo() + j.hi()) / 2.0).collect(),
    };
    let seeds: Vec<(&str, f64)> = spec.names.iter().map(String::as_str).zip(spec.seeds.iter().copied()).collect();
    let work: Vec<Vec<Round>> = (0..sessions).map(|s| workload(&spec, rounds, s as u64 + 1)).collect();
    println!("policy {path}: {} joints, {} sensors; {sessions} sessions x {rounds} rounds", spec.names.len(), spec.sensors.len());
    println!("load average at start: {}", loadavg());
    println!("| rep | arm | checks | p50 | p99 | p99.9 | max | heap allocs per check | rejects |");
    println!("|---|---|---:|---:|---:|---:|---:|---:|---:|");
    let arms: Vec<&str> = std::env::var("ARMS")
        .map(|a| a.split(',').map(|s| -> &'static str { Box::leak(s.to_string().into_boxed_str()) }).collect())
        .unwrap_or_else(|_| vec!["rust_guard", "fast", "fast_render", "typed_inline", "typed_worker", "engine_inline", "engine_worker"]);
    // Final motor state per session per arm, to check that arms agree.
    for rep in 1..=reps {
        let mut finals: Vec<(&str, Vec<Vec<Option<f64>>>)> = Vec::new();
        for &arm in &arms {
            let mut times: Vec<u64> = Vec::with_capacity(sessions * rounds);
            let (mut alloc_sum, mut rejects) = (0u64, 0u64);
            let mut fin = Vec::new();
            for w in &work {
                match arm {
                    "rust_guard" => {
                        let mut g = RustGuard { s: &spec, pos: [0.0; 64] };
                        g.pos[..spec.seeds.len()].copy_from_slice(&spec.seeds);
                        for r in w {
                            let (t0, a0) = (Instant::now(), allocs());
                            let k = g.check(&r.proposals, &r.sensors);
                            let (t1, a1) = (Instant::now(), allocs());
                            times.push((t1 - t0).as_nanos() as u64);
                            alloc_sum += a1 - a0;
                            rejects += k as u64;
                        }
                        fin.push(g.pos[..spec.names.len()].iter().map(|v| Some(*v)).collect());
                    }
                    "fast" | "fast_render" => {
                        let mut c = fp.open(&seeds).unwrap();
                        let render = arm == "fast_render";
                        let mut props = [None; 64];
                        let mut sens = [None; 64];
                        let (nj, ns) = (spec.names.len(), spec.sensors.len());
                        for r in w {
                            let (t0, a0) = (Instant::now(), allocs());
                            props[..nj].copy_from_slice(&r.proposals);
                            sens[..ns].copy_from_slice(&r.sensors);
                            let rep = c.step(&props[..nj], &sens[..ns]).unwrap();
                            let rej = rep.verdict() == hun_interp::safety::Verdict::Rejected;
                            if render {
                                std::hint::black_box(c.render());
                            }
                            let (t1, a1) = (Instant::now(), allocs());
                            times.push((t1 - t0).as_nanos() as u64);
                            alloc_sum += a1 - a0;
                            rejects += rej as u64;
                        }
                        fin.push((0..nj).map(|i| c.command(i)).collect());
                    }
                    "engine_inline" | "typed_inline" => {
                        let c = if arm == "engine_inline" { &reference } else { &core };
                        let (t, a, k, f) = c
                            .run_inline(&seeds, |ctl| {
                                let (mut t, mut a, mut k) = (Vec::with_capacity(w.len()), 0u64, 0u64);
                                for r in w {
                                    let (t0, a0) = (Instant::now(), allocs());
                                    let input = step_input(&spec, r);
                                    let rep = ctl.step(&input);
                                    let (t1, a1) = (Instant::now(), allocs());
                                    t.push((t1 - t0).as_nanos() as u64);
                                    a += a1 - a0;
                                    k += (rep.verdict == hun_interp::safety::Verdict::Rejected) as u64;
                                }
                                let cmds = ctl.commands();
                                let f: Vec<Option<f64>> = spec.names.iter().map(|n| cmds.iter().find(|c| &c.joint == n).map(|c| c.value)).collect();
                                (t, a, k, f)
                            })
                            .unwrap();
                        times.extend(t);
                        alloc_sum += a;
                        rejects += k;
                        fin.push(f);
                    }
                    "engine_worker" | "typed_worker" => {
                        let c = if arm == "engine_worker" { &reference } else { &core };
                        let mut ctl = c.open(&seeds).unwrap();
                        for r in w {
                            let (t0, a0) = (Instant::now(), allocs());
                            let input = step_input(&spec, r);
                            let rep = ctl.step(&input);
                            let (t1, a1) = (Instant::now(), allocs());
                            times.push((t1 - t0).as_nanos() as u64);
                            alloc_sum += a1 - a0;
                            rejects += (rep.verdict == hun_interp::safety::Verdict::Rejected) as u64;
                        }
                        let cmds = ctl.commands();
                        fin.push(spec.names.iter().map(|n| cmds.iter().find(|c| &c.joint == n).map(|c| c.value)).collect());
                        ctl.close();
                    }
                    o => panic!("unknown arm {o}"),
                }
            }
            let n = times.len();
            times.sort_unstable();
            println!(
                "| {rep} | {arm} | {n} | {} | {} | {} | {} | {:.2} | {rejects} |",
                fmt(pct(&times, 0.5)),
                fmt(pct(&times, 0.99)),
                fmt(pct(&times, 0.999)),
                fmt(pct(&times, 1.0)),
                alloc_sum as f64 / n as f64
            );
            finals.push((arm, fin));
        }
        let first = &finals[0];
        for (arm, f) in &finals[1..] {
            let same = f.iter().zip(&first.1).all(|(a, b)| a.iter().zip(b).all(|(x, y)| x.map(f64::to_bits) == y.map(f64::to_bits)));
            println!("rep {rep}: final motors of {arm} {} {}", if same { "equal" } else { "DIFFER from" }, first.0);
        }
    }
    // Cost of one clock read here (the fast path reads the clock 3 times a step).
    let t0 = Instant::now();
    let mut x = t0;
    for _ in 0..1_000_000 {
        x = std::hint::black_box(Instant::now());
    }
    println!("Instant::now(): {:.1} ns per read (1e6 reads)", (x - t0).as_nanos() as f64 / 1e6);
    println!("load average at end: {}", loadavg());
}
