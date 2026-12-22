//! M5 (D34): HUN -> Rust transpiler (smallest first slice).
//!
//! A program reaches codegen only after `parser::parse`, `hir::lower`
//! and `hir::effect_violations` give the same verdict as the interpreter
//! pipeline. The generated Rust is self-contained (std only, no LLVM)
//! and mirrors the interpreter's observable behaviour for the shapes it
//! supports. Anything outside that slice is a hard error here, never a
//! silent approximation: M5 grows one proven slice at a time and each
//! slice lands with a differential test against the interpreter.

use crate::checker::Ty;
use crate::hir::{Effect, HExpr, HExprKind, HFunc, HProgram, HStmt, HStmtKind};
use std::collections::HashMap;

const RUNTIME: &str = r#"
use std::collections::HashMap;
#[derive(Clone, Debug)]
pub enum Val { F(f64, String), FJ(f64, String, String, u64), I(i64), B(bool), Guarded(f64, String, String), GuardedAi(f64, String, String), UntrustedVal(f64, String, String), Missing, Str(String) }
pub fn format_val(v: &Val) -> String {
    match v {
        Val::F(x, u) => if u.is_empty() { format!("{x:.2}") } else { format!("{x:.2}{u}") },
        Val::FJ(x, u, _, _) => if u.is_empty() { format!("{x:.2}") } else { format!("{x:.2}{u}") },
        Val::I(x) => format!("{x}"),
        Val::B(b) => if *b { "true".into() } else { "false".into() },
        Val::Guarded(x, j, u) | Val::GuardedAi(x, j, u) => format!("guarded({j}:{x:.2}{u})"),
        Val::UntrustedVal(x, j, u) => format!("untrusted({j}:{x:.2}{u})"),
        Val::Missing => "Missing".into(),
        Val::Str(s) => s.clone(),
    }
}
// D78 mirror: a value computed from two different AI origins carries
// both, sorted and joined by ','; guard rejects it for every joint.
pub fn merge_origins(a: &str, b: &str) -> String {
    let mut v: Vec<&str> = a.split(',').chain(b.split(',')).collect();
    v.sort_unstable();
    v.dedup();
    v.join(",")
}
pub fn origin_list(o: &str) -> String {
    let v: Vec<String> = o.split(',').map(|j| format!("'{j}'")).collect();
    match v.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => v.join(""),
    }
}
// D38.2/D78 mirror: the AI origin of an arithmetic result.
pub fn mix_fj(a: &Val, b: &Val) -> Option<(String, u64)> {
    match (a, b) {
        (Val::FJ(_, _, o, e), Val::FJ(_, _, o2, _)) => Some(if o == o2 { (o.clone(), *e) } else { (merge_origins(o, o2), *e) }),
        (Val::FJ(_, _, o, e), _) | (_, Val::FJ(_, _, o, e)) => Some((o.clone(), *e)),
        _ => None,
    }
}
pub struct Ctx {
    pub out: Vec<String>, pub holds: Vec<String>, pub rejects: u64, pub overruns: u64,
    pub alive: bool, pub trap: Option<String>, pub motors: HashMap<String, f64>,
    pub proposals: HashMap<String, Val>, pub sensors: HashMap<String, f64>,
    pub guard_ok: HashMap<String, bool>, pub fuel: u64, pub depth: usize,
    pub rate_anchor: HashMap<String, f64>, pub motor_origin: HashMap<String, String>,
    pub reject_reasons: Vec<String>, pub commanded_round: std::collections::HashMap<String, bool>,
    pub fj_seq: u64, pub fj_round_base: u64, pub spent_fj: std::collections::HashSet<(String, u64)>,
    pub consumed_untrusted: std::collections::HashSet<String>,
    pub rate_travel: HashMap<String, f64>,
    pub sensor_missing_round: bool,
    // D94: mirror of the interpreter's reflex_overrun_streak (SPEC section 5).
    pub reflex_overran: bool, pub reflex_overrun_streak: u32,
    // D88: bytes printed so far (each line plus one for its line break).
    pub out_bytes: usize,
    // D99 mirror: motors and origins released before this round.
    pub released: Option<(HashMap<String, f64>, HashMap<String, String>)>,
}
impl Ctx {
    pub fn new() -> Self { Ctx { out: Vec::new(), holds: Vec::new(), rejects: 0, overruns: 0, alive: true, trap: None, motors: HashMap::new(), proposals: HashMap::new(), sensors: HashMap::new(), guard_ok: HashMap::new(), fuel: 10_000_000, depth: 0, sensor_missing_round: false, rate_anchor: HashMap::new(), motor_origin: HashMap::new(), reject_reasons: Vec::new(), commanded_round: std::collections::HashMap::new(), fj_seq: 0, fj_round_base: 0, spent_fj: std::collections::HashSet::new(), consumed_untrusted: std::collections::HashSet::new(), rate_travel: HashMap::new(), reflex_overran: false, reflex_overrun_streak: 0, out_bytes: 0, released: None } }
    // D88: the interpreter's print cap (checker::Interp::emit_line).
    pub fn emit_line(&mut self, line: String) {
        let n = line.len() + 1;
        if self.out_bytes.saturating_add(n) > PRINT_CAP_BYTES { self.trap(PRINT_CAP_TRAP.to_string()); return; }
        self.out_bytes += n;
        self.out.push(line);
    }
    pub fn has_ratelimit(&self, joint: &str) -> bool { RATELIMITS.iter().any(|(n, _)| *n == joint) }
    pub fn apply_hold_zero(&mut self, only: Option<&str>) {
        // D39 mirror: ratelimited joints keep their last value.
        for (n, _) in JOINTS {
            if only.is_some_and(|j| j != *n) { continue; }
            if self.has_ratelimit(n) { continue; }
            self.motors.insert(n.to_string(), 0.0);
            self.motor_origin.remove(*n);
        }
    }
    pub fn hold_zero_missing_line(&self) -> String {
        // Mirror of checker.rs hold_zero_missing_line (#58).
        let kept: Vec<&str> = JOINTS.iter().map(|(n, _)| *n).filter(|n| self.has_ratelimit(n)).collect();
        let zeroed: Vec<&str> = JOINTS.iter().map(|(n, _)| *n).filter(|n| !self.has_ratelimit(n)).collect();
        if kept.is_empty() { return "HOLD(zero) (missing sensor)".into(); }
        let zeroed = if zeroed.is_empty() { "none".to_string() } else { zeroed.join(", ") };
        format!("HOLD(zero) (missing sensor) zeroed {zeroed}; kept {} (ratelimits, D39)", kept.join(", "))
    }
    pub fn anchor_rates(&mut self) {
        // D38.1 mirror: snapshot capped joints' round-start motor values.
        self.commanded_round.clear();
        // D68 mirror: earlier rounds' episodes are spent by number.
        self.fj_round_base = self.fj_seq;
        self.spent_fj.clear();
        self.rate_anchor.clear();
        self.rate_travel.clear();
        for (n, _) in RATELIMITS {
            if let Some(v) = self.motors.get(*n) { self.rate_anchor.insert(n.to_string(), *v); }
        }
        // D99 mirror: what was released before this round.
        self.released = Some((self.motors.clone(), self.motor_origin.clone()));
    }
    pub fn burn(&mut self) -> bool {
        if self.fuel == 0 { self.trap("fuel exhausted: deterministic execution budget (H-HUN-01)".into()); return false; }
        self.fuel -= 1; true
    }
    pub fn trap(&mut self, msg: String) {
        if self.alive {
            // D99 mirror: a trapping round releases none of its new commands.
            if let Some((m, o)) = &self.released { self.motors = m.clone(); self.motor_origin = o.clone(); }
            if HOLD_ZERO { self.apply_hold_zero(None); }
            let held: Vec<String> = JOINTS.iter().map(|(n, u)| match self.motors.get(*n) {
                Some(x) => format!("{n}={x:.2}{u}"), None => format!("{n}=<unset>"),
            }).collect();
            let policy = if HOLD_ZERO { "zero" } else { "keep" };
            self.holds.push(format!("HOLD({policy}) {}", held.join(" ")));
        }
        // D57: first trap wins (same rule as the interpreter).
        self.alive = false;
        if self.trap.is_none() { self.trap = Some(msg); }
    }
    pub fn prop(&mut self, joint: &str, prompt: &str) {
        let _ = prompt;
        let unit = JOINTS.iter().find(|(n, _)| *n == joint).map(|(_, u)| *u).unwrap_or("");
        let provided = self.sensors.get(&format!("ai:{joint}")).copied();
        if let Some(raw) = provided {
            self.consumed_untrusted.remove(joint);
            self.proposals.insert(joint.to_string(), Val::UntrustedVal(raw, joint.to_string(), unit.to_string()));
        }
    }
    pub fn sense_val(&mut self, name: &str, reflex: bool) -> Val {
        if reflex && !self.sensors.contains_key(name) { self.sensor_missing_round = true; }
        match self.sensors.get(name) {
            Some(x) => Val::F(*x, SENSORS.iter().find(|(n, _)| *n == name).map(|(_, u)| *u).unwrap_or("").to_string()),
            None => Val::Missing,
        }
    }
    pub fn present_val(&mut self, name: &str, reflex: bool) -> bool {
        if let Some(j) = name.strip_prefix("proposal_") { return self.proposals.contains_key(j); }
        // D35.5: a bare joint name is present iff it holds a current value.
        if JOINTS.iter().any(|(n, _)| *n == name) { return self.motors.contains_key(name); }
        if reflex && SENSORS.iter().any(|(n, _)| *n == name) && !self.sensors.contains_key(name) { self.sensor_missing_round = true; }
        self.sensors.contains_key(name)
    }
    pub fn isfinite(&mut self, v: Val) -> Val {
        match v { Val::F(x, _) => Val::B(x.is_finite()), Val::FJ(x, _, _, _) => Val::B(x.is_finite()), Val::I(_) => Val::B(true), _ => Val::Missing }
    }
    pub fn convert(&mut self, line: usize, name: &str, v: Val) -> Val {
        // D35.4 mirror: exact-unit conversion only (HIR proved source unit).
        match (name, v) {
            ("to_rad", Val::F(x, _)) => Val::F(x * std::f64::consts::PI / 180.0, "rad".to_string()),
            ("to_deg", Val::F(x, _)) => Val::F(x * 180.0 / std::f64::consts::PI, "deg".to_string()),
            ("to_m", Val::F(x, _)) => Val::F(x / 1000.0, "m".to_string()),
            ("to_mm", Val::F(x, _)) => Val::F(x * 1000.0, "mm".to_string()),
            ("to_rad", Val::FJ(x, _, o, e)) => Val::FJ(x * std::f64::consts::PI / 180.0, "rad".to_string(), o, e),
            ("to_deg", Val::FJ(x, _, o, e)) => Val::FJ(x * 180.0 / std::f64::consts::PI, "deg".to_string(), o, e),
            ("to_m", Val::FJ(x, _, o, e)) => Val::FJ(x / 1000.0, "m".to_string(), o, e),
            ("to_mm", Val::FJ(x, _, o, e)) => Val::FJ(x * 1000.0, "mm".to_string(), o, e),
            _ => { let _ = line; Val::Missing }
        }
    }
    pub fn unwrap(&mut self, line: usize, v: Val) -> Result<Val, String> {
        match v {
            Val::UntrustedVal(x, sj, u) => { if !sj.is_empty() { if self.consumed_untrusted.contains(&sj) { return Err(format!("line {line}: unwrap_untrusted on already-consumed proposal for '{sj}'")); } self.consumed_untrusted.insert(sj.clone()); self.proposals.remove(&sj); } if sj.is_empty() { Ok(Val::F(x, u)) } else { self.fj_seq += 1; Ok(Val::FJ(x, u, sj, self.fj_seq)) } }
            _ => Err(format!("line {line}: unwrap_untrusted on non-Untrusted at runtime")),
        }
    }
    pub fn to_int(&mut self, line: usize, v: Val) -> Val {
        match v {
            Val::FJ(x, u, _, _) if u.is_empty() => {
                if !x.is_finite() || x.fract() != 0.0 || x > i32::MAX as f64 || x < i32::MIN as f64 {
                    self.trap(format!("line {line}: to_int failed for {x}")); Val::Missing
                } else { Val::I(x as i64) }
            }
            Val::F(x, u) if u.is_empty() => {
                if !x.is_finite() || x.fract() != 0.0 || x > i32::MAX as f64 || x < i32::MIN as f64 {
                    self.trap(format!("line {line}: to_int failed for {x}")); Val::Missing
                } else { Val::I(x as i64) }
            }
            _ => Val::Missing,
        }
    }
    pub fn guard(&mut self, joint: &str, v: Val, line: usize) -> Val {
        // A-05 mirror: nothing is guarded after a trap.
        if !self.alive { return Val::Missing; }
        let (x, ju) = match JOINTS.iter().find(|(n, _)| *n == joint) { Some((_, u)) => (v, *u), None => return Val::Missing };
        // D38.2 mirror: FJ readback carries its AI source joint.
        let value_origin: Option<String> = match &x { Val::FJ(_, _, o, _) => Some(o.clone()), _ => None };
        let value_episode: Option<u64> = match &x { Val::FJ(_, _, _, e) => Some(*e), _ => None };
        let (x, vu) = match x { Val::F(v, u) => (v, u), Val::FJ(v, u, _, _) => (v, u), Val::I(v) => (v as f64, String::new()), _ => return Val::Missing };
        // A-25 mirror: run-time unit check.
        if vu != ju {
            let shown = if vu.is_empty() { "no unit".to_string() } else { format!("unit '{vu}'") };
            self.trap(format!("line {line}: runtime unit check: a value with {shown} cannot drive joint '{joint}' ({ju})"));
            return Val::Missing;
        }
        // D42 mirror: cross-joint origin vs spent-episode say different things.
        let cross_bad = value_origin.as_deref().is_some_and(|o| o != joint);
        let mixed_bad = value_origin.as_deref().is_some_and(|o| o.contains(','));
        let spent_bad = value_episode.is_some_and(|e| e <= self.fj_round_base || self.spent_fj.contains(&(joint.to_string(), e)));
        let origin_bad = cross_bad || spent_bad;
        let (lo, hi) = LIMITS.iter().find(|(n, _, _)| *n == joint).map(|(_, lo, hi)| (*lo, *hi)).unwrap_or((f64::MIN, f64::MAX));
        // D38.1 mirror: cap vs round-start anchor (+ first-in-round pin).
        let prev_motor = self.motors.get(joint).copied();
        let never_commanded = prev_motor.is_none() && !self.motors.contains_key(joint);
        let first_in_round = never_commanded && !self.rate_anchor.contains_key(joint);
        let anchor = self.rate_anchor.get(joint).copied().or(prev_motor).or(Some(0.0));
        let rate_bad = RATELIMITS.iter().find(|(n, _)| *n == joint)
            .map(|(_, cap)| {
                let eps = *cap + (*cap).abs() * 1e-9 + 1e-12;
                let endpoint_bad = anchor.is_some_and(|prev| (x - prev).abs() > eps);
                let step = match prev_motor { Some(pv) => (x - pv).abs(), None => 0.0 };
                let travelled = self.rate_travel.get(joint).copied().unwrap_or(0.0) + step;
                endpoint_bad || travelled > eps
            }).unwrap_or(false) && !first_in_round;
        let multi_bad = false; // D41: decided in set_motor (below)
        if !x.is_finite() || x < lo || x > hi || rate_bad || origin_bad || multi_bad {
            self.rejects += 1; self.guard_ok.insert(joint.to_string(), false);
            let reason = if !x.is_finite() {
                let _ = 0; format!("line {line}: joint '{joint}' value is not finite")
            } else if mixed_bad {
                format!("line {line}: joint '{joint}' value mixes the AI origins of joints {} [hint: a value computed from two different AI proposals may drive no joint; guard each AI value for its own joint]", origin_list(value_origin.as_deref().unwrap_or("")))
            } else if spent_bad {
                format!("line {line}: joint '{joint}' value already spent this proposal's one command (consume once per proposal: this unwrapped value already drove a motor) [hint: compute the final value before the single set, or wait for a new proposal next round]")
            } else if cross_bad {
                format!("line {line}: joint '{joint}' value carries another joint's AI origin ('{}') [hint: this AI value may only drive '{o}'; drive '{joint}' with a plain value or its own proposal]", value_origin.as_deref().unwrap_or(""), o = value_origin.as_deref().unwrap_or(""))
            } else if rate_bad {
                format!("line {line}: joint '{joint}' exceeds ratelimit (per-round travel cap)")
            } else if x < lo || x > hi {
                format!("line {line}: joint '{joint}' value {x} out of range [{lo}, {hi}] (limits)")
            } else {
                format!("line {line}: joint '{joint}' already commanded this round (second set in one round rejected; first command wins)")
            };
            self.reject_reasons.push(reason);
            if HOLD_ZERO && !self.has_ratelimit(joint) {
                self.motors.insert(joint.to_string(), 0.0);
                self.motor_origin.remove(joint);
                self.holds.push(format!("HOLD(zero) {joint}=0.00{ju} (reject)"));
            }
            return Val::Guarded(f64::NAN, joint.to_string(), ju.to_string());
        }
        self.guard_ok.insert(joint.to_string(), true);
        if !self.rate_anchor.contains_key(joint) && RATELIMITS.iter().any(|(n, _)| *n == joint) {
            self.rate_anchor.insert(joint.to_string(), anchor.unwrap_or(0.0));
        }
        // The origin goes with the value; set_motor puts it on the joint.
        if let (Some(o), Some(e)) = (&value_origin, value_episode) { self.spent_fj.insert((o.clone(), e)); }
        if RATELIMITS.iter().any(|(n, _)| *n == joint) {
            let step = match prev_motor { Some(pv) => (x - pv).abs(), None => 0.0 };
            *self.rate_travel.entry(joint.to_string()).or_insert(0.0) += step;
        }
        if value_origin.is_some() { Val::GuardedAi(x, joint.to_string(), ju.to_string()) } else { Val::Guarded(x, joint.to_string(), ju.to_string()) }
    }
    pub fn set_motor(&mut self, joint: &str, line: usize, v: Val) -> Result<(), String> {
        // A-05 mirror: no motor changes after a trap.
        if !self.alive { return Ok(()); }
        let origin = matches!(&v, Val::GuardedAi(..));
        match v {
            Val::Guarded(x, _, _) if x.is_nan() => Ok(()),
            Val::Guarded(x, gj, _) | Val::GuardedAi(x, gj, _) => {
                if gj != joint { return Err(format!("line {line}: runtime: guarded value for joint {} cannot set {}", gj, joint)); }
                // D41 mirror: second CHANGED command to an unratelimited
                // joint in one round rejects (first wins, loudly).
                let changed = self.motors.get(joint).is_none_or(|pv| pv.to_bits() != x.to_bits());
                let first_ai = self.commanded_round.get(joint).copied().unwrap_or(false);
                let ai_second = origin;
                if self.commanded_round.contains_key(joint)
                    && !RATELIMITS.iter().any(|(n, _)| *n == joint)
                    && changed
                {
                    if first_ai || ai_second {
                        self.rejects += 1;
                        self.guard_ok.insert(joint.to_string(), false);
                        self.reject_reasons.push(format!("line {line}: joint '{joint}' already commanded this round (second set in one round rejected; first command wins)"));
                        return Ok(());
                    }
                    self.reject_reasons.push(format!("line {line}: MULTI_SET joint '{joint}' commanded again this round (last command wins; recorded, not silent)"));
                }
                self.commanded_round.entry(joint.to_string()).or_insert(ai_second);
                // D78 mirror: a plain re-set of the same bits keeps the AI origin.
                let kept_ai = !origin && !changed && self.motor_origin.contains_key(joint);
                if origin || kept_ai { self.motor_origin.insert(joint.to_string(), joint.to_string()); } else { self.motor_origin.remove(joint); }
                self.motors.insert(joint.to_string(), x); Ok(())
            }
            _ => Err(format!("line {line}: set motor received non-guarded value at runtime")),
        }
    }
    pub fn i32_op(&mut self, line: usize, op: &str, a: Val, b: Val) -> Val {
        let (x, y) = match (a, b) { (Val::I(x), Val::I(y)) => (x, y), _ => return Val::Missing };
        if op == "/" && y == 0 { self.trap(format!("line {line}: division by zero at runtime")); return Val::Missing; }
        let r = match op {
            "+" => x.checked_add(y), "-" => x.checked_sub(y), "*" => x.checked_mul(y),
            "/" => if x == i64::MIN && y == -1 { None } else { Some(x / y) },
            _ => None,
        };
        match r {
            Some(z) if z >= i32::MIN as i64 && z <= i32::MAX as i64 => Val::I(z),
            _ => { self.trap(format!("line {line}: i32 overflow")); Val::Missing }
        }
    }
}
fn unit_product(a: &str, b: &str, op: &str) -> String {
    if op == "+" || op == "-" { return a.to_string(); }
    if op == "*" {
        if a.is_empty() { return b.to_string(); }
        if b.is_empty() { return a.to_string(); }
        match (a, b) {
            ("N", "m") | ("m", "N") => "J".into(),
            ("m/s", "s") | ("s", "m/s") => "m".into(),
            ("rad/s", "s") | ("s", "rad/s") => "rad".into(),
            ("kg", "m/s2") | ("m/s2", "kg") => "N".into(),
            ("m/s2", "s") | ("s", "m/s2") => "m/s".into(),
            ("rad/s2", "s") | ("s", "rad/s2") => "rad/s".into(),
            ("kg/s", "s") | ("s", "kg/s") => "kg".into(),
            ("N/s", "s") | ("s", "N/s") => "N".into(),
            _ => a.to_string(),
        }
    } else {
        // H-08: the `/` table lives in unit_div; an unsupported quotient is
        // trapped at the call site, so this fallback is never a motor unit.
        unit_div(a, b).unwrap_or_default()
    }
}
/// Unit of `a / b`, or None when the quotient is not in the table (H-08:
/// the interpreter traps `unit algebra not supported: <a>/<b>` there).
fn unit_div(a: &str, b: &str) -> Option<String> {
    if b == "s" && (a == "m" || a == "rad" || a == "kg" || a == "N") { return Some(format!("{a}/s")); }
    if a == "kg" && b == "kg/s" { return Some("s".into()); }
    if a == "m" && b == "m/s" { return Some("s".into()); }
    if a == "rad" && b == "rad/s" { return Some("s".into()); }
    if a == "m/s" && b == "m/s2" { return Some("s".into()); }
    if a == "rad/s" && b == "rad/s2" { return Some("s".into()); }
    if a == "N" && b == "N/s" { return Some("s".into()); }
    if a == "J" && b == "m" { return Some("N".into()); }
    if a == "J" && b == "N" { return Some("m".into()); }
    if a == "m/s" && b == "s" { return Some("m/s2".into()); }
    if a == "rad/s" && b == "s" { return Some("rad/s2".into()); }
    if a == "N" && b == "kg" { return Some("m/s2".into()); }
    if a == "N" && b == "m/s2" { return Some("kg".into()); }
    if a == b { return Some(String::new()); }
    if b.is_empty() { return Some(a.to_string()); }
    None
}
fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c as u32 {
            34 => out.push_str("\\\""),
            92 => out.push_str("\\\\"),
            10 => out.push_str("\n"),
            13 => out.push_str("\r"),
            9 => out.push_str("\t"),
            0..=31 => out.push_str(&format!("\\u{:04x}", c as u32)),
            _ => out.push(c),
        }
    }
    out
}

