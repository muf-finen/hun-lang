//! `for` bounds must fit i32 (audit 2026-12-19, A-23 / RT-6).
//!
//! SPEC section 3 says integers are i32, and an integer literal outside
//! i32 is a compile error everywhere else ("i32 literal out of range").
//! `for i in A..<B` stored its bounds as u32, so `4294967294..<4294967298`
//! wrapped: a release build skipped the loop without a word, a debug
//! build panicked, and `3000000000..<3000000002` gave a loop variable
//! outside i32. A bound outside i32 is now the same compile error.
//!
//! New test file (owner approval for append-only new tests).

use hun_interp::run_source;
use hun_interp::safety::SafetyCore;
use std::collections::HashMap;

fn prog(range: &str) -> String {
    format!(
        "hun 0\nrobot r {{\n  joints: a: rad\n  limits: a: -3.0rad..3.0rad\n  hold: keep\n  reflex ctl() -> rad {{\n    deadline 0.002s\n    for i in {range} {{\n      print(i)\n    }}\n    return 0.0rad\n  }}\n  think plan() -> dimensionless {{ deadline 0.1s return 0.0 }}\n  main {{ print(0) }}\n}}\n"
    )
}

#[test]
fn for_bounds_outside_i32_are_a_compile_error() {
    for range in ["4294967294..<4294967298", "3000000000..<3000000002", "0..<2147483648", "2147483648..<2147483649", "0..<99999999999999999999"] {
        let src = prog(range);
        let o = run_source(&src, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(o.outcome, "compile_error", "{range}: {o:?}");
        let e = o.error.clone().unwrap_or_default();
        assert!(e.contains("i32 literal out of range"), "{range}: {e}");
        let typed = SafetyCore::load(&src);
        assert!(typed.is_err(), "{range}: the typed API must refuse it too");
    }
}

#[test]
fn for_bounds_inside_i32_still_run() {
    let o = run_source(&prog("2147483645..<2147483647"), 1, &HashMap::new(), &HashMap::new());
    assert_eq!(o.outcome, "ok", "{o:?}");
    assert_eq!(o.lines, vec!["0", "2147483645", "2147483646"], "{o:?}");
    let o = run_source(&prog("0..<3"), 1, &HashMap::new(), &HashMap::new());
    assert_eq!(o.lines, vec!["0", "0", "1", "2"], "{o:?}");
}

#[test]
fn the_cli_check_refuses_it_too() {
    let dir = std::env::temp_dir().join(format!("hun-for-i32-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("for.hun");
    std::fs::write(&f, prog("4294967294..<4294967298")).unwrap();
    for extra in [vec!["--check"], vec!["--compile", dir.join("for.rs").to_str().unwrap()], vec![]] {
        let mut args = vec![f.to_str().unwrap()];
        args.extend(extra.iter().copied());
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_hun-interp")).args(&args).output().unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert_eq!(out.status.code(), Some(2), "{args:?}: {text}");
        assert!(text.contains("i32 literal out of range"), "{args:?}: {text}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
