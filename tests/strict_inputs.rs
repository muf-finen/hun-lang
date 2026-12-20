//! D85: host inputs that cannot be read are an error, not silence.
//!
//! Audit 2026-12-20 (findings F06, F07, F16): the C ABI turned an
//! `ai_kv` or `sensor_kv` string with one invalid UTF-8 byte into no input
//! at all, dropped entries it could not parse (`9.9rad`, `0x10`), kept the
//! last of two entries with one key, ignored names that match no joint or
//! sensor, and clamped a negative `rounds` to 0. The CLI kept the last
//! duplicate and ignored unknown names. Measured on v0.11.0:
//! `shoulder=9.9,\xff=1` gave `ok` with 0 rejects, where `shoulder=9.9`
//! alone gave `reject`, so the record showed nothing although the AI sent
//! a value outside the limits.
//!
//! D85: the CLI and the C ABI read inputs with one strict parser. An
//! entry that cannot be read, or a name given twice, is a usage error (CLI
//! exit 64) or a C ABI reply with outcome `input_error` (exit code 64): no
//! round runs and the session is left as it was. A name the program does
//! not declare is reported, as the typed API's `unknown_inputs` does: the
//! C ABI reply lists it in `unknown_inputs` and the CLI prints a warning,
//! and the round runs (owner's choice, 2026-12-20). Opening a session,
//! which has no reply to carry a report, still refuses an unknown seed or
//! sensor name. The non-finite rules stay: every non-finite AI spelling
//! reaches guard and is rejected (A-27), a non-finite sensor reading is
//! Missing (D76), and the legacy `ai:<joint>` sensor key is still a
//! proposal.
//!
//! New test file, appended to tests/. Written before the fix; the first
//! run's failures are kept in _internal/. Section (d) and the CLI tests
//! were rewritten when the owner chose reporting over refusing.

use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::process::Command;

use hun_interp::ffi::{
    hun_exit_code_for_outcome, hun_free_string, hun_run_json, hun_session_close, hun_session_open, hun_session_step,
};

/// One AI-driven joint `shoulder` (rate cap 0.2rad per round) and one
/// sensor `force0`.
const PROG: &str = "hun 0\nrobot r {\n  joints: shoulder: rad\n  sensors: force0: N\n  limits: shoulder: -1.0rad..1.0rad\n  ratelimits: shoulder: 0.2rad\n  hold: keep\n  reflex c() -> rad { deadline 0.002s\n    if present(proposal_shoulder) { set shoulder = guard(unwrap_untrusted(proposal_shoulder), shoulder) }\n    if present(sense force0) { print(sense force0) }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    propose shoulder = ai(\"move\")\n    return 0.0 }\n  main { print(0) }\n}\n";

fn c(s: &str) -> CString {
    CString::new(s).unwrap()
}

fn take(p: *mut c_char) -> String {
    assert!(!p.is_null(), "the C ABI returned NULL");
    let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
    hun_free_string(p);
    s
}

/// The value of `"key":` in a flat JSON reply.
fn field<'a>(json: &'a str, key: &str) -> &'a str {
    let k = format!("\"{key}\":");
    let start = json.find(&k).unwrap_or_else(|| panic!("no {key} in {json}")) + k.len();
    let rest = &json[start..];
    let end = match rest.as_bytes()[0] {
        b'{' => rest.find('}').unwrap() + 1,
        b'[' => rest.find(']').unwrap() + 1,
        b'"' => rest[1..].find('"').unwrap() + 2,
        _ => rest.find([',', '}']).unwrap(),
    };
    &rest[..end]
}

fn outcome(json: &str) -> &str {
    field(json, "outcome").trim_matches('"')
}

fn open() -> *mut std::ffi::c_void {
    let h = hun_session_open(c(PROG).as_ptr(), c("shoulder=0.0").as_ptr(), std::ptr::null());
    assert!(!h.is_null(), "open must succeed");
    h
}

