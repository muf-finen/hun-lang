//! HUN checker + interpreter (SPEC.md §3-§11).
//! Compile errors here are returned as `CheckError` with a line.
//! Runtime outcomes: Reject (guard), Trap (HOLD stop), or printed values.

use crate::parser::{Expr, Program, Robot, Stmt};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub enum Ty {
    // Provenance-carrying plain value: the result of unwrap_untrusted.
    // A joint proposal from joint J keeps J as its origin through
    // arithmetic/let so guard(x, K) with K != J is a compile error
    // (B10). Origin "*" = ordinary value (literal/sensor/proposal-free).
    F64P(String, String), // unit, origin joint ("*" when ordinary)
    F64(String), // unit ("" dimensionless)
    I32,
    Bool,
    // wrappers are tracked with origin:
    Value(Box<Ty>),     // present sensor value
    Missing,            // possibly-missing value (sensor/proposal outside present)
    Untrusted(String, String),  // source joint, unit
    Guarded(String, String), // joint, unit
    Str,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct CheckError(pub String);
fn ce(line: usize, msg: impl std::fmt::Display) -> CheckError {
    CheckError(format!("line {line}: {msg}"))
}

fn joint_unit<'a>(r: &'a Robot, name: &str) -> Option<&'a str> {
    r.joints.iter().find(|(n, _)| n == name).map(|(_, u)| u.as_str())
}
fn sensor_unit<'a>(r: &'a Robot, name: &str) -> Option<&'a str> {
    r.sensors.iter().find(|(n, _)| n == name).map(|(_, u)| u.as_str())
}
fn limits_of(r: &Robot, name: &str) -> Option<(f64, f64)> {
    r.limits.iter().find(|(n, _, _, _)| n == name).map(|(_, lo, hi, _)| (*lo, *hi))
}

/// D38.1: tolerance for the ratelimit boundary. Decimal caps like 0.1
/// are inexact in binary floating point, so |delta| == cap can measure
/// a hair above cap; exactly-at-cap travel must pass, anything clearly
/// over (by more than this relative epsilon) still rejects.
fn rate_eps(cap: f64) -> f64 { cap.abs() * 1e-9 + 1e-12 }

/// D38.1: whether `travel` in one round is past the rate cap. `guard` and
/// D103's load check both ask here, so they turn at the same value.
fn past_rate_cap(travel: f64, cap: f64) -> bool { travel > cap + rate_eps(cap) }

/// D78: the AI origin of a value computed from values with two different
/// AI origins. It lists every source joint, sorted, joined by `,`. A joint
/// name is an identifier and never holds a `,`, so a mixed origin never
/// equals a joint name: `guard` rejects it for every joint.
pub(crate) fn merge_origins(a: &str, b: &str) -> String {
    let mut v: Vec<&str> = a.split(',').chain(b.split(',')).collect();
    v.sort_unstable();
    v.dedup();
    v.join(",")
}

/// D78: `'a' and 'b'`, `'a', 'b' and 'c'` for a reject reason.
pub(crate) fn origin_list(o: &str) -> String {
    let v: Vec<String> = o.split(',').map(|j| format!("'{j}'")).collect();
    match v.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => v.join(""),
    }
}

fn has_ratelimit(r: &Robot, name: &str) -> bool {
    r.ratelimits.iter().any(|(n, _, _)| n == name)
}

/// D39: under `hold: zero`, a ratelimited joint KEEPS its last guarded
/// value on reject/trap/missing-sensor — zeroing it would be a motor
/// command that bypasses the ratelimit. Only unratelimited joints zero.
fn apply_hold_zero(robot: &Robot, motors: &mut HashMap<String, f64>, only: Option<&str>, origins: &mut HashMap<String, Name>) {
    for (n, _) in &robot.joints {
        if only.is_some_and(|j| j != n) { continue; }
        if has_ratelimit(robot, n) { continue; }
        motors.insert(n.clone(), 0.0);
        origins.remove(n);
    }
}

/// The HOLD line for `hold: zero` on a missing sensor. Rate-limited
/// joints keep their value (D39), so the line names them; with none, the
/// text is the original `HOLD(zero) (missing sensor)`. codegen.rs mirrors
/// this in `hold_zero_missing_line`.
fn hold_zero_missing_line(robot: &Robot) -> String {
    let (kept, zeroed): (Vec<&str>, Vec<&str>) =
        robot.joints.iter().map(|(n, _)| n.as_str()).partition(|n| has_ratelimit(robot, n));
    if kept.is_empty() {
        return "HOLD(zero) (missing sensor)".into();
    }
    let zeroed = if zeroed.is_empty() { "none".to_string() } else { zeroed.join(", ") };
    format!("HOLD(zero) (missing sensor) zeroed {zeroed}; kept {} (ratelimits, D39)", kept.join(", "))
}

fn ratelimit_of(r: &Robot, name: &str) -> Option<f64> {
    r.ratelimits.iter().find(|(n, _, _)| n == name).map(|(_, v, _)| *v)
}

fn expr_line(e: &Expr) -> usize {
    match e {
        Expr::Num(_, _, _, ln) => *ln,
        Expr::StrLit(_, ln) => *ln,
        Expr::Var(_, ln) => *ln,
        Expr::Bin(_, _, _, ln) => *ln,
        Expr::Call(_, _, ln) => *ln,
        Expr::Index(_, _, ln) => *ln,
        Expr::Not(_, ln) => *ln,
    }
}

/// B11: map a declared type annotation (`x: rad`, `n: i32`) to a checker
/// type. Units are F64 plain values — a fn parameter carries NO
/// provenance (origins are only minted by unwrap_untrusted inside
/// present()), so F64P provenance laundering through a parameter stays
/// impossible: an unwrapped proposal passed as an argument arrives as
/// F64P at the call site, which the call-site check below rejects for
/// unit/type mismatch against the declared parameter type... except
/// same-unit F64P, which is checked explicitly there. Empty/unknown
/// annotations stay Unknown (fail-closed `wrong type Unknown` at guard).
pub fn ty_of_annotation(ann: &str) -> Ty {
    match ann {
        "i32" => Ty::I32,
        "bool" => Ty::Bool,
        // `dimensionless` is the SPEC spelling of the empty unit.
        "dimensionless" => Ty::F64(String::new()),
        "" => Ty::Unknown,
        u => Ty::F64(u.to_string()),
    }
}

struct Ctx<'a> {
    robot: &'a Robot,
    mode: Mode, // where we are checking
    vars: HashMap<String, Ty>,
    // vars known-present (inside if present(...)): name -> inner Ty
    present: HashMap<String, Ty>,
    // B12: declared return type of the fn/reflex/think being checked
    // (None in main / outside a function). Every `return e` inside a
    // user fn must match it, so a body cannot lie about its result type
    // and launder a wrong-unit value through the call result.
    ret_ty: Option<Ty>,
}
#[derive(Clone, Copy, PartialEq)]
enum Mode { Reflex, Think, Main, Fn }

impl<'a> Ctx<'a> {
    fn is_joint(&self, n: &str) -> bool { joint_unit(self.robot, n).is_some() }
    fn is_sensor(&self, n: &str) -> bool { sensor_unit(self.robot, n).is_some() }

    fn ty_of_expr(&mut self, e: &Expr) -> Result<Ty, CheckError> {
        match e {
            Expr::Num(v, unit, is_int, ln) => {
                if *is_int && unit.is_empty() {
                    if *v > i32::MAX as f64 || *v < i32::MIN as f64 {
                        return Err(ce(*ln, "i32 literal out of range (overflow)"));
                    }
                    Ok(Ty::I32)
                } else { Ok(Ty::F64(unit.clone())) }
            }
            Expr::StrLit(_, _) => Ok(Ty::Str),
            Expr::Var(name, ln) => self.ty_of_var(name, *ln),
            Expr::Index(name, idx, ln) => {
                // joint[i]: literal index out of range = compile error (SPEC §9)
                let _ = self.ty_of_expr(idx)?;
                if let Expr::Num(v, u, _, _) = &**idx {
                    if u.is_empty() {
                        let iv = *v as i64;
                        let cnt = if self.is_joint(name) { self.robot.joints.len() } else { 0 };
                        if iv < 0 || (cnt > 0 && iv as usize >= cnt) {
                            return Err(ce(*ln, format!("index {iv} out of range for '{name}' (length {cnt})")));
                        }
                    }
                }
                // indexing a joint yields its (possibly missing?) value; treat as F64 unit
                if let Some(u) = joint_unit(self.robot, name) { return Ok(Ty::F64(u.into())); }
                if let Some(t) = self.vars.get(name) { return Ok(t.clone()); }
                Err(ce(*ln, format!("unknown indexed name '{name}'")))
            }
            Expr::Call(name, args, ln) => self.ty_of_call(name, args, *ln),
            Expr::Bin(op, l, r, ln) => self.ty_of_bin(op, l, r, *ln),
            // D79: `!` takes a bool and gives a bool. Mirror of the HIR rule.
            Expr::Not(x, ln) => match self.ty_of_expr(x)? {
                Ty::Bool => Ok(Ty::Bool),
                t => Err(ce(*ln, format!("`!` needs a bool operand, got {t:?}"))),
            },
        }
    }

    fn ty_of_var(&self, name: &str, ln: usize) -> Result<Ty, CheckError> {
        if let Some(t) = self.present.get(name) { return Ok(t.clone()); }
        if let Some(j) = name.strip_prefix("proposal_") {
            if joint_unit(self.robot, j).is_some() {
                return Ok(Ty::Missing); // outside present() it is Maybe-Missing
            }
            return Err(ce(ln, format!("'{name}': no such joint proposal")));
        }
        if let Some(t) = self.vars.get(name) { return Ok(t.clone()); }
        if self.is_sensor(name) { return Ok(Ty::Missing); }
        // D35.5: a bare joint name reads as its current guarded value,
        // which is Possibly-Missing until the first successful guard —
        // same rule as sensors/proposals (use only under present()).
        // Inside present(joint) the present map above narrows it to F64(unit).
        if let Some(u) = joint_unit(self.robot, name) { let _ = u; return Ok(Ty::Missing); }
        Err(ce(ln, format!("unknown variable '{name}'")))
    }

