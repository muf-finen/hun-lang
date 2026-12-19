//! D79 (`!` on a bool) and D82 (block-scoped names, bool conditions) were
//! built in parallel branches. This file checks the two together after the
//! merge: the D82 name check must look inside a `!` operand, and a `!`
//! condition must satisfy the D82 bool-condition rule.
//!
//! New test file, appended to tests/ (owner approval for append-only new
//! tests). Written when the merge first failed to compile because the D82
//! name walk had no case for `!`.

use std::collections::HashMap;

fn run(src: &str) -> hun_interp::Outcome {
    hun_interp::run_source(src, 1, &HashMap::new(), &HashMap::new())
}

fn program(main: &str) -> String {
    format!(
        "hun 0\nrobot r {{\n  joints: s: rad\n  sensors: f: N\n  limits: s: -1.0rad..1.0rad\n  hold: keep\n  reflex c() -> rad {{\n    deadline 0.002s\n    return 0.0rad\n  }}\n  think t() -> dimensionless {{\n    deadline 0.1s\n    return 0.0\n  }}\n  main {{\n{main}\n  }}\n}}\n"
    )
}

#[test]
fn not_of_a_visible_bool_is_a_valid_condition() {
    let out = run(&program(
        "    let b = 1.0 > 2.0\n    if !b {\n      set s = guard(0.5rad, s)\n    }",
    ));
    assert_eq!(out.outcome, "ok", "{out:?}");
    assert_eq!(out.motors.get("s").map(String::as_str), Some("0.50rad"), "{out:?}");
}

#[test]
fn name_from_an_ended_block_inside_not_is_a_compile_error() {
    let out = run(&program(
        "    if 1.0 > 0.5 {\n      let b = true\n    }\n    if !b {\n      set s = guard(0.5rad, s)\n    }",
    ));
    assert_eq!(out.outcome, "compile_error", "{out:?}");
    let msg = out.lines.join("\n") + &format!("{out:?}");
    assert!(msg.contains("unknown variable 'b'"), "error must name the ended variable: {msg}");
    assert!(out.motors.is_empty(), "no motor may be commanded: {out:?}");
}

#[test]
fn not_of_a_non_bool_condition_is_a_compile_error() {
    let out = run(&program("    if !1.0rad {\n      set s = guard(0.5rad, s)\n    }"));
    assert_eq!(out.outcome, "compile_error", "{out:?}");
    assert!(out.motors.is_empty(), "{out:?}");
}

#[test]
fn not_inside_and_or_keeps_both_rules() {
    let ok = run(&program(
        "    let a = true\n    if a && !(1.0 > 2.0) {\n      set s = guard(0.25rad, s)\n    }",
    ));
    assert_eq!(ok.outcome, "ok", "{ok:?}");
    assert_eq!(ok.motors.get("s").map(String::as_str), Some("0.25rad"), "{ok:?}");
    let bad = run(&program("    if true || !2 {\n      set s = guard(0.25rad, s)\n    }"));
    assert_eq!(bad.outcome, "compile_error", "{bad:?}");
}
