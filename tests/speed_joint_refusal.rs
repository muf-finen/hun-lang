//! D103: a session sets a speed joint to 0 when a round releases no command
//! for it. A speed joint that could not be set to 0 is therefore refused when
//! a session program is loaded: 0 is outside its limits, or its ratelimit is
//! too small for one step to 0 from every value its limits allow, by the
//! comparison `guard` makes (D38.1). One-shot paths do not change.
//!
//! The programs are written in the exact policy shape, so that
//! `FastPolicy::recognize` returning `None` is due to the refusal.

use std::collections::HashMap;
use std::ffi::CString;
use std::path::PathBuf;
use std::process::Command;

use hun_interp::checker::speed_stop_violation;
use hun_interp::fastpolicy::FastPolicy;
use hun_interp::ffi::{hun_session_close, hun_session_open};
use hun_interp::safety::SafetyCore;
use hun_interp::{run_source, Session};

fn program(unit: &str, lo: &str, hi: &str, cap: Option<&str>) -> String {
    let rate = cap.map(|c| format!("  ratelimits: w: {c}{unit}\n")).unwrap_or_default();
    format!(
        "hun 0\nrobot r {{\n  joints: w: {unit}\n  limits: w: {lo}{unit}..{hi}{unit}\n{rate}  hold: keep\n  reflex enforce() -> dimensionless {{\n    deadline 0.002s\n    if present(proposal_w) {{ set w = guard(unwrap_untrusted(proposal_w), w) }}\n    return 0.0\n  }}\n  think accept() -> dimensionless {{\n    deadline 0.1s\n    propose w = ai(\"w\")\n    return 0.0\n  }}\n  main {{ print(0) }}\n}}\n"
    )
}

/// Each program that has no way to 0, with the text it is refused with. When
/// both causes apply, the limits are reported.
fn refused() -> Vec<(String, String)> {
    let cap = |cap, from, least| {
        format!("joint 'w' is in rad/s and HUN could not set it to 0 when a round releases no command for it, because its ratelimit {cap}rad/s is too small for one step to 0 from {from}rad/s (D103); use a ratelimit of at least {least}rad/s, or remove it and let the drive limit acceleration")
    };
    let limits = || "joint 'w' is in m/s and HUN could not set it to 0 when a round releases no command for it, because 0 is outside its limits (D103); use limits that contain 0".to_string();
    vec![
        (program("rad/s", "-2.0", "2.0", Some("0.1")), cap("0.1", "2", "2")),
        // enough from most speeds, not from the fastest
        (program("rad/s", "-2.0", "2.0", Some("1.9")), cap("1.9", "2", "2")),
        // enough from one side only
        (program("rad/s", "-0.5", "3.0", Some("1.0")), cap("1", "3", "3")),
        (program("rad/s", "-3.0", "0.5", Some("1.0")), cap("1", "-3", "3")),
        (program("m/s", "0.5", "2.0", None), limits()),
        (program("m/s", "0.5", "2.0", Some("0.1")), limits()),
        // no cap makes 0 legal outside the limits
        (program("m/s", "0.5", "2.0", Some("100.0")), limits()),
    ]
}

fn seeds(w: f64) -> HashMap<String, f64> {
    [("w".to_string(), w)].into()
}

fn c_open(src: &str, w: f64) -> *mut std::ffi::c_void {
    let src = CString::new(src).unwrap();
    let seeds = CString::new(format!("w={w:?}")).unwrap();
    hun_session_open(src.as_ptr(), seeds.as_ptr(), std::ptr::null())
}

#[test]
fn every_session_entry_point_refuses_a_speed_joint_it_cannot_stop() {
    for (src, text) in refused() {
        assert_eq!(SafetyCore::load(&src).err().map(|e| e.message).as_ref(), Some(&text), "load: {src}");
        for (name, (session, error)) in [
            ("open", Session::open(&src, &seeds(1.0), &HashMap::new())),
            ("open_reference", Session::open_reference(&src, &seeds(1.0), &HashMap::new())),
        ] {
            assert!(session.is_none(), "{name}: {src}");
            assert_eq!(error.as_ref(), Some(&text), "{name}: {src}");
        }
        assert!(c_open(&src, 1.0).is_null(), "hun_session_open: {src}");
        assert!(FastPolicy::recognize(&src).is_none(), "fast path: {src}");
    }
}