    fn ty_of_call(&mut self, name: &str, args: &[Expr], ln: usize) -> Result<Ty, CheckError> {
        match name {
            "__true" | "__false" => Ok(Ty::Bool),
            "sense" => {
                if self.mode != Mode::Reflex { return Err(ce(ln, "`sense` allowed only in reflex (SPEC §4)")); }
                if args.len() != 1 { return Err(ce(ln, "sense needs exactly 1 argument")); }
                match &args[0] {
                    Expr::Var(s, _) => {
                        if let Some(u) = sensor_unit(self.robot, s) {
                            // Inside a present(sense X) branch the sensor is known-present (SPEC §4)
                            if self.present.contains_key(s) {
                                return Ok(Ty::F64(u.into()));
                            }
                            Ok(Ty::Missing)
                        }
                        else { Err(ce(ln, format!("'`{s}` is not a declared sensor'"))) }
                    }
                    _ => Err(ce(ln, "sense argument must be a sensor name")),
                }
            }
            "present" => {
                if args.len() != 1 { return Err(ce(ln, "present needs exactly 1 argument")); }
                // present(sense X) / present(proposal_j) / present(var)
                match &args[0] {
                    Expr::Call(f, a2, _) if f == "sense" && a2.len() == 1 => {
                        let _ = self.ty_of_call("sense", a2, ln)?;
                        Ok(Ty::Bool)
                    }
                    // D91: present(<sensor>) is a sensor read (the branch
                    // sees its value), so it is allowed only where `sense` is.
                    Expr::Var(v, _) if self.is_sensor(v) && self.mode != Mode::Reflex => {
                        Err(ce(ln, format!("`present({v})` names sensor '{v}' and is allowed only in reflex, like `sense` (SPEC §4, D91)")))
                    }
                    Expr::Var(v, _) => {
                        if v.starts_with("proposal_") || self.is_sensor(v) || self.vars.contains_key(v) || self.is_joint(v) { Ok(Ty::Bool) }
                        else { Err(ce(ln, format!("present on unknown '{v}'"))) }
                    }
                    _ => Err(ce(ln, "present argument must be sense <sensor> or proposal_<joint>")),
                }
            }
            "ai" => Err(ce(ln, "`ai(...)` allowed only as `propose <joint> = ai(...)` in think (SPEC §6)")),
            // B70: read-only observation of the cumulative overrun counter.
            // Returns i32; takes no arguments (fail-closed otherwise). Writes nothing.
            "overruns" => {
                if !args.is_empty() { return Err(ce(ln, "overruns takes no arguments")); }
                Ok(Ty::I32)
            }
            // B67: read-only observation of the last guard outcome for a joint.
            // Returns Bool; argument must be a declared joint name (fail-closed
            // compile error otherwise). Writes nothing.
            "guarded_ok" => {
                if args.len() != 1 { return Err(ce(ln, "guarded_ok needs exactly 1 argument (a joint name)")); }
                match &args[0] {
                    Expr::Var(j, _) if self.is_joint(j) => Ok(Ty::Bool),
                    Expr::Var(j, _) => Err(ce(ln, format!("'{j}' is not a joint"))),
                    _ => Err(ce(ln, "guarded_ok argument must be a joint name")),
                }
            }
            "guard" => {
                if args.len() != 2 { return Err(ce(ln, "guard needs (value, joint)")); }
                let vt = self.ty_of_expr(&args[0])?;
                let jt = match &args[1] {
                    Expr::Var(j, _) => j.clone(),
                    _ => return Err(ce(ln, "guard second argument must be a joint name")),
                };
                let ju = match joint_unit(self.robot, &jt) {
                    Some(u) => u.to_string(),
                    None => return Err(ce(ln, format!("'{jt}' is not a joint"))),
                };
                match &vt {
                    Ty::Untrusted(_, _) => Err(ce(ln, "guard cannot take Untrusted directly: use unwrap_untrusted first (SPEC §6)")),
                    Ty::Guarded(_, _) => Err(ce(ln, "value already guarded")),
                    Ty::Missing => Err(ce(ln, "guard cannot take a possibly-Missing value: check present() first")),
                    Ty::F64(u) => {
                        if *u != ju { return Err(ce(ln, format!("unit mismatch: value is {u:?} but joint '{jt}' is {ju:?}"))); }
                        Ok(Ty::Guarded(jt.clone(), ju))
                    }
                    Ty::F64P(u, origin) => {
                        // B10: an unwrapped proposal keeps its source joint.
                        // guard(x, K) is a compile error when x came from
                        // proposal_<J> with J != K (same unit included).
                        if origin != "*" && origin != &jt && jt != *origin {
                            return Err(ce(ln, format!("proposal for joint '{origin}' cannot drive joint '{jt}': guard(x, {jt}) needs a value from proposal_{jt} or an ordinary {ju:?} value")));
                        }
                        if *u != ju { return Err(ce(ln, format!("unit mismatch: value is {u:?} but joint '{jt}' is {ju:?}"))); }
                        Ok(Ty::Guarded(jt.clone(), ju))
                    }
                    Ty::I32 => {
                        // dimensionless int to a dimensionless joint does not exist in v0.1 (units required)
                        Err(ce(ln, "guard value must have the joint's unit (got dimensionless i32)"))
                    }
                    _ => Err(ce(ln, format!("guard value has wrong type {:?}", vt))),
                }
            }
            "unwrap_untrusted" => {
                // B44 (red-team a2 breach): unwrap_untrusted is forbidden
                // inside user-fn bodies entirely. A fn returning
                // unwrap_untrusted(proposal_j) mints a plain declared-type
                // value whose provenance is erased at the `->` boundary,
                // laundering proposal_j into guard(..., K) — the mirror
                // image of B11 (F64P must not ENTER a fn by argument).
                // The only legal unwrap site is reflex (inside present);
                // present-narrowing is never active in Mode::Fn, so
                // unwrap there was already always an error via Missing,
                // except when the result fed `return` and B12's
                // Unknown-wildcard let the declared type stand in.
                if self.mode == Mode::Fn {
                    return Err(ce(ln, "`unwrap_untrusted` is not allowed inside a user fn: proposals must be unwrapped in reflex inside present(...) (provenance cannot cross a fn boundary; SPEC §6)"));
                }
                if args.len() != 1 { return Err(ce(ln, "unwrap_untrusted needs 1 argument")); }
                let at = self.ty_of_expr(&args[0])?;
                // proposal var outside present: Missing wrapping Untrusted — allow only if it names a proposal
                let is_proposal = matches!(&args[0], Expr::Var(v, _) if v.starts_with("proposal_"));
                match at {
                    Ty::Untrusted(j, u) if !j.is_empty() => Ok(Ty::F64P(u, j)),
                    Ty::Missing if is_proposal => Err(ce(ln, "proposal may be Missing: use inside present(...) first")),
                    _ => Err(ce(ln, "unwrap_untrusted expects Untrusted<T> (from a present proposal)")),
                }
            }
            // D35.3: read-only finiteness probe. false for NaN and +/-inf,
            // true for every finite f64 (any unit) and every i32. Never a
            // path around guard: the set site still requires guard(...).
            "isfinite" => {
                if args.len() != 1 { return Err(ce(ln, "isfinite needs exactly 1 argument")); }
                let at = self.ty_of_expr(&args[0])?;
                match at {
                    Ty::F64(_) | Ty::F64P(_, _) | Ty::I32 => Ok(Ty::Bool),
                    _ => Err(ce(ln, format!("isfinite expects a numeric value, got {at:?}"))),
                }
            }
            // D35.4: the ONLY deg<->rad / mm<->m conversions. Exact source
            // unit required; the result carries the target unit.
            "to_rad" | "to_deg" | "to_m" | "to_mm" => {
                if args.len() != 1 { return Err(ce(ln, format!("{name} needs exactly 1 argument"))); }
                let (src_u, dst_u) = match name {
                    "to_rad" => ("deg", "rad"),
                    "to_deg" => ("rad", "deg"),
                    "to_m" => ("mm", "m"),
                    _ => ("m", "mm"),
                };
                let at = self.ty_of_expr(&args[0])?;
                match at {
                    Ty::F64(u) if u == src_u => Ok(Ty::F64(dst_u.into())),
                    _ => Err(ce(ln, format!("{name} expects a {src_u} value, got {at:?} [hint: {name}(x) converts only {src_u} to {dst_u}; convert the value to {src_u} first (SPEC section 3, D35)]"))),
                }
            }
            "to_int" => {
                if args.len() != 1 { return Err(ce(ln, "to_int needs 1 argument")); }
                let at = self.ty_of_expr(&args[0])?;
                match at { Ty::F64(u) if u.is_empty() => Ok(Ty::I32), _ => Err(ce(ln, "to_int expects dimensionless f64")) }
            }
            "print" => {
                if args.is_empty() { return Err(ce(ln, "print needs at least 1 argument")); }
                for a in args { let _ = self.ty_of_expr(a)?; }
                Ok(Ty::Unknown)
            }
            other => {
                // user fn? (B11 call-site check: an argument must fit the
                // callee's DECLARED parameter type. In particular an
                // F64P proposal value (same unit included) is rejected
                // here — parameters carry no provenance, so accepting it
                // would launder proposal_<J> into a plain value that can
                // guard() for a different joint K. Unknown annotations
                // stay unchecked (the value still faces guard Unknown
                // fail-closed inside the body).
                if let Some(f) = self.robot.fns.iter().find(|f| f.name == other) {
                    if args.len() != f.params.len() {
                        return Err(ce(ln, format!("call to '{other}' needs {} argument(s), got {}", f.params.len(), args.len())));
                    }
                    for (i, a) in args.iter().enumerate() {
                        let at = self.ty_of_expr(a)?;
                        let want = ty_of_annotation(f.param_tys.get(i).map(|s| s.as_str()).unwrap_or(""));
                        match (&want, &at) {
                            (Ty::Unknown, _) => {}
                            (Ty::F64P(_, _), _) => return Err(ce(ln, format!("call to '{other}': argument {} has wrapper type {:?} (B11)", i + 1, at))),
                            (_, Ty::F64P(u, origin)) => {
                                if matches!(&want, Ty::F64(wu) if wu == u) {
                                    return Err(ce(ln, format!("call to '{other}': argument {} is an unwrapped proposal for '{origin}' — proposal values cannot enter a user fn (provenance would be lost; SPEC §6) [hint: inline the scaling at the guard site instead, e.g. guard(raw * 2.0, {origin}); or pass a plain value and apply the fn to ordinary data]", i + 1)));
                                }
                                return Err(ce(ln, format!("call to '{other}': argument {} does not match declared type {:?}, got {:?}", i + 1, want, at)));
                            }
                            _ => {
                                if want != at {
                                    return Err(ce(ln, format!("call to '{other}': argument {} does not match declared type {:?}, got {:?}", i + 1, want, at)));
                                }
                            }
                        }
                    }
                    // B12: the call result carries the DECLARED return
                    // type (already verified against every `return` in
                    // the body above), so guard(ident(...), j) decides
                    // by unit instead of dying as Unknown. Undeclared
                    // (`->` absent) stays Unknown -> fail-closed.
                    return Ok(ty_of_annotation(&f.ret));
                }
                Err(ce(ln, format!("unknown call '{other}'")))
            }
        }
    }

    fn ty_of_bin(&mut self, op: &str, l: &Expr, r: &Expr, ln: usize) -> Result<Ty, CheckError> {
        let lt = self.ty_of_expr(l)?;
        let rt = self.ty_of_expr(r)?;
        // Untrusted/Guarded/Missing in arithmetic: errors (SPEC §6/§4)
        for (t, what) in [(&lt, "left"), (&rt, "right")] {
            match t {
                Ty::Untrusted(_, _) => return Err(ce(ln, format!("Untrusted value on {what} of '{op}': unwrap with unwrap_untrusted inside present() first"))),
                Ty::Guarded(_, _) => return Err(ce(ln, format!("Guarded value on {what} of '{op}': guarded values go only to set"))),
                Ty::Missing => return Err(ce(ln, format!("possibly-Missing value on {what} of '{op}': check present() first"))),
                _ => {}
            }
        }
        match op {
            "+" | "-" => {
                // B10 provenance arithmetic: F64P(unit, origin) +/- a plain
                // same-unit value keeps the origin; mixing two different
                // proposal origins is rejected; result of two ordinary
                // F64 stays F64 (no provenance to carry).
                fn unit_of(t: &Ty) -> Option<&str> { match t { Ty::F64(u) => Some(u.as_str()), Ty::F64P(u, _) => Some(u.as_str()), _ => None } }
                fn origin_of(t: &Ty) -> Option<&str> { match t { Ty::F64P(_, o) => Some(o.as_str()), _ => None } }
                match (&lt, &rt) {
                    (Ty::I32, Ty::I32) => Ok(Ty::I32),
                    _ => {
                        let (Some(a), Some(b)) = (unit_of(&lt), unit_of(&rt)) else {
                            return Err(ce(ln, format!("'{}' needs matching numeric operands, got {:?} and {:?}", op, lt, rt)));
                        };
                        if a != b { return Err(ce(ln, format!("unit mismatch in '{op}': {a:?} vs {b:?}"))); }
                        match (origin_of(&lt), origin_of(&rt)) {
                            (Some(o), None) | (None, Some(o)) => Ok(Ty::F64P(a.to_string(), o.to_string())),
                            (Some(o1), Some(o2)) if o1 == o2 => Ok(Ty::F64P(a.to_string(), o1.to_string())),
                            (Some(o1), Some(o2)) => Err(ce(ln, format!("cannot mix proposals for '{o1}' and '{o2}' in '{op}': origins differ"))),
                            (None, None) => Ok(Ty::F64(a.to_string())),
                        }
                    }
                }
            }
            "*" => {
                // K-02/D24: a proposal value scaled by a dimensionless factor
                // keeps its origin; proposal x proposal (any origin) or a
                // physical-quantity factor stays rejected.
                fn is_dimless(t: &Ty) -> bool { matches!(t, Ty::F64(u) if u.is_empty()) }
                fn mul_unit(a: &str, b: &str) -> Result<String, String> {
                    if a.is_empty() { return Ok(b.to_string()); }
                    if b.is_empty() { return Ok(a.to_string()); }
                    if (a == "N" && b == "m") || (a == "m" && b == "N") { return Ok("J".into()); }
                    if (a == "m/s" && b == "s") || (a == "s" && b == "m/s") { return Ok("m".into()); }
                    if (a == "rad/s" && b == "s") || (a == "s" && b == "rad/s") { return Ok("rad".into()); }
                    if (a == "kg" && b == "m/s2") || (a == "m/s2" && b == "kg") { return Ok("N".into()); }
                    // D29: second-order rates mirror m/s x s = m
                    if (a == "m/s2" && b == "s") || (a == "s" && b == "m/s2") { return Ok("m/s".into()); }
                    if (a == "rad/s2" && b == "s") || (a == "s" && b == "rad/s2") { return Ok("rad/s".into()); }
                    // D27 (M3 unseen exam set1): mass-flow style rates —
                    // length denominators mirror the m/s, rad/s rules.
                    if (a == "kg/s" && b == "s") || (a == "s" && b == "kg/s") { return Ok("kg".into()); }
                    if (a == "N/s" && b == "s") || (a == "s" && b == "N/s") { return Ok("N".into()); }
                    Err(format!("'*' dimension error (SPEC §3 v0.2): {a:?} × {b:?} is not a physical product"))
                }
                fn f64p_of(t: &Ty) -> Option<(&str, &str)> {
                    match t { Ty::F64P(u, o) => Some((u.as_str(), o.as_str())), _ => None }
                }
                match (&lt, &rt) {
                    _ if f64p_of(&lt).is_some() && f64p_of(&rt).is_some() => {
                        Err(ce(ln, "'*' cannot multiply two proposal values (SPEC §6/D24)"))
                    }
                    _ if let Some((u, o)) = f64p_of(&lt).or_else(|| f64p_of(&rt)) => {
                        let other = if f64p_of(&lt).is_some() { &rt } else { &lt };
                        let u = u.to_string(); let o = o.to_string();
                        if is_dimless(other) || matches!(other, Ty::I32) { Ok(Ty::F64P(u, o)) }
                        else { Err(ce(ln, format!("proposal value may only be scaled by a dimensionless factor (SPEC §6/D24), got {:?}", other))) }
                    }
                    (Ty::F64(a), Ty::F64(b)) => match mul_unit(a, b) { Ok(u) => Ok(Ty::F64(u)), Err(m) => Err(ce(ln, m)) },
                    (Ty::I32, Ty::I32) => Ok(Ty::I32),
                    (Ty::F64(a), Ty::I32) => Ok(Ty::F64(a.clone())),
                    (Ty::I32, Ty::F64(b)) => Ok(Ty::F64(b.clone())),
                    _ => Err(ce(ln, format!("'*' operand types {:?} and {:?}", lt, rt))),
                }
            }
            "/" => {
                // literal zero divisor: compile error (SPEC §3)
                if let Expr::Num(0.0, _, _, _) = r {
                    return Err(ce(ln, "division by literal zero"));
                }
                // K-02/D24: proposal / dimensionless keeps origin; proposal /
                // proposal and dimensionless / proposal stay rejected.
                fn f64p_of(t: &Ty) -> Option<(&str, &str)> {
                    match t { Ty::F64P(u, o) => Some((u.as_str(), o.as_str())), _ => None }
                }
                if let Some((u, o)) = f64p_of(&lt) {
                    let dimless = matches!(&rt, Ty::F64(w) if w.is_empty()) || matches!(rt, Ty::I32);
                    if dimless { return Ok(Ty::F64P(u.to_string(), o.to_string())); }
                    return Err(ce(ln, format!("proposal value may only be divided by a dimensionless factor (SPEC §6/D24), got {:?}", rt)));
                }
                if f64p_of(&rt).is_some() {
                    return Err(ce(ln, "'/' cannot divide by a proposal value (SPEC §6/D24)"));
                }
                match (&lt, &rt) {
                    // Unit rule table: one row per rule so each can be reviewed against its decision; some rows share a result.
                    #[allow(clippy::if_same_then_else)]
                    (Ty::F64(a), Ty::F64(b)) => {
                        if a.is_empty() && !b.is_empty() { Err(ce(ln, format!("dimensionless ÷ {b:?} not allowed"))) }
                        else if b == "s" && (a == "m" || a == "rad") { Ok(Ty::F64(format!("{a}/s"))) }
                        // D27: X/s and X/(Y/s)->s÷... same family as m/s above
                        else if b == "s" && (a == "kg" || a == "N") { Ok(Ty::F64(format!("{a}/s"))) }
                        // D29: (m/s)/s = m/s2, (rad/s)/s = rad/s2
                        else if a == "m/s" && b == "s" { Ok(Ty::F64("m/s2".into())) }
                        else if a == "rad/s" && b == "s" { Ok(Ty::F64("rad/s2".into())) }
                        else if a == "kg" && b == "kg/s" { Ok(Ty::F64("s".into())) }
                        // D32: X / (X/Y) = Y for the same-base rate pairs
                        else if a == "m" && b == "m/s" { Ok(Ty::F64("s".into())) }
                        else if a == "rad" && b == "rad/s" { Ok(Ty::F64("s".into())) }
                        else if a == "m/s" && b == "m/s2" { Ok(Ty::F64("s".into())) }
                        else if a == "rad/s" && b == "rad/s2" { Ok(Ty::F64("s".into())) }
                        else if a == "N" && b == "N/s" { Ok(Ty::F64("s".into())) }
                        else if a == "J" && b == "m" { Ok(Ty::F64("N".into())) }
                        else if a == "J" && b == "N" { Ok(Ty::F64("m".into())) }
                        // B87 (D20): a = F/m  (N ÷ kg = m/s2), m = F/a
                        else if a == "N" && b == "kg" { Ok(Ty::F64("m/s2".into())) }
                        else if a == "N" && b == "m/s2" { Ok(Ty::F64("kg".into())) }
                        else if a == b { Ok(Ty::F64(String::new())) }
                        else if b.is_empty() { Ok(Ty::F64(a.clone())) }
                        else { Err(ce(ln, format!("division {a:?} ÷ {b:?} not allowed"))) }
                    }
                    (Ty::I32, Ty::I32) => Ok(Ty::I32),
                    (Ty::F64(a), Ty::I32) if a.is_empty() => Ok(Ty::F64(String::new())),
                    _ => Err(ce(ln, format!("'/' operand types {:?} and {:?}", lt, rt))),
                }
            }
            ">" | "<" | ">=" | "<=" | "==" | "!=" => {
                // D35.2: an unwrapped proposal (F64P) may be COMPARED with an
                // ordinary same-unit value (and with a same-origin proposal)
                // so authors can range-check before guard. Comparison yields
                // bool only — it cannot launder provenance into a motor
                // command; guard at the set site still decides (D35).
                fn num_unit(t: &Ty) -> Option<(&str, Option<&str>)> {
                    match t {
                        Ty::F64(u) => Some((u.as_str(), None)),
                        Ty::F64P(u, o) => Some((u.as_str(), Some(o.as_str()))),
                        _ => None,
                    }
                }
                match (&lt, &rt) {
                    (Ty::F64(a), Ty::F64(b)) if a == b => Ok(Ty::Bool),
                    (Ty::I32, Ty::I32) => Ok(Ty::Bool),
                    (Ty::Bool, Ty::Bool) => Ok(Ty::Bool),
                    _ => {
                        let ok = match (num_unit(&lt), num_unit(&rt)) {
                            (Some((ua, oa)), Some((ub, ob))) if ua == ub => match (oa, ob) {
                                (Some(_), None) | (None, Some(_)) => true,
                                (Some(x), Some(y)) => x == y,
                                (None, None) => true,
                            },
                            _ => false,
                        };
                        if ok {
                            Ok(Ty::Bool)
                        } else if num_unit(&lt).is_some() && num_unit(&rt).is_some() {
                            Err(ce(ln, format!("comparison '{op}' needs matching types, got {lt:?} and {rt:?} [hint: convert with to_rad/to_m/to_deg/to_mm so both sides carry the same unit, and compare a proposal only against its own joint's values (SPEC section 3/6, D35)]")))
                        } else {
                            Err(ce(ln, format!("comparison '{op}' needs matching types, got {lt:?} and {rt:?} [hint: compare only values of the same type and unit, e.g. raw > 0.5rad (SPEC section 3, D35)]")))
                        }
                    }
                }
            }
            "&&" | "||" => Ok(Ty::Bool),
            _ => Err(ce(ln, format!("unknown operator '{op}'"))),
        }
    }

