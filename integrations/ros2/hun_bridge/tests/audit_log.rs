//! Audit log and replay (issue #58, D74).
//!
//! What these tests hold the bridge to:
//! - with `--audit-log`, every request gets one JSON Lines record that
//!   holds the exact inputs, the host's source label, two timestamps and
//!   the reply the host was sent, word for word;
//! - the record is written and flushed before the reply goes out, so a
//!   command never leaves the bridge without its record;
//! - a failed write stops the bridge: the host gets an `error` instead of
//!   commands, and the bridge exits with code 3;
//! - logging changes no reply: a run with the log gives the same replies
//!   as a run without it;
//! - records are chained by SHA-256, and `--replay` reruns a log against a
//!   program and reports every step whose verdict, per-joint outcome or
//!   commands differ.

use hun_interp::safety::SafetyCore;
use hun_ros2_bridge::audit::{sha256_hex, AuditLog};
use hun_ros2_bridge::json::{parse, Value};
use hun_ros2_bridge::replay::replay;
use hun_ros2_bridge::{Bridge, Next};
use std::io::{self, Write};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

const ARM3: &str = include_str!("../../arm3.hun");

fn program() -> String {
    format!("{}/../arm3.hun", env!("CARGO_MANIFEST_DIR"))
}

/// A writer the test can read back, that can be told to fail.
#[derive(Clone, Default)]
struct Shared {
    buf: Arc<Mutex<Vec<u8>>>,
    fail: Arc<Mutex<bool>>,
}

impl Write for Shared {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        if *self.fail.lock().unwrap() {
            return Err(io::Error::other("disk full (test)"));
        }
        self.buf.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        if *self.fail.lock().unwrap() {
            return Err(io::Error::other("disk full (test)"));
        }
        Ok(())
    }
}

impl Shared {
    fn text(&self) -> String {
        String::from_utf8(self.buf.lock().unwrap().clone()).unwrap()
    }
    fn records(&self) -> Vec<Value> {
        self.text().lines().map(|l| parse(l).unwrap_or_else(|| panic!("not JSON: {l}"))).collect()
    }
}

fn logged_bridge() -> (Bridge, Shared) {
    let sink = Shared::default();
    let log = AuditLog::new(Box::new(sink.clone()));
    let core = SafetyCore::load(ARM3).unwrap();
    let b = Bridge::with_audit(core, "arm3.hun", log).expect("audit_start written");
    (b, sink)
}

fn reply(b: &mut Bridge, line: &str) -> String {
    match b.handle(line) {
        Next::Continue(s) | Next::Exit(s) => s,
        Next::Abort(s) => panic!("bridge aborted: {s}"),
    }
}

fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or_else(|| panic!("no string '{key}' in {v:?}"))
}

#[test]
fn sha256_matches_the_standard_test_vectors() {
    assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    // One million 'a', several blocks and a padding block of its own.
    assert_eq!(
        sha256_hex(&vec![b'a'; 1_000_000]),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
}

#[test]
fn each_request_gets_one_record_with_inputs_source_times_and_the_exact_reply() {
    let (mut b, sink) = logged_bridge();
    let opened = reply(&mut b, "open j1=0,j2=0,j3=0");
    let r1 = reply(&mut b, "step j1=0.1,j2=nan;q1=0,q2=0,q3=0;planner-7");
    let r2 = reply(&mut b, "step j1=0.2;q1=0,q3=0");
    let recs = sink.records();
    assert_eq!(recs.len(), 4, "{}", sink.text());

    let start = &recs[0];
    assert_eq!(s(start, "type"), "audit_start");
    assert_eq!(s(start, "program"), "arm3.hun");
    assert_eq!(s(start, "program_sha256"), sha256_hex(ARM3.as_bytes()));
    assert_eq!(s(start, "hun"), hun_interp::VERSION);
    assert_eq!(start.get("ready").map(Value::to_json), parse(&b.ready_line()).map(|v| v.to_json()));

    assert_eq!(s(&recs[1], "type"), "open");
    assert_eq!(s(&recs[1], "seeds"), "j1=0.0,j2=0.0,j3=0.0");
    assert_eq!(recs[1].get("reply").unwrap().to_json(), opened);

    let st = &recs[2];
    assert_eq!(s(st, "type"), "step");
    assert_eq!(st.get("step").and_then(Value::as_num), Some(1.0));
    assert_eq!(s(st, "source"), "planner-7");
    assert_eq!(s(st, "proposals"), "j1=0.1,j2=NaN");
    assert_eq!(s(st, "sensors"), "q1=0.0,q2=0.0,q3=0.0");
    assert_eq!(st.get("reply").unwrap().to_json(), r1, "the logged reply is the one the host got");
    assert_eq!(st.get("reply").unwrap().get("verdict").and_then(Value::as_str), Some("rejected"));

    assert_eq!(recs[3].get("source"), Some(&Value::Null), "no source given");
    assert_eq!(recs[3].get("reply").unwrap().to_json(), r2);

    // Monotonic time never goes back; wall time is milliseconds since 1970.
    let mono: Vec<f64> = recs.iter().map(|r| r.get("t_mono_ns").and_then(Value::as_num).unwrap()).collect();
    assert!(mono.windows(2).all(|w| w[0] <= w[1]), "{mono:?}");
    let wall = recs[2].get("wall_ms").and_then(Value::as_num).unwrap();
    assert!(wall > 1.7e12, "{wall}");
    // seq counts records from 0.
    let seq: Vec<f64> = recs.iter().map(|r| r.get("seq").and_then(Value::as_num).unwrap()).collect();
    assert_eq!(seq, vec![0.0, 1.0, 2.0, 3.0]);
}

#[test]
fn records_are_chained_by_the_sha256_of_the_previous_line() {
    let (mut b, sink) = logged_bridge();
    reply(&mut b, "open j1=0,j2=0,j3=0");
    reply(&mut b, "step j1=0.1;q1=0,q2=0,q3=0");
    reply(&mut b, "jump");
    reply(&mut b, "close");
    let text = sink.text();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 5, "{text}");
    assert_eq!(parse(lines[0]).unwrap().get("prev"), Some(&Value::Null));
    for w in lines.windows(2) {
        let rec = parse(w[1]).unwrap();
        assert_eq!(s(&rec, "prev"), sha256_hex(w[0].as_bytes()), "{}", w[1]);
    }
    assert_eq!(s(&parse(lines[3]).unwrap(), "type"), "error");
    assert_eq!(s(&parse(lines[4]).unwrap(), "type"), "close");
}