/// One step with raw bytes for `ai_kv` (NUL added here).
fn step_bytes(h: *mut std::ffi::c_void, ai: &[u8], sensors: &str) -> String {
    let mut ai = ai.to_vec();
    ai.push(0);
    take(hun_session_step(h, ai.as_ptr() as *const c_char, c(sensors).as_ptr()))
}

fn step(h: *mut std::ffi::c_void, ai: &str, sensors: &str) -> String {
    step_bytes(h, ai.as_bytes(), sensors)
}

fn run_json(ai: &[u8], sensors: &[u8], rounds: i32) -> String {
    let (mut a, mut s) = (ai.to_vec(), sensors.to_vec());
    a.push(0);
    s.push(0);
    take(hun_run_json(c(PROG).as_ptr(), rounds, a.as_ptr() as *const c_char, s.as_ptr() as *const c_char))
}

fn assert_input_error(reply: &str, when: &str) {
    assert_eq!(outcome(reply), "input_error", "{when}: {reply}");
    assert_ne!(field(reply, "error"), "null", "{when}: an input error names the bad entry: {reply}");
    assert_eq!(field(reply, "motors_exact"), "{}", "{when}: no motor value is reported as commanded: {reply}");
}

/// Entries that are not `name=<number>`.
const MALFORMED: [&[u8]; 9] = [
    b"shoulder=9.9,\xff=1",
    b"shoulder=\xff",
    b"shoulder=9.9rad",
    b"shoulder=0x10",
    b"shoulder=abc",
    b"shoulder=",
    b"shoulder",
    b"=0.5",
    b"shoulder=0.5;force0=1",
];

// ---- (a) and (b): malformed or non-UTF-8 entries ----

#[test]
fn a_malformed_ai_entry_is_an_input_error_in_a_session_step() {
    for bad in MALFORMED {
        let h = open();
        let r = step_bytes(h, bad, "force0=1");
        hun_session_close(h);
        assert_input_error(&r, &String::from_utf8_lossy(bad));
    }
}

#[test]
fn a_malformed_entry_is_an_input_error_in_run_json() {
    for bad in MALFORMED {
        let r = run_json(bad, b"force0=1", 1);
        assert_input_error(&r, &format!("ai {}", String::from_utf8_lossy(bad)));
    }
    for bad in [&b"force0=\xff"[..], b"force0=3.0N", b"force0=abc", b"force0"] {
        let r = run_json(b"shoulder=0.1", bad, 1);
        assert_input_error(&r, &format!("sensors {}", String::from_utf8_lossy(bad)));
    }
}

#[test]
fn an_out_of_range_value_next_to_a_bad_byte_is_not_lost() {
    // The audit's probe: before D85 this came back `ok` with 0 rejects.
    let alone = run_json(b"shoulder=9.9", b"", 1);
    assert_eq!(outcome(&alone), "reject", "{alone}");
    let mixed = run_json(b"shoulder=9.9,\xff=1", b"", 1);
    assert_ne!(outcome(&mixed), "ok", "{mixed}");
    assert_input_error(&mixed, "shoulder=9.9 plus a bad byte");
}

// ---- (c): duplicate keys ----

#[test]
fn a_duplicate_key_is_an_input_error_on_the_c_abi() {
    let h = open();
    let r = step(h, "shoulder=9.9,shoulder=0.1", "force0=1");
    assert_input_error(&r, "duplicate ai key in a step");
    let r = step(h, "shoulder=0.1", "force0=1,force0=2");
    assert_input_error(&r, "duplicate sensor key in a step");
    hun_session_close(h);
    let r = run_json(b"shoulder=9.9, shoulder=0.1", b"", 1);
    assert_input_error(&r, "duplicate ai key in run_json");
}

// ---- (d): names that match no joint or sensor are reported ----

