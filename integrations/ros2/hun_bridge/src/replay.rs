//! Replay an audit log against a HUN program (issue #58, D74).
//!
//! ```text
//! hun-ros2-bridge --replay <program.hun> <log.jsonl>
//! ```
//!
//! For every session in the log the replay opens a controller from the
//! logged seeds and runs every logged step with the logged proposals and
//! sensors. A step differs when its verdict, the outcome of any joint
//! (`commanded` from AI or not, `held`, `rejected`, `unchanged`) or the
//! commands sent differ from the logged reply. Reason texts are shown but
//! not compared, because they hold line numbers that move when the
//! program is edited.
//!
//! Run it against the program that wrote the log to check the log, or
//! against a new version of the program to see which past steps it would
//! decide differently.
//!
//! It also checks each session's `prev` chain and `seq` numbers. Exit
//! codes: 0 every step matches, 1 some steps differ, 2 the log is damaged
//! (a line that is not a complete record, a broken chain) or the program
//! does not pass HUN's compile gate, 64 usage.
//!
//! What the chain cannot show: records cut from the end of a session, or
//! a whole session removed, leave a chain that still checks out. The
//! replay names every session that has no `close` record as incomplete,
//! in its own line and in the summary (A-13). That alone does not change
//! the exit code, because a bridge whose host closes stdin without
//! sending `close` (or that crashes or loses power) also leaves no
//! `close`. A session removed whole leaves no trace at all.
//!
//! Timing: a program with `min_period:` (D67) rejects steps that come too
//! early, so when asked to pace, the replay waits until each step's
//! logged time since `open`. A step logged within about a millisecond of
//! `min_period` can still come out differently. Each wait is at most
//! `min_period` (A-30): any wait that long gives the same verdict as a
//! longer one, so a long idle gap or a forged `t_mono_ns` cannot stall
//! the replay.

use crate::audit::sha256_hex;
use crate::json::{parse, Value};
use crate::{parse_kv, step_json};
use hun_interp::safety::{SafetyController, SafetyCore, StepInput};
use std::time::{Duration, Instant};

/// Differing steps shown in full; the rest are counted.
const SHOWN: usize = 50;

/// The result of a replay.
#[derive(Debug, Default)]
pub struct ReplayReport {
    /// What to print.
    pub text: String,
    pub sessions: usize,
    pub steps: usize,
    pub differ: usize,
    /// Sessions with no `close` record (A-13).
    pub incomplete: usize,
    /// A line was not a record, or the chain or `seq` did not hold.
    pub damaged: bool,
    /// Nothing could be replayed (the program does not pass the gate).
    pub fatal: bool,
}

impl ReplayReport {
    pub fn exit_code(&self) -> i32 {
        if self.fatal || self.damaged {
            2
        } else if self.differ > 0 {
            1
        } else {
            0
        }
    }

    fn say(&mut self, line: String) {
        self.text.push_str(&line);
        self.text.push('\n');
    }
}

struct Session {
    ctl: Option<SafetyController>,
    /// Logged `t_mono_ns` of the open, and when the replay opened.
    opened_at: Option<(f64, Instant)>,
    /// Time cut from the logged schedule by the `min_period` cap.
    skipped: Duration,
    /// The session's `audit_start` line, its number, and whether a
    /// `close` record has been seen.
    number: usize,
    start_line: usize,
    closed: bool,
}

/// How long to wait before a step logged `logged_ns` after the open,
/// `elapsed` after the replay's open, so that the gaps between steps
/// match the log. A wait is at most `cap` (the program's `min_period`):
/// the cut is added to `skipped` and taken off later steps' times, so the
/// steps after a long gap keep their logged spacing.
fn pace_wait(logged_ns: f64, elapsed: Duration, skipped: &mut Duration, cap: Duration) -> Duration {
    let since_open = if logged_ns.is_finite() && logged_ns > 0.0 {
        Duration::try_from_secs_f64(logged_ns / 1e9).unwrap_or(Duration::MAX)
    } else {
        Duration::ZERO
    };
    let wait = since_open.saturating_sub(*skipped).saturating_sub(elapsed);
    if wait > cap {
        *skipped = skipped.saturating_add(wait - cap);
        cap
    } else {
        wait
    }
}