#[test]
fn logged_inputs_read_back_to_the_same_bits() {
    let (mut b, sink) = logged_bridge();
    reply(&mut b, "open j1=0,j2=0,j3=0");
    reply(&mut b, "step j1=0.1,j2=1e-300,j3=-inf;q1=-0.0,q2=0.30000000000000004,q3=inf");
    let rec = &sink.records()[2];
    let back = hun_ros2_bridge::parse_kv(s(rec, "proposals")).unwrap();
    let want = [("j1", 0.1f64), ("j2", 1e-300), ("j3", f64::NEG_INFINITY)];
    for ((k, v), (wk, wv)) in back.iter().zip(want) {
        assert_eq!((k.as_str(), v.to_bits()), (wk, wv.to_bits()));
    }
    let back = hun_ros2_bridge::parse_kv(s(rec, "sensors")).unwrap();
    assert_eq!(back[0].1.to_bits(), (-0.0f64).to_bits());
    assert_eq!(back[1].1.to_bits(), 0.30000000000000004f64.to_bits());
    assert_eq!(back[2].1, f64::INFINITY);
}

#[test]
fn a_bad_source_label_is_an_error_and_runs_no_round() {
    let (mut b, _) = logged_bridge();
    reply(&mut b, "open j1=0,j2=0,j3=0");
    let long = "x".repeat(65);
    for bad in ["step j1=0.1;q1=0,q2=0,q3=0;has space", "step j1=0.1;q1=0,q2=0,q3=0;a\"b", &format!("step ;q1=0;{long}"), "step ;;x;y"] {
        let r = reply(&mut b, bad);
        assert!(r.contains("\"type\":\"error\""), "{bad}: {r}");
    }
    let r = reply(&mut b, "step ;q1=0,q2=0,q3=0");
    assert!(r.contains("\"verdict\":\"accepted\""), "{r}");
    assert!(r.contains("{\"joint\":\"j1\",\"value\":0.0,"), "no round moved j1: {r}");
}

#[test]
fn the_source_field_is_accepted_without_an_audit_log_too() {
    let mut b = Bridge::new(SafetyCore::load(ARM3).unwrap());
    reply(&mut b, "open j1=0,j2=0,j3=0");
    let r = reply(&mut b, "step j1=0.1;q1=0,q2=0,q3=0;planner-7");
    assert!(r.contains("{\"joint\":\"j1\",\"value\":0.1,"), "{r}");
}

#[test]
fn a_failed_write_stops_the_bridge_before_any_command_is_sent() {
    let (mut b, sink) = logged_bridge();
    reply(&mut b, "open j1=0,j2=0,j3=0");
    reply(&mut b, "step j1=0.1;q1=0,q2=0,q3=0");
    *sink.fail.lock().unwrap() = true;
    match b.handle("step j1=0.2;q1=0,q2=0,q3=0") {
        Next::Abort(r) => {
            assert!(r.starts_with("{\"type\":\"error\""), "{r}");
            assert!(r.contains("audit log"), "{r}");
            assert!(!r.contains("commands"), "no commands go out without a record: {r}");
        }
        other => panic!("expected Abort, got {other:?}"),
    }
}