    fn check_block(&mut self, body: &[Stmt]) -> Result<(), CheckError> {
        for s in body { self.check_stmt(s)?; }
        Ok(())
    }

    fn check_stmt(&mut self, s: &Stmt) -> Result<(), CheckError> {
        match s {
            Stmt::Deadline(_, _) => Ok(()),
            Stmt::Break => Ok(()),
            Stmt::Let(name, e, ln) => {
                let t = self.ty_of_expr(e)?;
                // Binding a possibly-Missing value without a present() check is a
                // compile error (SPEC §4/§9). Inside a present(...) branch, sense/
                // proposal narrow to a concrete type, so they never reach here as Missing.
                if matches!(t, Ty::Missing) {
                    return Err(ce(*ln, "binding a possibly-Missing value without present() check (SPEC §4)"));
                }
                self.vars.insert(name.clone(), t);
                Ok(())
            }
            Stmt::Assign(name, e, ln) => {
                let t = self.ty_of_expr(e)?;
                if let Some(old) = self.vars.get(name).cloned() {
                    // B9: assignment must keep type AND unit. This covers
                    // straight-line, if-body and for-body alike because
                    // check_block mutates this one env (for-loop vars sit
                    // in it as I32, so overwriting a loop var with a
                    // non-i32 changes the type and is rejected here).
                    // Unknown stays a wildcard in both directions (user-fn
                    // results / untyped params are re-checked at `set`).
                    if old != t && old != Ty::Unknown && t != Ty::Unknown {
                        return Err(ce(*ln, format!("assignment changes type of '{name}': was {old:?}, new {t:?} (types and units are fixed at first binding)")));
                    }
                    self.vars.insert(name.clone(), t);
                } else if self.present.contains_key(name) {
                    self.vars.insert(name.clone(), t);
                } else {
                    return Err(ce(*ln, format!("assignment to undeclared '{name}'")));
                }
                Ok(())
            }
            Stmt::SetMotor(joint, e, ln) => {
                if self.mode == Mode::Think {
                    return Err(ce(*ln, "think cannot `set` a motor (SPEC §5/§6)"));
                }
                if !self.is_joint(joint) { return Err(ce(*ln, format!("'{joint}' is not a joint"))); }
                let t = self.ty_of_expr(e)?;
                match t {
                    Ty::Guarded(gj, gu) => {
                        if gj != *joint {
                            return Err(ce(*ln, format!("guarded value for joint '{gj}' cannot set joint '{joint}': guard(x, {gj}) may only feed `set {gj}`")));
                        }
                        let ju = joint_unit(self.robot, joint).unwrap();
                        if gu != ju { return Err(ce(*ln, format!("guarded unit {gu:?} does not match joint '{joint}' unit {ju:?}"))); }
                        Ok(())
                    }
                    Ty::Untrusted(_, _) => Err(ce(*ln, "cannot set motor from Untrusted: go through propose -> present -> unwrap_untrusted -> guard (SPEC §6)")),
                    Ty::F64P(_, _) => Err(ce(*ln, "unwrapped proposal value must go through guard(..., {:?}) for its joint".replace("{:?}", joint))),
                    _ => Err(ce(*ln, format!("set needs Guarded<T> from guard(...), got {:?}", t))),
                }
            }
            Stmt::Propose(joint, _text, ln) => {
                if self.mode != Mode::Think {
                    return Err(ce(*ln, "`propose` allowed only in think (SPEC §6)"));
                }
                if !self.is_joint(joint) { return Err(ce(*ln, format!("propose target '{joint}' is not a joint"))); }
                Ok(())
            }
            Stmt::If(cond, then, els, _) => {
                let _ = self.ty_of_expr(cond)?;
                // present(x) in cond makes x known-present in then-branch (SPEC §4/§6)
                let mut added: Vec<String> = Vec::new();
                if let Expr::Call(f, a, _) = cond {
                    if f == "present" && a.len() == 1 {
                        if let Some(name) = present_target(a[0].clone(), self) {
                            if let Some(inner) = inner_ty_of_present_target(&name, self) {
                                self.present.insert(name.clone(), inner);
                                added.push(name);
                            }
                        }
                    }
                }
                let r1 = self.check_block(then);
                for n in &added { self.present.remove(n); }
                r1?;
                self.check_block(els)
            }
            Stmt::For(var, _start, _n, body, _) => {
                self.vars.insert(var.clone(), Ty::I32);
                let r = self.check_block(body);
                self.vars.remove(var);
                r
            }
            Stmt::While(_, _, ln) => Err(ce(*ln, "`while` without a bound is a compile error in v0.1; use `for i in 0..<N>` (SPEC §7)")),
            Stmt::Return(e) => {
                // B12: inside a user fn (or reflex/think) the returned
                // type must match the DECLARED return type exactly —
                // a body must not lie (`fn liar(x: m) -> rad { return x }`
                // is a compile error here, not a laundered rad downstream).
                // Unknown on either side stays unchecked (guard/set-site
                // still sees Unknown and rejects fail-closed). F64P
                // proposal values are rejected by a plain F64/Others
                // declared type because they are not == to it.
                let t = self.ty_of_expr(e)?;
                if let Some(want) = &self.ret_ty {
                    if *want != Ty::Unknown && t != Ty::Unknown && *want != t {
                        let ln = expr_line(e);
                        return Err(ce(ln, format!("return type mismatch: declared {:?}, got {:?} (B12: return must match the declared `->` type)", want, t)));
                    }
                }
                Ok(())
            }
            Stmt::Print(es) => {
                // D35.5: printing a possibly-Missing value bare is a compile
                // error (it used to print the word Missing and look like a
                // real answer); gate it with present(...) like every use.
                for e in es {
                    let at = self.ty_of_expr(e)?;
                    if matches!(at, Ty::Missing) {
                        let ln = expr_line(e);
                        return Err(ce(ln, "cannot print a possibly-Missing value: check present(...) first, e.g. if present(shoulder) { print(shoulder) } else { print(\"UNSET\") } (SPEC section 4/6, D35)"));
                    }
                }
                Ok(())
            }
            Stmt::ExprStmt(e) => { let _ = self.ty_of_expr(e)?; Ok(()) }
        }
    }
}

fn present_target(e: Expr, ctx: &Ctx) -> Option<String> {
    match e {
        Expr::Call(f, a, _) if f == "sense" && a.len() == 1 => {
            if let Expr::Var(v, _) = &a[0] { return Some(v.clone()); }
            None
        }
        Expr::Var(v, _) => {
            let _ = ctx;
            Some(v)
        }
        _ => None,
    }
}
fn inner_ty_of_present_target(name: &str, ctx: &Ctx) -> Option<Ty> {
    if let Some(j) = name.strip_prefix("proposal_") {
        if let Some(u) = joint_unit(ctx.robot, j) { return Some(Ty::Untrusted(j.to_string(), u.into())); }
        return None;
    }
    if let Some(u) = sensor_unit(ctx.robot, name) { return Some(Ty::F64(u.into())); }
    // D35.5/D38.2: present(<joint>) narrows a bare joint read to its
    // current value WITH the joint as origin (F64P), so a readback can
    // only guard its own joint at compile time. Plain-origin readbacks
    // stay legal for their own joint; cross-joint use is rejected by
    // the F64P guard rule below (origin must equal target joint).
    if let Some(u) = joint_unit(ctx.robot, name) { return Some(Ty::F64(u.into())); }
    ctx.vars.get(name).cloned()
}

/// D72: under `hold: zero` a reject, trap or missing-sensor round sets
/// every joint without `ratelimits` to 0 (D39). If 0 is outside such a
/// joint's limits, that 0 would be a motor command outside the limits,
/// so the configuration is refused at compile time. Ratelimited joints
/// keep their last guarded value and are not affected. Shared by the AST
/// checker and the HIR gate so both give the same verdict and message.
pub fn hold_zero_violation(joint: &str, lo: f64, hi: f64, unit: &str, ratelimited: bool) -> Option<String> {
    if ratelimited || (lo <= 0.0 && 0.0 <= hi) {
        return None;
    }
    Some(format!(
        "hold: zero would command joint '{joint}' to 0{unit} on a reject, trap or missing sensor, outside its limits {lo}{unit}..{hi}{unit} (D72); use hold: keep, or add ratelimits for '{joint}' so it keeps its last guarded value"
    ))
}

/// Why a speed joint has a value from which HUN may not set it to 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum NoStop {
    /// 0 is outside its limits.
    Limits,
    /// The step to 0 is past its rate cap (D39).
    Ratelimit,
}

/// D86, D103: whether 0 is a legal command for a joint from every value it
/// can have; `None` when it is. A joint's value is a seed, a command that
/// passed guard, or 0, so it is always inside `lo..hi`, and the longest step
/// to 0 starts at the end farther from 0. When both causes apply, the limits
/// are reported. A cap or a limit that is not a number gives a cause too.
pub(crate) fn no_stop(lo: f64, hi: f64, cap: Option<f64>) -> Option<NoStop> {
    if !(lo <= 0.0 && 0.0 <= hi) {
        return Some(NoStop::Limits);
    }
    let farthest = lo.abs().max(hi.abs());
    cap.filter(|&cap| !cap.is_finite() || past_rate_cap(farthest, cap)).map(|_| NoStop::Ratelimit)
}

/// D103: a `Session` sets a speed joint (a unit with `/s`, as in D86) to 0
/// when a round releases no command for it. A joint where that 0 could be
/// outside its limits, or a step past its rate cap (`cap`, if it has one), is
/// refused when a session program is loaded; one-shot paths do not set it and
/// do not ask. Shared by `session_gate`, the fast path and `policy`, so all
/// give the same verdict and message.
pub fn speed_stop_violation(joint: &str, lo: f64, hi: f64, unit: &str, cap: Option<f64>) -> Option<String> {
    if !unit.contains("/s") {
        return None;
    }
    let (cause, advice) = match (no_stop(lo, hi, cap)?, cap) {
        (NoStop::Ratelimit, Some(cap)) => {
            let from = if -lo > hi { lo } else { hi };
            (
                format!("its ratelimit {cap}{unit} is too small for one step to 0 from {from}{unit}"),
                format!("use a ratelimit of at least {}{unit}, or remove it and let the drive limit acceleration", from.abs()),
            )
        }
        _ => ("0 is outside its limits".to_string(), "use limits that contain 0".to_string()),
    };
    Some(format!(
        "joint '{joint}' is in {unit} and HUN could not set it to 0 when a round releases no command for it, because {cause} (D103); {advice}"
    ))
}

/// D98: a `ratelimits` cap is written in the joint's own unit and is the
/// most the joint may move in one control round (SPEC §6). Before D98 the
/// joint's unit with `/s` after it was also accepted, so `a: 2.0rad/s`
/// compiled and meant 2.0 rad per round, not per second (audit A-15).
/// A cap with a time unit is now refused with advice on how to write it.
/// Shared by the AST checker, the HIR gate and `transpile`, so all three
/// give the same verdict and message. `None` when the unit is the joint's.
pub fn ratelimit_unit_violation(joint: &str, cap: f64, cap_unit: &str, joint_unit: &str) -> Option<String> {
    if cap_unit == joint_unit {
        return None;
    }
    // The spellings of "the joint's unit per second": `rad` -> `rad/s`, and
    // for a speed joint `m/s` -> `m/s2` (D29 writes (m/s)/s as m/s2).
    let per_second = cap_unit == format!("{joint_unit}/s")
        || (joint_unit.ends_with("/s") && cap_unit == format!("{joint_unit}2"));
    if per_second {
        // Show the number only when it is a valid cap; a bad number gets
        // its own "must be > 0" error once the unit is fixed.
        let shown = if cap.is_finite() && cap > 0.0 { cap.to_string() } else { "<cap>".to_string() };
        Some(format!(
            "ratelimit for '{joint}': {cap}{cap_unit} reads as a rate per second, but a ratelimits cap is how far the joint may move per round, in its own unit {joint_unit:?} (SPEC §6, D98). For a per-round cap write `{joint}: {shown}{joint_unit}`, and use `min_period:` to bound how often rounds run (the fastest the joint can then move is the cap divided by min_period)"
        ))
    } else {
        Some(format!("ratelimit for '{joint}': unit {cap_unit:?} does not match joint unit {joint_unit:?}"))
    }
}

/// D84: both bounds of a `limits` row must be finite. Before D84 only
/// `lo < hi` was checked, so `-infrad..infrad` (or `1e309rad`, which the
/// lexer reads as infinity) compiled and `guard` accepted every finite
/// value: a joint with no limits, which SPEC §2 makes a compile error.
/// NaN is left to the `lo must be < hi` check, which already refuses it,
/// so its message does not change. `None` when both bounds are finite.
pub fn limits_finite_violation(joint: &str, lo: f64, hi: f64) -> Option<String> {
    if lo.is_infinite() || hi.is_infinite() {
        Some(format!("limits for '{joint}': lo and hi must be finite numbers, got {lo}..{hi} (SPEC §2, D84). Give the joint's real travel range"))
    } else {
        None
    }
}