fn tmp_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("speed-refusal-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Exit code, and stdout followed by stderr.
fn hun(args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_hun-interp")).args(args).output().expect("run hun-interp");
    let text = [out.stdout, out.stderr].concat();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&text).into_owned())
}

#[test]
fn policy_compile_and_check_refuse_it_on_the_joints_line() {
    let dir = tmp_dir("policy");
    let (toml, out) = (dir.join("p.toml"), dir.join("p.hun"));
    let (toml_arg, out_arg) = (toml.to_str().unwrap(), out.to_str().unwrap());
    for (joint, cause) in [
        ("unit = \"rad/s\"\nlo = -2.0\nhi = 2.0\nratelimit = 0.1\n", "use a ratelimit of at least 2rad/s, or remove it"),
        ("unit = \"rad/s\"\nlo = -2.0\nhi = 2.0\nratelimit = 1.9\n", "use a ratelimit of at least 2rad/s, or remove it"),
        ("unit = \"rad/s\"\nlo = -0.5\nhi = 3.0\nratelimit = 1.0\n", "use a ratelimit of at least 3rad/s, or remove it"),
        ("unit = \"m/s\"\nlo = 0.5\nhi = 2.0\nratelimit = 100.0\n", "because 0 is outside its limits"),
        ("unit = \"m/s\"\nlo = 0.5\nhi = 2.0\n", "because 0 is outside its limits"),
    ] {
        // the joint's table starts on line 4
        std::fs::write(&toml, format!("[robot]\nname = \"r\"\n\n[joints.w]\n{joint}")).unwrap();
        for args in [vec!["policy", "check", toml_arg], vec!["policy", "compile", toml_arg, "-o", out_arg]] {
            let (code, text) = hun(&args);
            assert_ne!(code, 0, "{args:?}: {text}");
            assert!(text.contains("line 4: joint 'w'") && text.contains(cause) && text.contains("D103"), "{args:?}: {text}");
        }
        assert!(!out.exists(), "a refused policy writes no program");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn one_shot_paths_still_accept_it() {
    let dir = tmp_dir("one-shot");
    let (hun_file, rs) = (dir.join("p.hun"), dir.join("p.rs"));
    for (src, _) in refused() {
        let out = run_source(&src, 1, &HashMap::new(), &HashMap::new());
        assert_eq!(out.outcome, "ok", "{out:?}");
        std::fs::write(&hun_file, &src).unwrap();
        let (code, text) = hun(&[hun_file.to_str().unwrap(), "--check"]);
        assert_eq!(code, 0, "--check: {text}");
        let _ = std::fs::remove_file(&rs);
        let (code, text) = hun(&[hun_file.to_str().unwrap(), "--compile", rs.to_str().unwrap()]);
        assert_eq!(code, 0, "--compile: {text}");
        assert!(rs.exists(), "--compile writes a file");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every session entry point takes the program, with `w` starting at `w`.
fn assert_loads(src: &str, w: f64) {
    SafetyCore::load(src).unwrap_or_else(|e| panic!("{}: {src}", e.message));
    for (session, error) in [
        Session::open(src, &seeds(w), &HashMap::new()),
        Session::open_reference(src, &seeds(w), &HashMap::new()),
    ] {
        assert!(session.is_some(), "{error:?}: {src}");
    }
    let handle = c_open(src, w);
    assert!(!handle.is_null(), "{src}");
    hun_session_close(handle);
    assert!(FastPolicy::recognize(src).is_some(), "{src}");
}

#[test]
fn an_uncapped_speed_joint_with_zero_in_its_limits_loads() {
    assert_loads(&program("rad/s", "-2.0", "2.0", None), 1.0);
    // 0 on the edge of the limits
    assert_loads(&program("m/s", "0.0", "2.0", None), 1.0);
}

#[test]
fn a_capped_position_joint_still_loads() {
    assert_loads(&program("rad", "0.5", "2.0", Some("0.1")), 1.0);
}

/// Limits and a cap that lets `w` reach 0 in one step from both ends.
const LOADS: [(&str, &str, &str); 7] = [
    ("-2.0", "2.0", "100.0"),
    ("-2.0", "2.0", "2.5"),
    // exactly the farthest value
    ("-2.0", "2.0", "2.0"),
    ("-0.5", "3.0", "3.0"),
    ("-3.0", "0.5", "3.0"),
    ("0.0", "2.0", "2.0"),
    ("-2.0", "0.0", "2.0"),
];

#[test]
fn a_cap_that_lets_the_joint_stop_from_anywhere_loads() {
    for (lo, hi, cap) in LOADS {
        assert_loads(&program("rad/s", lo, hi, Some(cap)), 0.0);
    }
}

#[test]
fn policy_check_and_compile_take_such_a_cap() {
    let dir = tmp_dir("policy-cap");
    let (toml, out) = (dir.join("p.toml"), dir.join("p.hun"));
    let (toml_arg, out_arg) = (toml.to_str().unwrap(), out.to_str().unwrap());
    for (lo, hi, cap) in LOADS {
        std::fs::write(&toml, format!("[robot]\nname = \"r\"\n\n[joints.w]\nunit = \"rad/s\"\nlo = {lo}\nhi = {hi}\nratelimit = {cap}\n")).unwrap();
        let _ = std::fs::remove_file(&out);
        for args in [vec!["policy", "check", toml_arg], vec!["policy", "compile", toml_arg, "-o", out_arg]] {
            let (code, text) = hun(&args);
            assert_eq!(code, 0, "{args:?} {lo}..{hi} cap {cap}: {text}");
        }
        assert_loads(&std::fs::read_to_string(&out).unwrap(), 0.0);
    }
    // A position joint may have any cap, and limits without 0.
    std::fs::write(&toml, "[robot]\nname = \"r\"\n\n[joints.w]\nunit = \"rad\"\nlo = 0.5\nhi = 2.0\nratelimit = 0.1\n").unwrap();
    for args in [vec!["policy", "check", toml_arg], vec!["policy", "compile", toml_arg, "-o", out_arg]] {
        let (code, text) = hun(&args);
        assert_eq!(code, 0, "{args:?}: {text}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Whether `guard` lets `w` go from `from` to 0 in one round. It runs on a
/// one-shot path, which has no D103 check: `main` puts `w` at `from` (a first
/// command is not capped, D38.1) and the reflex commands 0.
fn guard_allows_zero(lo: f64, hi: f64, cap: f64, from: f64) -> bool {
    let src = format!(
        "hun 0\nrobot r {{\n  joints: w: rad/s\n  limits: w: {lo:?}rad/s..{hi:?}rad/s\n  ratelimits: w: {cap:?}rad/s\n  hold: keep\n  reflex c() -> dimensionless {{\n    deadline 10.0s\n    set w = guard(0.0rad/s, w)\n    return 0.0\n  }}\n  think t() -> dimensionless {{\n    deadline 10.0s\n    return 0.0\n  }}\n  main {{ set w = guard({from:?}rad/s, w) }}\n}}\n"
    );
    let out = run_source(&src, 1, &HashMap::new(), &HashMap::new());
    match out.outcome.as_str() {
        "ok" => true,
        "reject" => {
            assert!(out.reject_reasons.iter().all(|r| r.contains("exceeds ratelimit")), "{out:?}\n{src}");
            false
        }
        _ => panic!("{out:?}\n{src}"),
    }
}

fn capped(lo: f64, hi: f64, cap: f64) -> String {
    program("rad/s", &format!("{lo:?}"), &format!("{hi:?}"), Some(&format!("{cap:?}")))
}

/// The load check and `guard` turn at the same cap, to the last bit: no
/// second tolerance. The turning point is found by asking `guard`.
#[test]
fn the_load_check_turns_exactly_where_guard_does() {
    for (lo, hi) in [(-2.0_f64, 2.0_f64), (-0.5, 3.0), (-3.0, 0.5), (-0.3, 0.1), (-0.1, 0.7), (0.0, 2.0), (-1.1, 0.0)] {
        let far = if -lo > hi { lo } else { hi };
        let (mut small, mut large) = (far.abs() / 2.0, far.abs());
        assert!(!guard_allows_zero(lo, hi, small, far) && guard_allows_zero(lo, hi, large, far), "{lo}..{hi}");
        while small.next_up() < large {
            let mid = f64::from_bits(small.to_bits() + (large.to_bits() - small.to_bits()) / 2);
            if guard_allows_zero(lo, hi, mid, far) { large = mid } else { small = mid }
        }
        assert!(small < far.abs(), "the tolerance puts the turn below {far}");
        assert!(SafetyCore::load(&capped(lo, hi, small)).is_err(), "{lo}..{hi} cap {small:?}: guard refuses 0 from {far}");
        assert!(FastPolicy::recognize(&capped(lo, hi, small)).is_none(), "{lo}..{hi} cap {small:?}");
        assert_loads(&capped(lo, hi, large), 0.0);
        // The other end and the values between are nearer to 0.
        for part in 0..=8 {
            let from = (lo + (hi - lo) * f64::from(part) / 8.0).clamp(lo, hi);
            assert!(guard_allows_zero(lo, hi, large, from), "{lo}..{hi} cap {large:?} from {from}");
        }
    }
}

/// Over random limits and caps: a program loads if, and only if, 0 is inside
/// the limits and `guard` allows it from both ends.
#[test]
fn a_program_loads_only_if_guard_allows_zero_from_both_ends() {
    let mut state = 0x0D10_3B0B_u64;
    let mut next = |n: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % n
    };
    let (mut loads, mut refusals) = (0, 0);
    for case in 0..300 {
        let lo = -(next(400) as f64) / 100.0;
        let hi = (1 + next(400)) as f64 / 100.0;
        let far = (-lo).max(hi);
        let cap = far * [0.3, 0.9, 1.0 - 1e-8, 1.0 - 1e-9, 1.0 - 1e-10, 1.0, 1.0 + 1e-9, 1.5][next(8) as usize];
        let want = guard_allows_zero(lo, hi, cap, lo) && guard_allows_zero(lo, hi, cap, hi);
        let src = capped(lo, hi, cap);
        assert_eq!(SafetyCore::load(&src).is_ok(), want, "case {case}: {lo:?}..{hi:?} cap {cap:?}");
        assert_eq!(FastPolicy::recognize(&src).is_some(), want, "case {case}: {lo:?}..{hi:?} cap {cap:?}");
        // The advice in the message works: the cap it names loads.
        if let Err(e) = SafetyCore::load(&src) {
            let least = e.message.split("at least ").nth(1).and_then(|t| t.split("rad/s").next()).expect("names a cap");
            assert_loads(&capped(lo, hi, least.parse().unwrap()), 0.0);
        }
        if want { loads += 1 } else { refusals += 1 }
    }
    assert!(loads > 50 && refusals > 50, "{loads} loaded, {refusals} refused");
}

/// The compile gate refuses these caps before D103 is asked. The shared check
/// refuses them by itself too, and never asks about a position joint.
#[test]
fn a_cap_that_is_no_cap_is_refused() {
    for cap in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -100.0] {
        assert!(speed_stop_violation("w", -2.0, 2.0, "rad/s", Some(cap)).is_some(), "{cap}");
        assert!(speed_stop_violation("w", -2.0, 2.0, "rad", Some(cap)).is_none(), "{cap}");
    }
}

/// Position joints: any cap loads, wherever 0 is, and a silent round, a
/// missing reading or a reject still leaves the value.
#[test]
fn a_capped_position_joint_keeps_its_value() {
    for (lo, hi, cap) in [("-2.0", "2.0", "0.1"), ("-2.0", "2.0", "2.0"), ("0.5", "2.0", "0.1"), ("0.5", "2.0", "100.0")] {
        for hold in ["keep", "zero"] {
            let src = program("rad", lo, hi, Some(cap)).replace("hold: keep", &format!("hold: {hold}"));
            assert_loads(&src, 1.0);
            for (mut s, e) in [
                Session::open(&src, &seeds(1.0), &HashMap::new()),
                Session::open_reference(&src, &seeds(1.0), &HashMap::new()),
            ]
            .map(|(s, e)| (s.expect("opens"), e))
            {
                assert_eq!(e, None);
                for ai in [HashMap::new(), seeds(f64::NAN), seeds(9.0)] {
                    let o = s.step(&ai, &HashMap::new());
                    assert_eq!(s.motors().get("w"), Some(&1.0), "{lo}..{hi} cap {cap} hold {hold}: {o:?}");
                }
            }
        }
    }
}