#[test]
fn the_log_changes_no_reply() {
    let script = [
        "open j1=0,j2=0,j3=0",
        "step j1=0.1;q1=0,q2=0,q3=0",
        "step j1=0.5,j2=nan;q1=0,q2=0,q3=0;ai",
        "step j3=0.15;q1=0,q2=0",
        "step ;q1=0,q2=0,q3=nan",
        "step j1=0.3,j2=0.1,j3=-0.1;q1=0,q2=0,q3=0;ai",
        "step j9=1;q9=1",
        "bogus",
        "step j2=9;q1=0,q2=0,q3=0",
        "close",
    ];
    let mut plain = Bridge::new(SafetyCore::load(ARM3).unwrap());
    let (mut logged, _) = logged_bridge();
    for line in script {
        let a = plain.handle(line);
        let b = logged.handle(line);
        // Normalize Abort to fail loudly; the rest must be identical.
        assert_eq!(a, b, "{line}");
    }
}

fn demo_log() -> String {
    let (mut b, sink) = logged_bridge();
    reply(&mut b, "open j1=0,j2=0,j3=0");
    for i in 1..=20 {
        let t = 0.05 * i as f64;
        reply(&mut b, &format!("step j1={t},j2={t},j3=-{t};q1=0,q2=0,q3=0;ai"));
    }
    reply(&mut b, "step j1=nan;q1=0,q2=0,q3=0;ai");
    reply(&mut b, "step j3=0.5;q1=0,q2=0,q3=0;ai");
    reply(&mut b, "step j1=1.2;q1=0,q3=0;ai");
    reply(&mut b, "close");
    sink.text()
}

#[test]
fn replay_of_an_untouched_log_against_its_program_finds_no_difference() {
    let r = replay(ARM3, &demo_log(), false);
    assert_eq!(r.exit_code(), 0, "{}", r.text);
    assert_eq!((r.steps, r.differ), (23, 0), "{}", r.text);
    assert!(r.text.contains("program matches the log"), "{}", r.text);
    assert!(r.text.contains("chain ok"), "{}", r.text);
}

#[test]
fn replay_against_a_changed_policy_names_the_steps_that_differ() {
    // A tighter cap: every step that moved a joint by more than 0.03 rad
    // is now rejected.
    let tighter = ARM3.replace("0.2rad", "0.03rad");
    assert_ne!(tighter, ARM3, "arm3.hun has a 0.2rad cap to tighten");
    let r = replay(&tighter, &demo_log(), false);
    assert_eq!(r.exit_code(), 1, "{}", r.text);
    assert!(r.differ > 0, "{}", r.text);
    assert!(r.text.contains("program differs from the log"), "{}", r.text);
    assert!(r.text.contains("step 1 "), "the first move differs: {}", r.text);
    assert!(r.text.contains("logged accepted, replayed rejected"), "{}", r.text);
}

#[test]
fn replay_reports_an_edited_or_missing_line_as_a_broken_chain() {
    let log = demo_log();
    let edited = log.replacen("\"proposals\":\"j1=NaN\"", "\"proposals\":\"j1=0.5\"", 1);
    assert_ne!(edited, log);
    let r = replay(ARM3, &edited, false);
    assert_eq!(r.exit_code(), 2, "{}", r.text);
    assert!(r.text.contains("chain broken"), "{}", r.text);

    let mut lines: Vec<&str> = log.lines().collect();
    lines.remove(5);
    let r = replay(ARM3, &(lines.join("\n") + "\n"), false);
    assert_eq!(r.exit_code(), 2, "{}", r.text);
    assert!(r.text.contains("chain broken"), "{}", r.text);

    // A last line cut short by a crash is reported, the rest still replays.
    let cut = &log[..log.len() - 10];
    let r = replay(ARM3, cut, false);
    assert_eq!(r.exit_code(), 2, "{}", r.text);
    assert!(r.text.contains("not a complete JSON record"), "{}", r.text);
    assert_eq!(r.steps, 23, "{}", r.text);
}

#[test]
fn replay_refuses_a_program_that_does_not_pass_the_gate() {
    let r = replay("hun 0\nrobot r {\n}\n", &demo_log(), false);
    assert_eq!(r.exit_code(), 2, "{}", r.text);
}

// ---- the binary ----

fn tmp(name: &str) -> TestTmp {
    let d = TestTmp::new("hun-audit").file(name);
    let _ = std::fs::remove_file(&d);
    d
}

