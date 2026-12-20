// D93: a number literal that is not zero but is too small for an f64
// (`1e-400`) used to become 0 without a word, so `guard(1e-400rad, a)`
// commanded 0rad with outcome `ok`. It is a compile error now, in every
// path that reads source (the lexer is shared). Literals that are really
// zero, and small literals an f64 can hold, are unchanged.

use std::collections::HashMap;
use std::process::Command;

use hun_interp::run_source;

fn prog(lit: &str) -> String {
    format!(
        "hun 0\nrobot r {{\n  joints: a: rad\n  limits: a: -1.0rad..1.0rad\n  reflex c() -> rad {{ deadline 0.5s\n    set a = guard({lit}rad, a)\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 0.5s return 0.0 }}\n  main {{ print(1) }}\n}}\n"
    )
}

fn run(lit: &str) -> hun_interp::Outcome {
    run_source(&prog(lit), 1, &HashMap::new(), &HashMap::new())
}

#[test]
fn a_nonzero_literal_that_underflows_to_zero_is_a_compile_error() {
    for lit in ["1e-400", "2.5e-330", "0.0001e-330", "9E-999"] {
        let out = run(lit);
        assert_eq!(out.outcome, "compile_error", "{lit} must not compile: {out:?}");
        let msg = out.error.as_deref().unwrap_or("");
        assert!(msg.contains(lit) && msg.contains("D93"), "{lit}: the error names the literal and D93: {msg}");
        assert!(out.motors.is_empty(), "{lit}: no motor may be commanded: {:?}", out.motors);
    }
}

#[test]
fn zero_and_representable_small_literals_still_compile() {
    for (lit, want) in [("0.0", 0.0), ("0e-400", 0.0), ("0.000e5", 0.0), ("1e-300", 1e-300), ("4e-320", 4e-320)] {
        let out = run(lit);
        assert_eq!(out.outcome, "ok", "{lit} must still compile and run: {out:?}");
        let exact = out.motors_exact.get("a").cloned().unwrap_or_default();
        let v: f64 = exact.trim_end_matches("rad").parse().unwrap_or(f64::NAN);
        assert_eq!(v, want, "{lit}: motors_exact {exact}");
    }
}

#[test]
fn an_underflowing_literal_outside_guard_is_refused_too() {
    let src = "hun 0\nrobot r {\n  joints: a: rad\n  limits: a: -1.0rad..1.0rad\n  reflex c() -> rad { deadline 0.5s return 0.0rad }\n  think p() -> dimensionless { deadline 0.5s return 0.0 }\n  main { print(1e-400) }\n}\n";
    let out = run_source(src, 1, &HashMap::new(), &HashMap::new());
    assert_eq!(out.outcome, "compile_error", "{out:?}");
}

#[test]
fn cli_check_and_compile_refuse_the_literal() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("hun-d93-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let hun = dir.join("u.hun");
    std::fs::write(&hun, prog("1e-400")).unwrap();
    let exe = env!("CARGO_BIN_EXE_hun-interp");
    let check = Command::new(exe).arg(&hun).arg("--check").output().unwrap();
    assert_eq!(check.status.code(), Some(2), "--check must be a compile error (exit 2)");
    let rs = dir.join("u.rs");
    let comp = Command::new(exe).arg(&hun).arg("--compile").arg(&rs).output().unwrap();
    assert_ne!(comp.status.code(), Some(0), "--compile must refuse");
    assert!(!rs.exists(), "--compile must not write a file");
    let _ = std::fs::remove_dir_all(&dir);
}
