//! Keep-out harness (D102 study): runs HUN's own check on scenario moves.
//!   keepout-harness eval <program.hun> <moves.txt>        one line per move: clear | blocked <reason>
//!   keepout-harness edge <program.hun> <n> <seed> <scale>  n "last clear" moves (bisection on move length)
//!   keepout-harness endpoints <program.hun> <moves.txt>   a naive end-poses-only checker, for comparison
//!   keepout-harness bench <program.hun> <moves.txt> <reps> time per move check
use hun_interp::keepout::Kin;
use std::time::Instant;

fn parse_moves(text: &str) -> Vec<(Vec<f64>, Vec<f64>, String)> {
    text.lines().filter(|l| !l.trim().is_empty()).map(|l| {
        let (body, tag) = l.split_once('#').unwrap_or((l, ""));
        let (a, b) = body.split_once('|').unwrap();
        let p = |s: &str| s.split_whitespace().map(|x| x.parse::<f64>().unwrap()).collect::<Vec<_>>();
        (p(a), p(b), tag.trim().to_string())
    }).collect()
}

struct Rng(u64);
impl Rng { fn u(&mut self) -> f64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 11) as f64 / (1u64 << 53) as f64 } }

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let src = std::fs::read_to_string(&a[1]).unwrap();
    let mut kin = Kin::from_source(&src).unwrap().unwrap();
    match a[0].as_str() {
        "work" => {
            // The counted work units of the longest move the rate caps allow,
            // and of one pose (D102, SPEC section 13).
            println!("max_work={} pose_work={} budget={}", kin.max_work().map_or("uncountable".into(), |w| w.to_string()), kin.pose_work().map_or("uncountable".into(), |w| w.to_string()), hun_interp::keepout::MAX_WORK);
        }
        "eval" => {
            for (qa, qb, tag) in parse_moves(&std::fs::read_to_string(&a[2]).unwrap()) {
                match kin.move_violation(&qa, &qb) {
                    None => println!("clear # {tag}"),
                    Some(w) => println!("blocked {w} # {tag}"),
                }
            }
        }
        "endpoints" => {
            // A naive checker for comparison: start and end pose only, with the track margin.
            for (qa, qb, tag) in parse_moves(&std::fs::read_to_string(&a[2]).unwrap()) {
                let v = kin.pose_violation(&qa, kin.track()).or_else(|| kin.pose_violation(&qb, kin.track()));
                match v { None => println!("clear # {tag}"), Some(w) => println!("blocked {w} # {tag}") }
            }
        }
        "edge" => {
            // Joint limits from the program, in the chain's order.
            let prog = hun_interp::parser::parse(&src).unwrap();
            let lim: Vec<(f64, f64)> = kin.joints().iter().map(|j| {
                let l = prog.robot.limits.iter().find(|(n, ..)| n == j).unwrap();
                (l.1, l.2)
            }).collect();
            let n: usize = a[2].parse().unwrap();
            let mut r = Rng(a[3].parse().unwrap());
            let scale: f64 = a[4].parse().unwrap();
            let mut found = 0;
            let mut tries = 0u64;
            while found < n {
                tries += 1;
                if tries > 50_000_000 { eprintln!("gave up after {tries} tries, {found} found"); break; }
                let qa: Vec<f64> = lim.iter().map(|(lo, hi)| lo + (hi - lo) * r.u()).collect();
                if kin.move_violation(&qa, &qa).is_some() { continue; }
                let d: Vec<f64> = lim.iter().map(|(lo, hi)| (r.u() * 2.0 - 1.0) * (hi - lo) * scale).collect();
                let at = |s: f64| -> Vec<f64> { qa.iter().zip(&d).zip(&lim).map(|((x, dx), (lo, hi))| (x + dx * s).clamp(*lo, *hi)).collect() };
                if kin.move_violation(&qa, &at(1.0)).is_none() { continue; }
                // bisection: largest s with the move still clear
                let (mut lo, mut hi) = (0.0, 1.0);
                for _ in 0..40 { let m = 0.5 * (lo + hi); if kin.move_violation(&qa, &at(m)).is_none() { lo = m } else { hi = m } }
                let qb = at(lo);
                let f = |v: &[f64]| v.iter().map(|x| format!("{x:?}")).collect::<Vec<_>>().join(" ");
                println!("{} | {} # edge", f(&qa), f(&qb));
                found += 1;
            }
        }
        "step" => {
            // Session step latency through the typed API, worker and inline,
            // with the program's zones and with its zone lines removed.
            use hun_interp::safety::{SafetyCore, StepInput, Verdict};
            let steps: usize = a[2].parse().unwrap();
            let plain: String = src.lines().filter(|l| {
                let t = l.trim_start();
                !(t.starts_with("chain:") || t.starts_with("body:") || t.starts_with("keepout:") || t.starts_with("keepin:"))
            }).map(|l| format!("{l}\n")).collect();
            let joints = kin.joints().to_vec();
            let seeds: Vec<(&str, f64)> = joints.iter().map(|j| (j.as_str(), 0.0)).collect();
            // A small back-and-forth on every joint, clear of the zones.
            let input = |i: usize| -> StepInput {
                let q = 0.05 * ((i % 8) as f64 / 7.0);
                joints.iter().fold(StepInput::new(), |s, j| s.propose(j, q))
            };
            let pct = |mut t: Vec<u64>| -> String {
                t.sort_unstable();
                let p = |x: f64| t[((t.len() - 1) as f64 * x) as usize];
                format!("p50={}ns p95={}ns p99={}ns max={}ns", p(0.5), p(0.95), p(0.99), p(1.0))
            };
            for (name, program) in [("zones", src.as_str()), ("no zones", plain.as_str())] {
                let core = SafetyCore::load(program).unwrap();
                let mut ctl = core.open(&seeds).unwrap();
                let mut t = Vec::with_capacity(steps);
                for i in 0..steps {
                    let inp = input(i);
                    let s = Instant::now();
                    let r = ctl.step(&inp);
                    t.push(s.elapsed().as_nanos() as u64);
                    assert_eq!(r.verdict, Verdict::Accepted, "{name} step {i}: {:?}", r.reject_reasons);
                }
                println!("worker {name}: n={steps} {}", pct(t));
                let t = core.run_inline(&seeds, |ctl| {
                    let mut t = Vec::with_capacity(steps);
                    for i in 0..steps {
                        let inp = input(i);
                        let s = Instant::now();
                        let r = ctl.step(&inp);
                        t.push(s.elapsed().as_nanos() as u64);
                        assert_eq!(r.verdict, Verdict::Accepted);
                    }
                    t
                }).unwrap();
                println!("inline {name}: n={steps} {}", pct(t));
            }
            println!("load={}", std::fs::read_to_string("/proc/loadavg").unwrap_or_default().split_whitespace().take(3).collect::<Vec<_>>().join(" "));
        }
        "bench" => {
            let mv = parse_moves(&std::fs::read_to_string(&a[2]).unwrap());
            let reps: usize = a[3].parse().unwrap();
            let mut t = Vec::new();
            for _ in 0..reps {
                for (qa, qb, _) in &mv {
                    let s = Instant::now();
                    std::hint::black_box(kin.move_violation(qa, qb));
                    t.push(s.elapsed().as_nanos() as u64);
                }
            }
            t.sort_unstable();
            let p = |x: f64| t[((t.len() - 1) as f64 * x) as usize];
            println!("n={} p50={}ns p95={}ns p99={}ns max={}ns load={}", t.len(), p(0.5), p(0.95), p(0.99), p(1.0),
                std::fs::read_to_string("/proc/loadavg").unwrap().split_whitespace().take(3).collect::<Vec<_>>().join(" "));
        }
        _ => panic!("mode"),
    }
}