impl Session {
    fn close(&mut self) {
        if let Some(c) = self.ctl.take() {
            c.close();
        }
    }
}

/// Replay `log` (the log file's text) against the program `program_src`.
/// With `pace`, a program with `min_period:` is stepped at the logged
/// times.
pub fn replay(program_src: &str, log: &str, pace: bool) -> ReplayReport {
    let mut r = ReplayReport::default();
    let core = match SafetyCore::load(program_src) {
        Ok(c) => c,
        Err(e) => {
            r.fatal = true;
            r.say(format!("replay: the program does not pass HUN's compile gate: {}", e.message));
            return r;
        }
    };
    let sha = sha256_hex(program_src.as_bytes());
    let cap = core.min_period();
    let pace = pace && cap.is_some();
    let mut session: Option<Session> = None;
    let mut prev_line: Option<(usize, &str)> = None;
    let mut next_seq = 0u64;
    let mut shown = 0usize;

    let lines: Vec<&str> = log.split_inclusive('\n').collect();
    for (idx, raw) in lines.iter().enumerate() {
        let n = idx + 1;
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        if line.trim().is_empty() {
            continue;
        }
        let rec = match parse(line) {
            Some(v @ Value::Obj(_)) => v,
            _ => {
                r.damaged = true;
                r.say(format!("line {n}: not a complete JSON record"));
                prev_line = Some((n, line));
                next_seq += 1;
                continue;
            }
        };
        let kind = rec.get("type").and_then(Value::as_str).unwrap_or("");
        let seq = rec.get("seq").and_then(Value::as_num);

        // The chain: `audit_start` begins one, every other record names
        // the SHA-256 of the line before it.
        if kind == "audit_start" {
            if let Some(mut s) = session.take() {
                s.close();
                incomplete_check(&mut r, &s);
            }
            next_seq = 0;
            if rec.get("prev") != Some(&Value::Null) {
                r.damaged = true;
                r.say(format!("line {n}: chain broken (audit_start must have prev null)"));
            }
        } else {
            let want = prev_line.map(|(_, l)| sha256_hex(l.as_bytes()));
            let got = rec.get("prev").and_then(Value::as_str).map(str::to_string);
            if session.is_none() || want.is_none() || want != got {
                r.damaged = true;
                let after = prev_line.map(|(m, _)| format!("line {m}")).unwrap_or_else(|| "nothing".into());
                r.say(format!("line {n}: chain broken (prev does not match {after})"));
            }
        }
        if seq != Some(next_seq as f64) {
            r.damaged = true;
            r.say(format!("line {n}: seq is {}, expected {next_seq}", seq.map(|s| s.to_string()).unwrap_or("missing".into())));
        }
        next_seq = seq.map(|s| s as u64 + 1).unwrap_or(next_seq + 1);
        prev_line = Some((n, line));

        match kind {
            "audit_start" => {
                r.sessions += 1;
                let logged_sha = rec.get("program_sha256").and_then(Value::as_str).unwrap_or("");
                let program_note = if logged_sha == sha {
                    "program matches the log".to_string()
                } else {
                    format!("program differs from the log (logged sha256 {logged_sha}, replaying {sha})")
                };
                let hun = rec.get("hun").and_then(Value::as_str).unwrap_or("?");
                let hun_note = if hun == hun_interp::VERSION {
                    String::new()
                } else {
                    format!("; logged with HUN {hun}, replaying with HUN {}", hun_interp::VERSION)
                };
                r.say(format!("session {} (line {n}): {program_note}{hun_note}", r.sessions));
                session = Some(Session {
                    ctl: None,
                    opened_at: None,
                    skipped: Duration::ZERO,
                    number: r.sessions,
                    start_line: n,
                    closed: false,
                });
            }
            "open" => {
                let Some(s) = session.as_mut() else { continue };
                let logged_ok =
                    rec.get("reply").and_then(|v| v.get("type")).and_then(Value::as_str) == Some("opened");
                let seeds = rec.get("seeds").and_then(Value::as_str).map(parse_kv);
                let replayed = match seeds {
                    Some(Ok(seeds)) => {
                        let refs: Vec<(&str, f64)> = seeds.iter().map(|(k, v)| (k.as_str(), *v)).collect();
                        core.open(&refs).map_err(|e| e.message)
                    }
                    _ => Err("the record has no readable seeds".to_string()),
                };
                match (logged_ok, replayed) {
                    (true, Ok(ctl)) => {
                        s.ctl = Some(ctl);
                        let t = rec.get("t_mono_ns").and_then(Value::as_num).unwrap_or(0.0);
                        s.opened_at = Some((t, Instant::now()));
                    }
                    (false, Err(_)) => {}
                    (true, Err(e)) => {
                        r.differ += 1;
                        if shown < SHOWN {
                            shown += 1;
                            r.say(format!("open (line {n}): logged opened, replayed refused: {e}"));
                        }
                    }
                    (false, Ok(ctl)) => {
                        ctl.close();
                        r.differ += 1;
                        if shown < SHOWN {
                            shown += 1;
                            r.say(format!("open (line {n}): logged refused, replayed opened"));
                        }
                    }
                }
            }
            "step" => {
                r.steps += 1;
                let step_no = rec.get("step").and_then(Value::as_num).unwrap_or(0.0);
                let Some(s) = session.as_mut() else { continue };
                let Some(ctl) = s.ctl.as_mut() else {
                    r.differ += 1;
                    if shown < SHOWN {
                        shown += 1;
                        r.say(format!("step {step_no} (line {n}): the replay has no open controller (the open differed)"));
                    }
                    continue;
                };
                let (p, sn) = (
                    rec.get("proposals").and_then(Value::as_str).map(parse_kv),
                    rec.get("sensors").and_then(Value::as_str).map(parse_kv),
                );
                let (Some(Ok(p)), Some(Ok(sn))) = (p, sn) else {
                    r.damaged = true;
                    r.say(format!("step {step_no} (line {n}): proposals or sensors cannot be read"));
                    continue;
                };
                let mut input = StepInput::new();
                for (k, v) in &p {
                    input = input.propose(k, *v);
                }
                for (k, v) in &sn {
                    input = input.sense(k, *v);
                }
                if let (true, Some(cap), Some((t_open, at)), Some(t)) =
                    (pace, cap, s.opened_at, rec.get("t_mono_ns").and_then(Value::as_num))
                {
                    let wait = pace_wait(t - t_open, at.elapsed(), &mut s.skipped, cap);
                    if !wait.is_zero() {
                        std::thread::sleep(wait);
                    }
                }
                let again = parse(&step_json(&ctl.step(&input))).expect("step_json writes JSON");
                let logged = rec.get("reply").cloned().unwrap_or(Value::Null);
                if let Some(lines) = compare(&logged, &again) {
                    r.differ += 1;
                    if shown < SHOWN {
                        shown += 1;
                        let v = |x: &Value| x.get("verdict").and_then(Value::as_str).unwrap_or("?").to_string();
                        let head = if v(&logged) == v(&again) {
                            format!("verdict {} in both; outcomes or commands differ", v(&logged))
                        } else {
                            format!("logged {}, replayed {}", v(&logged), v(&again))
                        };
                        r.say(format!("step {step_no} (line {n}): {head}"));
                        for l in lines {
                            r.say(format!("  {l}"));
                        }
                    }
                }
            }
            "close" => {
                if let Some(s) = session.as_mut() {
                    s.close();
                    s.closed = true;
                }
            }
            // `error` records ran no round; nothing to replay.
            _ => {}
        }
    }
    if let Some(mut s) = session.take() {
        s.close();
        incomplete_check(&mut r, &s);
    }
    if r.differ > shown {
        let more = r.differ - shown;
        r.say(format!("... and {more} more differing steps"));
    }
    let plural = |k: usize, w: &str| if k == 1 { format!("{k} {w}") } else { format!("{k} {w}s") };
    let chain = if r.damaged { "log damaged" } else { "chain ok" };
    let incomplete = if r.incomplete > 0 { format!(", {}", plural(r.incomplete, "incomplete session")) } else { String::new() };
    let summary = format!(
        "summary: {}, {}, {} differ, {chain}{incomplete}",
        plural(r.sessions, "session"),
        plural(r.steps, "step"),
        r.differ
    );
    r.say(summary);
    r
}

