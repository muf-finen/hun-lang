// D88: printed output is capped at 1 MiB per run (CLI, `run_source`,
// `hun_run_json`, the `--compile` binary) and per step (`Session`). A
// program that prints more traps with HOLD instead of growing the host's
// memory without limit. Each printed line counts its bytes plus one for
// the line break.
//
// The programs print a 100-character string literal in a bounded loop,
// so every line is 101 bytes and the totals below do not depend on the
// machine: 12,000 lines are 1,212,000 bytes (over 1 MiB = 1,048,576) and
// 6,000 lines are 606,000 bytes (under it).

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;

use hun_interp::{run_source, Session};

const CAP: usize = 1024 * 1024;

fn prog(lines_per_round: u32) -> String {
    let text = "x".repeat(100);
    format!(
        "hun 0\nrobot r {{\n  joints: a: rad\n  limits: a: -1.0rad..1.0rad\n  reflex c() -> rad {{ deadline 10.0s\n    for i in 0..<{lines_per_round} {{ print(\"{text}\") }}\n    set a = guard(0.5rad, a)\n    return 0.0rad }}\n  think p() -> dimensionless {{ deadline 10.0s return 0.0 }}\n  main {{ print(0) }}\n}}\n"
    )
}

fn printed_bytes(lines: &[String]) -> usize {
    lines.iter().map(|l| l.len() + 1).sum()
}

#[test]
fn a_run_that_prints_more_than_1_mib_traps() {
    let out = run_source(&prog(12_000), 1, &HashMap::new(), &HashMap::new());
    assert_eq!(out.outcome, "trap", "{:?}", out.trap);
    let reason = out.trap.as_deref().unwrap_or("");
    assert!(reason.contains("print output over 1 MiB"), "trap reason must name the cap: {reason}");
    assert!(printed_bytes(&out.lines) <= CAP, "kept output must stay within the cap: {} bytes", printed_bytes(&out.lines));
}

#[test]
fn the_cap_counts_the_whole_run_across_rounds() {
    // 6,000 lines a round: under the cap in one round, over it by round 2.
    let one = run_source(&prog(6_000), 1, &HashMap::new(), &HashMap::new());
    assert_eq!(one.outcome, "ok", "{:?}", one.trap);
    let two = run_source(&prog(6_000), 2, &HashMap::new(), &HashMap::new());
    assert_eq!(two.outcome, "trap", "{:?}", two.trap);
    assert!(two.trap.as_deref().unwrap_or("").contains("print output over 1 MiB"), "{:?}", two.trap);
}

#[test]
fn a_session_gets_the_cap_per_step() {
    let mut seeds = HashMap::new();
    seeds.insert("a".to_string(), 0.0);
    let (s, e) = Session::open(&prog(6_000), &seeds, &HashMap::new());
    let mut s = s.unwrap_or_else(|| panic!("open failed: {e:?}"));
    for i in 0..3 {
        let o = s.step(&HashMap::new(), &HashMap::new());
        assert_eq!(o.outcome, "ok", "step {i}: 606,000 bytes a step is under the cap: {:?}", o.trap);
        assert_eq!(o.lines.len(), 6_000, "step {i}");
    }
    let (s, e) = Session::open(&prog(12_000), &seeds, &HashMap::new());
    let mut s = s.unwrap_or_else(|| panic!("open failed: {e:?}"));
    let o = s.step(&HashMap::new(), &HashMap::new());
    assert_eq!(o.outcome, "trap", "{:?}", o.trap);
    assert!(o.trap.as_deref().unwrap_or("").contains("print output over 1 MiB"), "{:?}", o.trap);
    assert!(printed_bytes(&o.lines) <= CAP, "{} bytes", printed_bytes(&o.lines));
}

#[test]
fn printing_under_the_cap_is_unchanged() {
    let out = run_source(&prog(3), 2, &HashMap::new(), &HashMap::new());
    assert_eq!(out.outcome, "ok", "{:?}", out.trap);
    assert_eq!(out.lines.len(), 7, "main's line plus 3 a round: {:?}", out.lines.len());
}

// --- the transpiled binary keeps the same cap -----------------------------

fn run(exe: &str, args: &[&str]) -> (i32, String) {
    let out = Command::new(exe).args(args).output().expect("run binary");
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned())
}

fn trap_field(json: &str) -> Option<String> {
    let start = json.find("\"trap\":\"")? + "\"trap\":\"".len();
    let end = json[start..].find('"')?;
    Some(json[start..start + end].to_string())
}

struct Tmp(PathBuf);
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn compiled_binary_traps_on_the_print_cap_like_the_interpreter() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "rustc".to_string());
    let interp = env!("CARGO_BIN_EXE_hun-interp");
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("hun-print-cap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let tmp = Tmp(dir);
    let hun = tmp.0.join("cap.hun");
    std::fs::write(&hun, prog(12_000)).unwrap();
    let hp = hun.to_string_lossy().into_owned();
    let rs = tmp.0.join("cap.rs");
    let (crc, cout) = run(interp, &[&hp, "--compile", &rs.to_string_lossy()]);
    assert_eq!(crc, 0, "--compile must succeed: {cout}");
    let exe = tmp.0.join("cap.exe");
    let r = Command::new(&rustc)
        .args(["-O", &rs.to_string_lossy(), "-o", &exe.to_string_lossy()])
        .output()
        .expect("rustc");
    assert!(r.status.success(), "rustc failed: {}", String::from_utf8_lossy(&r.stderr));
    let (irc, ij) = run(interp, &[&hp, "--json"]);
    let (grc, gj) = run(&exe.to_string_lossy(), &[&hp, "--json"]);
    assert_eq!(irc, 4, "interpreter must trap (rc 4)");
    assert_eq!(grc, 4, "compiled binary must trap (rc 4)");
    let it = trap_field(&ij).unwrap_or_default();
    assert!(it.contains("print output over 1 MiB"), "interp trap: {it}");
    assert_eq!(trap_field(&gj).unwrap_or_default(), it, "both engines give the same trap reason");
    assert_eq!(ij.len(), gj.len(), "same --json size from both engines");
}
