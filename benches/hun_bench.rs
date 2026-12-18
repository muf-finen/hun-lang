//! HUN micro-benchmarks (issue #53). Std only, no benchmark crate.
//!
//! Run:   cargo bench --bench hun_bench                 (full run)
//!        cargo bench --bench hun_bench -- --quick      (smaller sample counts)
//!        cargo bench --bench hun_bench -- --json out.json
//!
//! Every case times single calls with `Instant` and reports latency
//! percentiles over all samples, so tail latency is visible, not only the
//! mean. `scripts/bench.py` runs this together with the process-level
//! measurements and records the machine. Numbers depend on the machine,
//! the OS scheduler and load; they are measurements of this code on that
//! machine, not real-time guarantees (SAFETY_CONTRACT N4).

use hun_interp::checker::Interp;
use hun_interp::{ffi, hir, parser, run_source, Session};
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::hint::black_box;
use std::time::{Duration, Instant};

struct Prog {
    name: &'static str,
    src: &'static str,
    /// Session seeds for ratelimited joints ("j=v,...").
    seeds: &'static str,
    /// Sensor readings and AI proposals supplied every round.
    sensors: &'static [(&'static str, f64)],
    ai: &'static [(&'static str, f64)],
}

const PROGS: &[Prog] = &[
    Prog {
        name: "pick",
        src: include_str!("../examples/pick.hun"),
        seeds: "",
        sensors: &[("force0", 1.0)],
        ai: &[("shoulder", 0.4)],
    },
    Prog {
        name: "mujoco_pick3",
        src: include_str!("../examples/mujoco_pick3.hun"),
        seeds: "",
        sensors: &[("force0", 1.0)],
        ai: &[("base", 0.3), ("shoulder", 0.4), ("elbow", -0.2), ("grip", 0.02)],
    },
    Prog {
        name: "arm3_sensor",
        src: include_str!("programs/arm3_sensor.hun"),
        seeds: "base=0.0,shoulder=0.0,elbow=0.0",
        sensors: &[("cmd_base", 0.1), ("cmd_shoulder", 0.3), ("cmd_elbow", -0.2), ("force0", 1.0)],
        ai: &[],
    },
];

#[derive(Clone)]
struct Stats {
    case: String,
    samples: usize,
    min: f64,
    p50: f64,
    p90: f64,
    p99: f64,
    p999: f64,
    max: f64,
    mean: f64,
}

fn stats(case: &str, mut ns: Vec<f64>) -> Stats {
    ns.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = ns.len();
    let q = |p: f64| ns[((p * (n as f64 - 1.0)).round() as usize).min(n - 1)];
    Stats {
        case: case.to_string(),
        samples: n,
        min: ns[0],
        p50: q(0.50),
        p90: q(0.90),
        p99: q(0.99),
        p999: q(0.999),
        max: ns[n - 1],
        mean: ns.iter().sum::<f64>() / n as f64,
    }
}

fn fmt_ns(v: f64) -> String {
    if v >= 1e6 {
        format!("{:.2} ms", v / 1e6)
    } else if v >= 1e3 {
        format!("{:.2} us", v / 1e3)
    } else {
        format!("{:.0} ns", v)
    }
}

fn time_each(n: usize, warmup: usize, mut f: impl FnMut()) -> Vec<f64> {
    for _ in 0..warmup {
        f();
    }
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let t = Instant::now();
        f();
        out.push(t.elapsed().as_nanos() as f64);
    }
    out
}

fn kv(pairs: &[(&str, f64)]) -> String {
    pairs.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(",")
}

fn map(pairs: &[(&str, f64)]) -> HashMap<String, f64> {
    pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}

fn seeds_map(s: &str) -> HashMap<String, f64> {
    s.split(',')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap();
            (k.to_string(), v.parse().unwrap())
        })
        .collect()
}

/// Run `f` on a thread with the same 64 MiB stack the interpreter uses,
/// so direct `Interp` cases measure the same conditions as the library.
fn on_big_stack<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap()
}

struct Cfg {
    quick: bool,
}

impl Cfg {
    fn n(&self, full: usize) -> usize {
        if self.quick { (full / 10).max(50) } else { full }
    }
}