/// A session that ended with no `close` record: the bridge stopped at
/// end of input, crashed or lost power, or its last records were removed.
/// The chain cannot tell these apart (A-13).
fn incomplete_check(r: &mut ReplayReport, s: &Session) {
    if !s.closed {
        r.incomplete += 1;
        r.say(format!(
            "session {} (line {}) is incomplete: no close record. The host may have ended without close, the bridge may have stopped, or the last records may have been removed; the chain cannot tell which",
            s.number, s.start_line
        ));
    }
}

/// What one joint's outcome is, for comparison: kind and AI origin.
fn outcome_key(o: &Value) -> (String, Option<bool>) {
    let kind = o.get("outcome").and_then(Value::as_str).unwrap_or("?").to_string();
    let from_ai = match o.get("from_ai") {
        Some(Value::Bool(b)) => Some(*b),
        _ => None,
    };
    (kind, from_ai)
}

fn describe(o: Option<&Value>) -> String {
    let Some(o) = o else { return "absent".into() };
    let (kind, from_ai) = outcome_key(o);
    let mut s = kind;
    if from_ai == Some(true) {
        s.push_str(" (from AI)");
    }
    if let Some(reason) = o.get("reason").and_then(Value::as_str) {
        s.push_str(&format!(" ({reason})"));
    }
    s
}