/// D81: a robot has exactly one reflex. Before D81 every reflex after the
/// first compiled and never ran. `None` when `n <= 1` (zero is reported
/// separately as "needs at least one reflex").
pub fn reflex_count_violation(n: usize) -> Option<String> {
    if n > 1 {
        Some(format!("robot has {n} reflexes; only one reflex is supported (SPEC §2, D81). Put every reflex check in one reflex, or move shared code into a fn it calls"))
    } else {
        None
    }
}

/// D81: a reflex takes no parameters (nothing would bind them; they used
/// to compile and then trap as unknown variables).
pub fn reflex_params_violation(name: &str) -> String {
    format!("reflex '{name}' must not have parameters (SPEC §2, D81); read inputs with sense(...) inside the reflex")
}

pub fn check_program(prog: &Program) -> Result<(), CheckError> {
    let r = &prog.robot;
    if r.joints.is_empty() { return Err(CheckError("robot needs at least one joint (SPEC §2)".into())); }
    if r.reflexes.is_empty() { return Err(CheckError("robot needs at least one reflex (SPEC §2)".into())); }
    // D81 parity with hir::effect_violations.
    if let Some(msg) = reflex_count_violation(r.reflexes.len()) { return Err(CheckError(msg)); }
    if let Some(f) = r.reflexes.iter().find(|f| !f.params.is_empty()) { return Err(CheckError(reflex_params_violation(&f.name))); }
    if r.thinks.len() != 1 { return Err(CheckError(format!("robot needs exactly one think, found {} (SPEC §2)", r.thinks.len()))); }
    // D80 parity with the parser: one name, one fn, none named like a builtin.
    for (i, f) in r.fns.iter().enumerate() {
        if let Some(first) = r.fns[..i].iter().find(|g| g.name == f.name) {
            return Err(CheckError(format!("line {}: duplicate fn '{}': already declared at line {} (D80: each fn needs its own name)", f.line, f.name, first.line)));
        }
        if crate::hir::BUILTIN_CALLS.contains(&f.name.as_str()) {
            return Err(CheckError(format!("line {}: fn '{}' uses the name of a builtin (D80)", f.line, f.name)));
        }
    }
    // duplicate joints/sensors
    for (i, (n, _)) in r.joints.iter().enumerate() {
        if r.joints[..i].iter().any(|(m, _)| m == n) { return Err(CheckError(format!("duplicate joint '{n}'"))); }
    }
    // limits complete + unit + lo<hi (B9: the declared limit unit must
    // match the joint's unit — a mismatched unit makes the numeric
    // range meaningless at the guard, so it is a compile error, never
    // a runtime reject downstream)
    for (n, ju) in &r.joints {
        match r.limits.iter().find(|(m, _, _, _)| m == n) {
            None => return Err(CheckError(format!("missing limits for joint '{n}' (SPEC §2)"))),
            Some((_, lo, hi, lu)) => {
                if lu != ju {
                    return Err(CheckError(format!("limits for joint '{n}': unit {lu:?} does not match joint unit {ju:?}")));
                }
                if lo >= hi { return Err(CheckError(format!("limits for '{n}': lo must be < hi"))); }
                if let Some(msg) = limits_finite_violation(n, *lo, *hi) { return Err(CheckError(msg)); }
            }
        }
    }
    for (n, _, _, _) in &r.limits {
        if joint_unit(r, n).is_none() { return Err(CheckError(format!("limits for unknown joint '{n}'"))); }
    }
    // opt-in rate caps: known joint, finite, > 0, unit == joint unit
    for (n, v, ru) in &r.ratelimits {
        let ju = match joint_unit(r, n) {
            Some(u) => u,
            None => return Err(CheckError(format!("ratelimit for unknown joint '{n}'"))),
        };
        if let Some(msg) = ratelimit_unit_violation(n, *v, ru, ju) { return Err(CheckError(msg)); }
        if !v.is_finite() || *v <= 0.0 { return Err(CheckError(format!("ratelimit for '{n}': must be > 0"))); }
        if r.ratelimits.iter().filter(|(m, _, _)| m == n).count() > 1 { return Err(CheckError(format!("duplicate ratelimit for joint '{n}'"))); }
    }
    // D72: hold: zero must never command a motor outside its limits.
    if r.hold_zero {
        for (n, _) in &r.joints {
            if let Some((_, lo, hi, lu)) = r.limits.iter().find(|(m, _, _, _)| m == n) {
                let ratelimited = r.ratelimits.iter().any(|(m, _, _)| m == n);
                if let Some(msg) = hold_zero_violation(n, *lo, *hi, lu, ratelimited) {
                    return Err(CheckError(msg));
                }
            }
        }
    }
    // functions (no deadline required, but body checked in Fn mode)
    // B11: seed parameters with their DECLARED types (was: all Unknown,
    // which made guard(x, ...) fail-closed-reject even correct-unit
    // calls and left HIR unable to decide the set-site). Unannotated
    // params stay Unknown -> guard still rejects them (fail-closed).
    for f in &r.fns {
        let mut ctx = Ctx { robot: r, mode: Mode::Fn, vars: HashMap::new(), present: HashMap::new(), ret_ty: Some(ty_of_annotation(&f.ret)) };
        for (i, p) in f.params.iter().enumerate() {
            let t = ty_of_annotation(f.param_tys.get(i).map(|s| s.as_str()).unwrap_or(""));
            ctx.vars.insert(p.clone(), t);
        }
        ctx.check_block(&f.body)?;
    }
    for f in &r.reflexes {
        let mut ctx = Ctx { robot: r, mode: Mode::Reflex, vars: HashMap::new(), present: HashMap::new(), ret_ty: Some(ty_of_annotation(&f.ret)) };
        ctx.check_block(&f.body)?;
    }
    for f in &r.thinks {
        let mut ctx = Ctx { robot: r, mode: Mode::Think, vars: HashMap::new(), present: HashMap::new(), ret_ty: Some(ty_of_annotation(&f.ret)) };
        ctx.check_block(&f.body)?;
    }
    {
        let mut ctx = Ctx { robot: r, mode: Mode::Main, vars: HashMap::new(), present: HashMap::new(), ret_ty: None };
        ctx.check_block(&r.main_body)?;
    }
    Ok(())
}

// ---------------- Interpreter ----------------

/// The unit a value carries. Every unit the lexer and parser accept is one
/// of a fixed list, kept as a static string, so copying a value never copies
/// its unit to the heap. A unit outside that list (only possible for a
/// `Robot` built by hand, not parsed) is shared and freed with its last use.
#[derive(Clone)]
pub enum Unit {
    Fixed(&'static str),
    Other(Name),
}
impl std::ops::Deref for Unit {
    type Target = str;
    fn deref(&self) -> &str { match self { Unit::Fixed(s) => s, Unit::Other(s) => s } }
}
impl PartialEq for Unit {
    fn eq(&self, o: &Unit) -> bool { **self == **o }
}
impl PartialEq<str> for Unit {
    fn eq(&self, o: &str) -> bool { **self == *o }
}
impl PartialEq<&str> for Unit {
    fn eq(&self, o: &&str) -> bool { **self == **o }
}
// Debug prints the bare unit text, as the String it replaces did, so runtime
// error messages that format a `Val` with `{:?}` read the same as before.
impl std::fmt::Debug for Unit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { std::fmt::Debug::fmt(&**self, f) }
}
impl std::fmt::Display for Unit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { f.write_str(self) }
}
impl From<&str> for Unit {
    fn from(s: &str) -> Unit { unit_of(s) }
}
/// A joint name or AI origin, shared between values instead of copied.
pub type Name = std::sync::Arc<str>;
/// The unit for `s`: the static string for a unit in the lexer's list.
pub fn unit_of(s: &str) -> Unit {
    Unit::Fixed(match s {
        "" => "", "rad/s2" => "rad/s2", "rad/s" => "rad/s", "m/s2" => "m/s2", "m/s" => "m/s", "kg/s" => "kg/s",
        "N/s" => "N/s", "deg" => "deg", "rad" => "rad", "kg" => "kg", "mm" => "mm", "m" => "m", "s" => "s",
        "N" => "N", "J" => "J",
        other => return Unit::Other(Name::from(other)),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    F(f64, Unit), // value, unit ("" dimensionless)
    // D38.2: a value read back from a joint whose current command is
    // AI-sourced. Carries the AI source joint so guard() can reject it
    // for any other joint at runtime (compile-time types stay plain F64
    // for joint reads, so ordinary readbacks remain legal everywhere).
    FJ(f64, Unit, Name, u64), // value, unit, AI source joint, episode id (D38 B1b)
    I(i64),
    B(bool),
    Guarded(f64, Name, Unit), // value, joint, unit
    // The same, for a value that came from this joint's own AI proposal
    // (guard passes an AI value only for its own joint). The origin travels
    // with the value and reaches the motor only when `set` applies it (D69
    // review): a value guarded but never set must not change what the joint
    // reads back as. A separate variant keeps `Val` at 64 bytes; an extra
    // field made it 72 and the compiled hot loop about 6 times slower.
    GuardedAi(f64, Name, Unit),
    UntrustedVal(f64, Name, Unit), // value, source joint, unit
    Missing,
    Str(String),
}

/// Host-supplied answerer for `ai("...")` (ROADMAP #4 / D25).
///
/// The interpreter calls [`AiProvider::propose`] exactly once per executed
/// `propose <joint> = ai("<text>")` statement, with the target joint and the
/// literal prompt text. The returned value — whatever it is, finite or not,
/// in range or not — enters the program ONLY as an `UntrustedVal` proposal
/// for that joint (SPEC §6): it still needs `present` → `unwrap_untrusted`
/// → `guard` before it can move a motor. `None` means "no answer": the
/// proposal stays Missing (D17), never a silent 0.0. Implementations must
/// not panic; there is no channel here that writes motor state directly.
pub trait AiProvider {
    fn propose(&mut self, joint: &str, prompt: &str) -> Option<f64>;
}

impl<F: FnMut(&str, &str) -> Option<f64>> AiProvider for F {
    fn propose(&mut self, joint: &str, prompt: &str) -> Option<f64> {
        self(joint, prompt)
    }
}

/// D69: what happened to one joint since the last session step report.
/// The last event wins, except that a hold only marks joints it touched
/// (see `mark_hold`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum JointEvent {
    Commanded { from_ai: bool },
    Held(String),
    Rejected(String),
}

/// D88: most bytes a run (or one Session step) may print. Each line counts
/// its bytes plus one for the line break. Past it the program traps.
pub const PRINT_CAP_BYTES: usize = 1024 * 1024;
/// D88: the trap reason, shared with the transpiled binary.
pub const PRINT_CAP_TRAP: &str = "print output over 1 MiB in one run or step (D88)";

pub struct Interp<'a> {
    robot: &'a Robot,
    // D54: value of the `return` that produced Flow::Return, taken by the
    // user-fn call that is unwinding (a nested return carries it out).
    ret_val: Option<Val>,
    pub out: Vec<String>,
    // D88: bytes in `out` (each line plus one for its line break). The
    // cap is per run, and per step for a Session (see `clear_output`).
    out_bytes: usize,
    pub rejects: u64,
    pub overruns: u64,
    // D86: the same misses counted per side (overruns = their sum), and
    // the sides that missed since the buffer was last cleared (a Session
    // clears it every step; a one-shot run keeps it for the whole run).
    pub think_overruns: u64,
    pub reflex_overruns: u64,
    pub deadline_miss: Vec<String>,
    // The session rules, set by `SessionCore`: a late reflex round's
    // commands are dropped (D86), and a speed joint is set to 0 when a
    // round releases no command for it or traps (D103). The one-shot
    // paths simulate rounds and only count (as they ignore min_period).
    pub(crate) drop_late_reflex: bool,
    reflex_overrun_streak: u32, // R-ORI-1: consecutive reflex overruns (SPEC §5)
    pub proposals: HashMap<String, Val>, // joint -> UntrustedVal
    motors: HashMap<String, f64>,        // joint -> last guarded value (private: R-ORI-2)
    // D38.1: ratelimit anchor per joint = motor value at control-round
    // start (snapshot taken in run_round/run_main; see anchor_rates()).
    // Within a round the cap compares against the ANCHOR, so repeated
    // small steps cannot accumulate past the cap. Absent = no anchor yet
    // (first command free, unchanged).
    rate_anchor: HashMap<Name, f64>,
    // D38 B3: cumulative |travel| this round since anchor (successful
    // guarded moves only). Cap compares CUMULATIVE path travel, so
    // oscillating +-cap steps accumulate and stop, not just endpoints.
    rate_travel: HashMap<Name, f64>,
    // D38.2: AI origin of the value currently commanded to each joint
    // (joint -> source joint when the last successful guard carried an
    // unwrapped proposal; absent = ordinary). A readback of that value
    // is typed F64P(unit, origin) at compile time, so provenance sticks.
    motor_origin: HashMap<String, Name>,
    // Joint names as shared strings, in declaration order.
    jsyms: Vec<Name>,
    // The legacy `ai:<joint>` sensor key of each joint, in the same order.
    ai_keys: Vec<String>,
    // D99: the motors and their AI origins as they were released before
    // the current round started (taken in anchor_rates, at the start of
    // `main` and of every round). A trap puts the motors back to this
    // before it applies `hold`, so a trapping round releases none of its
    // new commands. None until the first round starts.
    released: Option<(HashMap<String, f64>, HashMap<String, Name>)>,
    // D38 B1b: (origin joint, value bits) of FJ readback/unwrapped values
    // that have already commanded via guard. Re-guarding the same FJ
    // value copy a second time (env reuse) must reject: one AI proposal
    // commands its joint at most once, copies included.
    spent_fj: std::collections::HashSet<(Name, u64)>,
    // D38 B1a: origins whose UntrustedVal has been consumed by an unwrap.
    // Any later unwrap of a copy (env alias) fails closed.
    consumed_untrusted: std::collections::HashSet<Name>,
    // D38 B1b: monotonically increasing episode stamps for FJ values.
    fj_seq: u64,
    // D68: the episode counter at the start of the current round. Any
    // AI value with an episode at or below it comes from an earlier
    // round and counts as spent, so `spent_fj` can be emptied each round
    // and stays bounded by one round's work.
    fj_round_base: u64,
    // B67: per-joint outcome of the most recent guard evaluation in this
    // run (true = approved, false = rejected). Read-only via guarded_ok().
    guard_last_ok: HashMap<Name, bool>,
    // D41: human-readable reason per guard reject this run (observability:
    // --json reject_reasons + text mode). Never affects guard decisions.
    pub reject_reasons: Vec<String>,
    // D41: joints successfully commanded in the current control round
    // (main counts as round zero; reset at each run_round/run_main).
    commanded_this_round: std::collections::HashMap<Name, bool>, // joint -> first command was AI-sourced (FJ)
    pub sensors: HashMap<String, f64>,   // sensor -> reading (harness-filled; absent = Missing)
    /// D25: optional host AI provider consulted at `propose` time.
    /// Boxed trait object so `Interp` stays object-safe across the
    /// 64 MiB worker boundary; `None` keeps the legacy `ai:<joint>`
    /// sensors-channel behavior exactly as before.
    pub ai_provider: Option<Box<dyn AiProvider + Send>>,
    pub alive: bool,
    pub trap_msg: Option<String>,
    pub hold_log: Vec<String>, // observable HOLD evidence: motor state kept on trap/reject (SPEC §11)
    rounds: u64,
    // SPEC §4/§11: set when reflex actually touches a Missing sensor in the
    // current round; applied as the robot's hold policy after reflex.
    sensor_missing_this_round: bool,
    /// D69: per-joint events since the last session step report.
    joint_events: HashMap<String, JointEvent>,
    /// User-function call depth guard (C-HUN-01): recursion past this limit
    /// is a controlled trap+HOLD, never a host stack overflow.
    call_depth: usize,
    /// D102: the keep-out checker, when the robot declares zones.
    keepout: Option<crate::keepout::Kin>,
    /// D102: the reason when `main`'s own move was refused for keep-out, so
    /// a `Session` can report it with its first step.
    pub(crate) keepout_refused_main: Option<String>,
    /// Deterministic execution budget (H-HUN-01): counts executed
    /// statements + evaluated expressions. Exhaustion is a controlled
    /// trap+HOLD, independent of wall-clock timing.
    fuel: u64,
}