fn bench_all(cfg: &Cfg) -> (Vec<Stats>, Vec<(String, f64)>) {
    let mut res = Vec::new();
    let mut extra: Vec<(String, f64)> = Vec::new();

    // Timer overhead: an empty closure through the same harness.
    res.push(stats("timer/empty", time_each(cfg.n(200_000), 1000, || {
        black_box(());
    })));

    // Thread spawn + join with the interpreter's 64 MiB stack, and with
    // the platform default, to isolate what every stateless call pays.
    res.push(stats("thread/spawn_join_64mib", time_each(cfg.n(2_000), 50, || {
        std::thread::Builder::new()
            .stack_size(64 * 1024 * 1024)
            .spawn(|| black_box(1))
            .unwrap()
            .join()
            .unwrap();
    })));
    res.push(stats("thread/spawn_join_default", time_each(cfg.n(2_000), 50, || {
        std::thread::spawn(|| black_box(1)).join().unwrap();
    })));

    for p in PROGS {
        let name = p.name;

        // Compile gate: parse + HIR lower + effect checks (what --check runs).
        res.push(stats(&format!("gate/{name}"), time_each(cfg.n(5_000), 100, || {
            let prog = parser::parse(black_box(p.src)).unwrap();
            let h = hir::lower(&prog.robot);
            assert!(hir::effect_violations(&h).is_empty());
            black_box(h);
        })));

        // One control round (think + reflex) on the interpreter directly.
        let n = cfg.n(200_000);
        let src = p.src;
        let sensors = map(p.sensors);
        let ai: Vec<(String, f64)> = p.ai.iter().map(|(k, v)| (format!("ai:{k}"), *v)).collect();
        // A bare `Interp` has one fuel budget for its whole life (that is the
        // one-shot `--rounds N` contract), so a long measurement is split
        // into blocks, each on a fresh interpreter. `Session` refuels per
        // step (D65) and does not need this.
        let (samples, overruns, alive) = on_big_stack(move || {
            let prog = parser::parse(src).unwrap();
            let blocks = 10;
            let mut samples = Vec::with_capacity(n);
            let (mut overruns, mut alive) = (0u64, true);
            for _ in 0..blocks {
                let mut it = Interp::new(&prog.robot);
                // `main` of every bench program guards each capped joint
                // once, so the interpreter starts from a known position.
                it.run_main();
                samples.extend(time_each(n / blocks, 1000, || {
                    it.sensors.clear();
                    for (k, v) in &sensors {
                        it.sensors.insert(k.clone(), *v);
                    }
                    for (k, v) in &ai {
                        it.sensors.insert(k.clone(), *v);
                    }
                    it.run_round();
                }));
                overruns += it.overruns as u64;
                alive &= it.alive;
            }
            (samples, overruns, alive)
        });
        assert!(alive, "{name}: interpreter trapped during the round benchmark");
        let s = stats(&format!("round/{name}"), samples);
        extra.push((format!("round/{name}/overruns"), overruns as f64));
        extra.push((format!("round/{name}/rounds_per_s_at_p50"), 1e9 / s.p50));
        res.push(s);

        // Same round through the Rust Session API (worker thread + channel).
        let seeds = seeds_map(p.seeds);
        let (sess, err) = Session::open(p.src, &seeds, &HashMap::new());
        let mut sess = sess.unwrap_or_else(|| panic!("{name}: open failed: {err:?}"));
        let ai_m = map(p.ai);
        let sen_m = map(p.sensors);
        let samples = time_each(cfg.n(100_000), 1000, || {
            let o = sess.step(&ai_m, &sen_m);
            black_box(o);
        });
        sess.close();
        res.push(stats(&format!("session_step/{name}"), samples));

        // Same round through the C ABI (string parsing + JSON out).
        let src_c = CString::new(p.src).unwrap();
        let seeds_c = CString::new(p.seeds).unwrap();
        let ai_c = CString::new(kv(p.ai)).unwrap();
        let sen_c = CString::new(kv(p.sensors)).unwrap();
        let h = ffi::hun_session_open(src_c.as_ptr(), seeds_c.as_ptr(), std::ptr::null());
        assert!(!h.is_null(), "{name}: C ABI open failed");
        let samples = time_each(cfg.n(50_000), 500, || {
            let s = ffi::hun_session_step(h, ai_c.as_ptr(), sen_c.as_ptr());
            assert!(!s.is_null());
            black_box(unsafe { CStr::from_ptr(s) }.to_bytes().len());
            ffi::hun_free_string(s);
        });
        ffi::hun_session_close(h);
        res.push(stats(&format!("c_abi_step/{name}"), samples));

        // Session open + close (parse, gate, spawn worker, join).
        res.push(stats(&format!("session_open_close/{name}"), time_each(cfg.n(2_000), 20, || {
            let (s, _) = Session::open(p.src, &seeds, &HashMap::new());
            s.unwrap().close();
        })));

        // Stateless one-shot call: parse + gate + main + 1 round, on a
        // freshly spawned 64 MiB worker (what hun_run_json pays per call).
        let ai_m = map(p.ai);
        let sen_m = map(p.sensors);
        res.push(stats(&format!("run_source_1round/{name}"), time_each(cfg.n(2_000), 20, || {
            let o = run_source(p.src, 1, &ai_m, &sen_m);
            assert_eq!(o.outcome, "ok", "{name}: {:?}", o.trap);
            black_box(o);
        })));
    }

    // Long-running session under a sustained sensor dropout: does the
    // per-step cost stay flat? Reported in blocks so growth is visible.
    let p = &PROGS[0];
    let (sess, _) = Session::open(p.src, &HashMap::new(), &HashMap::new());
    let mut sess = sess.unwrap();
    let none: HashMap<String, f64> = HashMap::new();
    let ai_m = map(p.ai);
    let block = if cfg.quick { 2_000 } else { 10_000 };
    for b in 0..5 {
        let samples = time_each(block, 0, || {
            black_box(sess.step(&ai_m, &none));
        });
        res.push(stats(&format!("session_dropout/pick/steps_{}..{}", b * block, (b + 1) * block), samples));
    }
    sess.close();

    (res, extra)
}

