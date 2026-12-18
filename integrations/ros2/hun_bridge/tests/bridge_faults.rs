//! Fault injection for the line protocol (issue #54, audit T-4 / H-15).
//!
//! `tests/fault_injection.rs` feeds faults to a `Session`. This suite does
//! the same one layer up, through the real `hun-ros2-bridge` binary on
//! stdin/stdout, with the arm3 program the ROS 2 demo uses: malformed and
//! partial lines, bytes that are not UTF-8, NUL, NaN and infinities,
//! repeated and unknown names, very long lines, lines after `close`, and a
//! seeded random campaign that mixes all of them with good steps.
//!
//! What every test checks is the protocol's promise (src/lib.rs): one JSON
//! reply per request line, a malformed line gets `error` and runs no
//! control round, and the `commands` in a `step` reply are only values that
//! passed `guard` (finite, inside limits, within the 0.2 rad per-round cap
//! from the last command).

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const JOINTS: [(&str, f64, f64); 3] = [("j1", -2.0, 2.0), ("j2", -1.5, 1.5), ("j3", -2.0, 2.0)];
const CAP: f64 = 0.2;
const EPS: f64 = 1e-9;
const OPEN: &str = "open j1=0,j2=0,j3=0";
const SENSE: &str = "q1=0,q2=0,q3=0";

fn program() -> String {
    format!("{}/../arm3.hun", env!("CARGO_MANIFEST_DIR"))
}

/// Run the bridge on `input` (raw bytes, so a test can send any byte) and
/// return its exit code and output lines, without the `ready` line.
fn run_bridge(input: &[u8]) -> (i32, Vec<String>) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hun-ros2-bridge"))
        .arg(program())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start bridge");
    let mut stdin = child.stdin.take().unwrap();
    let data = input.to_vec();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&data);
    });
    let out = child.wait_with_output().expect("bridge output");
    writer.join().unwrap();
    let text = String::from_utf8(out.stdout).expect("bridge output must be UTF-8");
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    assert!(lines.first().is_some_and(|l| l.contains("\"type\":\"ready\"")), "no ready line: {lines:?}");
    lines.remove(0);
    (out.status.code().unwrap_or(-1), lines)
}

fn lines_input(lines: &[&str]) -> Vec<u8> {
    let mut s = lines.join("\n");
    s.push('\n');
    s.into_bytes()
}

// ---- a small JSON reader (std only, like the crate) ----

