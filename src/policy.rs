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

mod sha256;
mod toml;
mod urdf;

use hun_interp::checker::{hold_zero_violation, speed_stop_violation};
use std::fmt;
use std::path::Path;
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
    workspace: Option<Workspace>,
}

/// D102: the arm and its keep-out zones, every length in metres.
struct Workspace {
    chain: Vec<Link>,
    radius: f64,
    calibration: f64,
    track: f64,
    step: f64,
    sha256: String,
    keep_out: Vec<(String, [f64; 3], [f64; 3])>,
    keep_in: Option<([f64; 3], [f64; 3])>,
}

/// One link of the chain: the HUN joint that drives it (None when fixed).
struct Link {
    joint: Option<String>,
    prismatic: bool,
    xyz: [f64; 3],
    rpy: [f64; 3],
    axis: [f64; 3],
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
/// `dir` is the policy file's folder: a robot description it names is
/// read from there (D102).
pub fn compile(source: &str, dir: &Path) -> Result<String, PolicyError> {
    let program = to_hun(&read(source, dir)?);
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

fn read(source: &str, dir: &Path) -> Result<Policy, PolicyError> {
    let root = toml::read(source)?;
    known_keys(
        &root,
        &["robot", "sensors", "joints", "workspace", "keep_out", "keep_in"],
        "a policy has the tables [robot], [sensors], [joints.<name>], and for keep-out zones [workspace], [keep_out.<name>] and [keep_in]",
    )?;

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
    let workspace = workspace(&root, &joints, &hold, dir)?;
    Ok(Policy { name, hold, sensors, joints, workspace })
}

/// D102: `[workspace]`, `[keep_out.<name>]` and `[keep_in]`.
fn workspace(root: &Table, joints: &[Joint], hold: &str, dir: &Path) -> Result<Option<Workspace>, PolicyError> {
    let zones_line = root.get("keep_out").or(root.get("keep_in")).map(|e| e.line);
    let Some(ws) = root.get("workspace") else {
        return match zones_line {
            Some(line) => Err(error(line, "keep-out zones need [workspace], which names the robot description (URDF) and the body size")),
            None => Ok(None),
        };
    };
    let Some(zones_at) = zones_line else {
        return Err(error(ws.line, "[workspace] needs at least one zone: [keep_out.<name>] or [keep_in]"));
    };
    if hold == "zero" {
        return Err(error(zones_at, "keep-out zones cannot be used with hold = \"zero\": setting joints to 0 is a move the zone check never sees; use hold = \"keep\""));
    }
    let t = table(ws)?;
    known_keys(
        t,
        &["urdf", "urdf_sha256", "tip", "unit", "radius", "calibration", "track", "step", "joints"],
        "[workspace] has urdf, urdf_sha256, tip, unit, radius, calibration, track, step and joints",
    )?;
    let text_of = |key: &str| -> Result<Option<(String, usize)>, PolicyError> {
        match t.get(key) {
            None => Ok(None),
            Some(e) => match &e.value {
                Value::Str(v) => Ok(Some((v.clone(), e.line))),
                _ => Err(error(e.line, format!("[workspace] {key} must be text in quotes"))),
            },
        }
    };
    let (urdf_name, urdf_line) = text_of("urdf")?.ok_or_else(|| error(ws.line, "[workspace] needs urdf, the robot description file"))?;
    let path = dir.join(&urdf_name);
    let bytes = std::fs::read(&path).map_err(|e| error(urdf_line, format!("cannot read the robot description {}: {e}", path.display())))?;
    let actual = sha256::hex(&bytes);
    match text_of("urdf_sha256")? {
        None => return Err(error(ws.line, format!("[workspace] needs urdf_sha256, so that a changed robot description is noticed; this file's is \"{actual}\""))),
        Some((want, line)) if want.to_ascii_lowercase() != actual => {
            return Err(error(line, format!("{urdf_name} has sha256 {actual}, not {want}: the robot description changed since the policy was written")));
        }
        Some(_) => {}
    }
    let scale = match text_of("unit")? {
        Some((u, _)) if u == "m" => 1.0,
        Some((u, _)) if u == "mm" => 1e-3,
        Some((_, line)) => return Err(error(line, "[workspace] unit must be \"m\" or \"mm\"")),
        None => return Err(error(ws.line, "[workspace] needs unit, \"m\" or \"mm\", for radius, calibration, track, step and every zone")),
    };
    let length = |key: &str| -> Result<f64, PolicyError> {
        match t.get(key) {
            None => Err(error(ws.line, format!("[workspace] needs {key}, a length"))),
            Some(e) => match e.value {
                Value::Num(v) if v.is_finite() => Ok(v * scale),
                _ => Err(error(e.line, format!("[workspace] {key} must be a finite number"))),
            },
        }
    };
    let (radius, calibration, track, step) = (length("radius")?, length("calibration")?, length("track")?, length("step")?);
    let text = String::from_utf8(bytes).map_err(|_| error(urdf_line, format!("{urdf_name} is not UTF-8 text")))?;
    let tip = text_of("tip")?;
    let chain = urdf::joints(&text)
        .and_then(|all| urdf::chain(&all, tip.as_ref().map(|(t, _)| t.as_str())))
        .map_err(|e| error(urdf_line, format!("{urdf_name}: {e}")))?;

    // Which policy joint drives each URDF joint (same name unless mapped).
    let mut map: Vec<(String, String, usize)> = Vec::new();
    if let Some(e) = t.get("joints") {
        for m in &table(e)?.entries {
            let Value::Str(to) = &m.value else {
                return Err(error(m.line, format!("[workspace.joints] {} must name a policy joint in quotes", m.key)));
            };
            map.push((m.key.clone(), to.clone(), m.line));
        }
    }
    for (from, _, line) in &map {
        if !chain.iter().any(|j| &j.name == from && j.kind != urdf::Kind::Fixed) {
            return Err(error(*line, format!("[workspace.joints] {from} is not a moving joint on the chain in {urdf_name}")));
        }
    }
    let mut links = Vec::new();
    let mut used: Vec<String> = Vec::new();
    for j in &chain {
        let joint = if j.kind == urdf::Kind::Fixed {
            None
        } else {
            let (name, line) = match map.iter().find(|(f, _, _)| *f == j.name) {
                Some((_, to, line)) => (to.clone(), *line),
                None => (j.name.clone(), urdf_line),
            };
            let Some(pj) = joints.iter().find(|p| p.name == name) else {
                return Err(error(line, format!("{urdf_name} joint {} moves, and the policy has no joint '{name}' for it; add [joints.{name}] or map it in [workspace.joints]", j.name)));
            };
            if used.contains(&name) {
                return Err(error(line, format!("policy joint '{name}' would drive two joints of {urdf_name}")));
            }
            used.push(name.clone());
            let prismatic = j.kind == urdf::Kind::Prismatic;
            match (prismatic, pj.unit.as_str()) {
                (false, "rad" | "deg") | (true, "m" | "mm") => {}
                _ => {
                    let want = if prismatic { "m or mm" } else { "rad or deg" };
                    return Err(error(line, format!("joint '{name}' is {}, but {urdf_name} joint {} needs {want}", pj.unit, j.name)));
                }
            }
            // URDF ignores lower and upper on a continuous joint (the
            // policy's limits are the only ones). For revolute and
            // prismatic joints the policy's interval must lie inside the
            // URDF's, compared exactly, with no tolerance, after the policy
            // value is put in the URDF's unit (`to_urdf_unit`).
            if let (Some((lower, upper)), urdf::Kind::Revolute | urdf::Kind::Prismatic) = (j.limit, j.kind) {
                let si = if prismatic { "m" } else { "rad" };
                let (lo, hi) = (to_urdf_unit(pj.lo, &pj.unit), to_urdf_unit(pj.hi, &pj.unit));
                let shown = |v: f64, si_v: f64| if pj.unit == si { format!("{v} {si}") } else { format!("{v} {} = {si_v} {si}", pj.unit) };
                if lo < lower {
                    let fit = closest_inside(lower, &pj.unit, true);
                    return Err(error(line, format!(
                        "joint '{name}' has lo = {}, below {urdf_name}'s lower limit {lower} {si} for {}; a policy limit must lie inside the URDF's (no tolerance); the lowest lo in {} that fits is {fit}",
                        shown(pj.lo, lo), j.name, pj.unit
                    )));
                }
                if hi > upper {
                    let fit = closest_inside(upper, &pj.unit, false);
                    return Err(error(line, format!(
                        "joint '{name}' has hi = {}, above {urdf_name}'s upper limit {upper} {si} for {}; a policy limit must lie inside the URDF's (no tolerance); the highest hi in {} that fits is {fit}",
                        shown(pj.hi, hi), j.name, pj.unit
                    )));
                }
            }
            Some(name)
        };
        links.push(Link { joint, prismatic: j.kind == urdf::Kind::Prismatic, xyz: j.xyz, rpy: j.rpy, axis: j.axis });
    }

    let corners = |e: &Entry, what: &str| -> Result<([f64; 3], [f64; 3]), PolicyError> {
        let b = table(e)?;
        known_keys(b, &["min", "max"], &format!("{what} has min and max, each [x, y, z]"))?;
        let corner = |key: &str| -> Result<[f64; 3], PolicyError> {
            let c = b.get(key).ok_or_else(|| error(e.line, format!("{what} needs {key} = [x, y, z]")))?;
            let bad = || error(c.line, format!("{what} {key} must be three finite numbers, [x, y, z]"));
            let Value::Array(items) = &c.value else { return Err(bad()) };
            let v: Vec<f64> = items.iter().map(|i| match i { Value::Num(x) if x.is_finite() => Ok(x * scale), _ => Err(bad()) }).collect::<Result<_, _>>()?;
            v.try_into().map_err(|_| bad())
        };
        let (lo, hi) = (corner("min")?, corner("max")?);
        if (0..3).any(|k| lo[k] >= hi[k]) {
            return Err(error(e.line, format!("{what}: min must be below max on every axis")));
        }
        Ok((lo, hi))
    };
    let mut keep_out = Vec::new();
    if let Some(e) = root.get("keep_out") {
        for z in &table(e)?.entries {
            check_name("zone", &z.key, z.line)?;
            if z.key == "keepin" {
                return Err(reserved("zone", &z.key, z.line));
            }
            let (lo, hi) = corners(z, &format!("[keep_out.{}]", z.key))?;
            keep_out.push((z.key.clone(), lo, hi));
        }
    }
    let keep_in = root.get("keep_in").map(|e| corners(e, "[keep_in]")).transpose()?;
    Ok(Some(Workspace { chain: links, radius, calibration, track, step, sha256: actual, keep_out, keep_in }))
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
    // D103: whatever `hold` is, as the program runs in sessions.
    if let Some(message) = speed_stop_violation(name, lo, hi, &unit, ratelimit.map(|(_, rate)| rate)) {
        return Err(error(e.line, message));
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
/// A policy joint value in the URDF's unit (rad or m), for comparing it
/// with the URDF's limits: `deg` with the engine's own factor (`PI / 180`,
/// as `keepout::unit_factor`), `mm` divided by 1000, which is correctly
/// rounded, so that 300 mm and a URDF's 0.3 m are the same number.
/// The only difference left from the exact value is that one rounding.
pub(crate) fn to_urdf_unit(v: f64, unit: &str) -> f64 {
    match unit {
        "deg" => v * (std::f64::consts::PI / 180.0),
        "mm" => v / 1000.0,
        _ => v,
    }
}

/// The policy value in `unit` closest to the URDF limit `bound` (in rad or
/// m) that still lies inside it: the largest whose `to_urdf_unit` is at
/// most `bound` when `bound` is an upper limit, the smallest at least
/// `bound` when it is a lower one. For the error message.
pub(crate) fn closest_inside(bound: f64, unit: &str, lower: bool) -> f64 {
    let back = match unit {
        "deg" => bound * (180.0 / std::f64::consts::PI),
        "mm" => bound * 1000.0,
        _ => bound,
    };
    let inside = |x: f64| if lower { to_urdf_unit(x, unit) >= bound } else { to_urdf_unit(x, unit) <= bound };
    type Step = fn(f64) -> f64;
    let (inward, outward): (Step, Step) = if lower { (f64::next_up, f64::next_down) } else { (f64::next_down, f64::next_up) };
    let mut x = back;
    // A few steps settle the conversion's rounding either way.
    for _ in 0..64 {
        if inside(x) {
            break;
        }
        x = inward(x);
    }
    for _ in 0..64 {
        let y = outward(x);
        if !inside(y) {
            break;
        }
        x = y;
    }
    x
}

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
    if let Some(w) = &p.workspace {
        let three = |v: &[f64; 3], u: &str| v.iter().map(|x| format!("{}{u}", number(*x))).collect::<Vec<_>>().join(" ");
        let links = w.chain.iter().map(|l| match &l.joint {
            Some(j) => format!(
                "{j} {} {} {} {}",
                if l.prismatic { "prismatic" } else { "revolute" },
                three(&l.xyz, "m"),
                three(&l.rpy, "rad"),
                three(&l.axis, "")
            ),
            None => format!("fixed {} {}", three(&l.xyz, "m"), three(&l.rpy, "rad")),
        });
        line(format!("  chain: {}", list(links.collect())));
        line(format!(
            "  body: radius {}m, calibration {}m, track {}m, step {}m, urdf \"sha256:{}\"",
            number(w.radius),
            number(w.calibration),
            number(w.track),
            number(w.step),
            w.sha256
        ));
        let bounds = |lo: &[f64; 3], hi: &[f64; 3]| (0..3).map(|k| format!("{}m..{}m", number(lo[k]), number(hi[k]))).collect::<Vec<_>>().join(" ");
        if !w.keep_out.is_empty() {
            line(format!("  keepout: {}", list(w.keep_out.iter().map(|(n, lo, hi)| format!("{n} {}", bounds(lo, hi))).collect())));
        }
        if let Some((lo, hi)) = &w.keep_in {
            line(format!("  keepin: {}", bounds(lo, hi)));
        }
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

#[cfg(test)]
mod limit_tests {
    use super::{closest_inside, to_urdf_unit};

    #[test]
    fn equal_decimals_in_mm_and_m_compare_equal() {
        for (mm, m) in [(300.0, 0.3), (1700.0, 1.7), (1.0, 0.001), (-250.0, -0.25), (123.456, 0.123456)] {
            assert_eq!(to_urdf_unit(mm, "mm"), m, "{mm} mm");
        }
    }

    #[test]
    // 1.5707963 is a URDF limit written to 7 decimals, on purpose.
    #[allow(clippy::approx_constant)]
    fn the_closest_value_inside_is_inside_and_the_next_one_is_not() {
        for (bound, unit) in [(1.5707963, "deg"), (std::f64::consts::FRAC_PI_2, "deg"), (-2.9, "deg"), (0.3, "mm"), (-1.7, "mm"), (2.0, "rad")] {
            let hi = closest_inside(bound, unit, false);
            assert!(to_urdf_unit(hi, unit) <= bound && to_urdf_unit(hi.next_up(), unit) > bound, "{bound} {unit}: {hi}");
            let lo = closest_inside(bound, unit, true);
            assert!(to_urdf_unit(lo, unit) >= bound && to_urdf_unit(lo.next_down(), unit) < bound, "{bound} {unit}: {lo}");
        }
    }
}