#[test]
fn an_unknown_name_is_reported_on_the_c_abi() {
    let h = open();
    let r = step(h, "shoulder=0.1", "force0=1");
    assert_eq!(field(&r, "unknown_inputs"), "[]", "a clean step reports nothing: {r}");
    let r = step(h, "shoulderr=9.9", "force0=1");
    assert_eq!(outcome(&r), "ok", "an unknown name does not stop the round: {r}");
    assert_eq!(field(&r, "unknown_inputs"), "[\"proposal:shoulderr\"]", "ai key that is no joint: {r}");
    let r = step(h, "shoulder=0.2", "forc0=1");
    assert_eq!(field(&r, "unknown_inputs"), "[\"sensor:forc0\"]", "sensor key that is no sensor: {r}");
    assert!(field(&r, "motors_exact").contains("\"shoulder\":\"0.2rad\""), "the known name is still used: {r}");
    let r = step(h, "force0=0.1", "");
    assert_eq!(field(&r, "unknown_inputs"), "[\"proposal:force0\"]", "a sensor name used as an ai key: {r}");
    let r = step(h, "", "ai:elbow=0.1,ai:shoulder=0.3");
    assert_eq!(field(&r, "unknown_inputs"), "[\"proposal:elbow\"]", "legacy ai: key for a joint that does not exist: {r}");
    hun_session_close(h);
    let r = run_json(b"shoulderr=9.9,zz=1", b"forc0=1", 1);
    assert_eq!(outcome(&r), "ok", "{r}");
    assert_eq!(
        field(&r, "unknown_inputs"),
        "[\"proposal:shoulderr\",\"proposal:zz\",\"sensor:forc0\"]",
        "run_json lists every unknown name, sorted: {r}"
    );
    // An out-of-range value for a real joint is still rejected next to an
    // unknown name.
    let r = run_json(b"shoulder=9.9,shoulderr=0", b"", 1);
    assert_eq!(outcome(&r), "reject", "{r}");
    assert_eq!(field(&r, "unknown_inputs"), "[\"proposal:shoulderr\"]", "{r}");
}

#[test]
fn every_c_abi_reply_has_the_unknown_inputs_key() {
    let h = open();
    assert_eq!(field(&step(h, "shoulder=0.1,shoulder=0.2", ""), "unknown_inputs"), "[]", "input_error reply");
    hun_session_close(h);
    let stale = take(hun_session_step(h, std::ptr::null(), std::ptr::null()));
    assert_eq!(field(&stale, "unknown_inputs"), "[]", "trap reply for a closed handle: {stale}");
    let fb = take(hun_run_json(std::ptr::null(), 1, std::ptr::null(), std::ptr::null()));
    assert_eq!(field(&fb, "unknown_inputs"), "[]", "fallback reply: {fb}");
    let r = run_json(b"", b"", -1);
    assert_eq!(field(&r, "unknown_inputs"), "[]", "run_json input_error: {r}");
}

// ---- (e): negative rounds ----

#[test]
fn negative_rounds_is_an_input_error() {
    let r = run_json(b"", b"", -1);
    assert_input_error(&r, "rounds -1");
    let r = run_json(b"", b"", 0);
    assert_eq!(outcome(&r), "ok", "rounds 0 is still a plain run of main: {r}");
}

#[test]
fn input_error_maps_to_exit_code_64() {
    assert_eq!(hun_exit_code_for_outcome(c("input_error").as_ptr()), 64);
}

// ---- (f): what must keep working ----

#[test]
fn valid_inputs_nonfinite_rules_and_the_legacy_key_are_unchanged() {
    let h = open();
    let r = step(h, " shoulder = 0.1 ", "force0=1");
    assert_eq!(outcome(&r), "ok", "spaces around a valid entry: {r}");
    assert!(field(&r, "motors_exact").contains("\"shoulder\":\"0.1rad\""), "{r}");
    let r = step(h, "", ",,");
    assert_eq!(outcome(&r), "ok", "empty entries are no input: {r}");
    hun_session_close(h);
    // A-27: every non-finite AI spelling reaches guard and is rejected.
    for bad in ["nan", "NaN", "-nan", "Infinity", "1e999"] {
        let r = run_json(format!("shoulder={bad}").as_bytes(), b"", 1);
        assert_eq!(outcome(&r), "reject", "shoulder={bad}: {r}");
    }
    // D76: a non-finite sensor reading is Missing, not an input error.
    let r = run_json(b"", b"force0=nan", 1);
    assert_ne!(outcome(&r), "input_error", "force0=nan is Missing: {r}");
    // Underflow is a finite number (0).
    let r = run_json(b"shoulder=1e-400", b"", 1);
    assert_eq!(outcome(&r), "ok", "{r}");
    // The legacy `ai:<joint>` sensor key (D17) is still a proposal.
    let r = run_json(b"", b"ai:shoulder=9.9", 1);
    assert_eq!(outcome(&r), "reject", "ai:shoulder through sensor_kv: {r}");
}

