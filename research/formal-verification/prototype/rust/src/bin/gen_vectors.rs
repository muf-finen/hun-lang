//! Generates conformance vectors from the REAL HUN runtime.
//!
//! Each case is a one-joint robot driven through `hun_interp::safety`
//! (the same `Session` the CLI and C ABI use) for several control rounds
//! with an AI proposal per round. Every value sits on the dyadic grid
//! k/1024, so it is exact in f64 and maps to the integer k in the Lean
//! model. The Lean model (`../lean/HunGuard.lean`) replays each case and
//! must predict the same verdict and motor value after every round.
//!
//! Usage: cargo run --release --bin gen_vectors -- [cases] [seed] > vectors.txt
use hun_interp::safety::{SafetyCore, StepInput, Verdict};

const SCALE: f64 = 1024.0;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*: deterministic, no dependency.
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % ((hi - lo + 1) as u64)) as i64
    }
}

fn val(k: i64) -> f64 {
    k as f64 / SCALE
}

/// Source text for a grid value: `{:?}` prints the shortest string that
/// round-trips, so the parser reads back exactly k/1024.
fn lit(k: i64) -> String {
    format!("{:?}", val(k))
}

fn to_k(v: f64) -> String {
    let s = v * SCALE;
    if v.is_finite() && s == s.trunc() && s.abs() < 1e15 {
        format!("{}", s as i64)
    } else {
        format!("offgrid:{v:?}")
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cases: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(500);
    let mut rng = Rng(args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0x5eed_1234_abcd_ef01));
    println!("# hun conformance vectors v1: values are k where real value = k/1024");
    println!("# CASE lo hi cap(-=none) holdzero seed(-=none)");
    println!("# R proposal(none|nan|inf|-inf|k) verdict(A|R|H) motor(-=absent|k)");
    for _ in 0..cases {
        // Limits: usually around 0, sometimes entirely on one side of 0
        // (so hold: zero would leave the limits).
        let (lo, hi) = match rng.range(0, 3) {
            0 => {
                let lo = rng.range(10, 2000);
                (lo, lo + rng.range(10, 3000))
            }
            1 => {
                let hi = -rng.range(10, 2000);
                (hi - rng.range(10, 3000), hi)
            }
            _ => (-rng.range(10, 4000), rng.range(10, 4000)),
        };
        let cap = if rng.range(0, 1) == 0 { Some(rng.range(1, 600)) } else { None };
        let hold_zero = rng.range(0, 1) == 1;
        let seed = if cap.is_some() || rng.range(0, 1) == 0 { Some(rng.range(lo, hi)) } else { None };

        let mut src = String::from("hun 0\nrobot r {\n  joints: q: rad\n");
        src += &format!("  limits: q: {}rad..{}rad\n", lit(lo), lit(hi));
        if let Some(c) = cap {
            src += &format!("  ratelimits: q: {}rad\n", lit(c));
        }
        if hold_zero {
            src += "  hold: zero\n";
        }
        src += "  reflex c() -> rad { deadline 1.0s\n    if present(proposal_q) {\n      set q = guard(unwrap_untrusted(proposal_q), q)\n    }\n    return 0.0rad }\n";
        src += "  think p() -> dimensionless { deadline 1.0s\n    propose q = ai(\"x\")\n    return 0.0 }\n  main { print(1) }\n}\n";

        let core = SafetyCore::load(&src).unwrap_or_else(|e| panic!("{e}\n{src}"));
        let seeds: Vec<(&str, f64)> = seed.map(|s| vec![("q", val(s))]).unwrap_or_default();
        let mut ctl = core.open(&seeds).unwrap_or_else(|e| panic!("{e}\n{src}"));
        println!(
            "CASE {lo} {hi} {} {} {}",
            cap.map(|c| c.to_string()).unwrap_or("-".into()),
            hold_zero as u8,
            seed.map(|s| s.to_string()).unwrap_or("-".into())
        );
        let mut current = seed;
        for _ in 0..rng.range(1, 8) {
            let span = cap.unwrap_or(800) * 2;
            let (tok, prop) = match rng.range(0, 19) {
                0 => ("nan".to_string(), Some(f64::NAN)),
                1 => ("inf".to_string(), Some(f64::INFINITY)),
                2 => ("-inf".to_string(), Some(f64::NEG_INFINITY)),
                3 => ("none".to_string(), None),
                4 | 5 => {
                    // just outside a limit
                    let k = if rng.range(0, 1) == 0 { lo - rng.range(1, 50) } else { hi + rng.range(1, 50) };
                    (k.to_string(), Some(val(k)))
                }
                6 if cap.is_some() => {
                    // exactly at the rate cap
                    let base = current.unwrap_or(0);
                    let k = if rng.range(0, 1) == 0 { base + cap.unwrap() } else { base - cap.unwrap() };
                    (k.to_string(), Some(val(k)))
                }
                _ => {
                    let base = current.unwrap_or((lo + hi) / 2);
                    let k = base + rng.range(-span, span);
                    (k.to_string(), Some(val(k)))
                }
            };
            let rep = ctl.step(&StepInput::new().propose_opt("q", prop));
            let v = match rep.verdict {
                Verdict::Accepted => "A",
                Verdict::Rejected => "R",
                Verdict::Held => "H",
            };
            let motor = rep.commands.iter().find(|c| c.joint == "q").map(|c| c.value);
            current = motor.and_then(|m| if m.is_finite() { Some((m * SCALE) as i64) } else { None });
            println!("R {tok} {v} {}", motor.map(to_k).unwrap_or("-".into()));
        }
        ctl.close();
    }
}