fn run(args: &[&str], input: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hun-ros2-bridge"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start bridge");
    // The bridge may exit before it reads all of its input (a failed log
    // write stops it). Its exit code and output are what the tests check,
    // so a closed pipe here is not a failure.
    if let Err(e) = child.stdin.take().unwrap().write_all(input.as_bytes()) {
        assert_eq!(e.kind(), std::io::ErrorKind::BrokenPipe, "writing the bridge's input: {e}");
    }
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn binary_appends_to_the_log_and_replays_it() {
    let log = tmp("bin.jsonl");
    let path = log.to_str().unwrap();
    let input = "open j1=0,j2=0,j3=0\nstep j1=0.1;q1=0,q2=0,q3=0;ai\nstep j1=nan;q1=0,q2=0,q3=0\nclose\n";
    let (code, out, err) = run(&["--audit-log", path, &program()], input);
    assert_eq!(code, 0, "{out}{err}");
    // A second run appends a new session; the first stays.
    let (code, _, err) = run(&["--audit-log", path, &program()], input);
    assert_eq!(code, 0, "{err}");
    let text = std::fs::read_to_string(&log).unwrap();
    assert_eq!(text.matches("\"type\":\"audit_start\"").count(), 2, "{text}");
    assert_eq!(text.lines().count(), 10, "{text}");

    let (code, out, err) = run(&["--replay", &program(), path], "");
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("2 sessions, 4 steps, 0 differ"), "{out}");
    let _ = std::fs::remove_file(&log);
}

#[test]
fn binary_refuses_to_start_when_the_log_cannot_be_opened() {
    let root = TestTmp::new("hun-audit");
    let bad = root.join("hun-audit-no-such-dir").join("x").join("log.jsonl");
    let (code, out, err) = run(&["--audit-log", bad.to_str().unwrap(), &program()], "open j1=0,j2=0,j3=0\n");
    assert_eq!(code, 3, "{out}{err}");
    assert!(!out.contains("\"type\":\"ready\""), "no ready line without a log: {out}");
    assert!(out.contains("\"type\":\"error\""), "{out}");
}

#[cfg(target_os = "linux")]
#[test]
fn binary_stops_with_code_3_when_a_write_fails() {
    // /dev/full accepts the open and fails every write with ENOSPC, so
    // the first record (audit_start) already fails.
    let (code, out, err) = run(&["--audit-log", "/dev/full", &program()], "open j1=0,j2=0,j3=0\nstep j1=0.1;q1=0,q2=0,q3=0\n");
    assert_eq!(code, 3, "{out}{err}");
    assert!(!out.contains("\"commands\""), "{out}");
}

/// The bridge may stop before it has read all its input, as it does when a
/// write to the log fails. The test helper must then still report the exit
/// code instead of failing on the closed pipe. More input than a pipe holds
/// makes the closed pipe certain, so this does not depend on timing.
#[cfg(target_os = "linux")]
#[test]
fn helper_reports_the_exit_code_when_the_bridge_stops_before_reading_its_input() {
    let input = "step j1=0.1;q1=0,q2=0,q3=0\n".repeat(40_000);
    let (code, out, err) = run(&["--audit-log", "/dev/full", &program()], &input);
    assert_eq!(code, 3, "{out}{err}");
}

#[test]
fn usage_errors_exit_64() {
    for args in [vec![], vec!["--audit-log"], vec!["--replay", "x.hun"], vec!["--bogus", "x.hun"]] {
        let (code, _, _) = run(&args, "");
        assert_eq!(code, 64, "{args:?}");
    }
}

#[test]
fn replay_paces_a_min_period_program_at_the_logged_times() {
    // D67: steps closer than min_period are rejected. The live run waits
    // 30 ms between steps; an unpaced replay would send them back to back.
    let timed = ARM3.replace("\r\n", "\n").replace("  hold: keep\n", "  min_period: 0.02s\n  hold: keep\n");
    assert_ne!(timed, ARM3);
    let sink = Shared::default();
    let core = SafetyCore::load(&timed).unwrap();
    let mut b = Bridge::with_audit(core, "timed.hun", AuditLog::new(Box::new(sink.clone()))).unwrap();
    reply(&mut b, "open j1=0,j2=0,j3=0");
    for i in 1..=5 {
        std::thread::sleep(std::time::Duration::from_millis(30));
        let r = reply(&mut b, &format!("step j1={};q1=0,q2=0,q3=0", 0.05 * i as f64));
        assert!(r.contains("\"verdict\":\"accepted\""), "live step {i}: {r}");
    }
    let paced = replay(&timed, &sink.text(), true);
    assert_eq!((paced.exit_code(), paced.differ), (0, 0), "{}", paced.text);
    let rushed = replay(&timed, &sink.text(), false);
    assert_eq!(rushed.exit_code(), 1, "without pacing the steps come too early: {}", rushed.text);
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