fn json_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let quick = args.iter().any(|a| a == "--quick");
    let json_out = args.iter().position(|a| a == "--json").and_then(|i| args.get(i + 1).cloned());
    let cfg = Cfg { quick };
    let t0 = Instant::now();
    let (res, extra) = bench_all(&cfg);
    let total: Duration = t0.elapsed();

    println!(
        "{:<44} {:>8} {:>10} {:>10} {:>10} {:>10} {:>10} {:>10}",
        "case", "samples", "min", "p50", "p99", "p99.9", "max", "mean"
    );
    for s in &res {
        println!(
            "{:<44} {:>8} {:>10} {:>10} {:>10} {:>10} {:>10} {:>10}",
            s.case,
            s.samples,
            fmt_ns(s.min),
            fmt_ns(s.p50),
            fmt_ns(s.p99),
            fmt_ns(s.p999),
            fmt_ns(s.max),
            fmt_ns(s.mean)
        );
    }
    for (k, v) in &extra {
        println!("{k} = {v:.1}");
    }
    println!("total bench time: {:.1}s", total.as_secs_f64());

    if let Some(path) = json_out {
        let cases: Vec<String> = res
            .iter()
            .map(|s| {
                format!(
                    "{{\"case\":\"{}\",\"samples\":{},\"min_ns\":{},\"p50_ns\":{},\"p90_ns\":{},\"p99_ns\":{},\"p999_ns\":{},\"max_ns\":{},\"mean_ns\":{:.1}}}",
                    json_escape(&s.case), s.samples, s.min, s.p50, s.p90, s.p99, s.p999, s.max, s.mean
                )
            })
            .collect();
        let ex: Vec<String> = extra.iter().map(|(k, v)| format!("\"{}\":{:.3}", json_escape(k), v)).collect();
        let doc = format!(
            "{{\"schema\":1,\"quick\":{},\"cases\":[{}],\"extra\":{{{}}}}}\n",
            quick,
            cases.join(","),
            ex.join(",")
        );
        std::fs::write(&path, doc).expect("write bench json");
        println!("wrote {path}");
    }
}