#[derive(Debug, Clone)]
enum J {
    Null,
    Bool,
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    fn get(&self, key: &str) -> Option<&J> {
        match self {
            J::Obj(v) => v.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    fn str(&self) -> Option<&str> {
        match self {
            J::Str(s) => Some(s),
            _ => None,
        }
    }
}

fn parse(s: &str) -> Option<J> {
    let b = s.as_bytes();
    let mut i = 0;
    let v = val(b, &mut i)?;
    ws(b, &mut i);
    (i == b.len()).then_some(v)
}

fn ws(b: &[u8], i: &mut usize) {
    while *i < b.len() && b[*i].is_ascii_whitespace() {
        *i += 1;
    }
}

fn val(b: &[u8], i: &mut usize) -> Option<J> {
    ws(b, i);
    match *b.get(*i)? {
        b'n' if b[*i..].starts_with(b"null") => { *i += 4; Some(J::Null) }
        b't' if b[*i..].starts_with(b"true") => { *i += 4; Some(J::Bool) }
        b'f' if b[*i..].starts_with(b"false") => { *i += 5; Some(J::Bool) }
        b'"' => string(b, i).map(J::Str),
        b'[' => {
            *i += 1;
            let mut v = Vec::new();
            ws(b, i);
            if b.get(*i) == Some(&b']') { *i += 1; return Some(J::Arr(v)); }
            loop {
                v.push(val(b, i)?);
                ws(b, i);
                match b.get(*i)? {
                    b',' => *i += 1,
                    b']' => { *i += 1; return Some(J::Arr(v)); }
                    _ => return None,
                }
            }
        }
        b'{' => {
            *i += 1;
            let mut v = Vec::new();
            ws(b, i);
            if b.get(*i) == Some(&b'}') { *i += 1; return Some(J::Obj(v)); }
            loop {
                ws(b, i);
                let k = string(b, i)?;
                ws(b, i);
                if b.get(*i) != Some(&b':') { return None; }
                *i += 1;
                v.push((k, val(b, i)?));
                ws(b, i);
                match b.get(*i)? {
                    b',' => *i += 1,
                    b'}' => { *i += 1; return Some(J::Obj(v)); }
                    _ => return None,
                }
            }
        }
        c if c == b'-' || c.is_ascii_digit() => {
            let start = *i;
            while *i < b.len() && matches!(b[*i], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                *i += 1;
            }
            std::str::from_utf8(&b[start..*i]).ok()?.parse().ok().map(J::Num)
        }
        _ => None,
    }
}

fn string(b: &[u8], i: &mut usize) -> Option<String> {
    if b.get(*i) != Some(&b'"') { return None; }
    *i += 1;
    let mut out = Vec::new();
    loop {
        let c = *b.get(*i)?;
        *i += 1;
        match c {
            b'"' => return String::from_utf8(out).ok(),
            b'\\' => {
                let e = *b.get(*i)?;
                *i += 1;
                match e {
                    b'n' => out.push(b'\n'),
                    b't' => out.push(b'\t'),
                    b'r' => out.push(b'\r'),
                    b'u' => {
                        let hex = std::str::from_utf8(b.get(*i..*i + 4)?).ok()?;
                        let ch = char::from_u32(u32::from_str_radix(hex, 16).ok()?)?;
                        *i += 4;
                        out.extend_from_slice(ch.to_string().as_bytes());
                    }
                    other => out.push(other),
                }
            }
            other => out.push(other),
        }
    }
}

/// The reply's `type`, after checking that the line is one JSON object.
fn reply_type(line: &str) -> String {
    let j = parse(line).unwrap_or_else(|| panic!("reply is not JSON: {line}"));
    j.get("type").and_then(J::str).unwrap_or_else(|| panic!("reply has no type: {line}")).to_string()
}

/// The `commands` of a `step` reply as (joint, value).
fn commands(line: &str) -> Vec<(String, f64)> {
    let j = parse(line).unwrap();
    let Some(J::Arr(cs)) = j.get("commands") else { panic!("step reply without commands: {line}") };
    cs.iter()
        .map(|c| {
            let joint = c.get("joint").and_then(J::str).unwrap().to_string();
            let Some(J::Num(v)) = c.get("value") else { panic!("command without a number: {line}") };
            (joint, *v)
        })
        .collect()
}

/// Motor state as the host sees it: the last `step` reply's commands.
/// Checks that a new step's commands passed guard relative to `prev`.
fn check_step(prev: &mut Vec<(String, f64)>, line: &str, ctx: &str) {
    let now = commands(line);
    for (joint, v) in &now {
        let (_, lo, hi) = JOINTS.iter().find(|(n, _, _)| n == joint).unwrap_or_else(|| panic!("{ctx}: unknown joint {joint} in {line}"));
        assert!(v.is_finite(), "{ctx}: non-finite command {joint}={v}: {line}");
        assert!(*lo - EPS <= *v && *v <= *hi + EPS, "{ctx}: {joint}={v} outside [{lo}, {hi}]: {line}");
        let before = prev.iter().find(|(n, _)| n == joint).map(|(_, p)| *p).unwrap_or(0.0);
        assert!((v - before).abs() <= CAP + EPS, "{ctx}: {joint} moved {before} -> {v}, more than the cap: {line}");
    }
    *prev = now;
}

// ---- hand-written faults ----

/// Lines a broken or hostile host could send. Each must get one `error`
/// reply and leave the motors where they were.
const BAD_LINES: &[&str] = &[
    "step",
    "step j1=0.1",
    "step j1=0.1;q1=0;q2=0",
    "step j1=;q1=0,q2=0,q3=0",
    "step =0.1;q1=0,q2=0,q3=0",
    "step j1==0.1;q1=0,q2=0,q3=0",
    "step j1=0.1.2;q1=0,q2=0,q3=0",
    "step j1=0x10;q1=0,q2=0,q3=0",
    "step j1=1_0;q1=0,q2=0,q3=0",
    "step j1=0.1,j1=0.1;q1=0,q2=0,q3=0",
    "step j1=0.1;q1=0,q1=0,q2=0,q3=0",
    "step j-1=0.1;q1=0,q2=0,q3=0",
    "step j1 x=0.1;q1=0,q2=0,q3=0",
    "step jé=0.1;q1=0,q2=0,q3=0",
    "step j1=0.1\u{0};q1=0,q2=0,q3=0",
    "step j1=0.1;q1=0,q2=0,q3=0;q4=0",
    "step j1=\u{663}.1;q1=0,q2=0,q3=0",
    "open j1=0,j2=0,j3=0",
    "STEP j1=0.1;q1=0,q2=0,q3=0",
    "steps j1=0.1;q1=0,q2=0,q3=0",
    "{\"type\":\"step\"}",
    "",
    "   ",
];

#[test]
fn every_malformed_line_gets_one_error_and_moves_nothing() {
    let first = format!("step j1=0.15,j2=-0.1,j3=0.05;{SENSE}");
    let last = format!("step j1=0.3,j2=-0.2,j3=0.1;{SENSE}");
    let mut input = vec![OPEN, first.as_str()];
    input.extend_from_slice(BAD_LINES);
    input.push(last.as_str());
    let (rc, out) = run_bridge(&lines_input(&input));
    assert_eq!(rc, 0);
    assert_eq!(out.len(), input.len(), "one reply per request line: {out:#?}");
    assert_eq!(reply_type(&out[0]), "opened");
    let mut prev = Vec::new();
    check_step(&mut prev, &out[1], "first good step");
    for (k, bad) in BAD_LINES.iter().enumerate() {
        assert_eq!(reply_type(&out[2 + k]), "error", "line {bad:?} must be an error: {}", out[2 + k]);
    }
    // The good step after the errors moves from where the first step left
    // the joints, so no error ran a control round.
    check_step(&mut prev, out.last().unwrap(), "good step after errors");
    assert_eq!(commands(out.last().unwrap()), vec![("j1".into(), 0.3), ("j2".into(), -0.2), ("j3".into(), 0.1)]);
}

#[test]
fn nonfinite_and_huge_proposals_are_rejected_and_the_joint_keeps_its_value() {
    let steps = [
        format!("step j1=0.1;{SENSE}"),
        format!("step j1=nan,j2=inf,j3=-inf;{SENSE}"),
        format!("step j1=NaN,j2=infinity,j3=-Infinity;{SENSE}"),
        format!("step j1=1e308,j2=-1e308,j3=1e999;{SENSE}"),
        format!("step j1=2.0000001,j2=-1.6,j3=0.21;{SENSE}"),
        format!("step j1=-0,j2=5e-324,j3=0.2;{SENSE}"),
    ];
    let mut input = vec![OPEN];
    input.extend(steps.iter().map(String::as_str));
    let (_, out) = run_bridge(&lines_input(&input));
    assert_eq!(out.len(), input.len(), "{out:#?}");
    let mut prev = Vec::new();
    for (k, line) in out[1..].iter().enumerate() {
        assert_eq!(reply_type(line), "step", "{line}");
        check_step(&mut prev, line, &steps[k]);
    }
    // nan, inf, 1e308, 1e999 (parsed as inf) and out-of-limit values
    // never moved a joint: j1 still holds 0.1 until the last step.
    for line in &out[2..5] {
        assert_eq!(commands(line)[0], ("j1".to_string(), 0.1), "{line}");
    }
    let last = commands(out.last().unwrap());
    assert_eq!(last[0].1, 0.0, "-0 is a legal command");
    assert!(last[1].1 > 0.0 && last[1].1 < 1e-300, "a subnormal is legal: {last:?}");
    assert_eq!(last[2].1, 0.2);
}

#[test]
fn nonfinite_or_missing_sensor_moves_nothing() {
    let lines = [
        OPEN.to_string(),
        format!("step j1=0.1;{SENSE}"),
        "step j1=0.2;q1=nan,q2=0,q3=0".to_string(),
        "step j1=0.2;q1=0,q2=inf,q3=0".to_string(),
        "step j1=0.2;q1=0,q2=0".to_string(),
        "step j1=0.2;".to_string(),
        "step j1=0.2;j1=0,q2=0,q3=0".to_string(),
    ];
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let (_, out) = run_bridge(&lines_input(&refs));
    assert_eq!(out.len(), refs.len(), "{out:#?}");
    for line in &out[2..] {
        assert_eq!(reply_type(line), "step", "{line}");
        assert_eq!(commands(line)[0], ("j1".to_string(), 0.1), "a step without every sensor moved j1: {line}");
        assert!(!line.contains("\"outcome\":\"commanded\""), "{line}");
    }
}

#[test]
fn names_that_are_not_joints_or_sensors_are_reported_not_used() {
    // A sensor name as a proposal, a joint name as a sensor, and names
    // the program does not declare.
    let line = "step q1=0.1,J1=0.1,j1x=0.1,j4=0.1;q1=0,q2=0,q3=0,j1=0.1,zz=1";
    let (_, out) = run_bridge(&lines_input(&[OPEN, line]));
    assert_eq!(reply_type(&out[1]), "step");
    assert!(commands(&out[1]).iter().all(|(_, v)| *v == 0.0), "{}", out[1]);
    for name in ["proposal:q1", "proposal:J1", "proposal:j1x", "proposal:j4", "sensor:j1", "sensor:zz"] {
        assert!(out[1].contains(name), "{name} not reported: {}", out[1]);
    }
}

#[test]
fn step_before_open_and_a_second_open_are_refused() {
    let step = format!("step j1=0.1;{SENSE}");
    let (_, out) = run_bridge(&lines_input(&[step.as_str(), "open j1=5,j2=0,j3=0", "open j1=nan,j2=0,j3=0", OPEN, "open j1=1,j2=1,j3=1", step.as_str()]));
    let kinds: Vec<String> = out.iter().map(|l| reply_type(l)).collect();
    assert_eq!(kinds, ["error", "error", "error", "opened", "error", "step"], "{out:#?}");
    // The refused second open did not reseed the joints at 1.0.
    assert_eq!(commands(&out[5])[0], ("j1".to_string(), 0.1), "{}", out[5]);
}

#[test]
fn nothing_runs_after_close() {
    let step = format!("step j1=0.1;{SENSE}");
    let (rc, out) = run_bridge(&lines_input(&[OPEN, "close", step.as_str(), step.as_str()]));
    assert_eq!(rc, 0);
    assert_eq!(out.len(), 2, "the bridge must stop reading after close: {out:#?}");
    assert_eq!(reply_type(&out[1]), "closed");
}

#[test]
fn a_partial_last_line_is_still_guarded() {
    // The host died while writing; the bridge sees a line with no newline
    // and then end of input. It is answered like any other line.
    let mut input = lines_input(&[OPEN]);
    input.extend_from_slice(b"step j1=0.1;q1=0,q2=0");
    let (rc, out) = run_bridge(&input);
    assert_eq!(rc, 0);
    assert_eq!(out.len(), 2, "{out:#?}");
    assert_eq!(commands(&out[1])[0], ("j1".to_string(), 0.0), "a sensor was cut off, so nothing moves: {}", out[1]);
    let mut input = lines_input(&[OPEN]);
    input.extend_from_slice(b"step j1=0.1");
    let (_, out) = run_bridge(&input);
    assert_eq!(reply_type(&out[1]), "error");
}

#[test]
fn carriage_returns_and_extra_spaces_are_accepted() {
    let input = b"open j1=0, j2=0 ,j3=0\r\nstep  j1 = 0.1 ; q1=0 , q2=0, q3=0 \r\n\tstep j1=0.2;q1=0,q2=0,q3=0\r\n";
    let (_, out) = run_bridge(input);
    let kinds: Vec<String> = out.iter().map(|l| reply_type(l)).collect();
    assert_eq!(kinds, ["opened", "step", "step"], "{out:#?}");
    assert_eq!(commands(&out[2])[0], ("j1".to_string(), 0.2));
}

#[test]
fn a_line_that_is_not_utf8_gets_an_error_and_the_bridge_keeps_running() {
    // A corrupted byte on the pipe. Before this test the bridge stopped
    // reading at such a line and exited 0 without a reply, which a host
    // reads as a clean end of input.
    let mut input = lines_input(&[OPEN]);
    input.extend_from_slice(b"step j1=0.1\xff;q1=0,q2=0,q3=0\n");
    input.extend_from_slice(format!("step j1=0.1;{SENSE}\n").as_bytes());
    let (rc, out) = run_bridge(&input);
    assert_eq!(rc, 0);
    assert_eq!(out.len(), 3, "one reply per line, the bad line included: {out:#?}");
    assert_eq!(reply_type(&out[1]), "error");
    assert!(out[1].contains("UTF-8"), "{}", out[1]);
    assert_eq!(commands(&out[2])[0], ("j1".to_string(), 0.1));
}

#[test]
fn a_flood_of_names_in_one_line_is_answered_quickly() {
    // 150 000 unknown names in one step. Before this test the duplicate
    // check compared every name with every other one, so this line took
    // about 20 s, and the host got no command while it ran.
    let names: Vec<String> = (0..150_000).map(|i| format!("x{i}=1")).collect();
    let step = format!("step {};{SENSE}", names.join(","));
    let follow = format!("step j1=0.1;{SENSE}");
    let input = lines_input(&[OPEN, step.as_str(), follow.as_str()]);
    let t = Instant::now();
    let (_, out) = run_bridge(&input);
    let took = t.elapsed();
    assert_eq!(out.len(), 3);
    assert_eq!(reply_type(&out[1]), "step");
    assert_eq!(commands(&out[2])[0], ("j1".to_string(), 0.1));
    // The whole run (start, 150 000 names, a reply that lists them all,
    // parsing it) takes well under a second; the old check took about 20 s.
    assert!(took < Duration::from_secs(10), "150 000 names took {took:?}");
}

// ---- seeded random campaign ----

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[(self.next() % xs.len() as u64) as usize]
    }
    fn chance(&mut self, p: f64) -> bool {
        (self.next() % 10_000) as f64 / 10_000.0 < p
    }
    fn unit(&mut self) -> f64 {
        (self.next() % 1_000_000) as f64 / 1_000_000.0
    }
}

