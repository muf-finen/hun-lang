// D87: text mode shows the events that `--json` reports. Before, a run
// that ended `ok` printed neither its MULTI_SET reasons nor its HOLD
// lines (a missing sensor), and a `reject` run printed no HOLD lines, so
// a reader of the text output could not see that a joint was commanded
// twice or that the robot held. The verdict token stays the last line.

use std::path::PathBuf;
use std::process::Command;

const MULTI_AND_MISSING: &str = "hun 0\nrobot r {\n  joints: a: rad\n  sensors: s: rad\n  limits: a: -1.0rad..1.0rad\n  reflex c() -> rad { deadline 0.5s\n    set a = guard(0.1rad, a)\n    set a = guard(0.2rad, a)\n    if present(sense s) { set a = guard(sense s, a) }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.5s return 0.0 }\n  main { print(1) }\n}\n";

// hold: zero on a joint without ratelimits: the reject zeroes the joint.
const REJECT_ZERO: &str = "hun 0\nrobot r {\n  joints: a: rad\n  limits: a: -1.0rad..1.0rad\n  hold: zero\n  reflex c() -> rad { deadline 0.5s\n    set a = guard(0.5rad, a)\n    set a = guard(9.0rad, a)\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.5s return 0.0 }\n  main { print(1) }\n}\n";

struct Tmp(PathBuf);
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tmp(tag: &str) -> Tmp {
    let p = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("hun-d87-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    Tmp(p)
}

fn run(exe: &str, args: &[&str]) -> (i32, String) {
    let o = Command::new(exe).args(args).output().expect("run");
    (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned())
}

fn interp_text(t: &Tmp, name: &str, src: &str) -> (String, i32, String) {
    let f = t.0.join(format!("{name}.hun"));
    std::fs::write(&f, src).unwrap();
    let fp = f.to_string_lossy().into_owned();
    let (rc, out) = run(env!("CARGO_BIN_EXE_hun-interp"), &[&fp]);
    (fp, rc, out)
}

#[test]
fn ok_run_prints_multi_set_reasons_and_hold_lines() {
    let t = tmp("ok");
    let (_, rc, out) = interp_text(&t, "m", MULTI_AND_MISSING);
    assert_eq!(rc, 0, "{out}");
    let lines: Vec<&str> = out.lines().collect();
    assert!(lines.iter().any(|l| l.starts_with("REJECT_REASON ") && l.contains("MULTI_SET")), "MULTI_SET reason missing from text mode:\n{out}");
    assert!(lines.iter().any(|l| *l == "HOLD(keep) (missing sensor)"), "HOLD line missing from text mode:\n{out}");
    assert_eq!(lines.last().copied(), Some("OK"), "the verdict stays the last line:\n{out}");
}

#[test]
fn reject_run_prints_its_hold_lines() {
    let t = tmp("rej");
    let (_, rc, out) = interp_text(&t, "z", REJECT_ZERO);
    assert_eq!(rc, 3, "{out}");
    let lines: Vec<&str> = out.lines().collect();
    assert!(lines.iter().any(|l| l.starts_with("HOLD(zero)") && l.contains("(reject)")), "HOLD(zero) reject line missing:\n{out}");
    assert_eq!(lines.last().copied(), Some("REJECT"), "{out}");
}

#[test]
fn compiled_binary_prints_the_same_text() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "rustc".to_string());
    let t = tmp("cmp");
    for (name, src) in [("m", MULTI_AND_MISSING), ("z", REJECT_ZERO)] {
        let (fp, irc, iout) = interp_text(&t, name, src);
        let rs = t.0.join(format!("{name}.rs"));
        let (crc, _) = run(env!("CARGO_BIN_EXE_hun-interp"), &[&fp, "--compile", &rs.to_string_lossy()]);
        assert_eq!(crc, 0, "{name}: --compile");
        let exe = t.0.join(format!("{name}.exe"));
        let r = Command::new(&rustc).args(["-O", &rs.to_string_lossy(), "-o", &exe.to_string_lossy()]).output().expect("rustc");
        assert!(r.status.success(), "{name}: rustc: {}", String::from_utf8_lossy(&r.stderr));
        let (grc, gout) = run(&exe.to_string_lossy(), &[&fp]);
        assert_eq!((grc, gout.as_str()), (irc, iout.as_str()), "{name}: compiled text output must equal the interpreter's");
    }
}
