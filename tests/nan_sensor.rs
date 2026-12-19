//! D76: a NaN or infinite sensor reading is Missing at every entry point.
//!
//! The typed API already did this (D61, SAFETY_CONTRACT S16). The C ABI
//! (`hun_run_json`, `hun_session_step`), the CLI
//! (`--sensor s=nan`) and binaries built with `--compile` passed the NaN
//! to the program as a present reading, so `present(sense s)` was true.
//! Found by the #53 guard comparison: through the C ABI, `cube6.hun`
//! approved waypoints with an encoder reading missing in 19 of 50
//! `encoder_dropout` runs.
//!
//! New tests appended to tests/ (owner approval for append-only new
//! tests); no existing test is changed.

use hun_interp::ffi::{hun_free_string, hun_run_json, hun_session_close, hun_session_open, hun_session_step};
use hun_interp::safety::{JointOutcome, SafetyCore, StepInput};
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::process::Command;

const ARM3: &str = include_str!("../integrations/ros2/arm3.hun");

/// Commands `shoulder` only while the encoder has a reading.
const ENC: &str = "hun 0\nrobot r {\n  joints: shoulder: rad\n  sensors: enc: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex c() -> rad { deadline 0.002s\n    if present(sense enc) {\n      set shoulder = guard(0.5rad, shoulder)\n    }\n    return 0.0rad }\n  think p() -> dimensionless { deadline 0.1s\n    return 0.0 }\n  main { print(1) }\n}\n";

fn c(s: &str) -> CString {
    CString::new(s).unwrap()
}

fn take(p: *mut c_char) -> String {
    assert!(!p.is_null(), "the C ABI returned NULL");
    let s = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
    hun_free_string(p);
    s
}

/// The object or array value of `"key":` in a flat JSON reply.
fn field<'a>(json: &'a str, key: &str) -> &'a str {
    let k = format!("\"{key}\":");
    let start = json.find(&k).unwrap_or_else(|| panic!("no {key} in {json}")) + k.len();
    let close = match &json[start..start + 1] {
        "{" => '}',
        "[" => ']',
        _ => panic!("{key} is not an object or array in {json}"),
    };
    let end = json[start..].find(close).unwrap() + start + 1;
    &json[start..end]
}

#[test]
fn c_abi_session_step_treats_nonfinite_sensor_as_missing() {
    for bad in ["nan", "inf", "-inf"] {
        let h = hun_session_open(c(ARM3).as_ptr(), c("j1=0,j2=0,j3=0").as_ptr(), std::ptr::null());
        assert!(!h.is_null());
        let ok = take(hun_session_step(h, c("j1=0.1").as_ptr(), c("q1=0,q2=0,q3=0").as_ptr()));
        assert!(ok.contains("\"j1\":\"0.1"), "sanity: a full sensor set applies the proposal: {ok}");
        let r = take(hun_session_step(h, c("j1=0.2").as_ptr(), c(&format!("q1=0,q2={bad},q3=0")).as_ptr()));
        assert!(
            r.contains("\"j1\":\"0.1"),
            "q2={bad}: the proposal must not apply without a finite q2 (j1 stays 0.1): {r}"
        );
        assert!(
            field(&r, "outcomes").contains("{\"joint\":\"j1\",\"outcome\":\"held\""),
            "q2={bad}: j1 must be reported held: {r}"
        );
        assert!(field(&r, "hold").contains("missing sensor"), "q2={bad}: hold evidence must name the missing sensor: {r}");
        hun_session_close(h);
    }
}

