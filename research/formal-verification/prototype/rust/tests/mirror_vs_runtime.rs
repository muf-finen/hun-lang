//! The mirror in `src/lib.rs` must agree with the real runtime.
//!
//! Random one-joint programs run through `hun_interp::safety` (the real
//! Session), with arbitrary f64 proposals (not only grid values), and the
//! mirror replays the same rounds. Any verdict or motor-bit difference
//! fails the test. This is testing, not proof: it shows the copy that
//! Kani checks matches the code it was copied from on these inputs.
use hun_formal_proto::mirror::{apply_set, round_start, Cfg, St};
use hun_interp::safety::{SafetyCore, StepInput, Verdict};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn f(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit()
    }
}

fn lit(v: f64) -> String {
    // `{:?}` round-trips, and always has a '.' or exponent; the HUN lexer
    // reads plain decimals, so avoid exponents by keeping values moderate.
    let s = format!("{v:?}");
    assert!(!s.contains('e'), "literal {s} uses an exponent");
    s
}

#[test]
fn mirror_matches_runtime_on_random_f64_inputs() {
    let mut rng = Rng(0x0dd5_eed5_1234_5678);
    let mut rounds = 0;
    for case in 0..400 {
        let lo = rng.f(-5.0, 1.0);
        let hi = lo + rng.f(0.01, 6.0);
        let cap = if rng.next() % 2 == 0 { Some(rng.f(0.001, 1.0)) } else { None };
        let hold_zero = rng.next() % 2 == 0;
        let seed = if cap.is_some() || rng.next() % 2 == 0 { Some(rng.f(lo, hi)) } else { None };
        let c = Cfg { lo, hi, cap, hold_zero };

        let mut src = format!("hun 0\nrobot r {{\n  joints: q: rad\n  limits: q: {}rad..{}rad\n", lit(lo), lit(hi));
        if let Some(cv) = cap {
            src += &format!("  ratelimits: q: {}rad\n", lit(cv));
        }
        if hold_zero {
            src += "  hold: zero\n";
        }
        src += "  reflex c() -> rad { deadline 1.0s\n    if present(proposal_q) {\n      set q = guard(unwrap_untrusted(proposal_q), q)\n    }\n    return 0.0rad }\n";
        src += "  think p() -> dimensionless { deadline 1.0s\n    propose q = ai(\"x\")\n    return 0.0 }\n  main { print(1) }\n}\n";
        let core = SafetyCore::load(&src).unwrap_or_else(|e| panic!("case {case}: {e}\n{src}"));
        let seeds: Vec<(&str, f64)> = seed.map(|s| vec![("q", s)]).unwrap_or_default();
        let mut ctl = core.open(&seeds).unwrap();

        let mut st = St { motor: seed, anchor: None, travel: 0.0 };
        for _ in 0..(1 + rng.next() % 8) {
            let base = st.motor.unwrap_or((lo + hi) / 2.0);
            let x = match rng.next() % 12 {
                0 => f64::NAN,
                1 => f64::INFINITY,
                2 => f64::NEG_INFINITY,
                3 => lo - rng.f(0.0, 0.5),
                4 => hi + rng.f(0.0, 0.5),
                5 if cap.is_some() => base + cap.unwrap(), // exactly at cap in f64
                _ => base + rng.f(-1.0, 1.0) * cap.unwrap_or(1.0) * 2.0,
            };
            let rep = ctl.step(&StepInput::new().propose("q", x));
            let s0 = round_start(&c, &st);
            let (n, rejected) = apply_set(&c, &s0, x);
            let real_rejected = match rep.verdict {
                Verdict::Accepted => false,
                Verdict::Rejected => true,
                Verdict::Held => panic!("case {case}: unexpected trap"),
            };
            let real_motor = rep.commands.iter().find(|m| m.joint == "q").map(|m| m.value.to_bits());
            assert_eq!(
                (rejected, n.motor.map(f64::to_bits)),
                (real_rejected, real_motor),
                "case {case}: x={x:?} cfg={c:?} state={s0:?}\n{src}"
            );
            st = n;
            rounds += 1;
        }
        ctl.close();
    }
    assert!(rounds > 1000, "too few rounds: {rounds}");
}
