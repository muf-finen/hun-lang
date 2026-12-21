//! `hun-interp policy check` and `hun-interp policy compile` (D97).
//!
//! A policy file (TOML) names a robot's joints, limits, rate caps, sensors
//! and hold rule. This module checks it and writes the HUN program that
//! enforces it on the unchanged engine. The host sends every command as a
//! proposal, and the program passes each one through `guard`.
//!
//! `measure/policy/policy.py` is the prototype this was ported from. Both
//! must write the same bytes for the same policy; `tests/policy_cli.rs`
//! compares them. This compiler refuses more: a key it does not know (a
//! misspelt `ratelimit` must not become "no cap"), and everything the
//! engine would refuse, so that the error can name a line of the policy.

mod toml;

use hun_interp::checker::hold_zero_violation;
use std::fmt;
use toml::{Entry, Table, Value};

#[derive(Debug, PartialEq)]
pub struct PolicyError {
    /// Line of the policy file; `None` when no single line is wrong.
    pub line: Option<usize>,
    pub message: String,
}

impl fmt::Display for PolicyError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "line {line}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

struct Policy {
    name: String,
    hold: String,
    sensors: Vec<(String, String)>,
    joints: Vec<Joint>,
}

struct Joint {
    name: String,
    unit: String,
    lo: f64,
    hi: f64,
    ratelimit: Option<f64>,
    requires: Vec<String>,
}

/// The units HUN has (SPEC section 3), without `dimensionless`.
const UNITS: [&str; 14] =
    ["rad", "rad/s", "rad/s2", "deg", "m", "mm", "m/s", "m/s2", "s", "N", "N/s", "kg", "kg/s", "J"];

/// The HUN program for a policy file, already accepted by HUN's own checker.
pub fn compile(source: &str) -> Result<String, PolicyError> {
    let program = to_hun(&read(source)?);
    // `read` refuses what the engine would refuse, with a line number. This
    // is the backstop: no program leaves here that the engine has not checked.
    match hun_interp::declared_input_names(&program) {
        Ok(_) => Ok(program),
        Err(e) => Err(PolicyError {
            line: None,
            message: format!("HUN refuses the program made from this policy (its lines, not the policy's): {e}"),
        }),
    }
}

fn error(line: usize, message: impl Into<String>) -> PolicyError {
    PolicyError { line: Some(line), message: message.into() }
}

fn read(source: &str) -> Result<Policy, PolicyError> {
    let root = toml::read(source)?;
    known_keys(&root, &["robot", "sensors", "joints"], "a policy has the tables [robot], [sensors] and [joints.<name>]")?;

    let (mut name, mut hold) = ("policy".to_string(), "keep".to_string());
    if let Some(robot) = root.get("robot") {
        let robot = table(robot)?;
        known_keys(robot, &["name", "hold"], "[robot] has name and hold")?;
        if let Some(e) = robot.get("name") {
            let Value::Str(text) = &e.value else {
                return Err(error(e.line, "the robot's name must be text in quotes"));
            };
            check_name("robot", text, e.line)?;
            name = text.clone();
        }
        if let Some(e) = robot.get("hold") {
            hold = match &e.value {
                Value::Str(h) if h == "keep" || h == "zero" => h.clone(),
                _ => return Err(error(e.line, "hold must be \"keep\" or \"zero\"")),
            };
        }
    }

    let mut sensors = Vec::new();
    if let Some(e) = root.get("sensors") {
        for e in &table(e)?.entries {
            check_name("sensor", &e.key, e.line)?;
            let what = format!("sensor '{}'", e.key);
            let unit = match &e.value {
                Value::Str(u) if u == "dimensionless" => u.clone(),
                _ => unit(e, &what)?,
            };
            sensors.push((e.key.clone(), unit));
        }
    }

    let mut joints: Vec<Joint> = Vec::new();
    if let Some(e) = root.get("joints") {
        for e in &table(e)?.entries {
            joints.push(joint(e, &sensors, &hold)?);
        }
    }
    if joints.is_empty() {
        let line = root.get("joints").map(|e| e.line);
        return Err(PolicyError { line, message: "a policy needs at least one joint: [joints.<name>]".into() });
    }
    // The engine calls the command for joint `x` `proposal_x`.
    for e in root.get("joints").map(table).transpose()?.iter().flat_map(|t| &t.entries) {
        if e.key.strip_prefix("proposal_").is_some_and(|j| joints.iter().any(|x| x.name == j)) {
            return Err(error(e.line, format!("joint '{}': HUN uses this name for the command of another joint; choose another name", e.key)));
        }
    }
    Ok(Policy { name, hold, sensors, joints })
}

