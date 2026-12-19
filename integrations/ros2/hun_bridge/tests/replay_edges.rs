//! `--replay` edge cases (audit 2026-12-19, A-13 and A-30).
//!
//! - A-13 (IF-05): the SHA-256 chain cannot show that records were cut
//!   from the end of a session, or that a whole session was removed. The
//!   replay said "chain ok" for such a log and gave no hint. A session
//!   with no `close` record (and a file that ends mid-session) is now
//!   reported as an incomplete session in its own line and in the summary.
//!   The exit code stays 0 for that alone: a bridge whose host just closes
//!   stdin also leaves no `close` (frozen test
//!   `replay_paces_a_min_period_program_at_the_logged_times` replays such
//!   a log and expects 0).
//! - A-30 (IF-06): a paced replay slept for whatever `t_mono_ns` said
//!   (1e300 ns hung it). Each wait is now at most the program's
//!   `min_period`: any wait that long gives the same verdict as a longer
//!   one, so the cap changes no result.
//! - A-30 (IF-07): "... and N more differing steps" counted steps that
//!   were already printed.
//!
//! New test file (owner approval for append-only new tests).

use hun_interp::safety::SafetyCore;
use hun_ros2_bridge::audit::{sha256_hex, AuditLog};
use hun_ros2_bridge::json::{parse, Value};
use hun_ros2_bridge::replay::replay;
use hun_ros2_bridge::{Bridge, Next};
use std::io::{self, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const ARM3: &str = include_str!("../../arm3.hun");

#[derive(Clone, Default)]
struct Shared(Arc<Mutex<Vec<u8>>>);

impl Write for Shared {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Shared {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

fn reply(b: &mut Bridge, line: &str) -> String {
    match b.handle(line) {
        Next::Continue(s) | Next::Exit(s) => s,
        Next::Abort(s) => panic!("bridge aborted: {s}"),
    }
}

/// One bridge session of `program`: open, `steps` steps, then close if
/// asked. Returns the log text.
fn session(program: &str, steps: usize, close: bool) -> String {
    session_paced(program, steps, close, Duration::ZERO)
}

/// Like `session`, with `gap` between steps.
fn session_paced(program: &str, steps: usize, close: bool, gap: Duration) -> String {
    let sink = Shared::default();
    let core = SafetyCore::load(program).unwrap();
    let mut b = Bridge::with_audit(core, "p.hun", AuditLog::new(Box::new(sink.clone()))).unwrap();
    reply(&mut b, "open j1=0,j2=0,j3=0");
    for i in 1..=steps {
        let t = 0.01 * i as f64;
        std::thread::sleep(gap);
        reply(&mut b, &format!("step j1={t};q1=0,q2=0,q3=0;ai"));
    }
    if close {
        reply(&mut b, "close");
    }
    sink.text()
}

fn drop_last_lines(log: &str, n: usize) -> String {
    let lines: Vec<&str> = log.lines().collect();
    lines[..lines.len() - n].iter().map(|l| format!("{l}\n")).collect()
}

fn t_of(line: &str) -> u128 {
    let at = line.find("\"t_mono_ns\":").unwrap() + "\"t_mono_ns\":".len();
    line[at..at + line[at..].find(',').unwrap()].parse().unwrap()
}

/// Give line `i` (for `i` in `lines`) the `t_mono_ns` text `f(i, old)`
/// and recompute the chain, as someone who can write the file could.
fn forge_times(log: &str, lines_to_change: std::ops::Range<usize>, f: impl Fn(usize, u128) -> String) -> String {
    let mut lines: Vec<String> = log.lines().map(str::to_string).collect();
    for i in lines_to_change.clone() {
        let l = &lines[i];
        let at = l.find("\"t_mono_ns\":").unwrap() + "\"t_mono_ns\":".len();
        let end = at + l[at..].find(',').unwrap();
        lines[i] = format!("{}{}{}", &l[..at], f(i, t_of(l)), &l[end..]);
    }
    for i in lines_to_change.start.max(1)..lines.len() {
        let prev = sha256_hex(lines[i - 1].as_bytes());
        let v = parse(&lines[i]).unwrap();
        if v.get("type").and_then(Value::as_str) == Some("audit_start") {
            break;
        }
        let old = v.get("prev").and_then(Value::as_str).unwrap().to_string();
        lines[i] = lines[i].replacen(&old, &prev, 1);
    }
    lines.iter().map(|l| format!("{l}\n")).collect()
}

#[test]
fn a_complete_log_has_no_incomplete_session() {
    let log = session(ARM3, 3, true) + &session(ARM3, 2, true);
    let r = replay(ARM3, &log, false);
    assert_eq!(r.exit_code(), 0, "{}", r.text);
    assert_eq!(r.incomplete, 0, "{}", r.text);
    assert!(!r.text.contains("incomplete"), "{}", r.text);
    assert!(r.text.contains("summary: 2 sessions, 5 steps, 0 differ, chain ok"), "{}", r.text);
}

#[test]
fn a_session_cut_at_the_end_is_reported_incomplete() {
    let full = session(ARM3, 5, true);
    // The close alone, and the last two steps with the close.
    for n in [1, 3] {
        let cut = drop_last_lines(&full, n);
        let r = replay(ARM3, &cut, false);
        assert_eq!(r.incomplete, 1, "cut {n}: {}", r.text);
        assert!(r.text.contains("session 1 (line 1) is incomplete"), "cut {n}: {}", r.text);
        assert!(r.text.contains("1 incomplete session"), "cut {n}: the summary must say so: {}", r.text);
        assert_eq!(r.exit_code(), 0, "cut {n}: a missing close alone keeps exit 0: {}", r.text);
    }
}

#[test]
fn a_session_with_no_close_before_the_next_one_is_reported_incomplete() {
    // Session 1 lost its last records, then the bridge started again and
    // appended session 2.
    let log = drop_last_lines(&session(ARM3, 4, true), 2) + &session(ARM3, 2, true);
    let r = replay(ARM3, &log, false);
    assert_eq!(r.incomplete, 1, "{}", r.text);
    assert!(r.text.contains("session 1 (line 1) is incomplete"), "{}", r.text);
    assert!(!r.text.contains("session 2 (line 4) is incomplete"), "{}", r.text);
}

/// Runs a paced replay on another thread; fails if it is still running
/// after 5 s or took 2 s or more.
fn paced_replay_quickly(program: &str, log: &str, what: &str) -> (i32, usize, String) {
    let (tx, rx) = std::sync::mpsc::channel();
    let (p, l) = (program.to_string(), log.to_string());
    let started = Instant::now();
    std::thread::spawn(move || {
        let r = replay(&p, &l, true);
        let _ = tx.send((r.exit_code(), r.differ, r.text));
    });
    let out = rx
        .recv_timeout(Duration::from_secs(5))
        .unwrap_or_else(|_| panic!("{what}: the paced replay was still sleeping after 5 s"));
    assert!(started.elapsed() < Duration::from_secs(2), "{what}: took {:?}", started.elapsed());
    out
}

fn timed_arm3() -> String {
    let timed = ARM3.replace("\r\n", "\n").replace("  hold: keep\n", "  min_period: 0.02s\n  hold: keep\n");
    assert_ne!(timed, ARM3);
    timed
}

#[test]
fn a_paced_replay_does_not_sleep_for_a_forged_time() {
    let timed = timed_arm3();
    let log = session_paced(&timed, 3, true, Duration::from_millis(30));
    // Line 0 audit_start, 1 open, 2..4 steps, 5 close. One step's time is
    // forged to an absurd value: the replay must finish quickly. (The
    // verdicts after it may differ, since the log's times are now wrong.)
    for t in ["1e300", "18446744073709551615", "340282366920938463463374607431768211455"] {
        let forged = forge_times(&log, 3..4, |_, _| t.to_string());
        let (code, _, text) = paced_replay_quickly(&timed, &forged, t);
        assert!(code == 0 || code == 1, "t_mono_ns {t}: {text}");
    }
}

#[test]
fn a_long_idle_gap_is_shortened_and_changes_no_verdict() {
    const HOUR_NS: u128 = 3_600_000_000_000;
    let timed = timed_arm3();
    let log = session_paced(&timed, 4, true, Duration::from_millis(30));
    // The host went quiet for an hour before step 2 (line index 3).
    let idle = forge_times(&log, 3..6, |_, old| (old + HOUR_NS).to_string());
    let (code, differ, text) = paced_replay_quickly(&timed, &idle, "one hour idle");
    assert_eq!((code, differ), (0, 0), "{text}");
    // The spacing after the gap is still the logged one: if step 3 had
    // come 1 ms after step 2, the replay rejects it as too early.
    let t2 = t_of(idle.lines().nth(3).unwrap());
    let early = forge_times(&idle, 4..6, |i, _| (t2 + 1_000_000 * (i as u128 - 3)).to_string());
    let r = replay(&timed, &early, true);
    assert!(
        r.text.contains("step 3 (line 5): logged accepted, replayed rejected"),
        "a step 1 ms after the previous one is too early: {}",
        r.text
    );
}

#[test]
fn the_more_differing_steps_count_is_what_was_not_shown() {
    // Seeds of 0 are outside j1's limits in this program, so the replayed
    // open is refused and every step differs ("no open controller").
    let narrow = ARM3.replace("j1: -2.0rad..2.0rad", "j1: 0.5rad..1.0rad");
    assert_ne!(narrow, ARM3);
    for steps in [5, 70] {
        let log = session(ARM3, steps, true);
        let r = replay(&narrow, &log, false);
        assert_eq!(r.differ, steps + 1, "{}", r.text);
        let shown = r.text.lines().filter(|l| l.starts_with("open (line") || l.starts_with("step ")).count();
        let more: usize = r
            .text
            .lines()
            .find_map(|l| l.strip_prefix("... and ").and_then(|x| x.split(' ').next()).and_then(|n| n.parse().ok()))
            .unwrap_or(0);
        assert_eq!(shown + more, r.differ, "{steps} steps: shown {shown} + more {more}: {}", r.text);
        assert!(shown <= 50, "{steps} steps: at most 50 shown: {}", r.text);
    }
}