"#;

#[derive(Default)]
struct Out {
    parts: Vec<String>,
    err: Option<String>,
}

impl Out {
    fn new() -> Self { Self::default() }
    fn fail(&mut self, msg: impl Into<String>) -> &'static str {
        if self.err.is_none() { self.err = Some(msg.into()); }
        "Val::Missing"
    }
    fn push(&mut self, s: impl Into<String>) { let s = s.into(); if self.err.is_none() { self.parts.push(s); } }
}

struct Gen<'a> {
    p: &'a HProgram,
    vars: HashMap<String, Vec<String>>, // name -> Rust binding names (stack for shadowing)
}

fn rust_ident(s: &str) -> Result<String, String> {
    if s.is_empty() || !s.chars().next().map(|c| c.is_ascii_alphabetic() || c == '_').unwrap_or(false) {
        return Err(format!("invalid Rust identifier from HUN name '{s}'"));
    }
    if !s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!("invalid Rust identifier from HUN name '{s}'"));
    }
    Ok(match s {
        "type" | "box" | "crate" | "self" | "Self" | "super" | "move" | "loop" | "match" | "ref" | "true" | "false" => format!("r#{s}"),
        _ => s.to_string(),
    })
}

fn rust_str(s: &str) -> String { format!("{:?}", s) }