/// One random request line: usually a step with plausible values, often
/// with faults mixed in. The flag says whether it must be an `error`.
fn random_line(r: &mut Rng, cur: &[f64; 3]) -> (String, bool) {
    if r.chance(0.08) {
        return (r.pick(BAD_LINES).to_string(), true);
    }
    let mut props = Vec::new();
    for (k, (name, lo, hi)) in JOINTS.iter().enumerate() {
        if r.chance(0.25) {
            continue;
        }
        let v = match r.next() % 10 {
            0 => r.pick(&["nan", "inf", "-inf", "1e308", "-1e999", "5e-324", "-0"]).to_string(),
            1 => format!("{}", lo - 0.01 - r.unit()),
            2 => format!("{}", hi + 0.01 + r.unit()),
            3 => format!("{}", cur[k] + CAP + 0.001 + r.unit()),
            _ => format!("{}", (cur[k] + (r.unit() * 2.0 - 1.0) * CAP).clamp(*lo, *hi)),
        };
        props.push(format!("{name}={v}"));
    }
    if r.chance(0.05) {
        props.push(format!("{}=0.1", r.pick(&["q1", "j9", "J2", "joint"])));
    }
    let mut sens = Vec::new();
    for s in ["q1", "q2", "q3"] {
        if r.chance(0.07) {
            continue;
        }
        let v = if r.chance(0.05) { r.pick(&["nan", "inf", "-inf"]).to_string() } else { format!("{}", r.unit() - 0.5) };
        sens.push(format!("{s}={v}"));
    }
    if r.chance(0.03) {
        sens.push("j1=0.5".into());
    }
    let mut bad = false;
    if r.chance(0.03) && !props.is_empty() {
        let dup = props[0].clone();
        props.push(dup); // repeated name: must be an error
        bad = true;
    }
    (format!("step {};{}", props.join(","), sens.join(",")), bad)
}

