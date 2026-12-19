//! H-08 (audit 2026-12-20, F11): run-time `/` must fail closed on a unit
//! quotient it does not support. Before the fix the fall-through branch kept
//! the numerator's unit, so `1.0rad / 1.0m` became a value in `rad` and
//! reached `guard` as if it were an angle.
//!
//! The HIR gate types such quotients `Unknown`/rejects them, so these
//! programs are run behind the gate: parse, then drive `Interp` directly
//! (the same method as tests/duplicate_fn.rs). New test file; no existing
//! test is edited.

use hun_interp::checker::Interp;
use hun_interp::parser::parse;

fn run_main(main_body: &str) -> (Option<String>, Option<f64>) {
    let src = format!(
        "hun 0
robot r {{
  joints: shoulder: rad
  sensors: force0: N
  limits: shoulder: -3.0rad..3.0rad
  reflex control() -> rad {{ deadline 0.002s
    return 0.0rad }}
  main {{
    {main_body}
  }}
}}
"
    );
    let prog = parse(&src).expect("parses");
    let mut it = Interp::new(&prog.robot);
    it.run_main();
    let m = it.motors_ref().get("shoulder").copied();
    (it.trap_msg.clone(), m)
}

#[test]
fn unsupported_quotient_traps_and_never_reaches_a_motor() {
    for e in ["1.0rad / 1.0m", "1.0m / 1.0rad", "1.0 / 2.0s", "1.0N / 1.0rad"] {
        let (trap, motor) = run_main(&format!("set shoulder = guard({e}, shoulder)"));
        let t = trap.unwrap_or_else(|| panic!("{e}: no trap"));
        assert!(t.contains("unit algebra not supported"), "{e}: {t}");
        assert_eq!(motor, None, "{e}: a motor was commanded");
    }
}

#[test]
fn supported_quotients_still_work() {
    for e in ["1.0rad / 2.0", "1.0rad / 2.0rad", "1.0rad / 2.0s"] {
        let (trap, _) = run_main(&format!("let x = {e}"));
        assert!(trap.is_none(), "{e}: {trap:?}");
    }
}