// ---- (g): an input error leaves the session as it was ----

#[test]
fn an_input_error_leaves_the_session_as_it_was() {
    let h = open();
    let first = step(h, "shoulder=0.2", "force0=1");
    assert!(field(&first, "motors_exact").contains("\"shoulder\":\"0.2rad\""), "{first}");
    let bad = step(h, "shoulder=0.4,shoulder=0.3", "force0=1");
    assert_input_error(&bad, "duplicate between two good steps");
    // The session is not locked and the rate anchor is still 0.2rad: a
    // step to 0.4rad (0.2 from the anchor) passes.
    let next = step(h, "shoulder=0.4", "force0=1");
    assert_eq!(outcome(&next), "ok", "{next}");
    assert!(field(&next, "motors_exact").contains("\"shoulder\":\"0.4rad\""), "{next}");
    hun_session_close(h);
}

/// An open has no reply to carry a report, so an unknown seed or sensor
/// name refuses it (the typed API refuses an unknown seed too).
#[test]
fn a_session_open_with_a_bad_seed_or_sensor_string_is_refused() {
    for (seeds, sensors) in [
        ("shoulder=0.0,shoulder=0.1", ""),
        ("shoulder=0.0,elbow=0.0", ""),
        ("shoulder=0.0rad", ""),
        ("shoulder=0.0", "force0=1,force0=2"),
        ("shoulder=0.0", "forc0=1"),
    ] {
        let h = hun_session_open(c(PROG).as_ptr(), c(seeds).as_ptr(), c(sensors).as_ptr());
        if !h.is_null() {
            hun_session_close(h);
            panic!("seeds {seeds:?} sensors {sensors:?}: open must be refused");
        }
    }
}

// ---- CLI and the compiled binary ----

fn run_cli(exe: &std::path::Path, args: &[&str]) -> (i32, String) {
    let out = Command::new(exe).args(args).output().expect("run");
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    (out.status.code().unwrap_or(-1), text)
}

const CLI_BAD: [&[&str]; 2] = [
    &["--ai", "shoulder=9.9", "--ai", "shoulder=0.1"],
    &["--sensor", "force0=1", "--sensor", "force0=2"],
];

/// Unknown names, each with the warning line the CLI prints for it.
const CLI_UNKNOWN: [(&[&str], &str); 3] = [
    (&["--ai", "shoulderr=9.9"], "hun: warning: --ai 'shoulderr': the program declares no joint with that name (D85)"),
    (&["--sensor", "forc0=1"], "hun: warning: --sensor 'forc0': the program declares no sensor with that name (D85)"),
    (&["--sensor", "ai:elbow=0.1"], "hun: warning: --sensor 'ai:elbow': the program declares no sensor with that name (D85)"),
];

fn warnings(text: &str) -> Vec<&str> {
    text.lines().filter(|l| l.starts_with("hun: warning:")).collect()
}