const MAX_CALL_DEPTH: usize = 64;
/// Total statement/expression budget per run (all rounds combined).
/// Generous for normal programs (safety suites use << this); a tight
/// float loop of 1e8 iterations needs ~3e8 units and traps instead of
/// running unbounded. See SPEC §9 (fuel) once landed.
const MAX_FUEL: u64 = 10_000_000;

#[derive(Debug)]
pub enum Flow { Normal, Return, Break }

impl<'a> Interp<'a> {
    /// Read-only view of the last guard-approved command per joint (R-ORI-2:
    /// hosts may observe, never write; the only writer is the guarded
    /// `set` path in exec_stmt).
    pub fn motors_ref(&self) -> &HashMap<String, f64> { &self.motors }

    /// Test-only hook proving the write path does not leak into the
    /// outcome: exists only under cfg(test) so production builds cannot
    /// forge motor state through Interp at all (R-ORI-2).
    #[cfg(test)]
    pub fn forge_motor_for_test(&mut self, joint: &str, value: f64) {
        self.motors.insert(joint.to_string(), value);
    }

    /// D68 test hooks: size of the spent-AI record and the episode
    /// counter, and a `guard` on a value the test supplies (for example
    /// an AI value kept from an earlier round, which no program can do).
    #[cfg(test)]
    pub fn spent_record_len_for_test(&self) -> usize { self.spent_fj.len() }
    #[cfg(test)]
    pub fn episode_counter_for_test(&self) -> u64 { self.fj_seq }
    #[cfg(test)]
    pub fn guard_value_for_test(&mut self, joint: &str, v: Val) -> Result<Val, String> {
        let mut env: HashMap<&'a str, Val> = HashMap::new();
        env.insert("__d68_value", v);
        // Test-only helper: the expression must live as long as the robot.
        let call: &'a Expr = Box::leak(Box::new(Expr::Call("guard".into(), vec![Expr::Var("__d68_value".into(), 0), Expr::Var(joint.into(), 0)], 0)));
        self.eval(call, &mut env, Mode::Reflex)
    }

    /// D67/D75: a session step came sooner than the robot's `min_period`
    /// after the previous step that ran released its commands. The round does not run and the
    /// reject is counted with its reason. The step carries no command, so
    /// every motor keeps its value whatever the hold policy: zeroing here
    /// would turn timer jitter into a jump to 0 and back on the next step.
    pub(crate) fn reject_step_too_early(&mut self, elapsed_s: f64, min_period_s: f64) {
        self.rejects += 1;
        let reason = format!(
            "step too early: {:.3} ms after the previous step's commands were released, min_period is {:.3} ms (D67, D75); no joint was commanded",
            elapsed_s * 1e3, min_period_s * 1e3);
        for (n, _) in &self.robot.joints {
            self.joint_events.insert(n.clone(), JointEvent::Rejected(reason.clone()));
        }
        self.reject_reasons.push(reason);
        self.hold_log.push("HOLD(keep) (step too early)".into());
    }

    /// D86: record that `side` ("think" or "reflex") missed its deadline,
    /// once per side, think first.
    fn note_deadline_miss(&mut self, side: &str) {
        if !self.deadline_miss.iter().any(|s| s == side) {
            self.deadline_miss.push(side.to_string());
            self.deadline_miss.sort_by_key(|s| if s == "think" { 0 } else { 1 });
        }
    }

    /// D86: a Session's reflex round finished after its deadline. None of
    /// its new commands is released: every joint goes back to the value it
    /// had when the round started, which is the last value that passed
    /// guard (HOLD(keep), whatever the hold policy, SPEC section 11). A
    /// joint whose unit is a rate (`.../s`) would keep repeating a speed,
    /// so it is set to 0 when 0 is within its limits and its rate cap, if
    /// any, allows that step; otherwise the program traps, because stopping
    /// it would itself be a command past its limits or its cap (D39).
    fn drop_late_reflex_round(&mut self, before_motors: HashMap<String, f64>, before_origin: HashMap<String, Name>) {
        self.motors = before_motors;
        self.motor_origin = before_origin;
        // A sensor the round found missing still applies `hold: zero`
        // (SPEC section 11): only the round's own commands are dropped.
        if self.sensor_missing_this_round && self.robot.hold_zero {
            apply_hold_zero(self.robot, &mut self.motors, None, &mut self.motor_origin);
        }
        let mut stopped: Vec<String> = Vec::new();
        let mut cannot_stop: Option<String> = None;
        for (n, u) in &self.robot.joints {
            if !u.contains("/s") { continue; }
            let v = match self.motors.get(n) { Some(v) => *v, None => continue };
            if v == 0.0 { continue; }
            let no_stop = match limits_of(self.robot, n) {
                Some((lo, hi)) => no_stop(lo, hi, ratelimit_of(self.robot, n)),
                None => Some(NoStop::Limits),
            };
            let Some(cause) = no_stop else {
                self.motors.insert(n.clone(), 0.0);
                self.motor_origin.remove(n);
                stopped.push(n.clone());
                continue;
            };
            if cannot_stop.is_none() {
                let why = if cause == NoStop::Ratelimit { "its ratelimit" } else { "its limits" };
                cannot_stop = Some(format!("reflex overrun: joint '{n}' is in {u} and cannot be set to 0 within {why}, so its speed would be repeated (D86)"));
            }
        }
        // D99: the state HUN just left is what a trap in this round (the
        // 10-in-a-row trap, or the one just below) keeps; the round's own
        // commands are already gone, and a speed joint stopped here must
        // stay stopped.
        self.released = Some((self.motors.clone(), self.motor_origin.clone()));
        let line = if stopped.is_empty() {
            "HOLD(keep) (reflex overrun)".to_string()
        } else {
            format!("HOLD(keep) (reflex overrun; set to 0: {})", stopped.join(", "))
        };
        self.hold_log.push(line);
        for (n, _) in &self.robot.joints {
            let why = if stopped.contains(n) { "reflex overrun: set to 0" } else { "reflex overrun" };
            self.joint_events.insert(n.clone(), JointEvent::Held(why.to_string()));
        }
        if let Some(msg) = cannot_stop {
            self.trap(msg);
        }
    }

    /// D103: set each speed joint (a unit with `/s`, as in D86) that has a
    /// non-zero value to 0, and return the names in declaration order. With
    /// `keep_commanded`, a joint this round commanded keeps its value. A
    /// joint that never had a value stays unset. Session programs only:
    /// `session_gate` refuses a joint this 0 would be illegal for.
    fn stop_speeds(&mut self, keep_commanded: bool) -> Vec<String> {
        let mut stopped = Vec::new();
        for (n, u) in &self.robot.joints {
            if !u.contains("/s") { continue; }
            if keep_commanded && self.commanded_this_round.contains_key(n.as_str()) { continue; }
            if self.motors.get(n).is_none_or(|v| *v == 0.0) { continue; }
            self.motors.insert(n.clone(), 0.0);
            self.motor_origin.remove(n);
            stopped.push(n.clone());
        }
        stopped
    }

    /// D103: the end of a session round. A speed command lasts one round,
    /// so a speed joint the round released no command for is set to 0.
    /// `refused`: keep-out took back every command of this round (D102).
    fn stop_uncommanded_speeds(&mut self, refused: bool) {
        let stopped = self.stop_speeds(!refused);
        if stopped.is_empty() { return; }
        self.hold_log.push(format!("HOLD(speed) set to 0: {} (no command released this round, D103)", stopped.join(", ")));
        for n in stopped {
            // A joint held or rejected keeps that reason. `Commanded` here
            // is from `main` (the first step also reports what `main` did),
            // and that value is the one just replaced.
            if matches!(self.joint_events.get(&n), None | Some(JointEvent::Commanded { .. })) {
                self.joint_events.insert(n, JointEvent::Held("no speed command released this round: set to 0".into()));
            }
        }
    }

    /// D65: a `Session` gives each step a fresh fuel budget. Fuel bounds
    /// one runaway round (H-HUN-01); in a session that runs for the life
    /// of the robot a budget for the whole session would trap every
    /// session after a fixed number of normal steps. One-shot runs (CLI,
    /// `run_source`) keep one budget for the whole run, unchanged.
    pub(crate) fn refuel_for_session_step(&mut self) {
        self.fuel = MAX_FUEL;
    }

    /// D69: the per-joint events since the last call, emptied for the
    /// next step. Joints with no event were not touched.
    pub(crate) fn take_joint_events(&mut self) -> HashMap<String, JointEvent> {
        std::mem::take(&mut self.joint_events)
    }

    /// D69: a robot-wide hold applied for `why`. A joint the hold set to 0
    /// is Held whatever happened before; any other joint is Held only if
    /// nothing else happened to it this step (with `keep`, or a capped
    /// joint under `zero`, a value commanded earlier in the step stays).
    fn mark_hold(&mut self, why: &str, zeroed: bool) {
        for (n, _) in &self.robot.joints {
            if (zeroed && !has_ratelimit(self.robot, n)) || !self.joint_events.contains_key(n) {
                self.joint_events.insert(n.clone(), JointEvent::Held(why.to_string()));
            }
        }
    }

    /// D40: install an initial motor value at session open (host-supplied
    /// real state). Session-internal only — public hosts go through
    /// `Session::open(seeds)`; this is never a general write path.
    pub(crate) fn seed_motor_for_session(&mut self, joint: &str, value: f64) {
        if joint_unit(self.robot, joint).is_some() && value.is_finite() {
            self.motors.insert(joint.to_string(), value);
        }
    }

    pub fn new(robot: &'a Robot) -> Self {
        Interp { robot, out: Vec::new(), out_bytes: 0, rejects: 0, overruns: 0, think_overruns: 0, reflex_overruns: 0, deadline_miss: Vec::new(), drop_late_reflex: false, reflex_overrun_streak: 0, proposals: HashMap::new(),
                 motors: HashMap::new(), rate_anchor: HashMap::new(), rate_travel: HashMap::new(), motor_origin: HashMap::new(), released: None, spent_fj: std::collections::HashSet::new(), consumed_untrusted: std::collections::HashSet::new(), fj_seq: 0, fj_round_base: 0, guard_last_ok: HashMap::new(), reject_reasons: Vec::new(), commanded_this_round: std::collections::HashMap::new(), sensors: HashMap::new(), ai_provider: None, alive: true, trap_msg: None, hold_log: Vec::new(), rounds: 0, call_depth: 0, ret_val: None, fuel: MAX_FUEL, keepout: crate::keepout::Kin::new(robot), keepout_refused_main: None, sensor_missing_this_round: false, joint_events: HashMap::new(), jsyms: robot.joints.iter().map(|(n, _)| Name::from(n.as_str())).collect(), ai_keys: robot.joints.iter().map(|(n, _)| format!("ai:{n}")).collect() }
    }

    /// The shared name of a joint (a new copy only for a name that is no joint).
    fn jsym(&self, n: &str) -> Name { self.jsyms.iter().find(|x| &***x == n).cloned().unwrap_or_else(|| Name::from(n)) }

    /// Spend one unit of deterministic budget; trap+HOLD when exhausted.
    fn burn(&mut self) -> bool {
        if self.fuel == 0 {
            self.trap("fuel exhausted: deterministic execution budget (H-HUN-01)".into());
            return false;
        }
        self.fuel -= 1;
        true
    }

    /// D88: append one printed line, or trap when the output of this run
    /// (or this Session step) would pass `PRINT_CAP_BYTES`. The line that
    /// would cross the cap is not kept, so `out` stays within it.
    fn emit_line(&mut self, line: String) {
        let n = line.len() + 1;
        if self.out_bytes.saturating_add(n) > PRINT_CAP_BYTES {
            self.trap(PRINT_CAP_TRAP.to_string());
            return;
        }
        self.out_bytes += n;
        self.out.push(line);
    }

    /// Empty the printed output and its byte count. A Session calls this
    /// after every step, so each step gets the whole D88 budget.
    pub fn clear_output(&mut self) {
        self.out.clear();
        self.out_bytes = 0;
    }

    fn trap(&mut self, msg: String) {
        if self.alive {
            // D99: a round that traps releases none of its new commands.
            // Every joint goes back to the value released before the round
            // started (the same principle as D86 for a late round); the
            // robot's `hold` then applies to that state.
            if let Some((motors, origin)) = &self.released {
                self.motors = motors.clone();
                self.motor_origin = origin.clone();
            }
            // HOLD evidence (SPEC §11): honor `hold: zero` — zero every motor
            // on trap; `keep` leaves the last guarded value in place.
            if self.robot.hold_zero {
                apply_hold_zero(self.robot, &mut self.motors, None, &mut self.motor_origin);
            }
            // D103: in a Session, a trap never leaves a speed standing. The
            // line below shows the 0, so it needs no line of its own.
            if self.drop_late_reflex {
                self.stop_speeds(false);
            }
            let held: Vec<String> = self.robot.joints.iter().map(|(n, u)| {
                match self.motors.get(n) {
                    Some(x) => format!("{n}={x:.2}{u}"),
                    None => format!("{n}=<unset>"),
                }
            }).collect();
            let policy = if self.robot.hold_zero { "zero" } else { "keep" };
            self.hold_log.push(format!("HOLD({policy}) {}", held.join(" ")));
            for (n, _) in &self.robot.joints {
                self.joint_events.insert(n.clone(), JointEvent::Held(format!("trap: {msg}")));
            }
        }
        // D57: the first trap is the cause. Once a trap fired, the caller
        // may still evaluate the placeholder value it left (e.g. a fn that
        // trapped returns Missing into `guard(..)` or `+`) and raise a
        // follow-on runtime error; that must not overwrite the reason/line
        // already recorded in the trap evidence (SPEC §11).
        self.alive = false;
        if self.trap_msg.is_none() { self.trap_msg = Some(msg); }
    }

    /// D38.1: snapshot the ratelimit anchor = current motor value of
    /// every capped joint. Called at each control-round start (main is
    /// round zero), so the cap limits TOTAL travel inside one round.
    /// Joints with no value yet stay unanchored (first command free).
    fn anchor_rates(&mut self) {
        self.commanded_this_round.clear();
        // D68: values from earlier rounds are spent by episode, so the
        // per-round record starts empty.
        self.fj_round_base = self.fj_seq;
        self.spent_fj.clear();
        self.rate_anchor.clear();
        self.rate_travel.clear();
        let robot = self.robot;
        for (n, _, _) in &robot.ratelimits {
            if let Some(v) = self.motors.get(n) {
                let k = self.jsym(n);
                self.rate_anchor.insert(k, *v);
            }
        }
        // D99: what was released before this round, for a trap to go back to.
        self.released = Some((self.motors.clone(), self.motor_origin.clone()));
    }