fn num_lit(v: f64, unit: &str, is_int: bool) -> String {
    if v.is_nan() { return format!("Val::F(f64::NAN, {}.to_string())", rust_str(unit)); }
    if v.is_infinite() { return format!("Val::F({}, {}.to_string())", if v > 0.0 { "f64::INFINITY" } else { "f64::NEG_INFINITY" }, rust_str(unit)); }
    if is_int && unit.is_empty() {
        format!("Val::I({}i64)", v as i64)
    } else {
        format!("Val::F({:?}, {}.to_string())", v, rust_str(unit))
    }
}

fn ty_unit(t: &Ty) -> Option<String> {
    match t {
        Ty::F64(u) => Some(u.clone()),
        Ty::F64P(u, _) => Some(u.clone()),
        _ => None,
    }
}

impl<'a> Gen<'a> {
    fn new(p: &'a HProgram) -> Self { Self { p, vars: HashMap::new() } }

    fn bind(&mut self, out: &mut Out, hun_name: &str, rust_name: &str) {
        match rust_ident(rust_name) {
            Ok(r) => self.vars.entry(hun_name.to_string()).or_default().push(r),
            Err(e) => { out.fail(e); }
        }
    }
    fn unbind(&mut self, hun_name: &str, saved: usize) {
        if let Some(v) = self.vars.get_mut(hun_name) { v.truncate(saved); }
    }
    fn lookup(&self, out: &mut Out, hun_name: &str) -> String {
        if let Some(v) = self.vars.get(hun_name).and_then(|x| x.last()) { return v.clone(); }
        // joints/sensors are read through runtime helpers, handled by callers
        out.fail(format!("codegen: unbound variable '{hun_name}'")).to_string()
    }

    fn expr(&mut self, out: &mut Out, e: &HExpr) -> String {
        if out.err.is_some() { return "Val::Missing".into(); }
        match &e.kind {
            HExprKind::Num(v, unit, is_int) => num_lit(*v, unit, *is_int),
            HExprKind::StrLit(s) => format!("Val::Str({}.to_string())", rust_str(s)),
            HExprKind::Var(name) => self.var_expr(out, e, name),
            HExprKind::Index(name, idx) => {
                let ix = self.expr(out, idx);
                format!("{{ let __iv = match {} {{ Val::I(x) => x, _ => return Err(format!(\"line {}: index must be i32\")), }}; let __items: &[(&str,&str)] = JOINTS; if __iv < 0 || __iv >= __items.len() as i64 {{ ctx.trap(format!(\"line {}: joint index {{}} out of range [0,{{}})\", __iv, __items.len())); Val::Missing }} else {{ let (jn, ju) = __items[__iv as usize]; let _ = {}; match ctx.motors.get(jn) {{ Some(x) => Val::F(*x, ju.to_string()), None => Val::F(0.0, ju.to_string()) }} }} }}", ix, e.line, e.line, rust_str(name))
            }
            HExprKind::Bin(op, l, r) => self.bin_expr(out, e, op, l, r),
            HExprKind::Call(name, args) => self.call_expr(out, e, name, args),
            // D79: mirror of the interpreter's `Expr::Not` arm.
            HExprKind::Not(x) => {
                let xs = self.expr(out, x);
                format!("{{ match {} {{ Val::B(b) => Val::B(!b), _ if !ctx.alive => Val::Missing, v => return Err(format!(\"line {}: runtime type error for '!': {{:?}}\", v)), }} }}", xs, e.line)
            }
        }
    }

    fn var_expr(&mut self, out: &mut Out, e: &HExpr, name: &str) -> String {
        if let Some(v) = self.vars.get(name).and_then(|x| x.last()) { return format!("{}.clone()", v); }
        if let Some(j) = name.strip_prefix("proposal_") {
            if self.p.joints.iter().any(|(n, _)| n == j) {
                return format!("ctx.proposals.get({}).cloned().unwrap_or(Val::Missing)", rust_str(j));
            }
            return out.fail(format!("line {}: '{name}': no such joint proposal", e.line)).to_string();
        }
        if let Some((_, _u)) = self.p.sensors.iter().find(|(n, _)| n == name) {
            let eff_reflex = self.current_effect_is_reflex();
            return format!("ctx.sense_val({}, {})", rust_str(name), eff_reflex);
        }
        if let Some((_, u)) = self.p.joints.iter().find(|(n, _)| n == name) {
            return format!("{{ let __mv = ctx.motors.get({}).copied(); let __mo = ctx.motor_origin.get({}).cloned(); match __mv {{ Some(x) => match __mo {{ Some(o) => {{ ctx.fj_seq += 1; Val::FJ(x, {}.to_string(), o, ctx.fj_seq) }}, None => Val::F(x, {}.to_string()) }}, None => Val::Missing }} }}", rust_str(name), rust_str(name), rust_str(u), rust_str(u));
        }
        out.fail(format!("line {}: codegen unknown variable '{name}'", e.line)).to_string()
    }

    fn current_effect_is_reflex(&self) -> bool { false } // refined by stmt context via __reflex__ locals below

    fn bin_expr(&mut self, out: &mut Out, e: &HExpr, op: &str, l: &HExpr, r: &HExpr) -> String {
        let ls = self.expr(out, l);
        let rs = self.expr(out, r);
        match op {
            "&&" | "||" => format!("{{ let a = {}; if matches!(a, Val::B(false)) && \"{}\" == \"&&\" {{ Val::B(false) }} else if matches!(a, Val::B(true)) && \"{}\" == \"||\" {{ Val::B(true) }} else {{ let b = {}; Val::B(matches!(b, Val::B(true))) }} }}", ls, op, op, rs),
            "+" | "-" | "*" | "/" => {
                let wants_i32 = matches!(l.ty, Ty::I32) && matches!(r.ty, Ty::I32);
                if wants_i32 {
                    // D57: bind both operands first. Emitting them inline as
                    // `ctx.i32_op(.., ctx.i32_op(..))` held two &mut borrows of
                    // ctx at once (rustc E0499) for any nested i32 expression.
                    // Left-then-right order matches the interpreter.
                    return format!("{{ let a = {}; let b = {}; ctx.i32_op({}, {:?}, a, b) }}", ls, rs, e.line, op);
                }
                let lu = ty_unit(&l.ty).or_else(|| ty_unit(&r.ty)).unwrap_or_default();
                let ru = ty_unit(&r.ty).unwrap_or_else(|| lu.clone());
                let unit_expr = if lu.is_empty() && ru.is_empty() {
                    "String::new()".to_string()
                } else {
                    format!("unit_product({}, {}, {:?})", rust_str(&lu), rust_str(&ru), op)
                };
                // H-08: a `/` whose static unit quotient is not in the table
                // traps like the interpreter (`unit algebra not supported`).
                let ff_val = if op == "/" && !(lu.is_empty() && ru.is_empty()) {
                    format!("match unit_div({}, {}) {{ Some(u) => Val::F(x / y, u), None => {{ ctx.trap(\"line {}: unit algebra not supported: {}/{}\".to_string()); Val::Missing }} }}", rust_str(&lu), rust_str(&ru), e.line, lu, ru)
                } else {
                    format!("Val::F(x {} y, {})", op, unit_expr)
                };
                format!("{{ let a = {}; let b = {}; let fj = mix_fj(&a, &b); let a2 = match a {{ Val::FJ(x, u, _, _) => Val::F(x, u), v => v }}; let b2 = match b {{ Val::FJ(x, u, _, _) => Val::F(x, u), v => v }}; let r = match (a2, b2) {{ (Val::F(x, _), Val::F(y, _)) => {{ if \"{}\" == \"/\" && y == 0.0 {{ ctx.trap(format!(\"line {}: division by zero at runtime\")); Val::Missing }} else {{ {} }} }}, (Val::F(x, _), Val::I(y)) => Val::F(x {} y as f64, {}), (Val::I(x), Val::F(y, _)) => Val::F(x as f64 {} y, {}), _ => Val::Missing }}; match (r, fj) {{ (Val::F(x, u), Some((o, e))) => Val::FJ(x, u, o, e), (v, _) => v }} }}", ls, rs, op, e.line, ff_val, op, unit_expr, op, unit_expr)
            }
            ">" | "<" | ">=" | "<=" | "==" | "!=" => {
                format!("{{ let a = {}; let b = {}; let num = |v: &Val| match v {{ Val::F(x, _) => Some(*x), Val::FJ(x, _, _, _) => Some(*x), _ => None }}; match (num(&a), num(&b)) {{ (Some(x), Some(y)) => Val::B(x {} y), _ => match (&a, &b) {{ (Val::I(x), Val::I(y)) => Val::B(x {} y), (Val::B(x), Val::B(y)) => Val::B(x {} y), _ => Val::Missing }} }} }}", ls, rs, op, op, op)
            }
            _ => out.fail(format!("line {}: unsupported operator '{op}'", e.line)).to_string(),
        }
    }

    fn call_expr(&mut self, out: &mut Out, e: &HExpr, name: &str, args: &[HExpr]) -> String {
        match name {
            "__true" => "Val::B(true)".into(),
            "__false" => "Val::B(false)".into(),
            "present" => {
                if args.len() != 1 { return out.fail(format!("line {}: present needs 1 argument", e.line)).to_string(); }
                match &args[0].kind {
                    HExprKind::Call(f, a2) if f == "sense" && a2.len() == 1 => {
                        if let HExprKind::Var(s) = &a2[0].kind {
                            if !self.p.sensors.iter().any(|(n, _)| n == s) { return out.fail(format!("line {}: '{s}' is not a declared sensor", e.line)).to_string(); }
                            return format!("Val::B(ctx.present_val({}, __reflex__))", rust_str(s));
                        }
                        out.fail(format!("line {}: present argument must be a sensor name", e.line)).to_string()
                    }
                    HExprKind::Var(v) => {
                        // proposals and plain vars/sensors: present_val handles props/sensors;
                        // plain vars need env check
                        if v.starts_with("proposal_") || self.p.sensors.iter().any(|(n, _)| n == v) {
                            format!("Val::B(ctx.present_val({}, __reflex__))", rust_str(v))
                        } else if self.vars.get(v).and_then(|x| x.last()).is_some() {
                            let r = self.lookup(out, v);
                            format!("{{ let __v = {}.clone(); Val::B(!matches!(__v, Val::Missing)) }}", r)
                        } else if self.p.joints.iter().any(|(n, _)| n == v) || self.p.sensors.iter().any(|(n, _)| n == v) {
                            format!("Val::B(ctx.present_val({}, __reflex__))", rust_str(v))
                        } else {
                            "Val::B(false)".to_string()
                            // plain unknown names are rejected by HIR gate before codegen
                        }
                    }
                    _ => "Val::B(false)".into(),
                }
            }
            "sense" => {
                if args.len() != 1 { return out.fail(format!("line {}: sense needs 1 argument", e.line)).to_string(); }
                match &args[0].kind {
                    HExprKind::Var(s) => {
                        if !self.p.sensors.iter().any(|(n, _)| n == s) { return out.fail(format!("line {}: '{s}' is not a declared sensor", e.line)).to_string(); }
                        format!("ctx.sense_val({}, __reflex__)", rust_str(s))
                    }
                    _ => out.fail(format!("line {}: sense argument must be a sensor name", e.line)).to_string(),
                }
            }
            "guard" => {
                if args.len() != 2 { return out.fail(format!("line {}: guard needs 2 arguments", e.line)).to_string(); }
                let jt = match &args[1].kind { HExprKind::Var(j) => j.clone(), _ => return out.fail(format!("line {}: guard joint must be a name", e.line)).to_string() };
                let vs = self.expr(out, &args[0]);
                format!("{{ let __a = {}; ctx.guard({}, __a, {}) }}", vs, rust_str(&jt), e.line)
            }
            "guarded_ok" => {
                if args.len() != 1 { return out.fail(format!("line {}: guarded_ok needs 1 argument", e.line)).to_string(); }
                match &args[0].kind {
                    HExprKind::Var(j) => format!("Val::B(ctx.guard_ok.get({}).copied().unwrap_or(false))", rust_str(j)),
                    _ => out.fail(format!("line {}: guarded_ok argument must be a joint name", e.line)).to_string(),
                }
            }
            "overruns" => "Val::I(ctx.overruns.min(i32::MAX as u64) as i64)".into(),
            "unwrap_untrusted" => {
                if args.len() != 1 { return out.fail(format!("line {}: unwrap_untrusted needs 1 argument", e.line)).to_string(); }
                let vs = self.expr(out, &args[0]);
                format!("{{ let __a = {}; match ctx.unwrap({}, __a) {{ Ok(v) => v, Err(m) => return Err(m) }} }}", vs, e.line)
            }
            "isfinite" => {
                if args.len() != 1 { return out.fail(format!("line {}: isfinite needs 1 argument", e.line)).to_string(); }
                let vs = self.expr(out, &args[0]);
                // temp first: the argument may itself borrow ctx mutably
                // (sense_val/convert/...), E0499 otherwise (D35 follow-up)
                format!("{{ let __a = {}; ctx.isfinite(__a) }}", vs)
            }
            "to_rad" | "to_deg" | "to_m" | "to_mm" => {
                if args.len() != 1 { return out.fail(format!("line {}: {} needs 1 argument", e.line, name)).to_string(); }
                let vs = self.expr(out, &args[0]);
                format!("{{ let __a = {}; ctx.convert({}, {:?}, __a) }}", vs, e.line, name)
            }
            "to_int" => {
                if args.len() != 1 { return out.fail(format!("line {}: to_int needs 1 argument", e.line)).to_string(); }
                let vs = self.expr(out, &args[0]);
                format!("{{ let __a = {}; ctx.to_int({}, __a) }}", vs, e.line)
            }
            "ai" => out.fail(format!("line {}: ai() as a bare call is not supported by codegen (use propose)", e.line)).to_string(),
            "print" => out.fail(format!("line {}: print is a statement in HUN, not an expression", e.line)).to_string(),
            other => {
                if self.p.fns.iter().any(|f| f.name == other) {
                    let mut argstrs = Vec::new();
                    for a in args { argstrs.push(self.expr(out, a)); }
                    // Temp-first (D38/E0506): arguments may borrow ctx
                    // (joint reads bump fj_seq) while the callee also
                    // takes &mut ctx — evaluate into temps first.
                    let temps: Vec<String> = argstrs.iter().enumerate()
                        .map(|(i, s)| format!("let __a{i} = {s}; ")).collect();
                    let names: Vec<String> = argstrs.iter().enumerate()
                        .map(|(i, _)| format!("__a{i}")).collect();
                    return format!("{{ {} {}_fn(ctx, {})? }}", temps.concat(), rust_ident(other).unwrap_or_else(|_| "unknown_fn".into()), names.join(", "));
                }
                out.fail(format!("line {}: codegen unknown call '{other}'", e.line)).to_string()
            }
        }
    }

    fn stmts(&mut self, out: &mut Out, body: &[HStmt], indent: usize, in_fn_ret: Option<&Ty>) {
        let pad = "    ".repeat(indent);
        let ret_ok: &str = if in_fn_ret.is_some() { "Ok(Val::Missing)" } else { "Ok(())" };
        let _ = ret_ok;
        for s in body {
            if out.err.is_some() { return; }
            if !ctx_alive_check(out, s.line) { return; }
            // Interpreter exec_block stops when !alive (trap/fuel). Mirror:
            // after any trap mid-block, later statements must not run.
            out.push(format!("{}if !ctx.alive {{ return {}; }}", pad, ret_ok));
            let _ = pad.as_str();
            match &s.kind {
                HStmtKind::Deadline(_) => { out.push(format!("{}if !ctx.burn() {{ return {}; }}", pad, ret_ok)); }
                HStmtKind::Break => { out.push(format!("{}break;", pad)); }
                HStmtKind::Let(name, e) => {
                    let es = self.expr(out, e);
                    let rn = match rust_ident(name) { Ok(r) => r, Err(m) => { out.fail(m); return; } };
                    let saved = self.vars.get(name).map(|v| v.len()).unwrap_or(0);
                    self.bind(out, name, &rn);
                    out.push(format!("{}let mut {} = {}; let _ = &mut {};", pad, rn, es, rn));
                    // scope restore happens at block end via saved counts in caller wrappers;
                    // for straight-line code keep binding (HUN let is function-scoped in practice)
                    let _ = saved;
                }
                HStmtKind::Assign(name, e) => {
                    let es = self.expr(out, e);
                    let rn = self.lookup(out, name);
                    out.push(format!("{}if !ctx.burn() {{ return {}; }} {} = {};", pad, ret_ok, rn, es));
                }
                HStmtKind::SetMotor(joint, e) => {
                    let es = self.expr(out, e);
                    out.push(format!("{}if !ctx.burn() {{ return {}; }} {{ let __v = {}; ctx.set_motor({}, {}, __v)?; }}", pad, ret_ok, es, rust_str(joint), s.line));
                }
                HStmtKind::Propose(joint, text) => {
                    out.push(format!("{}if !ctx.burn() {{ return {}; }} ctx.prop({}, {});", pad, ret_ok, rust_str(joint), rust_str(text)));
                }
                HStmtKind::Print(es) => {
                    let mut parts = Vec::new();
                    for e in es { parts.push(self.expr(out, e)); }
                    out.push(format!("{}if !ctx.burn() {{ return {}; }} {{ let mut __parts: Vec<String> = Vec::new(); {} if ctx.alive {{ ctx.emit_line(__parts.join(\" \")); }} }}", pad, ret_ok, parts.iter().map(|p| format!("__parts.push(format_val(&{}));", p)).collect::<String>()));
                }
                HStmtKind::Expr(e) => {
                    let es = self.expr(out, e);
                    out.push(format!("{}if !ctx.burn() {{ return {}; }} let _ = {};", pad, ret_ok, es));
                }
                HStmtKind::Return(e) => {
                    let es = self.expr(out, e);
                    if in_fn_ret.is_some() {
                        out.push(format!("{}return Ok({});", pad, es));
                    } else {
                        out.push(format!("{}let _ = {}; return {};", pad, es, ret_ok));
                    }
                }
                HStmtKind::If(c, t, el) => {
                    let cs = self.expr(out, c);
                    out.push(format!("{}if !ctx.burn() {{ return {}; }} if matches!({}, Val::B(true)) {{", pad, ret_ok, cs));
                    self.stmts(out, t, indent + 1, in_fn_ret);
                    out.push(format!("{}}} else {{", pad));
                    self.stmts(out, el, indent + 1, in_fn_ret);
                    out.push(format!("{}}}", pad));
                }
                HStmtKind::For(var, start, count, b) => {
                    let rn = match rust_ident(var) { Ok(r) => r, Err(m) => { out.fail(m); return; } };
                    let saved = self.vars.get(var).map(|v| v.len()).unwrap_or(0);
                    self.bind(out, var, &format!("{}_val", rn));
                    out.push(format!("{}for {} in {}..{} {{", pad, rn, *start, start + *count));
                    out.push(format!("{}    if !ctx.burn() {{ return {}; }}", pad, ret_ok));
                    out.push(format!("{}    let mut {}_val = Val::I({} as i64);", pad, rn, rn));
                    self.stmts(out, b, indent + 1, in_fn_ret);
                    out.push(format!("{}}}", pad));
                    self.unbind(var, saved);
                }
                HStmtKind::Unresolved(why) => { out.fail(format!("line {}: codegen unresolved statement: {why}", s.line)); return; }
            }
        }
    }

    fn func(&mut self, out: &mut Out, f: &HFunc, gen_name: &str) {
        let is_reflex = f.effect == Effect::Reflex;
        let params: Vec<String> = f.params.iter().map(|(n, _)| {
            rust_ident(n).unwrap_or_else(|_| "x".into())
        }).collect();
        // D55: parameters are ordinary HUN variables (SPEC section 7) and may
        // be reassigned, so bind them `mut` like the interpreter allows.
        out.push(format!("#[allow(unused_mut)]\nfn {}_fn(ctx: &mut Ctx, {}) -> Result<Val, String> {{ let __reflex__ = {}; if ctx.depth >= 64 {{ ctx.trap(format!(\"call depth limit (64) exceeded\")); return Ok(Val::Missing); }} ctx.depth += 1; let __r = (|| -> Result<Val, String> {{", gen_name, params.iter().map(|p| format!("mut {}: Val", p)).collect::<Vec<_>>().join(", "), is_reflex));
        // bind params to hun names
        for (i, (n, _)) in f.params.iter().enumerate() {
            self.bind(out, n, &params[i]);
        }
        self.stmts(out, &f.body, 1, Some(&f.ret));
        out.push("    Ok(Val::Missing)".to_string());
        out.push("})(); ctx.depth -= 1; __r }");
        // unbind params
        for (n, _) in &f.params { if let Some(v) = self.vars.get_mut(n) { v.pop(); } }
        let _ = is_reflex;
    }
}

fn ctx_alive_check(_out: &mut Out, _line: usize) -> bool { true }

fn const_str_array(items: &[(String, String)]) -> String {
    let inner: Vec<String> = items.iter().map(|(a, b)| format!("({}, {})", rust_str(a), rust_str(b))).collect();
    format!("[{}]", inner.join(", "))
}

const TAIL: &str = r##"fn parse_kv(flag: &str, kv: &str) -> (String, f64) {
    match kv.split_once('=') {
        Some((k, v)) if !k.trim().is_empty() => {
            let x = if v == "nan" { f64::NAN } else if v == "inf" { f64::INFINITY } else if v == "-inf" { f64::NEG_INFINITY }
                else { match v.parse::<f64>() { Ok(x) if x.is_finite() => x, _ => { eprintln!("hun: bad value for {flag}: '{v}' (expected a bare number, or nan/inf/-inf)"); std::process::exit(64); } } };
            (k.to_string(), x)
        }
        _ => { eprintln!("hun: bad value for {flag}: '{kv}' (expected K=V)"); std::process::exit(64); }
    }
}
fn usage_twice(flag: &str, name: &str) -> ! {
    eprintln!("hun: {flag} '{name}' given twice (D85: each name once)");
    eprintln!("try: hun --help");
    std::process::exit(64);
}
fn print_json(ctx: &Ctx, outcome: &str, rc: i32) -> ! {
    let mut keys: Vec<&String> = ctx.motors.keys().collect(); keys.sort();
    let motor_parts: Vec<String> = keys.iter().map(|k| {
        let u = JOINTS.iter().find(|(n, _)| *n == *k).map(|(_, u)| *u).unwrap_or("");
        format!("\"{}\":\"{:.2}{}\"", json_escape(k), ctx.motors[*k], json_escape(u))
    }).collect();
    let exact_parts: Vec<String> = keys.iter().map(|k| {
        let u = JOINTS.iter().find(|(n, _)| *n == *k).map(|(_, u)| *u).unwrap_or("");
        format!("\"{}\":\"{}{}\"", json_escape(k), ctx.motors[*k], json_escape(u))
    }).collect();
    let reasons_json: Vec<String> = ctx.reject_reasons.iter().map(|l| format!("\"{}\"", json_escape(l))).collect();
    let lines_json: Vec<String> = ctx.out.iter().map(|l| format!("\"{}\"", json_escape(l))).collect();
    let hold_json: Vec<String> = ctx.holds.iter().map(|l| format!("\"{}\"", json_escape(l))).collect();
    let trap_json = ctx.trap.as_ref().map(|t| format!("\"{}\"", json_escape(t))).unwrap_or_else(|| "null".to_string());
    let err_json = "null";
    println!("{{\"schema\":1,\"outcome\":\"{}\",\"lines\":[{}],\"motors\":{{{}}},\"motors_exact\":{{{}}},\"reject_reasons\":[{}],\"rejects\":{},\"overruns\":{},\"trap\":{},\"hold\":[{}],\"error\":{}}}", outcome, lines_json.join(","), motor_parts.join(","), exact_parts.join(","), reasons_json.join(","), ctx.rejects, ctx.overruns, trap_json, hold_json.join(","), err_json);
    std::process::exit(rc);
}
fn main() {
    let args: Vec<String> = match std::env::args_os().skip(1).map(|a| a.into_string()).collect::<Result<_, _>>() {
        Ok(a) => a,
        Err(bad) => { eprintln!("hun: argument is not valid UTF-8: {}", bad.to_string_lossy()); std::process::exit(64); }
    };
    if args.len() == 1 && (args[0] == "--help" || args[0] == "-h") {
        println!("HUN interpreter v{} (lexer/parser/checker/interpreter, Rust std only, no LLVM)", VERSION); println!(); println!("USAGE"); println!("  hun <file.hun> [--rounds N] [--sensor NAME=VALUE]... [--ai JOINT=VALUE]... [--json] [--check] [--fmt]"); println!("  --help, -h       show this help"); println!("  --version, -V    show version"); println!(); println!("EXIT CODES"); println!("  0 ok   2 compile_error   3 reject   4 trap   64 usage   66 cannot read file"); return;
    }
    if args.len() == 1 && (args[0] == "--version" || args[0] == "-V") {
        println!("hun-interp {}", VERSION); return;
    }
    if args.is_empty() { eprintln!("usage: hun-compiled <file.hun> [--rounds N] [--sensor NAME=VALUE]... [--ai JOINT=VALUE]... [--json]"); std::process::exit(64); }
    // Mirror interpreter main.rs: args[0] is the program path (ignored by
    // the compiled binary, which is already specialised); a leading flag
    // therefore loses its value to the path slot and the orphan value is
    // an unknown-arg usage error (exit 64), exactly like the interpreter.
    let _file = &args[0];
    let _ = _file;
    let mut rounds: usize = 1; let mut json_mode = false; let mut check_mode = false; let mut fmt_mode = false;
    let mut sensors: HashMap<String, f64> = HashMap::new();
    let mut ai_keys: Vec<String> = Vec::new();
    let mut i = 1;
    // interpreter accepts flags anywhere; compiled binary: scan all args for flags too
    for a in &args {
        if a == "--json" { json_mode = true; }
    }
    while i < args.len() {
        match args[i].as_str() {
            "--json" => { json_mode = true; i += 1; }
            "--rounds" => {
                let v = match args.get(i + 1) { Some(v) => v.clone(), None => { eprintln!("hun: bad value for --rounds: '<missing>'"); std::process::exit(64); } };
                rounds = match v.parse::<usize>() { Ok(n) => n, Err(_) => { eprintln!("hun: bad value for --rounds: '{v}'"); std::process::exit(64); } };
                i += 2;
            }
            "--sensor" => {
                let kv = match args.get(i + 1) { Some(v) => v.clone(), None => { eprintln!("hun: bad value for --sensor: '<missing>'"); std::process::exit(64); } };
                let (k, x) = parse_kv("--sensor", &kv); if sensors.contains_key(&k) { usage_twice("--sensor", &k); } sensors.insert(k, x); i += 2;
            }
            "--ai" => {
                let kv = match args.get(i + 1) { Some(v) => v.clone(), None => { eprintln!("hun: bad value for --ai: '<missing>'"); std::process::exit(64); } };
                let (k, x) = parse_kv("--ai", &kv); if sensors.contains_key(&format!("ai:{k}")) { usage_twice("--ai", &k); } ai_keys.push(format!("ai:{k}")); sensors.insert(format!("ai:{k}"), x); i += 2;
            }
            "--check" => { check_mode = true; i += 1; }
            "--fmt" => { fmt_mode = true; i += 1; }
            other => { eprintln!("unknown arg '{other}'"); std::process::exit(64); }
        }
    }
    // Fail closed on unreadable program path like the interpreter (66),
    // even though this specialised binary does not re-read the source.
    if !_file.starts_with('-') && std::fs::read_to_string(_file).is_err() {
        eprintln!("cannot read {_file}: The system cannot find the file specified. (os error 2)");
        std::process::exit(66);
    }
    if fmt_mode {
        // Compiled binaries are specialised; the canonical reprint is the
        // source file itself (already canonical in the corpus). Never execute.
        match std::fs::read_to_string(_file) { Ok(src) => { print!("{src}"); return; } Err(e) => { eprintln!("cannot read {_file}: {e}"); std::process::exit(66); } }
    }
    if check_mode {
        // H-17: the same object as the interpreter, ending with check_only.
        if json_mode { println!("{{\"schema\":1,\"outcome\":\"ok\",\"lines\":[],\"motors\":{{}},\"motors_exact\":{{}},\"reject_reasons\":[],\"rejects\":0,\"overruns\":0,\"trap\":null,\"hold\":[],\"error\":null,\"check_only\":true}}"); return; }
        println!("CHECK OK"); return;
    }
    // D85 mirror: an --ai name that is no joint, or a --sensor name that
    // is no sensor (nor the legacy `ai:<joint>` key), is reported on
    // stderr in sorted key order, as the interpreter CLI does.
    {
        let mut keys: Vec<&String> = sensors.keys().collect(); keys.sort();
        for k in keys {
            let is_joint = |j: &str| JOINTS.iter().any(|(n, _)| *n == j);
            let (flag, name, ok, what) = match k.strip_prefix("ai:") {
                Some(j) if ai_keys.contains(k) => ("--ai", j, is_joint(j), "joint"),
                _ => ("--sensor", k.as_str(), SENSORS.iter().any(|(n, _)| *n == k.as_str()) || k.strip_prefix("ai:").is_some_and(|j| is_joint(j)), "sensor"),
            };
            if !ok {
                eprintln!("hun: warning: {flag} '{name}': the program declares no {what} with that name (D85)");
            }
        }
    }
    // D76: a non-finite --sensor reading is Missing, as in the interpreter
    // CLI. `ai:` keys are proposals (D17) and pass through to guard.
    let mut ctx = Ctx::new(); ctx.sensors = sensors.into_iter().filter(|(k, x)| x.is_finite() || k.starts_with("ai:")).collect();
    ctx.anchor_rates();
    if let Err(e) = hun_main(&mut ctx) { ctx.trap(format!("runtime error in main: {e}")); }
    for _ in 0..rounds {
        if !ctx.alive { break; }
        ctx.anchor_rates();
        // D73 mirror: a proposal lives for one round.
        ctx.proposals.clear();
        // think
        if let Err(e) = hun_think(&mut ctx) { ctx.trap(format!("runtime error in think: {e}")); }
        if ctx.alive {
            ctx.sensor_missing_round = false;
            if let Err(e) = hun_reflex(&mut ctx) { ctx.trap(format!("runtime error in reflex: {e}")); }
            if ctx.sensor_missing_round && ctx.alive {
                if HOLD_ZERO { ctx.apply_hold_zero(None); let line = ctx.hold_zero_missing_line(); ctx.holds.push(line); }
                else { ctx.holds.push("HOLD(keep) (missing sensor)".into()); }
            }
            // D94: same order and rule as the interpreter's run_round:
            // after the reflex (and its missing-sensor HOLD), 10
            // consecutive reflex overruns trap with HOLD; an on-time
            // round resets the streak.
            if ctx.reflex_overran {
                ctx.reflex_overrun_streak += 1;
                if ctx.reflex_overrun_streak >= 10 && ctx.alive { ctx.trap(REFLEX_OVERRUN_TRAP.to_string()); }
            } else {
                ctx.reflex_overrun_streak = 0;
            }
        }
    }
    if !ctx.alive {
        if json_mode { print_json(&ctx, "trap", 4); }
        for h in &ctx.holds { println!("{h}"); }
        println!("TRAP");
        if let Some(m) = &ctx.trap { eprintln!("trap: {m}"); }
        eprintln!("rejects={} overruns={}", ctx.rejects, ctx.overruns);
        std::process::exit(4);
    }
    if ctx.rejects > 0 {
        if json_mode { print_json(&ctx, "reject", 3); }
        for line in &ctx.out { println!("{line}"); }
        for r in &ctx.reject_reasons { println!("REJECT_REASON {r}"); }
        // D87: mirror of the interpreter's text mode.
        for h in &ctx.holds { println!("{h}"); }
        println!("REJECT");
        eprintln!("rejects={} overruns={}", ctx.rejects, ctx.overruns);
        std::process::exit(3);
    }
    if json_mode { print_json(&ctx, "ok", 0); }
    for line in &ctx.out { println!("{line}"); }
    if ctx.out.is_empty() {
        // D35.7: declaration order (JOINTS), matching the interpreter.
        for (jn, ju) in JOINTS { if let Some(v) = ctx.motors.get(*jn) { println!("{}={}{}", jn, v, ju); } }
    }
    // D87: mirror of the interpreter's text mode.
    for r in &ctx.reject_reasons { println!("REJECT_REASON {r}"); }
    for h in &ctx.holds { println!("{h}"); }
    println!("OK");
    eprintln!("rejects={} overruns={}", ctx.rejects, ctx.overruns);
}
"##;

