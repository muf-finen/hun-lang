//! Research prototype for HUN formal verification (not part of the HUN
//! build; nothing here is linked into `hun-interp`).
//!
//! - [`mirror`]: a line-by-line copy of the guard decision in
//!   `src/checker.rs` (written at commit effe43d, re-checked at d34edef)
//!   as a pure function, in f64.
//! - `proofs` (only under `cargo kani`): Kani harnesses that check the
//!   mirror for every f64 input, and one harness that runs the real
//!   interpreter.
//! - `tests/mirror_vs_runtime.rs`: differential test, mirror vs the real
//!   `hun_interp::safety` runtime on random inputs, so the mirror cannot
//!   drift from the code it copies without a test failing.

pub mod mirror {
    /// Same formula as `rate_eps` in `src/checker.rs`.
    pub fn rate_eps(cap: f64) -> f64 {
        cap.abs() * 1e-9 + 1e-12
    }

    #[derive(Debug, Clone, Copy)]
    pub struct Cfg {
        pub lo: f64,
        pub hi: f64,
        pub cap: Option<f64>,
        pub hold_zero: bool,
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct St {
        pub motor: Option<f64>,
        pub anchor: Option<f64>,
        pub travel: f64,
    }

    /// The reject test of the `"guard"` builtin, origin checks passed in
    /// as one flag. Returns true when guard ACCEPTS `x`.
    pub fn accepts(c: &Cfg, s: &St, x: f64, origin_bad: bool) -> bool {
        let prev_motor = s.motor;
        let never_commanded = prev_motor.is_none();
        let first_in_round = never_commanded && s.anchor.is_none();
        let anchor = s.anchor.or(prev_motor).or(Some(0.0));
        let rate_bad = c
            .cap
            .map(|cap| {
                let eps = cap + rate_eps(cap);
                let endpoint_bad = anchor.is_some_and(|prev| (x - prev).abs() > eps);
                let step = match prev_motor {
                    Some(p) => (x - p).abs(),
                    None => 0.0,
                };
                let travelled = s.travel + step;
                endpoint_bad || travelled > eps
            })
            .unwrap_or(false)
            && !first_in_round;
        !(!x.is_finite() || x < c.lo || x > c.hi || rate_bad || origin_bad)
    }

    /// `set j = guard(x, j)` then hold on reject.
    pub fn apply_set(c: &Cfg, s: &St, x: f64) -> (St, bool) {
        if accepts(c, s, x, false) {
            let mut n = *s;
            if c.cap.is_some() {
                if n.anchor.is_none() {
                    n.anchor = Some(s.motor.unwrap_or(0.0));
                }
                let step = match s.motor {
                    Some(p) => (x - p).abs(),
                    None => 0.0,
                };
                n.travel += step;
            }
            n.motor = Some(x);
            (n, false)
        } else {
            let mut n = *s;
            if c.hold_zero && c.cap.is_none() {
                n.motor = Some(0.0);
            }
            (n, true)
        }
    }

    /// `anchor_rates` at round start.
    pub fn round_start(c: &Cfg, s: &St) -> St {
        St { motor: s.motor, anchor: if c.cap.is_some() { s.motor } else { None }, travel: 0.0 }
    }
}

#[cfg(kani)]
mod proofs {
    use super::mirror::*;

    fn any_finite() -> f64 {
        let v: f64 = kani::any();
        kani::assume(v.is_finite());
        v
    }

    fn any_cfg() -> Cfg {
        let lo = any_finite();
        let hi = any_finite();
        kani::assume(lo < hi);
        let cap = if kani::any() {
            let c = any_finite();
            kani::assume(c > 0.0);
            Some(c)
        } else {
            None
        };
        Cfg { lo, hi, cap, hold_zero: kani::any() }
    }

    fn any_state() -> St {
        let motor = if kani::any() { Some(any_finite()) } else { None };
        let anchor = if kani::any() { Some(any_finite()) } else { None };
        let travel = any_finite();
        kani::assume(travel >= 0.0);
        St { motor, anchor, travel }
    }

    /// P1 on the mirror, for EVERY f64 (NaN, infinities, subnormals).
    #[kani::proof]
    fn accepted_value_is_finite_and_in_limits() {
        let c = any_cfg();
        let s = any_state();
        let x: f64 = kani::any();
        if accepts(&c, &s, x, false) {
            assert!(x.is_finite());
            assert!(c.lo <= x && x <= c.hi);
        }
    }

    /// P4 on the mirror: an accepted move of a capped joint that already
    /// has a value stays within cap + rate_eps(cap) of the anchor.
    #[kani::proof]
    fn accepted_move_respects_cap_plus_eps() {
        let c = any_cfg();
        let s = any_state();
        kani::assume(s.motor.is_some());
        let x: f64 = kani::any();
        if let Some(cap) = c.cap {
            if accepts(&c, &s, x, false) {
                let a = s.anchor.or(s.motor).unwrap();
                assert!((x - a).abs() <= cap + rate_eps(cap));
            }
        }
    }

    /// Expected to FAIL: without the epsilon the cap does not hold exactly
    /// in f64. Kept to show where the integer Lean model and f64 differ.
    #[kani::proof]
    #[kani::should_panic]
    fn accepted_move_respects_cap_exactly_fails() {
        let c = any_cfg();
        let s = any_state();
        kani::assume(s.motor.is_some());
        let x: f64 = kani::any();
        if let Some(cap) = c.cap {
            if accepts(&c, &s, x, false) {
                let a = s.anchor.or(s.motor).unwrap();
                assert!((x - a).abs() <= cap);
            }
        }
    }

    /// P2 on the mirror: a reject under hold: keep never changes the motor.
    #[kani::proof]
    fn reject_under_keep_leaves_motor() {
        let mut c = any_cfg();
        c.hold_zero = false;
        let s = any_state();
        let x: f64 = kani::any();
        let (n, rejected) = apply_set(&c, &s, x);
        if rejected {
            assert!(n.motor.map(f64::to_bits) == s.motor.map(f64::to_bits));
        }
    }

    /// The real interpreter on a fixed program, symbolic AI value.
    #[kani::proof]
    fn real_interp_any_proposal_stays_in_limits() {
        use hun_interp::checker::Interp;
        use hun_interp::parser;
        const SRC: &str = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_shoulder) {\n      set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose shoulder = ai(\"x\")\n    return 0.0 }\n  main { print(1) }\n}\n";
        let prog = parser::parse(SRC).expect("parses");
        let mut it = Interp::new(&prog.robot);
        let x: f64 = kani::any();
        it.sensors.insert("ai:shoulder".to_string(), x);
        it.run_main();
        it.run_round();
        if let Some(v) = it.motors_ref().get("shoulder") {
            assert!(v.is_finite() && *v >= -3.0 && *v <= 3.0);
        }
    }
}
