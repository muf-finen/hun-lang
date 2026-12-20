//! H-08 (compiled side, SAFETY_CONTRACT S14): the `--compile` runtime must
//! fail closed on an unsupported unit quotient exactly like the interpreter
//! (PR #122, tests/unit_quotient_trap.rs). The HIR gate already rejects these
//! quotients in source, so no valid program reaches the fall-through; the
//! generated runtime is therefore tested directly: its `/` unit table is
//! cut out of real `--compile` output, built with rustc, and compared with
//! the interpreter's unit table and trap reason for the same operands.
//! New test file; no existing test is edited.

use hun_interp::checker::Interp;
use hun_interp::parser::parse;
use std::process::Command;

const UNITS: [&str; 12] = ["", "rad", "m", "s", "kg", "N", "J", "m/s", "rad/s", "m/s2", "rad/s2", "N/s"];

/// Interpreter reference: Ok(unit) or Err(trap text) for `1.0<u> / 2.0<v>`.
fn interp_quotient(u: &str, v: &str) -> Option<Result<String, String>> {
    let src = format!(
        "hun 0\nrobot r {{\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  \
         reflex control() -> rad {{ deadline 0.002s\n    return 0.0rad }}\n  main {{\n    \
         let a = 1.0{u}\n    let b = 2.0{v}\n    let x = a / b\n    print(x)\n  }}\n}}\n"
    );
    let prog = parse(&src).ok()?;
    let mut it = Interp::new(&prog.robot);
    it.run_main();
    Some(match it.trap_msg.clone() {
        Some(t) => Err(t),
        None => Ok(it.out.first().cloned().unwrap_or_default()),
    })
}

#[test]
fn compiled_unit_table_matches_interpreter_trap_for_trap() {
    let dir = std::env::temp_dir().join(format!("hun-h08c-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let interp = env!("CARGO_BIN_EXE_hun-interp");
    let hun = dir.join("p.hun");
    std::fs::write(&hun, "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex control() -> rad { deadline 0.002s\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main {\n    let x = 1.0rad / 2.0\n    print(x)\n  }\n}\n").unwrap();
    let rs = dir.join("p.rs");
    let o = Command::new(interp).args([hun.to_str().unwrap(), "--compile", rs.to_str().unwrap()]).output().unwrap();
    assert!(o.status.success(), "--compile failed: {}", String::from_utf8_lossy(&o.stdout));
    let gen = std::fs::read_to_string(&rs).unwrap();

    // Cut `unit_div` out of the generated runtime (top-level fn, closes at col 0).
    let start = gen.find("fn unit_div(").expect("generated runtime has no unit_div: the `/` table is not fail-closed (H-08)");
    let end = start + gen[start..].find("\n}\n").unwrap() + 3;
    let mut h = String::from("#![allow(dead_code)]\n");
    h.push_str(&gen[start..end]);
    h.push_str("fn main() {\n  let us: [&str; 12] = [");
    for u in UNITS { h.push_str(&format!("{u:?}, ")); }
    h.push_str("];\n  for a in us.iter() { for b in us.iter() {\n    match unit_div(a, b) { Some(u) => println!(\"{}|{}|ok|{}\", a, b, u), None => println!(\"{}|{}|trap|\", a, b) }\n  } }\n}\n");
    let hr = dir.join("h.rs");
    std::fs::write(&hr, h).unwrap();
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "rustc".into());
    let exe = dir.join("h.exe");
    let r = Command::new(&rustc).args([hr.to_str().unwrap(), "-o", exe.to_str().unwrap()]).output().unwrap();
    assert!(r.status.success(), "harness: {}", String::from_utf8_lossy(&r.stderr));
    let out = String::from_utf8(Command::new(&exe).output().unwrap().stdout).unwrap();

    let (mut traps, mut checked) = (0, 0);
    for line in out.lines() {
        let f: Vec<&str> = line.split('|').collect();
        let (a, b, kind, unit) = (f[0], f[1], f[2], f[3]);
        let Some(res) = interp_quotient(a, b) else { continue };
        checked += 1;
        match res {
            Err(t) => {
                traps += 1;
                assert!(t.contains(&format!("unit algebra not supported: {a}/{b}")) || t.contains("division by zero"), "{a}/{b}: {t}");
                assert_eq!(kind, "trap", "{a}/{b}: interpreter traps ({t}) but compiled keeps a unit ({unit:?})");
            }
            Ok(_) => assert_eq!(kind, "ok", "{a}/{b}: interpreter accepts but compiled traps"),
        }
    }
    assert!(traps >= 10 && checked >= 30, "too few cases: {traps} traps of {checked}");
    let _ = std::fs::remove_dir_all(&dir);
}
