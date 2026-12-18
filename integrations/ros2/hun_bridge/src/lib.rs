//! Line protocol between a host process (the ROS 2 node in ../python)
//! and HUN's typed safety API (`hun_interp::safety`, D61).
//!
//! One request per input line, one JSON object per output line:
//!
//! | request                     | reply `type`                      |
//! |-----------------------------|-----------------------------------|
//! | `open j1=0.0,j2=0.0,...`    | `opened`, or `error`              |
//! | `step <proposals>;<sensors>`| `step`, or `error`                |
//! | `close`                     | `closed` (then the bridge exits)  |
//!
//! `<proposals>` and `<sensors>` are `name=value` lists separated by
//! commas; either may be empty. A name that is left out is Missing.
//! Values are Rust `f64` spellings, so `nan`, `inf` and `-inf` reach HUN
//! as written. On start the bridge prints one `ready` line describing
//! the program's joints and sensors.
//!
//! A malformed line is answered with `error` and runs no control round,
//! so no motor value changes. The bridge never invents a motor value:
//! `commands` in a `step` reply are exactly the guarded values from HUN.

use hun_interp::safety::{JointOutcome, SafetyController, SafetyCore, StepInput, StepReport, Verdict};

/// Bridge state: the loaded program, and a controller once opened.
pub struct Bridge {
    core: SafetyCore,
    ctl: Option<SafetyController>,
}

/// What the main loop should do after a line.
#[derive(Debug, PartialEq)]
pub enum Next {
    Continue(String),
    Exit(String),
}

impl Bridge {
    pub fn new(core: SafetyCore) -> Bridge {
        Bridge { core, ctl: None }
    }

    /// The `ready` line: robot name, joints (unit, limits, cap), sensors.
    pub fn ready_line(&self) -> String {
        let joints: Vec<String> = self
            .core
            .joints()
            .iter()
            .map(|j| {
                format!(
                    "{{\"name\":{},\"unit\":{},\"lo\":{},\"hi\":{},\"rate_limit\":{}}}",
                    json_str(&j.name),
                    json_str(&j.unit),
                    json_num(j.limits.0),
                    json_num(j.limits.1),
                    j.rate_limit.map(json_num).unwrap_or_else(|| "null".into())
                )
            })
            .collect();
        let sensors: Vec<String> = self
            .core
            .sensors()
            .iter()
            .map(|s| format!("{{\"name\":{},\"unit\":{}}}", json_str(&s.name), json_str(&s.unit)))
            .collect();
        format!(
            "{{\"type\":\"ready\",\"robot\":{},\"joints\":[{}],\"sensors\":[{}]}}",
            json_str(self.core.robot_name()),
            joints.join(","),
            sensors.join(",")
        )
    }

    /// Handle one request line.
    pub fn handle(&mut self, line: &str) -> Next {
        let line = line.trim();
        let (cmd, rest) = match line.split_once(char::is_whitespace) {
            Some((c, r)) => (c, r.trim()),
            None => (line, ""),
        };
        match cmd {
            "open" => Next::Continue(self.open(rest)),
            "step" => Next::Continue(self.step(rest)),
            "close" => {
                if let Some(ctl) = self.ctl.take() {
                    ctl.close();
                }
                Next::Exit("{\"type\":\"closed\"}".into())
            }
            "" => Next::Continue(error("empty request")),
            other => Next::Continue(error(&format!("unknown request '{other}' (expected open, step or close)"))),
        }
    }

    fn open(&mut self, rest: &str) -> String {
        if self.ctl.is_some() {
            return error("already open; a controller is opened once from real state");
        }
        let seeds = match parse_kv(rest) {
            Ok(s) => s,
            Err(e) => return error(&e),
        };
        let refs: Vec<(&str, f64)> = seeds.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        match self.core.open(&refs) {
            Ok(ctl) => {
                self.ctl = Some(ctl);
                "{\"type\":\"opened\"}".into()
            }
            Err(e) => error(&e.message),
        }
    }