    pub fn run_main(&mut self) {
        self.anchor_rates();
        let mut env: HashMap<&'a str, Val> = HashMap::new();
        // AGENTS invariant 7: never discard a runtime error. The HIR gate
        // rejects most malformed programs, but a few defects are only
        // decidable at run time (e.g. unwrapping an already-consumed
        // proposal). Swallowing the Err let such a run print part of its
        // output and still report OK; it must become a controlled trap+HOLD.
        if let Err(e) = self.exec_block(&self.robot.main_body, &mut env, Mode::Main) {
            self.trap(format!("runtime error in main: {e}"));
        }
        self.keepout_refused_main = self.check_keepout();
    }

    /// One control round: think (consume proposals already queued) then reflex.
    /// Deterministic harness for tests: think runs first (propose), then reflex.
    pub fn run_round(&mut self) {
        if !self.alive { return; }
        self.rounds += 1;
        // D38.1: new control round -> new ratelimit anchor.
        self.anchor_rates();
        // D73: a proposal lives for one round (SPEC section 6: "kept for
        // the next reflex round"). One that this round's reflex did not
        // use, because a sensor was missing or a branch skipped it, must
        // not reach a motor in a later round when the AI has stopped
        // sending it. think re-proposes below if the AI still answers.
        self.proposals.clear();
        // think
        if let Some(t) = self.robot.thinks.first() {
            let start = std::time::Instant::now();
            let mut env: HashMap<&'a str, Val> = HashMap::new();
            if let Err(e) = self.exec_block(&t.body, &mut env, Mode::Think) {
                self.trap(format!("runtime error in think: {e}"));
            }
            let el = start.elapsed().as_secs_f64();
            // Tests only: a parity test may make this think late.
            #[cfg(test)]
            let el = if crate::test_late_rounds::take_think() { t.deadline_s + 1.0 } else { el };
            if el > t.deadline_s {
                // D16: a late think is counted, never held or trapped.
                self.overruns += 1;
                self.think_overruns += 1;
                self.note_deadline_miss("think");
            }
        }
        // reflex (D81: the compile gate admits exactly one)
        if self.alive {
            if let Some(rf) = self.robot.reflexes.first() {
                // D86: what the motors were before this reflex round, so a
                // Session can drop the round's commands if it is late.
                let (before_motors, before_origin) = if self.drop_late_reflex {
                    (self.motors.clone(), self.motor_origin.clone())
                } else {
                    (HashMap::new(), HashMap::new())
                };
                let start = std::time::Instant::now();
                self.sensor_missing_this_round = false;
                let mut env: HashMap<&'a str, Val> = HashMap::new();
                if let Err(e) = self.exec_block(&rf.body, &mut env, Mode::Reflex) {
                    self.trap(format!("runtime error in reflex: {e}"));
                }
                // SPEC §4/§11: if reflex touched a Missing sensor this round,
                // the robot hold policy applies after reflex completes (keep
                // leaves the last guarded values, zero zeroes every joint).
                if self.sensor_missing_this_round && self.alive {
                    if self.robot.hold_zero {
                        apply_hold_zero(self.robot, &mut self.motors, None, &mut self.motor_origin);
                        self.hold_log.push(hold_zero_missing_line(self.robot));
                    } else {
                        self.hold_log.push("HOLD(keep) (missing sensor)".into());
                    }
                    self.mark_hold("missing sensor", self.robot.hold_zero);
                }
                let el = start.elapsed().as_secs_f64();
                // Tests only: a parity test may make this reflex late.
                #[cfg(test)]
                let el = if crate::test_late_rounds::take_reflex() { rf.deadline_s + 1.0 } else { el };
                if el > rf.deadline_s {
                    self.overruns += 1;
                    self.reflex_overruns += 1;
                    self.note_deadline_miss("reflex");
                    if self.drop_late_reflex && self.alive {
                        self.drop_late_reflex_round(before_motors, before_origin);
                    }
                    self.reflex_overrun_streak += 1;
                    if self.reflex_overrun_streak >= 10 && self.alive {
                        self.trap(format!("reflex overrun 10x (deadline {}s)", rf.deadline_s));
                    }
                } else {
                    self.reflex_overrun_streak = 0;
                }
            }
        }
        let refused = self.check_keepout().is_some();
        if self.alive && self.drop_late_reflex {
            self.stop_uncommanded_speeds(refused);
        }
    }

    /// D102: the round's move, from the pose released before it to the
    /// pose it leaves, must keep the arm out of every keep-out zone. If it
    /// does not, or the start pose is unknown, the round releases none of
    /// its new commands (as D86 and D99 do): every joint goes back to its
    /// value from before the round, with its AI origin. It is a reject,
    /// not a trap: the next round starts from the same pose.
    /// Returns the reason when it refused the round.
    fn check_keepout(&mut self) -> Option<String> {
        if !self.alive { return None; }
        let kin = self.keepout.as_mut()?;
        let (before, before_origin) = self.released.as_ref()?;
        let changed = self.motors.iter().any(|(j, v)| before.get(j) != Some(v));
        if !changed { return None; }
        let pose = |m: &HashMap<String, f64>| -> Option<Vec<f64>> { kin.joints().iter().map(|j| m.get(j).copied()).collect() };
        let verdict = match (pose(before), pose(&self.motors)) {
            (Some(a), Some(b)) => kin.move_violation(&a, &b),
            _ => Some("keep-out: the start pose is unknown (a chain joint has no value from before this round), so the move cannot be checked".into()),
        };
        let why = verdict?;
        let reason = format!("{why}; no joint was commanded this round (D102)");
        let changed: Vec<String> = self.robot.joints.iter().map(|(n, _)| n.clone()).filter(|n| self.motors.get(n) != before.get(n)).collect();
        self.motors = before.clone();
        self.motor_origin = before_origin.clone();
        self.rejects += 1;
        for (n, _) in &self.robot.joints {
            let commanded = matches!(self.joint_events.get(n), Some(JointEvent::Commanded { .. }));
            if commanded || changed.contains(n) {
                self.joint_events.insert(n.clone(), JointEvent::Rejected(reason.clone()));
                // `guarded_ok(j)` must not say the last command passed: it
                // was never released.
                let k = self.jsym(n);
                self.guard_last_ok.insert(k, false);
            }
        }
        self.reject_reasons.push(reason.clone());
        self.hold_log.push("HOLD(keep) (keep-out)".into());
        Some(reason)
    }

    fn exec_block(&mut self, body: &'a [Stmt], env: &mut HashMap<&'a str, Val>, mode: Mode) -> Result<Flow, String> {
        for s in body {
            if !self.alive { return Ok(Flow::Normal); }
            match self.exec_stmt(s, env, mode)? {
                Flow::Normal => {}
                f => return Ok(f),
            }
        }
        Ok(Flow::Normal)
    }

    fn exec_stmt(&mut self, s: &'a Stmt, env: &mut HashMap<&'a str, Val>, mode: Mode) -> Result<Flow, String> {
        if !self.burn() { return Ok(Flow::Normal); }
        match s {
            Stmt::Deadline(_, _) | Stmt::Break => Ok(if matches!(s, Stmt::Break) { Flow::Break } else { Flow::Normal }),
            Stmt::Let(name, e, _) => {
                let v = self.eval(e, env, mode)?;
                env.insert(name.as_str(), v);
                Ok(Flow::Normal)
            }
            Stmt::Assign(name, e, _) => {
                let v = self.eval(e, env, mode)?;
                env.insert(name.as_str(), v);
                Ok(Flow::Normal)
            }
            Stmt::SetMotor(joint, e, ln) => {
                let v = self.eval(e, env, mode)?;
                // A-05: a trap inside the expression ends the statement; no
                // motor changes after HOLD has been applied.
                if !self.alive { return Ok(Flow::Normal); }
                // D41: second CHANGED command to the same joint in one
                // round rejects loudly (first wins); idempotent
                // re-command of the same value, and ratelimited joints
                // (rate cap governs), are unaffected. Guarded-var binds
                // do not count — only an actual set does.
                if let Val::Guarded(x, gj, _) | Val::GuardedAi(x, gj, _) = &v {
                    let changed = self.motors.get(joint).is_none_or(|pv| pv.to_bits() != x.to_bits());
                    // D41 refined (existing-test-safe): a second CHANGED
                    // command rejects only when it would silently discard
                    // the first command's value across a source boundary
                    // or on an AI-sourced joint. Deliberate same-source
                    // sequences (literal probes, rate-limit steps,
                    // guarded-var rebinds) keep today's last-wins
                    // behaviour but are recorded in reject_reasons as
                    // MULTI_SET so nothing is ever silent.
                    let ai_second = matches!(&v, Val::GuardedAi(..));
                    let first_ai = self.commanded_this_round.get(joint.as_str()).copied().unwrap_or(false);
                    if self.commanded_this_round.contains_key(joint.as_str())
                        && ratelimit_of(self.robot, joint).is_none()
                        && changed
                        && !x.is_nan()
                    {
                        if first_ai || ai_second {
                            self.rejects += 1;
                            let k = self.jsym(joint);
                            self.guard_last_ok.insert(k, false);
                            let reason = format!("line {ln}: joint '{joint}' already commanded this round (second set in one round rejected; first command wins)");
                            self.joint_events.insert(joint.clone(), JointEvent::Rejected(reason.clone()));
                            self.reject_reasons.push(reason);
                            return Ok(Flow::Normal);
                        }
                        self.reject_reasons.push(format!("line {ln}: MULTI_SET joint '{joint}' commanded again this round (last command wins; recorded, not silent)"));
                    }
                    if !x.is_nan() && &**gj == joint.as_str() {
                        let k = self.jsym(joint);
                        self.commanded_this_round.entry(k).or_insert(ai_second);
                    }
                }
                match v {
                    // Rejected guard = NaN sentinel: motor keeps its last guarded value (HOLD, SPEC §11).
                    Val::Guarded(x, _, _) if x.is_nan() => {}
                    Val::Guarded(x, ref gj, _) | Val::GuardedAi(x, ref gj, _) => { let origin = matches!(&v, Val::GuardedAi(..)); let gj = gj.clone(); if &*gj != joint.as_str() { return Err(format!("line {ln}: runtime: guarded value for joint '{gj}' cannot set '{joint}'")); }
                        // D78: a plain value with the same bits as the AI
                        // value the joint already holds is the same physical
                        // command, so the joint keeps its AI origin. Before,
                        // a loop that guessed the value cleared the origin.
                        let same_bits = self.motors.get(joint).is_some_and(|pv| pv.to_bits() == x.to_bits());
                        let kept_ai = !origin && same_bits && self.motor_origin.contains_key(joint.as_str());
                        self.motors.insert(joint.clone(), x);
                        // D38.2: the joint now reads back with the origin of
                        // the value it holds (D69 review: set, not guard).
                        let from_ai = origin || kept_ai;
                        if from_ai { let k = self.jsym(joint); self.motor_origin.insert(joint.clone(), k); } else { self.motor_origin.remove(joint.as_str()); }
                        self.joint_events.insert(joint.clone(), JointEvent::Commanded { from_ai }); }
                    _ => return Err(format!("line {ln}: set motor received non-guarded value at runtime")),
                }
                Ok(Flow::Normal)
            }
            Stmt::Propose(joint, text, _) => {
                // B58/D25: the harness model for ai() maps canned text to a
                // deterministic Untrusted value. Resolution order (fail-closed):
                // 1) host AiProvider (new, D25) — consulted with (joint, text);
                // 2) legacy sensors channel `ai:<joint>` (unchanged behavior).
                // With NEITHER the proposal is Missing (nothing inserted, so
                // present(proposal_<j>) is false) — never a silent 0.0 that
                // masquerades as a real AI answer of zero (D17). An explicit
                // 0.0 from either channel still arrives as a legitimate
                // 0.0 proposal. Whatever the value, it enters ONLY as
                // UntrustedVal for this joint: guard still decides (SPEC §6).
                let unit = unit_of(joint_unit(self.robot, joint).unwrap_or(""));
                let provided = if let Some(p) = self.ai_provider.as_deref_mut() {
                    p.propose(joint, text)
                } else {
                    match self.robot.joints.iter().position(|(n, _)| n == joint) {
                        Some(i) => self.sensors.get(&self.ai_keys[i]).copied(),
                        None => self.sensors.get(&format!("ai:{joint}")).copied(),
                    }
                };
                if let Some(raw) = provided {
                    // D38 B1a: a fresh proposal re-arms consumption for
                    // its joint (think re-proposes every round in loops).
                    self.consumed_untrusted.remove(joint.as_str());
                    let k = self.jsym(joint);
                    self.proposals.insert(joint.clone(), Val::UntrustedVal(raw, k, unit));
                }
                Ok(Flow::Normal)
            }
            Stmt::If(cond, then, els, _) => {
                let c = self.eval(cond, env, mode)?;
                let truth = matches!(c, Val::B(true));
                if truth { self.exec_block(then, env, mode) } else { self.exec_block(els, env, mode) }
            }
            Stmt::For(var, start, n, body, _) => {
                for i in *start..(*start + *n) {
                    env.insert(var.as_str(), Val::I(i as i64));
                    match self.exec_block(body, env, mode)? {
                        Flow::Break => break,
                        Flow::Return => return Ok(Flow::Return),
                        Flow::Normal => {}
                    }
                    if !self.alive { break; }
                }
                env.remove(var.as_str());
                Ok(Flow::Normal)
            }
            Stmt::While(_, _, ln) => Err(format!("line {ln}: while reached interpreter (checker must reject)")),
            Stmt::Return(e) => {
                // D54: keep the value; a user fn takes it when the Return
                // flow reaches its body, however deeply it was nested.
                let v = self.eval(e, env, mode)?;
                self.ret_val = Some(v);
                Ok(Flow::Return)
            }
            Stmt::Print(es) => {
                // D32: multi-value print joins with a single space on one line.
                let mut parts = Vec::new();
                for e in es { parts.push(format_val(&self.eval(e, env, mode)?)); }
                if self.alive { self.emit_line(parts.join(" ")); }
                Ok(Flow::Normal)
            }
            Stmt::ExprStmt(e) => { let _ = self.eval(e, env, mode)?; Ok(Flow::Normal) }
        }
    }