fn joint(e: &Entry, sensors: &[(String, String)], hold: &str) -> Result<Joint, PolicyError> {
    let name = &e.key;
    check_name("joint", name, e.line)?;
    if ["sense", "true", "false"].contains(&name.as_str()) {
        return Err(reserved("joint", name, e.line));
    }
    if sensors.iter().any(|(s, _)| s == name) {
        return Err(error(e.line, format!("'{name}' is both a joint and a sensor")));
    }
    let spec = table(e)?;
    known_keys(spec, &["unit", "lo", "hi", "ratelimit", "requires"], "a joint has unit, lo, hi, ratelimit and requires")?;

    let unit = match spec.get("unit") {
        None => return Err(error(e.line, format!("joint '{name}' needs a unit"))),
        Some(u) => unit(u, &format!("joint '{name}'"))?,
    };
    let bound = |key: &str| match spec.get(key) {
        None => Err(error(e.line, format!("joint '{name}' needs {key}, a finite number"))),
        Some(v) => finite(v, name),
    };
    let (lo, hi) = (bound("lo")?, bound("hi")?);
    if lo >= hi {
        return Err(error(e.line, format!("joint '{name}': lo must be below hi, but lo is {lo} and hi is {hi}")));
    }
    let ratelimit = match spec.get("ratelimit") {
        None => None,
        Some(v) => Some((v.line, finite(v, name)?)),
    };
    if let Some((line, _)) = ratelimit.filter(|(_, rate)| *rate <= 0.0) {
        return Err(error(line, format!("joint '{name}': ratelimit must be above 0; leave it out for no cap")));
    }
    if hold == "zero" {
        if let Some(message) = hold_zero_violation(name, lo, hi, &unit, ratelimit.is_some()) {
            return Err(error(e.line, message));
        }
    }

    let mut requires: Vec<String> = Vec::new();
    if let Some(r) = spec.get("requires") {
        let not_a_list = || error(r.line, format!("joint '{name}': requires must be a list of sensor names, such as [\"force\"]"));
        let Value::Array(items) = &r.value else { return Err(not_a_list()) };
        for item in items {
            let Value::Str(sensor) = item else { return Err(not_a_list()) };
            if !sensors.iter().any(|(s, _)| s == sensor) {
                return Err(error(r.line, format!("joint '{name}' requires {sensor:?}, which is not in [sensors]")));
            }
            if requires.contains(sensor) {
                return Err(error(r.line, format!("joint '{name}' lists the sensor '{sensor}' twice in requires")));
            }
            requires.push(sensor.clone());
        }
    }
    Ok(Joint { name: name.clone(), unit, lo, hi, ratelimit: ratelimit.map(|(_, rate)| rate), requires })
}

fn table(e: &Entry) -> Result<&Table, PolicyError> {
    match &e.value {
        Value::Table(t) => Ok(t),
        _ => Err(error(e.line, format!("'{}' must be a table", e.key))),
    }
}

/// A key this compiler does not know may be a misspelt limit, so it is an
/// error and never ignored.
fn known_keys(table: &Table, known: &[&str], help: &str) -> Result<(), PolicyError> {
    match table.entries.iter().find(|e| !known.contains(&e.key.as_str())) {
        Some(e) => Err(error(e.line, format!("unknown key {:?}: {help}", e.key))),
        None => Ok(()),
    }
}

fn check_name(what: &str, name: &str, line: usize) -> Result<(), PolicyError> {
    let shape = name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !shape {
        return Err(error(line, format!("bad {what} name {name:?}: use a-z, 0-9 and _, and start with a letter")));
    }
    // The lexer reads `inf`, and `inf` with a unit, as a number.
    if name.strip_prefix("inf").is_some_and(|rest| rest.is_empty() || UNITS.contains(&rest)) {
        return Err(reserved(what, name, line));
    }
    Ok(())
}