    fn step(&mut self, rest: &str) -> String {
        let Some(ctl) = self.ctl.as_mut() else {
            return error("not open: send 'open <seeds>' with the robot's real joint positions first");
        };
        let (p, s) = match rest.split_once(';') {
            Some((p, s)) => (p, s),
            None => return error("step needs '<proposals>;<sensors>' (either side may be empty)"),
        };
        let (proposals, sensors) = match (parse_kv(p), parse_kv(s)) {
            (Ok(p), Ok(s)) => (p, s),
            (Err(e), _) | (_, Err(e)) => return error(&e),
        };
        let mut input = StepInput::new();
        for (k, v) in &proposals {
            input = input.propose(k, *v);
        }
        for (k, v) in &sensors {
            input = input.sense(k, *v);
        }
        step_json(&ctl.step(&input))
    }
}

/// Parse `a=1.0,b=nan`. Empty input is an empty list. A malformed or
/// repeated entry is an error: a typo must not turn into a silent value.
pub fn parse_kv(s: &str) -> Result<Vec<(String, f64)>, String> {
    let mut out: Vec<(String, f64)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for part in s.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let Some((k, v)) = part.split_once('=') else {
            return Err(format!("malformed entry '{part}' (expected name=value)"));
        };
        let k = k.trim();
        if k.is_empty() || !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(format!("bad name in '{part}'"));
        }
        let v: f64 = v.trim().parse().map_err(|_| format!("bad number in '{part}'"))?;
        // A set, not a scan of `out`: a line with many names must not
        // take quadratic time while the host waits for a command.
        if !seen.insert(k) {
            return Err(format!("'{k}' given twice"));
        }
        out.push((k.to_string(), v));
    }
    Ok(out)
}

fn verdict_str(v: Verdict) -> &'static str {
    match v {
        Verdict::Accepted => "accepted",
        Verdict::Rejected => "rejected",
        Verdict::Held => "held",
    }
}

/// JSON for one step. `commands` keeps declaration order.
pub fn step_json(r: &StepReport) -> String {
    let commands: Vec<String> = r
        .commands
        .iter()
        .map(|c| format!("{{\"joint\":{},\"value\":{},\"unit\":{}}}", json_str(&c.joint), json_num(c.value), json_str(&c.unit)))
        .collect();
    // D69: what the step did to each joint, in declaration order.
    let outcomes: Vec<String> = r
        .outcomes
        .iter()
        .map(|o| {
            let rest = match &o.outcome {
                JointOutcome::Commanded { from_ai } => format!("\"outcome\":\"commanded\",\"from_ai\":{from_ai}"),
                JointOutcome::Held { reason } => format!("\"outcome\":\"held\",\"reason\":{}", json_str(reason)),
                JointOutcome::Rejected { reason } => format!("\"outcome\":\"rejected\",\"reason\":{}", json_str(reason)),
                JointOutcome::Unchanged => "\"outcome\":\"unchanged\"".to_string(),
                // A variant added in a later hun-interp version.
                _ => "\"outcome\":\"unknown\"".to_string(),
            };
            format!("{{\"joint\":{},{rest}}}", json_str(&o.joint))
        })
        .collect();
    format!(
        "{{\"type\":\"step\",\"verdict\":\"{}\",\"outcomes\":[{}],\"commands\":[{}],\"reject_reasons\":{},\"trap\":{},\"hold_evidence\":{},\"missing_sensors\":{},\"nonfinite_sensors\":{},\"unknown_inputs\":{},\"lines\":{},\"rejects_total\":{},\"overruns_total\":{}}}",
        verdict_str(r.verdict),
        outcomes.join(","),
        commands.join(","),
        json_list(&r.reject_reasons),
        r.trap.as_deref().map(json_str).unwrap_or_else(|| "null".into()),
        json_list(&r.hold_evidence),
        json_list(&r.missing_sensors),
        json_list(&r.nonfinite_sensors),
        json_list(&r.unknown_inputs),
        json_list(&r.lines),
        r.rejects_total,
        r.overruns_total
    )
}

