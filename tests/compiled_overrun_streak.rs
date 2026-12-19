// D94: the transpiled binary must keep the reflex overrun streak exactly
// as the interpreter does (SPEC section 5: 10 consecutive reflex overruns
// = trap+HOLD). Before D94 the generated code only counted overruns, so a
// compiled program that overran every round ended `ok` with rc 0 where
// the interpreter trapped with rc 4 (found on the arm64 CI runner under
// Rust 1.100.1, where the compiled code became slow enough to overrun).
//
// The reflex here overruns on any host: its deadline is 1 microsecond
// and its body runs a 200000-iteration loop, so the outcome does not
// depend on the speed of the machine. Every round overruns, which makes
// the overrun count and the printed counter values deterministic, so the
// full --json is compared byte-for-byte.

use std::path::PathBuf;
use std::process::Command;

fn run(exe: &str, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(exe).args(args).output().expect("run binary");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn json_field<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("\"{key}\":");
    let start = json.find(&pat)? + pat.len();
    let rest = &json[start..];
    let end = if rest.starts_with('"') {
        let close = rest[1..].find('"')? + 2;
        close
    } else if rest.starts_with('[') {
        rest.find(']')? + 1
    } else {
        rest.find(|c: char| c == ',' || c == '}')?
    };
    Some(&rest[..end])
}

struct Tmp(PathBuf);
impl Tmp {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!("{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
}
impl Drop for Tmp {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

/// Compile `src` with --compile + rustc -O, run interpreter and binary
/// with the same args, return ((irc, ijson), (grc, gjson)).
fn both(tag: &str, src: &str, args: &[&str]) -> ((i32, String), (i32, String)) {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty())
        .unwrap_or_else(|| "rustc".to_string());
    let interp = env!("CARGO_BIN_EXE_hun-interp").to_string();
    let tmp = Tmp::new(&format!("hun-streak-{tag}"));
    let hun = tmp.0.join(format!("{tag}.hun"));
    std::fs::write(&hun, src).unwrap();
    let hp = hun.to_string_lossy().into_owned();
    let rs = tmp.0.join(format!("{tag}.rs"));
    let (crc, cout, cerr) = run(&interp, &[&hp, "--compile", rs.to_string_lossy().as_ref()]);
    assert_eq!(crc, 0, "{tag}: --compile must succeed: {cout}{cerr}");
    let exe = tmp.0.join(format!("{tag}.exe"));
    let r = Command::new(&rustc)
        .args(["-O", &rs.to_string_lossy(), "-o", &exe.to_string_lossy()])
        .output().expect("rustc");
    assert!(r.status.success(), "{tag}: rustc failed: {}", String::from_utf8_lossy(&r.stderr));
    let mut full: Vec<&str> = vec![&hp, "--json"];
    full.extend_from_slice(args);
    let (irc, iout, _) = run(&interp, &full);
    let (grc, gout, _) = run(&exe.to_string_lossy(), &full);
    ((irc, iout.trim().to_string()), (grc, gout.trim().to_string()))
}

const ALWAYS_OVERRUNS: &str = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.000001s\n    for i in 0..<200000 { let x = 0.001rad }\n    print(overruns())\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s return 0.0 }\n  main { print(0) }\n}\n";

#[test]
fn compiled_binary_traps_on_the_10th_consecutive_reflex_overrun() {
    let ((irc, ij), (grc, gj)) = both("always", ALWAYS_OVERRUNS, &["--rounds", "12"]);

    // The interpreter is the reference: trap at the 10th round.
    assert_eq!(irc, 4, "interp must trap on the 10-streak: {ij}");
    assert_eq!(json_field(&ij, "outcome"), Some("\"trap\""), "interp: {ij}");
    assert_eq!(json_field(&ij, "overruns"), Some("10"), "interp: {ij}");

    // The compiled binary must do the same thing, field by field ...
    assert_eq!(grc, 4, "compiled must trap with rc 4 (interp rc {irc})\ncompiled: {gj}\ninterp: {ij}");
    for key in ["outcome", "trap", "overruns", "hold", "motors", "lines"] {
        assert_eq!(json_field(&gj, key), json_field(&ij, key),
            "field {key} differs\ncompiled: {gj}\ninterp: {ij}");
    }
    // ... and byte-for-byte (S14).
    assert_eq!(gj, ij, "full --json must match\ncompiled: {gj}\ninterp: {ij}");
}

// Think overruns are counted but never trap, in either engine (the
// streak is a reflex rule, SPEC section 5). This pins that the D94
// change did not start trapping on think overruns. The reflex is light
// with a 1 s deadline, so it never overruns; think overruns every round.
#[test]
fn think_overruns_are_counted_but_never_trap_in_either_engine() {
    let src = "hun 0\nrobot r {\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 1.0s\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.000001s\n    for i in 0..<200000 { let x = 0.001 }\n    return 0.0 }\n  main { print(0) }\n}\n";
    let ((irc, ij), (grc, gj)) = both("think", src, &["--rounds", "12"]);
    assert_eq!(irc, 0, "interp: think overruns must not trap: {ij}");
    assert_eq!(json_field(&ij, "overruns"), Some("12"), "interp: {ij}");
    assert_eq!(grc, 0, "compiled: think overruns must not trap: {gj}");
    assert_eq!(gj, ij, "full --json must match\ncompiled: {gj}\ninterp: {ij}");
}