fn reserved(what: &str, name: &str, line: usize) -> PolicyError {
    error(line, format!("the {what} name '{name}' is a reserved word in HUN; choose another name"))
}

fn unit(e: &Entry, what: &str) -> Result<String, PolicyError> {
    match &e.value {
        Value::Str(u) if UNITS.contains(&u.as_str()) => Ok(u.clone()),
        // The prototype writes limits such as `0.0dimensionless`, which HUN
        // cannot read, so no policy has ever had such a joint.
        Value::Str(u) if u == "dimensionless" => {
            Err(error(e.line, format!("{what}: a joint in a policy cannot be dimensionless; its unit must be one of {}", UNITS.join(", "))))
        }
        Value::Str(u) if !u.is_empty() => {
            Err(error(e.line, format!("{what} has the unknown unit {u:?}; HUN has {}, and dimensionless for sensors", UNITS.join(", "))))
        }
        _ => Err(error(e.line, format!("{what} needs a unit in quotes, such as \"rad\""))),
    }
}

fn finite(e: &Entry, joint: &str) -> Result<f64, PolicyError> {
    match e.value {
        Value::Num(v) if v.is_finite() => Ok(v),
        _ => Err(error(e.line, format!("joint '{joint}': {} must be a finite number", e.key))),
    }
}

/// `x` as Python's `repr` writes it, so that both compilers agree. Rust's
/// `{:?}` gives the same digits and switches to an exponent at the same
/// sizes, but writes `1e-5` and `1e16` for `1e-05` and `1e+16`.
fn number(x: f64) -> String {
    let text = format!("{x:?}");
    match text.split_once('e') {
        None => text,
        Some((digits, exponent)) => {
            let (sign, exponent) = match exponent.strip_prefix('-') {
                Some(e) => ('-', e),
                None => ('+', exponent),
            };
            format!("{digits}e{sign}{exponent:0>2}")
        }
    }
}

/// The HUN program, byte for byte what the prototype's `to_hun` writes.
fn to_hun(p: &Policy) -> String {
    let list = |items: Vec<String>| items.join(", ");
    let mut out = format!("hun 0\nrobot {} {{\n", p.name);
    let mut line = |text: String| {
        out.push_str(&text);
        out.push('\n');
    };
    line(format!("  joints: {}", list(p.joints.iter().map(|j| format!("{}: {}", j.name, j.unit)).collect())));
    if !p.sensors.is_empty() {
        line(format!("  sensors: {}", list(p.sensors.iter().map(|(s, u)| format!("{s}: {u}")).collect())));
    }
    let limits = p.joints.iter().map(|j| format!("{}: {}{u}..{}{u}", j.name, number(j.lo), number(j.hi), u = j.unit));
    line(format!("  limits: {}", list(limits.collect())));
    let capped = p.joints.iter().filter_map(|j| j.ratelimit.map(|rate| format!("{}: {}{}", j.name, number(rate), j.unit)));
    let capped: Vec<String> = capped.collect();
    if !capped.is_empty() {
        line(format!("  ratelimits: {}", list(capped)));
    }
    line(format!("  hold: {}", p.hold));
    line("  reflex enforce() -> dimensionless {".into());
    line("    deadline 0.002s".into());
    for j in &p.joints {
        let name = &j.name;
        let mut command = format!("if present(proposal_{name}) {{ set {name} = guard(unwrap_untrusted(proposal_{name}), {name}) }}");
        for sensor in j.requires.iter().rev() {
            command = format!("if present(sense {sensor}) {{ {command} }}");
        }
        line(format!("    {command}"));
    }
    line("    return 0.0".into());
    line("  }".into());
    line("  think accept() -> dimensionless {".into());
    line("    deadline 0.1s".into());
    for j in &p.joints {
        line(format!("    propose {0} = ai(\"{0}\")", j.name));
    }
    line("    return 0.0".into());
    line("  }".into());
    line("  main { print(0) }".into());
    line("}".into());
    out
}