pub fn error(msg: &str) -> String {
    format!("{{\"type\":\"error\",\"message\":{}}}", json_str(msg))
}

fn json_list(items: &[String]) -> String {
    let v: Vec<String> = items.iter().map(|s| json_str(s)).collect();
    format!("[{}]", v.join(","))
}

/// A finite number as JSON; NaN/inf (which JSON cannot hold) as null.
fn json_num(v: f64) -> String {
    if v.is_finite() {
        format!("{v:?}")
    } else {
        "null".into()
    }
}

pub fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARM3: &str = include_str!("../../arm3.hun");

    fn bridge() -> Bridge {
        Bridge::new(SafetyCore::load(ARM3).unwrap())
    }

    fn reply(b: &mut Bridge, line: &str) -> String {
        match b.handle(line) {
            Next::Continue(s) | Next::Exit(s) => s,
        }
    }

    #[test]
    fn ready_line_lists_joints_and_sensors() {
        let r = bridge().ready_line();
        assert!(r.starts_with("{\"type\":\"ready\",\"robot\":\"arm3\""), "{r}");
        assert!(r.contains("{\"name\":\"j2\",\"unit\":\"rad\",\"lo\":-1.5,\"hi\":1.5,\"rate_limit\":0.2}"), "{r}");
        assert!(r.contains("\"sensors\":[{\"name\":\"q1\",\"unit\":\"rad\"}"), "{r}");
    }

    #[test]
    fn step_before_open_is_refused() {
        let mut b = bridge();
        assert!(reply(&mut b, "step j1=0.1;q1=0,q2=0,q3=0").contains("\"type\":\"error\""));
    }

    #[test]
    fn good_step_returns_guarded_commands() {
        let mut b = bridge();
        assert_eq!(reply(&mut b, "open j1=0,j2=0,j3=0"), "{\"type\":\"opened\"}");
        let r = reply(&mut b, "step j1=0.1;q1=0,q2=0,q3=0");
        assert!(r.contains("\"verdict\":\"accepted\""), "{r}");
        assert!(r.contains("{\"joint\":\"j1\",\"value\":0.1,\"unit\":\"rad\"}"), "{r}");
    }

    // D69: the reply says per joint what the step did, so a hold is not
    // read as an applied target.
    #[test]
    fn step_reply_lists_per_joint_outcomes() {
        let mut b = bridge();
        reply(&mut b, "open j1=0,j2=0,j3=0");
        let r = reply(&mut b, "step j1=0.1,j2=nan;q1=0,q2=0,q3=0");
        assert!(r.contains("\"outcomes\":[{\"joint\":\"j1\",\"outcome\":\"commanded\",\"from_ai\":true},{\"joint\":\"j2\",\"outcome\":\"rejected\",\"reason\":"), "{r}");
        assert!(r.contains("{\"joint\":\"j3\",\"outcome\":\"unchanged\"}]"), "{r}");
        let r = reply(&mut b, "step j1=0.2;q1=0,q3=0");
        assert!(r.contains("\"verdict\":\"accepted\""), "{r}");
        assert!(r.contains("{\"joint\":\"j1\",\"outcome\":\"held\",\"reason\":\"missing sensor\"}"), "{r}");
    }

    /// The `"outcomes":[...]` text of a reply (no reason in these steps
    /// holds a `]`).
    fn outcomes_text(r: &str) -> &str {
        let start = r.find("\"outcomes\":[").unwrap_or_else(|| panic!("no outcomes: {r}"));
        let end = r[start..].find(']').unwrap() + start + 1;
        &r[start..end]
    }

    // D71: the bridge and the C ABI session step each write the per-joint
    // list with their own encoder. They must write the same text.
    #[test]
    fn step_outcomes_match_the_c_abi() {
        use hun_interp::ffi::{hun_free_string, hun_session_close, hun_session_open, hun_session_step};
        use std::ffi::{CStr, CString};
        let mut b = bridge();
        reply(&mut b, "open j1=0,j2=0,j3=0");
        let src = CString::new(ARM3).unwrap();
        let seeds = CString::new("j1=0,j2=0,j3=0").unwrap();
        let h = hun_session_open(src.as_ptr(), seeds.as_ptr(), std::ptr::null());
        assert!(!h.is_null());
        // AI applied; missing sensor; one joint over its rate cap.
        for (ai, sensors) in [("j1=0.1", "q1=0,q2=0,q3=0"), ("j1=0.2", "q1=0,q3=0"), ("j1=1.0,j2=0.1", "q1=0,q2=0,q3=0")] {
            let from_bridge = reply(&mut b, &format!("step {ai};{sensors}"));
            let (ai_c, sen_c) = (CString::new(ai).unwrap(), CString::new(sensors).unwrap());
            let p = hun_session_step(h, ai_c.as_ptr(), sen_c.as_ptr());
            let from_c = unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_string();
            hun_free_string(p);
            assert_eq!(outcomes_text(&from_bridge), outcomes_text(&from_c), "step {ai};{sensors}");
        }
        hun_session_close(h);
    }

    #[test]
    fn nan_proposal_and_missing_sensor_change_nothing() {
        let mut b = bridge();
        reply(&mut b, "open j1=0,j2=0,j3=0");
        let r = reply(&mut b, "step j1=nan;q1=0,q2=0,q3=0");
        assert!(r.contains("\"verdict\":\"rejected\""), "{r}");
        assert!(r.contains("not finite"), "{r}");
        assert!(r.contains("{\"joint\":\"j1\",\"value\":0.0,"), "{r}");
        let r = reply(&mut b, "step j1=0.1;q1=0,q3=0");
        assert!(r.contains("\"missing_sensors\":[\"q2\"]"), "{r}");
        assert!(r.contains("{\"joint\":\"j1\",\"value\":0.0,"), "{r}");
        let r = reply(&mut b, "step j1=0.1;q1=0,q2=inf,q3=0");
        assert!(r.contains("\"nonfinite_sensors\":[\"q2\"]"), "{r}");
        assert!(r.contains("{\"joint\":\"j1\",\"value\":0.0,"), "{r}");
    }

    #[test]
    fn malformed_lines_run_no_round() {
        let mut b = bridge();
        reply(&mut b, "open j1=0,j2=0,j3=0");
        for bad in ["step j1=0.1", "step j1=abc;q1=0", "step j1=0.1,j1=0.2;", "step j 1=0.1;", "jump", ""] {
            let r = reply(&mut b, bad);
            assert!(r.contains("\"type\":\"error\""), "{bad}: {r}");
        }
        let r = reply(&mut b, "step ;q1=0,q2=0,q3=0");
        assert!(r.contains("\"rejects_total\":0"), "no round ran with a rejected proposal: {r}");
    }

    #[test]
    fn open_refuses_bad_seeds_and_reopen() {
        let mut b = bridge();
        assert!(reply(&mut b, "open j1=0,j2=0").contains("error"));
        assert!(reply(&mut b, "open j1=0,j2=9,j3=0").contains("error"));
        assert!(reply(&mut b, "open j1=0,j2=0,j3=0").contains("opened"));
        assert!(reply(&mut b, "open j1=0,j2=0,j3=0").contains("already open"));
    }

    #[test]
    fn json_strings_are_escaped() {
        assert_eq!(json_str("a\"b\\c\n"), "\"a\\\"b\\\\c\\n\"");
        assert_eq!(json_num(f64::NAN), "null");
    }
}