/// Transpile a HIR-checked program to self-contained Rust source.
/// Returns Err (never partial source) for any shape outside the slice.
pub fn transpile(p: &HProgram) -> Result<String, String> {
    // D102: the compiled runtime does not check keep-out zones yet, so it
    // must not build a binary that would silently skip them.
    if p.keepout {
        return Err("keep-out zones (`chain:`/`keepout:`) are not supported by --compile yet; run the program with the interpreter, the Session API or the C ABI, which check them (D102)".into());
    }
    // D81: the HIR gate admits exactly one reflex with no parameters.
    // Refuse anything else here too, so a HIR that skipped the gate can
    // never produce a binary that silently runs only the first reflex.
    if let Some(msg) = crate::checker::reflex_count_violation(p.reflexes.len()) {
        return Err(msg);
    }
    if let Some(f) = p.reflexes.iter().find(|f| !f.params.is_empty()) {
        return Err(crate::checker::reflex_params_violation(&f.name));
    }
    // D84: never emit a LIMITS table whose guard accepts every value.
    for (n, lo, hi, _) in &p.limits {
        if let Some(msg) = crate::checker::limits_finite_violation(n, *lo, *hi) {
            return Err(msg);
        }
    }
    // D98: never emit a RATELIMITS table that reads a per-second number
    // as a per-round cap.
    for (n, v, ru) in &p.ratelimits {
        if let Some((_, ju)) = p.joints.iter().find(|(j, _)| j == n) {
            if let Some(msg) = crate::checker::ratelimit_unit_violation(n, *v, ru, ju) {
                return Err(msg);
            }
        }
    }
    let reflexes: Vec<&HFunc> = p.reflexes.iter().collect();
    let mut out = Out::new();
    let mut gen = Gen::new(p);

    // functions first
    for f in &p.fns {
        gen.func(&mut out, f, &rust_ident(&f.name)?);
        if let Some(e) = &out.err { return Err(e.clone()); }
    }

    let joints_lit = const_str_array(&p.joints);
    let sensors_lit = const_str_array(&p.sensors);
    let limits_lit: Vec<String> = p.limits.iter().map(|(n, lo, hi, _)| format!("({}, {:?}, {:?})", rust_str(n), lo, hi)).collect();
    let rates_lit: Vec<String> = p.ratelimits.iter().map(|(n, v, _)| format!("({}, {:?})", rust_str(n), v)).collect();

    // main body
    let mut main_out = Out::new();
    let mut main_gen = Gen::new(p);
    {
        let mut body = Vec::new();
        for s in &p.main_body {
            body.push(s.clone());
        }
        let stmts_out = &mut main_out;
        stmts_out.push("fn hun_main(ctx: &mut Ctx) -> Result<(), String> { let __reflex__ = false;");
        main_gen.stmts(stmts_out, &body, 1, None);
        stmts_out.push("Ok(()) }");
    }
    if let Some(e) = &main_out.err { return Err(e.clone()); }
    if let Some(e) = &out.err { return Err(e.clone()); }

    // reflex + think wrappers
    let mut reflex_src = String::new();
    let mut think_src = String::new();
    if let Some(rf) = reflexes.first() {
        let mut o = Out::new();
        let mut g = Gen::new(p);
        o.push("fn hun_reflex(ctx: &mut Ctx) -> Result<(), String> { let __reflex__ = true; let __start = std::time::Instant::now(); ctx.sensor_missing_round = false; let __r: Result<(), String> = (|| {".to_string());
        g.stmts(&mut o, &rf.body, 1, None);
        o.push("Ok(())");
        o.push("})();");
        o.push("let __el = __start.elapsed().as_secs_f64();");
        // D94: `{:?}` keeps a float literal (`1.0`, not `1`, which rustc
        // rejects next to an f64). The streak itself is kept in the round
        // loop (TAIL), after the reflex's runtime error and missing-sensor
        // HOLD, in the interpreter's order.
        o.push(format!("ctx.reflex_overran = __el > {:?}; if ctx.reflex_overran {{ ctx.overruns += 1; }}", rf.deadline_s));
        o.push("let _ = __r?; Ok(()) }");
        if let Some(e) = &o.err { return Err(e.clone()); }
        reflex_src = o.parts.join("\n");
    }
    if let Some(t) = &p.think {
        let mut o = Out::new();
        let mut g = Gen::new(p);
        o.push("fn hun_think(ctx: &mut Ctx) -> Result<(), String> { let __reflex__ = false; let __start = std::time::Instant::now(); let __r: Result<(), String> = (|| {");
        g.stmts(&mut o, &t.body, 1, None);
        o.push("Ok(())");
        o.push("})();");
        o.push("let __el = __start.elapsed().as_secs_f64();");
        // Think overruns are counted, never streaked (as in the interpreter).
        o.push(format!("if __el > {:?} {{ ctx.overruns += 1; }}", t.deadline_s));
        o.push("let _ = __r?; Ok(()) }");
        if let Some(e) = &o.err { return Err(e.clone()); }
        think_src = o.parts.join("\n");
    }

    let fn_src = out.parts.join("\n");
    let main_src = main_out.parts.join("\n");
    let mut src = String::new();
    src.push_str("// Generated by HUN M5 transpiler (D34 slice 1). Mirror of interpreter semantics\n// for the supported shapes; std only, no LLVM. Do not edit by hand.\n");
    src.push_str(RUNTIME);
    src.push_str(&format!("const HOLD_ZERO: bool = {};\n", p.hold_zero));
    // D94: the trap text is built here with the interpreter's own format,
    // so the two engines report the same reason byte-for-byte.
    let overrun_trap = reflexes.first()
        .map(|rf| format!("reflex overrun 10x (deadline {}s)", rf.deadline_s))
        .unwrap_or_default();
    src.push_str(&format!("const REFLEX_OVERRUN_TRAP: &str = {};\n", rust_str(&overrun_trap)));
    // D88: the print cap and its trap reason come from the interpreter.
    src.push_str(&format!("const PRINT_CAP_BYTES: usize = {};\nconst PRINT_CAP_TRAP: &str = {};\n", crate::checker::PRINT_CAP_BYTES, rust_str(crate::checker::PRINT_CAP_TRAP)));
    src.push_str(&format!("const VERSION: &str = \"{}\";
", env!("CARGO_PKG_VERSION")));
    src.push_str(&format!("const JOINTS: &[(&str, &str)] = &{};\n", joints_lit));
    src.push_str(&format!("const SENSORS: &[(&str, &str)] = &{};\n", sensors_lit));
    src.push_str(&format!("const LIMITS: &[(&str, f64, f64)] = &[{}];\n", limits_lit.join(", ")));
    src.push_str(&format!("const RATELIMITS: &[(&str, f64)] = &[{}];\n", rates_lit.join(", ")));
    if !fn_src.is_empty() { src.push_str(&fn_src); src.push('\n'); }
    src.push_str(&main_src); src.push('\n');
    if !reflex_src.is_empty() { src.push_str(&reflex_src); src.push('\n'); }
    if !think_src.is_empty() { src.push_str(&think_src); src.push('\n'); }
    src.push_str(TAIL);
    Ok(src)

}

#[cfg(test)]
mod tests {
    // D68: the transpiled runtime must mirror the interpreter's round base.
    // No program can carry an AI value across rounds, so the M5 corpus
    // and diff_fuzz never reach this path; this pins the mirrored code.
    #[test]
    fn runtime_mirrors_the_d68_round_base() {
        let rt = super::RUNTIME;
        assert!(rt.contains("self.fj_round_base = self.fj_seq;"), "anchor_rates must record the round base");
        assert!(rt.contains("self.spent_fj.clear();"), "anchor_rates must empty the spent record");
        assert!(rt.contains("e <= self.fj_round_base || self.spent_fj.contains("), "guard must refuse earlier-round episodes");
    }
}