#[test]
fn c_abi_session_step_matches_the_typed_api_on_nonfinite_sensors() {
    let core = SafetyCore::load(ARM3).unwrap();
    for (bad, val) in [("nan", f64::NAN), ("inf", f64::INFINITY), ("-inf", f64::NEG_INFINITY)] {
        let mut ctl = core.open(&[("j1", 0.0), ("j2", 0.0), ("j3", 0.0)]).unwrap();
        let typed = ctl.step(&StepInput::new().sense("q1", 0.0).sense("q2", val).sense("q3", 0.0).propose("j1", 0.1));
        let typed_j1 = typed.outcomes.iter().find(|o| o.joint == "j1").unwrap().outcome.clone();
        assert!(matches!(typed_j1, JointOutcome::Held { .. }), "typed API sanity: {typed_j1:?}");

        let h = hun_session_open(c(ARM3).as_ptr(), c("j1=0,j2=0,j3=0").as_ptr(), std::ptr::null());
        let r = take(hun_session_step(h, c("j1=0.1").as_ptr(), c(&format!("q1=0,q2={bad},q3=0")).as_ptr()));
        hun_session_close(h);
        let typed_cmd = typed.commands.iter().find(|m| m.joint == "j1").map(|m| m.value);
        assert_eq!(typed_cmd, Some(0.0), "typed API sanity");
        assert!(r.contains("\"j1\":\"0"), "q2={bad}: C ABI must leave j1 where the typed API does (0): {r}");
        assert!(!r.contains("\"j1\":\"0.1"), "q2={bad}: C ABI applied the proposal: {r}");
        assert!(field(&r, "outcomes").contains("{\"joint\":\"j1\",\"outcome\":\"held\""), "q2={bad}: {r}");
    }
}

#[test]
fn c_abi_run_json_treats_nonfinite_sensor_as_missing() {
    for bad in ["nan", "inf", "-inf"] {
        let r = take(hun_run_json(c(ENC).as_ptr(), 1, std::ptr::null(), c(&format!("enc={bad}")).as_ptr()));
        assert_eq!(field(&r, "motors"), "{}", "enc={bad}: shoulder must not be commanded: {r}");
        assert!(field(&r, "hold").contains("missing sensor"), "enc={bad}: {r}");
    }
    let r = take(hun_run_json(c(ENC).as_ptr(), 1, std::ptr::null(), c("enc=0.1").as_ptr()));
    assert!(field(&r, "motors").contains("\"shoulder\":\"0.50rad\""), "sanity: a finite reading commands: {r}");
}

fn run(exe: &str, args: &[&str]) -> (i32, String) {
    let out = Command::new(exe).args(args).output().expect("run binary");
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned())
}

fn enc_file(tag: &str) -> TestTmp {
    let dir = TestTmp::new(&format!("hun-d76-{tag}"));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.file("enc.hun");
    std::fs::write(&p, ENC).unwrap();
    p
}

#[test]
fn cli_treats_nonfinite_sensor_as_missing() {
    let exe = env!("CARGO_BIN_EXE_hun-interp");
    let f = enc_file("cli");
    let f = f.to_string_lossy();
    // The CLI accepts the spellings nan and inf (B72); -inf is a usage error.
    for bad in ["nan", "inf"] {
        let (rc, out) = run(exe, &[&f, "--rounds", "1", "--sensor", &format!("enc={bad}"), "--json"]);
        assert_eq!(rc, 0, "enc={bad}: a hold is not a reject or trap: {out}");
        assert_eq!(field(&out, "motors"), "{}", "enc={bad}: shoulder must not be commanded: {out}");
        assert!(field(&out, "hold").contains("missing sensor"), "enc={bad}: {out}");
    }
    let (_, out) = run(exe, &[&f, "--rounds", "1", "--sensor", "enc=0.1", "--json"]);
    assert!(field(&out, "motors").contains("\"shoulder\":\"0.50rad\""), "sanity: {out}");
}