#[test]
fn cli_refuses_duplicate_names_and_warns_of_unknown_ones() {
    let dir = TestTmp::new("hun-d85-cli");
    let file = dir.join("p.hun");
    std::fs::write(&file, PROG).unwrap();
    let exe = std::path::Path::new(env!("CARGO_BIN_EXE_hun-interp"));
    for extra in CLI_BAD {
        let mut args = vec![file.to_str().unwrap(), "--rounds", "1", "--json"];
        args.extend_from_slice(extra);
        let (code, text) = run_cli(exe, &args);
        assert_eq!(code, 64, "{extra:?}: {text}");
        assert!(text.contains(extra[0]), "{extra:?}: the error names the flag: {text}");
    }
    for (extra, line) in CLI_UNKNOWN {
        let mut args = vec![file.to_str().unwrap(), "--rounds", "1", "--json", "--ai", "shoulder=0.1"];
        args.extend_from_slice(extra);
        let (code, text) = run_cli(exe, &args);
        assert_eq!(code, 0, "{extra:?}: an unknown name does not stop the run: {text}");
        assert_eq!(warnings(&text), vec![line], "{extra:?}: {text}");
    }
    let (code, text) = run_cli(exe, &[file.to_str().unwrap(), "--rounds", "1", "--ai", "shoulder=0.1", "--sensor", "force0=1"]);
    assert_eq!(code, 0, "valid inputs still run: {text}");
    assert!(warnings(&text).is_empty(), "no warning for declared names: {text}");
}

#[test]
fn the_compiled_binary_treats_the_same_inputs_the_same_way() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "rustc".to_string());
    let dir = TestTmp::new("hun-d85-compiled");
    let file = dir.join("p.hun");
    std::fs::write(&file, PROG).unwrap();
    let rs = dir.join("p.rs");
    let bin = dir.join("p.bin");
    let exe = std::path::Path::new(env!("CARGO_BIN_EXE_hun-interp"));
    let (code, text) = run_cli(exe, &[file.to_str().unwrap(), "--compile", rs.to_str().unwrap()]);
    assert_eq!(code, 0, "--compile: {text}");
    let r = Command::new(&rustc).args(["-O", rs.to_str().unwrap(), "-o", bin.to_str().unwrap()]).output().expect("rustc");
    assert!(r.status.success(), "rustc failed: {}", String::from_utf8_lossy(&r.stderr));
    for extra in CLI_BAD {
        let mut args = vec![file.to_str().unwrap(), "--rounds", "1", "--json"];
        args.extend_from_slice(extra);
        let (icode, itext) = run_cli(exe, &args);
        let (gcode, gtext) = run_cli(&bin, &args);
        assert_eq!(gcode, 64, "{extra:?}: compiled {gtext}");
        assert_eq!(gcode, icode, "{extra:?}: interp {itext} compiled {gtext}");
    }
    for (extra, line) in CLI_UNKNOWN {
        let mut args = vec![file.to_str().unwrap(), "--rounds", "1", "--json", "--ai", "shoulder=0.1"];
        args.extend_from_slice(extra);
        let (icode, itext) = run_cli(exe, &args);
        let (gcode, gtext) = run_cli(&bin, &args);
        assert_eq!((gcode, icode), (0, 0), "{extra:?}: interp {itext} compiled {gtext}");
        assert_eq!(warnings(&gtext), vec![line], "{extra:?}: compiled {gtext}");
        assert_eq!(warnings(&gtext), warnings(&itext), "{extra:?}: interp {itext} compiled {gtext}");
    }
}

// ---- temporary files --------------------------------------------------
// Under CARGO_TARGET_TMPDIR, never the system temp dir (some antivirus
// tools block executables run from %TEMP%). Unique per call, removed on
// drop.
struct TestTmp {
    root: std::path::PathBuf,
}

impl TestTmp {
    fn new(tag: &str) -> TestTmp {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let base = std::path::Path::new(env!(
            "CARGO_TARGET_TMPDIR",
            "CARGO_TARGET_TMPDIR is not set: run these tests with `cargo test` (Cargo 1.54 or later)"
        ));
        std::fs::create_dir_all(base).unwrap_or_else(|e| panic!("cannot create {}: {e}", base.display()));
        loop {
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let root = base.join(format!("{tag}-{}-{n}", std::process::id()));
            match std::fs::create_dir(&root) {
                Ok(()) => return TestTmp { root },
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("cannot create {}: {e}", root.display()),
            }
        }
    }
}

impl std::ops::Deref for TestTmp {
    type Target = std::path::Path;
    fn deref(&self) -> &std::path::Path {
        &self.root
    }
}

impl Drop for TestTmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