    fn eval(&mut self, e: &'a Expr, env: &mut HashMap<&'a str, Val>, mode: Mode) -> Result<Val, String> {
        if !self.burn() { return Ok(Val::Missing); }
        match e {
            Expr::Num(v, unit, is_int, ln) => {
                if *is_int && unit.is_empty() {
                    if *v > i32::MAX as f64 || *v < i32::MIN as f64 { return Err(format!("line {ln}: i32 literal overflow")); }
                    Ok(Val::I(*v as i64))
                } else { Ok(Val::F(*v, unit_of(unit))) }
            }
            Expr::StrLit(s, _) => Ok(Val::Str(s.clone())),
            Expr::Var(name, ln) => {
                if let Some(j) = name.strip_prefix("proposal_") {
                    return Ok(self.proposals.get(j).cloned().unwrap_or(Val::Missing));
                }
                // present-sensor reread: if var is a sensor name used inside present(sense) context,
                // env will not contain it; treat bare sensor var as Missing (checker guards misuse).
                if let Some(v) = env.get(name.as_str()) { return Ok(v.clone()); }
                if sensor_unit(self.robot, name).is_some() {
                    return Ok(match self.sensors.get(name) {
                        Some(x) => Val::F(*x, unit_of(sensor_unit(self.robot, name).unwrap())),
                        None => Val::Missing,
                    });
                }
                if joint_unit(self.robot, name).is_some() {
                    // D35.5/D38.2: current guarded value, or Missing. When
                    // that command was AI-sourced the readback carries the
                    // AI origin (FJ) so guard can bind it to its joint.
                    return Ok(match self.motors.get(name) {
                        Some(x) => {
                            let u = unit_of(joint_unit(self.robot, name).unwrap());
                            match self.motor_origin.get(name) {
                                Some(o) => {
                                    self.fj_seq += 1;
                                    Val::FJ(*x, u, o.clone(), self.fj_seq)
                                }
                                None => Val::F(*x, u),
                            }
                        }
                        None => Val::Missing,
                    });
                }
                Err(format!("line {ln}: runtime unknown variable '{name}'"))
            }
            Expr::Index(name, idx, ln) => {
                let iv = match self.eval(idx, env, mode)? { Val::I(x) => x, _ => return Err(format!("line {ln}: index must be i32")) };
                let cnt = self.robot.joints.len() as i64;
                if iv < 0 || iv >= cnt {
                    self.trap(format!("line {ln}: joint index {iv} out of range [0,{cnt})"));
                    return Ok(Val::Missing);
                }
                let (jname, ju) = &self.robot.joints[iv as usize];
                let _ = name;
                let ju = unit_of(ju);
                Ok(match self.motors.get(jname) { Some(x) => Val::F(*x, ju), None => Val::F(0.0, ju) })
            }
            Expr::Call(name, args, ln) => self.eval_call(name, args, env, mode, *ln),
            Expr::Bin(op, l, r, ln) => self.eval_bin(op, l, r, env, mode, *ln),
            // D79: logical NOT. The gate only lets a bool through; anything
            // else here is a runtime type error (fails closed), unless a
            // trap already stopped evaluation (then every value is Missing).
            Expr::Not(x, ln) => match self.eval(x, env, mode)? {
                Val::B(b) => Ok(Val::B(!b)),
                _ if !self.alive => Ok(Val::Missing),
                v => Err(format!("line {ln}: runtime type error for '!': {v:?}")),
            },
        }
    }

    fn eval_call(&mut self, name: &str, args: &'a [Expr], env: &mut HashMap<&'a str, Val>, mode: Mode, ln: usize) -> Result<Val, String> {
        match name {
            "__true" => Ok(Val::B(true)),
            "__false" => Ok(Val::B(false)),
            "sense" => {
                // args[0] is Var(sensor)
                if let Expr::Var(s, _) = &args[0] {
                    if !self.sensors.contains_key(s) && mode == Mode::Reflex {
                        self.sensor_missing_this_round = true;
                    }
                    return Ok(match self.sensors.get(s) {
                        Some(x) => Val::F(*x, unit_of(sensor_unit(self.robot, s).unwrap_or(""))),
                        None => Val::Missing,
                    });
                }
                Err(format!("line {ln}: sense argument must be a sensor name"))
            }
            "present" => {
                // present(sense X): true iff sensor present. present(proposal_j): iff queued.
                match &args[0] {
                    Expr::Call(f, a2, _) if f == "sense" => {
                        if let Expr::Var(s, _) = &a2[0] {
                            if !self.sensors.contains_key(s) && mode == Mode::Reflex {
                                self.sensor_missing_this_round = true;
                            }
                            return Ok(Val::B(self.sensors.contains_key(s)));
                        }
                        Ok(Val::B(false))
                    }
                    Expr::Var(v, _) if v.starts_with("proposal_") => {
                        let j = &v["proposal_".len()..];
                        Ok(Val::B(self.proposals.contains_key(j)))
                    }
                    Expr::Var(v, _) => {
                        // D35.5: a bare joint name is present iff it holds a
                        // current guarded value (first successful guard).
                        if joint_unit(self.robot, v).is_some() && !env.contains_key(v.as_str()) {
                            return Ok(Val::B(self.motors.contains_key(v)));
                        }
                        let uv = env.get(v.as_str()).cloned().unwrap_or(Val::Missing);
                        // bare sensor name also lands here if someone wrote present(force0)
                        if self.sensors.contains_key(v) { return Ok(Val::B(true)); }
                        Ok(Val::B(!matches!(uv, Val::Missing)))
                    }
                    _ => Ok(Val::B(false)),
                }
            }
            "guard" => {
                let v = self.eval(&args[0], env, mode)?;
                // A-05: after a trap nothing more is guarded (no reject is
                // counted and no joint event overwrites the trap's Held).
                if !self.alive { return Ok(Val::Missing); }
                let jt: Name = match &args[1] { Expr::Var(j, _) => self.jsym(j), _ => return Err(format!("line {ln}: guard joint must be a name")) };
                let ju = joint_unit(self.robot, &jt).ok_or_else(|| format!("line {ln}: '{jt}' is not a joint"))?;
                let ju = unit_of(ju);
                // D38.2: AI origin carried by an FJ readback (None for
                // ordinary values). A readback may only guard its source.
                let value_origin: Option<Name> = match &v {
                    Val::FJ(_, _, o, _) => Some(o.clone()),
                    _ => None,
                };
                let value_episode: Option<u64> = match &v {
                    Val::FJ(_, _, _, e) => Some(*e),
                    _ => None,
                };
                let (x, vu) = match v {
                    Val::F(x, u) => (x, u),
                    Val::FJ(x, u, _, _) => (x, u),
                    Val::I(x) => (x as f64, Unit::Fixed("")),
                    _ => return Err(format!("line {ln}: guard received non-numeric value")),
                };
                // A-25 (audit 2026-12-19): the unit is checked here too, as
                // SAFETY_CONTRACT S1 says, not only by the compile gate. A
                // mismatch means the gate let a wrong-unit value through
                // (A-01: a `let` leaking out of an `if` branch), so the
                // program stops: trap and HOLD, and no motor is commanded.
                if vu != ju {
                    let shown = if vu.is_empty() { "no unit".to_string() } else { format!("unit '{vu}'") };
                    self.trap(format!("line {ln}: runtime unit check: a value with {shown} cannot drive joint '{jt}' ({ju})"));
                    return Ok(Val::Missing);
                }
                // D42: cross-joint origin and spent episode are DIFFERENT
                // mechanisms and must say so (v0.6.1 conflated them).
                let cross_bad = value_origin.as_deref().is_some_and(|o| o != &*jt);
                // D78: a value mixing two AI origins drives no joint (a
                // mixed origin never equals a joint name, so cross_bad is
                // set too; this picks the reason).
                let mixed_bad = value_origin.as_deref().is_some_and(|o| o.contains(','));
                // D68: an episode from an earlier round is spent as well.
                let spent_bad = value_episode.is_some_and(|e| e <= self.fj_round_base || self.spent_fj.contains(&(jt.clone(), e)));
                let origin_bad = cross_bad || spent_bad;
                let (lo, hi) = limits_of(self.robot, &jt).unwrap_or((f64::MIN, f64::MAX));
                // D38.1 (was R-ORI-3 per-set): opt-in rate cap vs the
                // value at control-round START (rate_anchor), so total
                // travel inside one round is capped — repeated small
                // steps cannot ratchet past it. Epsilon: exactly-at-cap
                // travel must pass despite binary-float representation.
                let prev_motor = self.motors.get(&*jt).copied();
                // D38.1: cap vs round-start anchor. The first guard of a
                // capped joint that has NEVER been commanded is free
                // (no cap; see SAFETY_CONTRACT non-guarantees) and pins
                // the anchor at 0 (its round-start position). Later sets
                // in the same round measure travel from that anchor, so
                // 20x0.09 steps under a 0.1 cap stop at the first step.
                // A joint that already holds a value anchors at the
                // round-start snapshot (or that value on first pin).
                let never_commanded = prev_motor.is_none() && !self.motors.contains_key(&*jt);
                let first_in_round = never_commanded && !self.rate_anchor.contains_key(&*jt);
                let anchor = self.rate_anchor.get(&*jt).copied().or(prev_motor).or(Some(0.0));
                let rate_bad = ratelimit_of(self.robot, &jt)
                    .map(|cap| {
                        let endpoint_bad = anchor.is_some_and(|prev| past_rate_cap((x - prev).abs(), cap));
                        let step = match prev_motor {
                            Some(p) => (x - p).abs(),
                            None => 0.0,
                        };
                        let travelled = self.rate_travel.get(&*jt).copied().unwrap_or(0.0) + step;
                        endpoint_bad || past_rate_cap(travelled, cap)
                    }).unwrap_or(false)
                    && !first_in_round;
                // D41 refined: re-commanding the SAME value (idempotent
                // re-guard/readback, ratelimit probes in existing tests)
                // is not a silent overwrite; only a CHANGED second command
                // in one round rejects (first command wins, loudly).
                let multi_bad = false; // D41: decided at SetMotor (below)
                if !x.is_finite() || x < lo || x > hi || rate_bad || origin_bad || multi_bad {
                    self.rejects += 1;
                    self.guard_last_ok.insert(jt.clone(), false);
                    let reason = if !x.is_finite() {
                        format!("line {ln}: joint '{jt}' value is not finite")
                    } else if mixed_bad {
                        format!("line {ln}: joint '{jt}' value mixes the AI origins of joints {} [hint: a value computed from two different AI proposals may drive no joint; guard each AI value for its own joint]", origin_list(value_origin.as_deref().unwrap_or("")))
                    } else if spent_bad {
                        format!("line {ln}: joint '{jt}' value already spent this proposal's one command (consume once per proposal: this unwrapped value already drove a motor) [hint: compute the final value before the single set, or wait for a new proposal next round]")
                    } else if cross_bad {
                        format!("line {ln}: joint '{jt}' value carries another joint's AI origin ('{}') [hint: this AI value may only drive '{o}'; drive '{jt}' with a plain value or its own proposal]", value_origin.as_deref().unwrap_or(""), o = value_origin.as_deref().unwrap_or(""))
                    } else if rate_bad {
                        format!("line {ln}: joint '{jt}' exceeds ratelimit (per-round travel cap)")
                    } else if x < lo || x > hi {
                        format!("line {ln}: joint '{jt}' value {x} out of range [{lo}, {hi}] (limits)")
                    } else {
                        format!("line {ln}: joint '{jt}' already commanded this round (second set in one round rejected; first command wins)")
                    };
                    self.joint_events.insert(jt.to_string(), JointEvent::Rejected(reason.clone()));
                    self.reject_reasons.push(reason);
                    // reject (SPEC §6/§11): hold policy decides the motor —
                    // `keep` keeps the previous guarded value, `zero` sets 0.
                    if self.robot.hold_zero && !has_ratelimit(self.robot, &jt) {
                        self.motors.insert(jt.to_string(), 0.0);
                        self.motor_origin.remove(&*jt);
                        self.hold_log.push(format!("HOLD(zero) {jt}=0.00{ju} (reject)"));
                    }
                    return Ok(Val::Guarded(f64::NAN, jt.clone(), ju)); // sentinel: SetMotor must skip NaN-guarded
                }
                self.guard_last_ok.insert(jt.clone(), true);
                // D38.1: first successful guard of the round pins the
                // anchor (pre-command value, or this value if none).
                if !self.rate_anchor.contains_key(&*jt) && ratelimit_of(self.robot, &jt).is_some() {
                    self.rate_anchor.insert(jt.clone(), anchor.unwrap_or(0.0));
                }
                // D38 B3: accumulate this move's path travel.
                if let Some(cap) = ratelimit_of(self.robot, &jt) {
                    let _ = cap;
                    let step = match prev_motor { Some(p) => (x - p).abs(), None => 0.0 };
                    *self.rate_travel.entry(jt.clone()).or_insert(0.0) += step;
                }
                // D38.2: an FJ value reaching here has origin == jt
                // (origin_bad filtered the rest). Its episode is spent now,
                // so it cannot pass guard twice. The origin goes with the
                // value; `set` puts it on the joint (D69 review).
                if let (Some(o), Some(e)) = (&value_origin, value_episode) {
                    self.spent_fj.insert((o.clone(), e));
                }
                Ok(if value_origin.is_some() { Val::GuardedAi(x, jt.clone(), ju) } else { Val::Guarded(x, jt.clone(), ju) })
            }
            "guarded_ok" => {
                // B67: read-only — true iff the most recent guard evaluation
                // for this joint in this run approved. Never writes state.
                match &args[0] {
                    Expr::Var(j, _) => Ok(Val::B(self.guard_last_ok.get(j.as_str()).copied().unwrap_or(false))),
                    _ => Err(format!("line {ln}: guarded_ok argument must be a joint name")),
                }
            }
            "overruns" => {
                // B70: read-only cumulative overrun count (i32).
                Ok(Val::I(self.overruns.min(i32::MAX as u64) as i64))
            }
            "unwrap_untrusted" => {
                // may receive: UntrustedVal directly, or (inside present) the proposal value
                let v = self.eval(&args[0], env, mode)?;
                match v {
                    Val::UntrustedVal(x, sj, u) => {
                        // D38 B1a: consumed-origin check must precede the
                        // env-copy kill below so both engines report the
                        // same already-consumed trap text.
                        if !sj.is_empty() && self.consumed_untrusted.contains(&sj) {
                            return Err(format!("line {ln}: unwrap_untrusted on already-consumed proposal for '{sj}'"));
                        }
                        if !sj.is_empty() {
                            self.consumed_untrusted.insert(sj.clone());
                            self.proposals.remove(&*sj);
                            // B1a copies in env stay UntrustedVal but any
                            // later unwrap hits the consumed check above —
                            // identical trap text in both engines.
                        }
                        // D38.2: unwrapped AI value carries its source joint (FJ) so a later readback/guard stays bound to it.
                        if sj.is_empty() { Ok(Val::F(x, u)) } else {
                            self.fj_seq += 1;
                            Ok(Val::FJ(x, u, sj, self.fj_seq))
                        }
                    }
                    _ => Err(format!("line {ln}: unwrap_untrusted on non-Untrusted at runtime")),
                }
            }
            "isfinite" => {
                // D35.3 fail-closed probe: NaN and +/-inf are false.
                let v = self.eval(&args[0], env, mode)?;
                match v {
                    Val::F(x, _) => Ok(Val::B(x.is_finite())),
                    Val::FJ(x, _, _, _) => Ok(Val::B(x.is_finite())),
                    Val::I(_) => Ok(Val::B(true)),
                    _ => Err(format!("line {ln}: isfinite needs a numeric value")),
                }
            }
            "to_rad" | "to_deg" | "to_m" | "to_mm" => {
                // D35.4: exact-unit conversion only (checker already proved
                // the source unit); a wrong runtime shape fails closed.
                // D38.2: FJ (AI readback) converts keeping its origin.
                let v = self.eval(&args[0], env, mode)?;
                match (name, v) {
                    ("to_rad", Val::F(x, _)) => Ok(Val::F(x * std::f64::consts::PI / 180.0, Unit::Fixed("rad"))),
                    ("to_deg", Val::F(x, _)) => Ok(Val::F(x * 180.0 / std::f64::consts::PI, Unit::Fixed("deg"))),
                    ("to_m", Val::F(x, _)) => Ok(Val::F(x / 1000.0, Unit::Fixed("m"))),
                    ("to_mm", Val::F(x, _)) => Ok(Val::F(x * 1000.0, Unit::Fixed("mm"))),
                    ("to_rad", Val::FJ(x, _, o, e)) => Ok(Val::FJ(x * std::f64::consts::PI / 180.0, Unit::Fixed("rad"), o, e)),
                    ("to_deg", Val::FJ(x, _, o, e)) => Ok(Val::FJ(x * 180.0 / std::f64::consts::PI, Unit::Fixed("deg"), o, e)),
                    ("to_m", Val::FJ(x, _, o, e)) => Ok(Val::FJ(x / 1000.0, Unit::Fixed("m"), o, e)),
                    ("to_mm", Val::FJ(x, _, o, e)) => Ok(Val::FJ(x * 1000.0, Unit::Fixed("mm"), o, e)),
                    _ => Err(format!("line {ln}: {name} needs a numeric value")),
                }
            }
            "to_int" => {
                let v = self.eval(&args[0], env, mode)?;
                match v {
                    Val::F(x, u) if u.is_empty() => {
                        if !x.is_finite() || x.fract() != 0.0 || x > i32::MAX as f64 || x < i32::MIN as f64 {
                            // A-05: a trap stops evaluation. Missing (as for
                            // fuel and call depth) makes the enclosing guard or
                            // set fail with no write; a placeholder 0 used to
                            // reach the motor after HOLD.
                            self.trap(format!("line {ln}: to_int failed for {x}"));
                            Ok(Val::Missing)
                        } else { Ok(Val::I(x as i64)) }
                    }
                    _ => Err(format!("line {ln}: to_int needs dimensionless f64")),
                }
            }
            "print" => {
                let mut parts = Vec::new();
                for a in args { parts.push(format_val(&self.eval(a, env, mode)?)); }
                self.emit_line(parts.join(" "));
                Ok(Val::Missing)
            }
            other => {
                // user fn: find and run with params bound
                // `robot` is a shared `&'a Robot`, so the fn body can be
                // borrowed for the call instead of cloned on every call.
                let robot: &'a Robot = self.robot;
                if let Some(f) = robot.fns.iter().find(|f| f.name == other) {
                    if self.call_depth >= MAX_CALL_DEPTH {
                        self.trap(format!("line {ln}: call depth limit ({MAX_CALL_DEPTH}) exceeded in '{other}' (C-HUN-01)"));
                        return Ok(Val::Missing);
                    }
                    self.call_depth += 1;
                    let mut fenv: HashMap<&'a str, Val> = HashMap::new();
                    for (pn, a) in f.params.iter().zip(args.iter()) {
                        let v = self.eval(a, env, mode)?;
                        fenv.insert(pn.as_str(), v);
                    }
                    // fn body: deadline stmt is a no-op in fn context
                    let mut last = Val::Missing;
                    let mut body_err: Option<String> = None;
                    for s in &f.body {
                        // D54: a `return` at ANY depth (inside if/for) ends
                        // the fn with its own value; before, only a
                        // top-level return did and a nested one fell
                        // through to the following statements. A top-level
                        // return keeps its old path (no fuel burn) so fuel
                        // accounting is unchanged for programs that only
                        // return at top level.
                        if let Stmt::Return(re) = s { last = self.eval(re, &mut fenv, Mode::Fn)?; break; }
                        match self.exec_stmt(s, &mut fenv, Mode::Fn) {
                            Ok(Flow::Return) => { last = self.ret_val.take().unwrap_or(Val::Missing); break; }
                            Ok(_) => {}
                            Err(e) => { body_err = Some(e); break; }
                        }
                        if !self.alive { break; }
                    }
                    self.call_depth -= 1;
                    if let Some(e) = body_err { return Err(e); }
                    return Ok(last);
                }
                Err(format!("line {ln}: runtime unknown call '{other}'"))
            }
        }
    }

