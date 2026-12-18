//! How long does the guard DECISION itself take? Times the mirror's
//! `accepts` (the arithmetic part of `guard`, no HashMap or String work)
//! so the report can compare it with a full round from docs/BENCHMARKS.md.
//! Usage: cargo run --release --bin guard_cost
use hun_formal_proto::mirror::{accepts, Cfg, St};
use std::hint::black_box;
use std::time::Instant;

fn main() {
    let c = Cfg { lo: -3.0, hi: 3.0, cap: Some(0.1), hold_zero: false };
    let s = St { motor: Some(0.5), anchor: Some(0.5), travel: 0.02 };
    let n: u64 = 50_000_000;
    let mut samples = Vec::new();
    for _ in 0..7 {
        let t = Instant::now();
        let mut acc = 0u64;
        for i in 0..n {
            let x = 0.5 + ((i & 255) as f64) * 0.001;
            acc += accepts(black_box(&c), black_box(&s), black_box(x), false) as u64;
        }
        black_box(acc);
        samples.push(t.elapsed().as_secs_f64() * 1e9 / n as f64);
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!("guard decision (mirror): median {:.2} ns/call over 7 runs of {n} calls (min {:.2}, max {:.2})", samples[3], samples[0], samples[6]);
}