#[test]
fn compiled_binary_treats_nonfinite_sensor_as_missing_like_the_interpreter() {
    let rustc = std::env::var("HUN_RUSTC").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "rustc".to_string());
    let exe = env!("CARGO_BIN_EXE_hun-interp");
    let f = enc_file("compiled");
    let rs = f.with_extension("rs");
    let bin = f.with_extension("bin");
    let (crc, ctext) = run(exe, &[&f.to_string_lossy(), "--compile", &rs.to_string_lossy()]);
    assert_eq!(crc, 0, "--compile: {ctext}");
    let r = Command::new(&rustc)
        .args(["-O", &rs.to_string_lossy(), "-o", &bin.to_string_lossy()])
        .output()
        .expect("rustc");
    assert!(r.status.success(), "rustc failed: {}", String::from_utf8_lossy(&r.stderr));
    for val in ["nan", "inf", "0.1"] {
        let args = ["--rounds", "1", "--sensor", &format!("enc={val}"), "--json"];
        let mut iargs = vec![f.to_str().unwrap()];
        iargs.extend(args);
        let (irc, iout) = run(exe, &iargs);
        let (grc, gout) = run(&bin.to_string_lossy(), &iargs);
        assert_eq!(grc, irc, "enc={val}: exit codes differ: interp {iout} compiled {gout}");
        // overruns depends on the wall clock in each process; compare the rest.
        assert_eq!(field(&gout, "motors"), field(&iout, "motors"), "enc={val}");
        assert_eq!(field(&gout, "hold"), field(&iout, "hold"), "enc={val}");
        if val != "0.1" {
            assert_eq!(field(&gout, "motors"), "{}", "enc={val}: compiled binary commanded shoulder: {gout}");
        }
    }
}

/// The `ai:` keys in the sensor map are the legacy D17 proposal channel
/// (the CLI passes `--ai` that way). D76 leaves them alone, so a NaN
/// proposal still reaches `guard` and is rejected with a reason.
#[test]
fn nan_proposals_are_not_sensors_and_still_reject_at_guard() {
    let exe = env!("CARGO_BIN_EXE_hun-interp");
    let (rc, out) = run(exe, &["examples/pick.hun", "--rounds", "1", "--ai", "shoulder=nan", "--json"]);
    assert_eq!(rc, 3, "--ai shoulder=nan must be a guard reject: {out}");
    assert!(out.contains("\"outcome\":\"reject\""), "{out}");
    let src = std::fs::read_to_string("examples/pick.hun").unwrap();
    let r = take(hun_run_json(c(&src).as_ptr(), 1, std::ptr::null(), c("ai:shoulder=nan").as_ptr()));
    assert!(r.contains("\"outcome\":\"reject\""), "an ai: key in sensor_kv is a proposal and must reach guard: {r}");
}


// ---- temporary files --------------------------------------------------
// Temporary files for these tests live in a fresh directory under
// CARGO_TARGET_TMPDIR (`<target>/tmp`), never in the system temp dir: some
// antivirus tools block executables that are run from %TEMP%. Each
// directory is unique per process and per call, so parallel test runs do
// not collide, and it is removed on drop, also when a test panics and
// unwinds. There is no fallback to the system temp dir.
struct TestTmp {
    root: std::path::PathBuf,
    path: std::path::PathBuf,
}

#[allow(dead_code)]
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
                Ok(()) => return TestTmp { path: root.clone(), root },
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("cannot create {}: {e}", root.display()),
            }
        }
    }

    /// The same directory, standing for the file `name` inside it.
    fn file(mut self, name: &str) -> TestTmp {
        self.path = self.root.join(name);
        self
    }
}

impl std::ops::Deref for TestTmp {
    type Target = std::path::Path;
    fn deref(&self) -> &std::path::Path {
        &self.path
    }
}

impl AsRef<std::path::Path> for TestTmp {
    fn as_ref(&self) -> &std::path::Path {
        &self.path
    }
}

impl AsRef<std::ffi::OsStr> for TestTmp {
    fn as_ref(&self) -> &std::ffi::OsStr {
        self.path.as_os_str()
    }
}

impl Drop for TestTmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