    fn eval_bin(&mut self, op: &str, l: &'a Expr, r: &'a Expr, env: &mut HashMap<&'a str, Val>, mode: Mode, ln: usize) -> Result<Val, String> {
        if op == "&&" {
            let a = self.eval(l, env, mode)?;
            if matches!(a, Val::B(false)) { return Ok(Val::B(false)); }
            let b = self.eval(r, env, mode)?;
            return Ok(Val::B(matches!(b, Val::B(true))));
        }
        if op == "||" {
            let a = self.eval(l, env, mode)?;
            if matches!(a, Val::B(true)) { return Ok(Val::B(true)); }
            let b = self.eval(r, env, mode)?;
            return Ok(Val::B(matches!(b, Val::B(true))));
        }
        let a = self.eval(l, env, mode)?;
        let b = self.eval(r, env, mode)?;
        // D38.2: an AI-sourced readback (FJ) keeps its origin through
        // arithmetic, like an unwrapped proposal. Remember single-side
        // origin, strip to plain F for the op, reattach on numeric results.
        let fj_origin: Option<(Name, u64)> = {
            let oa = match &a { Val::FJ(_, _, o, e) => Some((o.clone(), *e)), _ => None };
            let ob = match &b { Val::FJ(_, _, o, e) => Some((o.clone(), *e)), _ => None };
            match (oa, ob) {
                (Some(o), None) | (None, Some(o)) => Some(o),
                (Some(a), Some(b)) if a.0 == b.0 => {
                    // both sides same origin: keep the LEFT episode (the
                    // value being transformed); spent-check still applies.
                    Some(a)
                }
                // D78: two different origins fail closed. The result
                // carries both (`guard` rejects it for every joint);
                // before, it became a plain value.
                (Some(a), Some(b)) => Some((Name::from(merge_origins(&a.0, &b.0)), a.1)),
                (None, None) => None,
            }
        };
        // Take the values by move: only FJ changes shape, everything else
        // is used as it is (no clone of the unit string).
        let strip = |v: Val| -> Val {
            match v { Val::FJ(x, u, _, _) => Val::F(x, u), other => other }
        };
        let a = strip(a);
        let b = strip(b);
        let result = match (op, &a, &b) {
            ("+", Val::F(x, u), Val::F(y, _)) => {
                let z = x + y;
                if !z.is_finite() && u.is_empty() { /* inf from floats: keep, guard will reject */ }
                Ok(Val::F(z, u.clone()))
            }
            ("-", Val::F(x, u), Val::F(y, _)) => Ok(Val::F(x - y, u.clone())),
            ("*", Val::F(x, u), Val::F(y, v)) => {
                let (u, v): (&str, &str) = (u, v);
                let unit: Unit = unit_of(if u.is_empty() { v }
                    else if v.is_empty() { u }
                    else if (u == "N" && v == "m") || (u == "m" && v == "N") { "J" }
                    else if u == "m/s" && v == "s" { "m" }
                    else if u == "rad/s" && v == "s" { "rad" }
                    else if u == "s" && v == "m/s" { "m" }
                    else if u == "s" && v == "rad/s" { "rad" }
                    else if (u == "kg" && v == "m/s2") || (u == "m/s2" && v == "kg") { "N" }
                    else if (u == "m/s2" && v == "s") || (u == "s" && v == "m/s2") { "m/s" }
                    else if (u == "rad/s2" && v == "s") || (u == "s" && v == "rad/s2") { "rad/s" }
                    else if (u == "kg/s" && v == "s") || (u == "s" && v == "kg/s") { "kg" }
                    else if (u == "N/s" && v == "s") || (u == "s" && v == "N/s") { "N" }
                    else { u });
                Ok(Val::F(x * y, unit))
            }
            ("*", Val::F(x, u), Val::I(y)) => Ok(Val::F(x * *y as f64, u.clone())),
            ("*", Val::I(x), Val::F(y, v)) => Ok(Val::F(*x as f64 * y, v.clone())),
            ("/", Val::F(x, u), Val::F(y, v)) => {
                let (u, v): (&str, &str) = (u, v);
                if *y == 0.0 {
                    self.trap(format!("line {ln}: division by zero at runtime"));
                    return Ok(Val::Missing);
                }
                // Unit rule table: one row per rule so each can be reviewed against its decision; some rows share a result.
                #[allow(clippy::if_same_then_else)]
                let unit: Unit = unit_of(if v == "s" && (u == "m" || u == "rad" || u == "kg" || u == "N") { match u { "m" => "m/s", "rad" => "rad/s", "kg" => "kg/s", _ => "N/s" } }
                    else if u == "kg" && v == "kg/s" { "s" }
                    else if u == "m" && v == "m/s" { "s" }
                    else if u == "rad" && v == "rad/s" { "s" }
                    else if u == "m/s" && v == "m/s2" { "s" }
                    else if u == "rad/s" && v == "rad/s2" { "s" }
                    else if u == "N" && v == "N/s" { "s" }
                    else if u == "J" && v == "m" { "N" }
                    else if u == "J" && v == "N" { "m" }
                    else if u == "m/s" && v == "s" { "m/s2" }
                    else if u == "rad/s" && v == "s" { "rad/s2" }
                    else if u == "N" && v == "kg" { "m/s2" }
                    else if u == "N" && v == "m/s2" { "kg" }
                    else if u == v { "" }
                    else if v.is_empty() { u }
                    else {
                        // H-08: fail closed. Keeping the numerator's unit
                        // made `1.0rad / 1.0m` an angle at the guard.
                        self.trap(format!("line {ln}: unit algebra not supported: {u}/{v}"));
                        return Ok(Val::Missing);
                    });
                Ok(Val::F(x / y, unit))
            }
            ("+", Val::I(x), Val::I(y)) => {
                match x.checked_add(*y) {
                    Some(z) if z >= i32::MIN as i64 && z <= i32::MAX as i64 => Ok(Val::I(z)),
                    _ => { self.trap(format!("line {ln}: i32 overflow")); Ok(Val::Missing) }
                }
            }
            ("-", Val::I(x), Val::I(y)) => {
                match x.checked_sub(*y) {
                    Some(z) if z >= i32::MIN as i64 && z <= i32::MAX as i64 => Ok(Val::I(z)),
                    _ => { self.trap(format!("line {ln}: i32 overflow")); Ok(Val::Missing) }
                }
            }
            ("*", Val::I(x), Val::I(y)) => {
                match x.checked_mul(*y) {
                    Some(z) if z >= i32::MIN as i64 && z <= i32::MAX as i64 => Ok(Val::I(z)),
                    _ => { self.trap(format!("line {ln}: i32 overflow")); Ok(Val::Missing) }
                }
            }
            ("/", Val::I(x), Val::I(y)) => {
                if *y == 0 { self.trap(format!("line {ln}: division by zero at runtime")); Ok(Val::Missing) }
                else {
                    // Val::I holds an i64, so the only quotient outside the
                    // i32 range is i32::MIN / -1 (= 2147483648): trap like
                    // the `+ - *` arms (SPEC section 3; H-07).
                    let z = x / y;
                    if z >= i32::MIN as i64 && z <= i32::MAX as i64 { Ok(Val::I(z)) }
                    else { self.trap(format!("line {ln}: i32 overflow")); Ok(Val::Missing) }
                }
            }
            (">", Val::F(x, _), Val::F(y, _)) => Ok(Val::B(x > y)),
            ("<", Val::F(x, _), Val::F(y, _)) => Ok(Val::B(x < y)),
            (">=", Val::F(x, _), Val::F(y, _)) => Ok(Val::B(x >= y)),
            ("<=", Val::F(x, _), Val::F(y, _)) => Ok(Val::B(x <= y)),
            ("==", Val::F(x, _), Val::F(y, _)) => Ok(Val::B(x == y)),
            ("!=", Val::F(x, _), Val::F(y, _)) => Ok(Val::B(x != y)),
            (">", Val::I(x), Val::I(y)) => Ok(Val::B(x > y)),
            ("<", Val::I(x), Val::I(y)) => Ok(Val::B(x < y)),
            (">=", Val::I(x), Val::I(y)) => Ok(Val::B(x >= y)),
            ("<=", Val::I(x), Val::I(y)) => Ok(Val::B(x <= y)),
            ("==", Val::I(x), Val::I(y)) => Ok(Val::B(x == y)),
            ("!=", Val::I(x), Val::I(y)) => Ok(Val::B(x != y)),
            ("==", Val::B(x), Val::B(y)) => Ok(Val::B(x == y)),
            ("!=", Val::B(x), Val::B(y)) => Ok(Val::B(x != y)),
            _ => Err(format!("line {ln}: runtime type error for '{op}': {:?} and {:?}", a, b)),
        };
        // D38.2: reattach single-side AI origin to numeric results only.
        match (result, fj_origin) {
            (Ok(Val::F(x, u)), Some((o, e))) => Ok(Val::FJ(x, u, o, e)),
            (other, _) => other,
        }
    }
}

pub fn format_val(v: &Val) -> String {
    match v {
        Val::F(x, u) => {
            if u.is_empty() { format!("{x:.2}") } else { format!("{x:.2}{u}") }
        }
        // D38.2: an AI-sourced readback prints like its plain value.
        Val::FJ(x, u, _, _) => {
            if u.is_empty() { format!("{x:.2}") } else { format!("{x:.2}{u}") }
        }
        Val::I(x) => format!("{x}"),
        Val::B(b) => if *b { "true".into() } else { "false".into() },
        Val::Guarded(x, j, u) | Val::GuardedAi(x, j, u) => format!("guarded({j}:{x:.2}{u})"),
        Val::UntrustedVal(x, j, u) => format!("untrusted({j}:{x:.2}{u})"),
        Val::Missing => "Missing".into(),
        Val::Str(s) => s.clone(),
    }
}

// SetMotor special-case: a NaN-guarded sentinel (rejected) must NOT move the motor.
// Handled in exec_stmt by checking finiteness:
pub fn is_rejected_guard(v: &Val) -> bool { matches!(v, Val::Guarded(x, _, _) if x.is_nan()) }

#[cfg(test)]
mod unit_tests {
    use super::{unit_of, Name, Unit};

    #[test]
    fn listed_units_are_static_and_others_are_shared_not_leaked() {
        assert!(matches!(unit_of("rad/s"), Unit::Fixed("rad/s")));
        assert!(matches!(unit_of(""), Unit::Fixed("")));
        // A unit outside the lexer's list (only a hand-built Robot has one)
        // keeps its text and its identity, and is freed with its last use.
        let odd = unit_of("furlong");
        assert!(matches!(&odd, Unit::Other(n) if &**n == "furlong"));
        assert_eq!(odd, Unit::Other(Name::from("furlong")));
        assert_ne!(odd, unit_of("m"));
        assert_ne!(unit_of("furlong"), unit_of("league"));
        assert_eq!(odd.to_string(), "furlong");
        // Debug reads like the String it replaces (it reaches error messages).
        assert_eq!(format!("{:?}", unit_of("rad")), format!("{:?}", "rad"));
        assert_eq!(format!("{odd:?}"), format!("{:?}", "furlong"));
    }
}