fn commands_text(r: &Value) -> String {
    let items: Vec<String> = r
        .get("commands")
        .and_then(Value::as_arr)
        .unwrap_or(&[])
        .iter()
        .map(|c| {
            let j = c.get("joint").and_then(Value::as_str).unwrap_or("?");
            let v = c.get("value").map(Value::to_json).unwrap_or_default();
            format!("{j}={v}")
        })
        .collect();
    format!("[{}]", items.join(", "))
}

/// `None` when the two replies agree on verdict, per-joint outcomes and
/// commands; otherwise the lines that say how they differ.
fn compare(logged: &Value, again: &Value) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let empty: &[Value] = &[];
    let (lo, ao) = (
        logged.get("outcomes").and_then(Value::as_arr).unwrap_or(empty),
        again.get("outcomes").and_then(Value::as_arr).unwrap_or(empty),
    );
    let joint = |o: &Value| o.get("joint").and_then(Value::as_str).unwrap_or("?").to_string();
    let mut joints: Vec<String> = lo.iter().map(joint).collect();
    for j in ao.iter().map(joint) {
        if !joints.contains(&j) {
            joints.push(j);
        }
    }
    for j in &joints {
        let l = lo.iter().find(|o| &joint(o) == j);
        let a = ao.iter().find(|o| &joint(o) == j);
        if l.map(outcome_key) != a.map(outcome_key) {
            out.push(format!("{j}: logged {}, replayed {}", describe(l), describe(a)));
        }
    }
    let (lc, ac) = (logged.get("commands"), again.get("commands"));
    if lc != ac {
        out.push(format!("commands: logged {}, replayed {}", commands_text(logged), commands_text(again)));
    }
    if logged.get("verdict") != again.get("verdict") && out.is_empty() {
        out.push("verdict only".into());
    }
    (logged.get("verdict") != again.get("verdict") || !out.is_empty()).then_some(out)
}