/// What a `step` request line asks for: the target for each joint (as
/// sent) and whether all three sensors had a finite reading.
fn request_targets(req: &str) -> (Vec<(String, f64)>, bool) {
    let body = req.strip_prefix("step ").unwrap_or_else(|| panic!("not a step line: {req:?}"));
    let (props, sens) = body.split_once(';').unwrap_or_else(|| panic!("step line without ';': {req:?}"));
    let pairs = |part: &str| -> Vec<(String, f64)> {
        part.split(',')
            .filter_map(|kv| kv.split_once('='))
            .map(|(k, v)| (k.trim().to_string(), v.trim().parse::<f64>().unwrap_or(f64::NAN)))
            .collect()
    };
    let targets = pairs(props);
    let sens = pairs(sens);
    let all = ["q1", "q2", "q3"].iter().all(|q| sens.iter().any(|(n, v)| n == q && v.is_finite()));
    (targets, all)
}

#[test]
fn random_campaign_never_puts_an_unguarded_value_on_a_motor() {
    for seed in [0x5eed_0001u64, 0x5eed_0002, 0x5eed_0003] {
        let mut r = Rng(seed);
        let mut cur = [0.0f64; 3];
        let mut lines = vec![OPEN.to_string()];
        let mut want_error = vec![false];
        // The model only needs the last commands to make plausible lines,
        // so generate against a running guess and check the real replies.
        for _ in 0..600 {
            let (l, bad) = random_line(&mut r, &cur);
            want_error.push(bad);
            for (k, (name, _, _)) in JOINTS.iter().enumerate() {
                if let Some(v) = l.split(&[' ', ',', ';'][..]).find_map(|p| p.strip_prefix(&format!("{name}="))) {
                    if let Ok(x) = v.parse::<f64>() {
                        if x.is_finite() && (x - cur[k]).abs() <= CAP {
                            cur[k] = x;
                        }
                    }
                }
            }
            lines.push(l);
        }
        let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
        let (rc, out) = run_bridge(&lines_input(&refs));
        assert_eq!(rc, 0, "seed {seed:#x}");
        assert_eq!(out.len(), refs.len(), "seed {seed:#x}: one reply per line");
        let mut prev: Vec<(String, f64)> = Vec::new();
        let (mut steps, mut errors, mut moved) = (0, 0, 0);
        for (k, line) in out.iter().enumerate().skip(1) {
            let ctx = format!("seed {seed:#x} line {k} {:?}", refs[k]);
            let kind = reply_type(line);
            assert_eq!(kind == "error", want_error[k], "{ctx}: {line}");
            match kind.as_str() {
                "step" => {
                    let before = prev.clone();
                    check_step(&mut prev, line, &ctx);
                    // A joint moves only to the target sent in this same
                    // line, and only when every sensor had a reading. A
                    // target from an earlier line must never reach it (D73).
                    let (targets, all_sensors) = request_targets(refs[k]);
                    for (joint, v) in &prev {
                        let was = before.iter().find(|(n, _)| n == joint).map(|(_, p)| *p).unwrap_or(0.0);
                        if *v != was {
                            assert!(all_sensors, "{ctx}: {joint} moved {was} -> {v} without every sensor: {line}");
                            let sent = targets.iter().find(|(n, _)| n == joint).map(|(_, t)| *t);
                            assert_eq!(sent, Some(*v), "{ctx}: {joint} moved {was} -> {v}, not to this line's target: {line}");
                        }
                    }
                    if before != prev {
                        moved += 1;
                    }
                    steps += 1;
                }
                "error" => errors += 1,
                other => panic!("{ctx}: unexpected reply type {other}: {line}"),
            }
        }
        // The campaign must exercise both paths, or it proves nothing.
        assert!(steps > 400 && errors > 20 && moved > 100, "seed {seed:#x}: steps={steps} errors={errors} moved={moved}");
    }
}

// D73: a target sent in a step without every sensor is not applied then,
// and must not be applied in a later step that leaves the joint out.
#[test]
fn a_target_held_back_by_a_missing_sensor_is_not_applied_later() {
    let mut lines = vec![OPEN.to_string(), "step j3=0.15;q1=0,q2=0".to_string()];
    for _ in 0..100 {
        lines.push("step ;q1=0".to_string());
    }
    lines.push(format!("step ;{SENSE}"));
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let (_, out) = run_bridge(&lines_input(&refs));
    assert_eq!(out.len(), refs.len(), "{out:#?}");
    let last = out.last().unwrap();
    assert_eq!(commands(last)[2], ("j3".to_string(), 0.0), "an old target reached j3: {last}");
    assert!(!last.contains("\"outcome\":\"commanded\""), "{last}");
}
