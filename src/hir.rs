//! Typed HIR (M3, stage 1): a typed mirror of the AST built *from* the
//! existing checker's verdicts, without changing any runtime behaviour.
//!
//! Design constraint (from DEVELOPMENT_ROADMAP M3 + ARCHITECTURE_REVIEW):
//! HIR must be introduced behind the current checker/interpreter and proven
//! behaviour-preserving by diffing safety-suite outcomes before anything
//! switches to executing HIR directly. This stage only *annotates*:
//! every expression node carries the `Ty` the checker assigned, and every
//! statement carries its execution mode (effect context). The interpreter
//! still runs the AST; HIR is the contract a future codegen will consume.
//!
//! Effect tags mirror the checker `Mode` rules (SPEC §5/§6):
//! - Reflex: may `sense`, may `set` (guarded), may not `propose`/`ai`
//! - Think:  may `propose`/`ai`, may not `set`/`sense`
//! - Main:   may `set` (guarded), may not `ai`/`sense`/`propose`
//! - Fn:     inherits its caller's context at runtime; statically checked
//!   under Fn rules in the checker (its body is re-checked per call
//!   site only insofar as the AST checker already does).

use crate::checker::Ty;
use crate::parser::{Expr, Func, Robot, Stmt};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Reflex,
    Think,
    Main,
    Fn,
}

impl Effect {
    pub fn name(self) -> &'static str {
        match self {
            Effect::Reflex => "reflex",
            Effect::Think => "think",
            Effect::Main => "main",
            Effect::Fn => "fn",
        }
    }
    pub fn allows_sense(self) -> bool {
        matches!(self, Effect::Reflex)
    }
    pub fn allows_set(self) -> bool {
        matches!(self, Effect::Reflex | Effect::Main | Effect::Fn)
    }
    pub fn allows_propose(self) -> bool {
        matches!(self, Effect::Think)
    }
}

#[derive(Debug, Clone)]
pub struct HExpr {
    pub ty: Ty,
    pub kind: HExprKind,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub enum HExprKind {
    Num(f64, String, bool),
    StrLit(String),
    Var(String),
    Bin(&'static str, Box<HExpr>, Box<HExpr>),
    Call(String, Vec<HExpr>),
    Index(String, Box<HExpr>),
    /// D79: logical NOT of a bool.
    Not(Box<HExpr>),
}

#[derive(Debug, Clone)]
pub struct HStmt {
    pub effect: Effect,
    pub kind: HStmtKind,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub enum HStmtKind {
    Let(String, HExpr),
    Assign(String, HExpr),
    SetMotor(String, HExpr),
    Propose(String, String),
    If(HExpr, Vec<HStmt>, Vec<HStmt>),
    For(String, u32, u32, Vec<HStmt>),  // var, start, count (D32)
    Return(HExpr),
    Print(Vec<HExpr>),  // D32 multi-value
    Expr(HExpr),
    Deadline(f64),
    Break,
    /// A statement whose type could not be resolved by the checker
    /// (kept explicit so a future HIR executor can never silently run it).
    Unresolved(String),
}

/// Every call name that is a builtin. A call to one of these always runs
/// the builtin in the interpreter and in the compiled binary, so the parser
/// refuses a user `fn` with one of these names (D80).
pub const BUILTIN_CALLS: &[&str] = &["sense", "present", "ai", "guard", "guarded_ok", "overruns", "unwrap_untrusted", "to_int", "isfinite", "to_rad", "to_deg", "to_m", "to_mm", "print", "__true", "__false"];

#[derive(Debug, Clone)]
pub struct HFunc {
    pub name: String,
    pub effect: Effect,
    pub deadline_s: f64,
    // B14: declared parameter types (name, type) parallel to the AST
    // `Func.params`/`param_tys`, and the declared return type. HIR
    // call-site + return checking decides from these (mirror of the
    // checker B11/B12 rules) instead of trusting `.ty` annotations.
    pub params: Vec<(String, crate::checker::Ty)>,
    pub ret: crate::checker::Ty,
    pub body: Vec<HStmt>,
}

#[derive(Debug, Clone)]
pub struct HProgram {
    pub robot: String,
    pub joints: Vec<(String, String)>,
    pub sensors: Vec<(String, String)>,
    pub limits: Vec<(String, f64, f64, String)>,
    pub ratelimits: Vec<(String, f64, String)>,
    pub hold_zero: bool,
    /// D102: the robot declares keep-out zones.
    pub keepout: bool,
    pub fns: Vec<HFunc>,
    pub reflexes: Vec<HFunc>,
    pub think: Option<HFunc>,
    pub main_body: Vec<HStmt>,
}

/// Marks a D82 message that `effect_violations` reports after all others.
const D82_LATE: &str = "\u{0}D82-late:";

/// D82: a bare sensor name or `proposal_<joint>`: an input that is possibly
/// Missing outside `present(...)`.
fn is_bare_input(name: &str, joints: &[(String, String)], sensors: &[(String, String)]) -> bool {
    sensors.iter().any(|(n, _)| n == name)
        || name.strip_prefix("proposal_").is_some_and(|j| joints.iter().any(|(n, _)| n == j))
}

/// Count every HIR node (expressions + statements, recursively).
/// Used by tests to prove annotation actually covers the whole program.
pub fn count_nodes(p: &HProgram) -> usize {
    fn ce(e: &HExpr) -> usize {
        1 + match &e.kind {
            HExprKind::Bin(_, l, r) => ce(l) + ce(r),
            HExprKind::Call(_, args) => args.iter().map(ce).sum(),
            HExprKind::Index(_, i) => ce(i),
            HExprKind::Not(x) => ce(x),
            _ => 0,
        }
    }
    fn cs(s: &HStmt) -> usize {
        1 + match &s.kind {
            HStmtKind::Let(_, e) | HStmtKind::Assign(_, e) | HStmtKind::SetMotor(_, e)
            | HStmtKind::Return(e) | HStmtKind::Expr(e) => ce(e),
            HStmtKind::Print(es) => es.iter().map(ce).sum(),
            HStmtKind::If(c, t, el) => {
                ce(c) + t.iter().map(cs).sum::<usize>() + el.iter().map(cs).sum::<usize>()
            }
            HStmtKind::For(_, _, _, b) => b.iter().map(cs).sum(),
            _ => 0,
        }
    }
    p.fns.iter().map(|f| f.body.iter().map(cs).sum::<usize>()).sum::<usize>()
        + p.reflexes.iter().map(|f| f.body.iter().map(cs).sum::<usize>()).sum::<usize>()
        + p.think.as_ref().map(|f| f.body.iter().map(cs).sum::<usize>()).unwrap_or(0)
        + p.main_body.iter().map(cs).sum::<usize>()
}

/// Stage-2 effect check over HIR (M3): re-derives the checker's Mode rules
/// from HIR effect tags + call nodes. Returns one message per violation
/// (empty = agrees with the AST checker). This runs *alongside* the AST
/// checker in tests/CI diffing; it does not replace it yet — any mismatch
/// found by the suites is a bug in one of the two and must be fixed before
/// HIR becomes authoritative.
///
/// M3/2c-B3 call-graph rule (closes C-HUN-03): a user `fn` body is NOT
/// checked under a blanket `Effect::Fn` permission. Each fn's transitive
/// effects (set/sense/propose/ai, including effects reached through other
/// user fns) are computed by fixed-point over the call graph, and every
/// call site is then checked against the *caller's* context: think may
/// only call fns whose transitive effects fit Think, reflex likewise,
/// main likewise. Unknown callees and recursive cycles fail closed
/// (a fn in/behind a cycle gets no permissions unless proven acyclic-safe
/// — in practice cycles are rejected at any non-Fn call site that would
/// inherit effects beyond the caller's own).
/// M3/2c-B4 structure+limits parity (closes the last HIR-ok/AST-reject
/// gaps below the type layer): exactly-one-think, ≥1 joint/reflex, no
/// duplicate joints, and *complete* limits (every joint has limits,
/// lo<hi, no limits for unknown joints, no duplicate limit rows) must be
/// mirrored here, plus deadline sanity (reflex/think deadline_s must
/// be >0 and finite — parser already proved it is the first stmt; HIR
/// re-asserts the *value* so a future HIR-only path cannot run a
/// zero/NaN deadline). Missing-think is represented as `think: None`
/// (lower keeps only the first think) so "found 0" and "found 2" are
/// M3/2c-B5 ratelimits parity: `ratelimits` rows are mirrored into HIR and
/// checked fail-closed like limits (known joint, >0 finite, no duplicates;
/// absent rows are valid because the declaration is opt-in). Unit values
/// of limits/ratelimits are not stored in HIR (lo/hi are f64 in the joint's
/// unit by construction) — expression unit checking stays with the AST
/// checker until the type layer lands.
pub fn effect_violations(p: &HProgram) -> Vec<String> {
    let mut struct_out: Vec<String> = Vec::new();
    // D80 parity with the parser (which reports the lines): one name, one
    // fn, and no fn named like a builtin.
    for (i, f) in p.fns.iter().enumerate() {
        if p.fns[..i].iter().any(|g| g.name == f.name) {
            struct_out.push(format!("duplicate fn '{}' (D80: each fn needs its own name)", f.name));
        }
        if BUILTIN_CALLS.contains(&f.name.as_str()) {
            struct_out.push(format!("fn '{}' uses the name of a builtin (D80)", f.name));
        }
    }
    if p.joints.is_empty() {
        struct_out.push("robot needs at least one joint (SPEC §2)".into());
    }
    if p.reflexes.is_empty() {
        struct_out.push("robot needs at least one reflex (SPEC §2)".into());
    }
    // D81: exactly one reflex, with no parameters. A second reflex used
    // to compile and never run; reflex parameters were never bound.
    if let Some(msg) = crate::checker::reflex_count_violation(p.reflexes.len()) {
        struct_out.push(msg);
    }
    for f in &p.reflexes {
        if !f.params.is_empty() {
            struct_out.push(crate::checker::reflex_params_violation(&f.name));
        }
    }
    if p.think.is_none() {
        struct_out.push("robot needs exactly one think, found 0 (SPEC §2)".into());
    }
    for (i, (n, _)) in p.joints.iter().enumerate() {
        if p.joints[..i].iter().any(|(m, _)| m == n) {
            struct_out.push(format!("duplicate joint '{n}'"));
        }
    }
    for (n, ju) in &p.joints {
        match p.limits.iter().find(|(j, _, _, _)| j == n) {
            None => struct_out.push(format!("missing limits for joint '{n}' (SPEC §2)")),
            Some((_, lo, hi, lu)) => {
                if lu != ju {
                    struct_out.push(format!("limits for '{n}': unit {lu:?} does not match joint unit {ju:?}"));
                }
                // Written as !(lo < hi) so a NaN bound fails too.
                #[allow(clippy::neg_cmp_op_on_partial_ord)]
                if !(lo < hi) {
                    struct_out.push(format!("limits for '{n}': lo must be < hi"));
                }
            }
        }
    }
    for (i, (n, lo, hi, lu)) in p.limits.iter().enumerate() {
        match p.joints.iter().find(|(j, _)| j == n) {
            None => struct_out.push(format!("limits for unknown joint '{n}'")),
            Some((_, ju)) if lu != ju => {
                struct_out.push(format!("limits for '{n}': unit {lu:?} does not match joint unit {ju:?}"));
            }
            _ => {}
        }
        if p.limits[..i].iter().any(|(m, _, _, _)| m == n) {
            struct_out.push(format!("duplicate limits for joint '{n}'"));
        }
        // Written as !(lo < hi) so a NaN bound fails too.
        #[allow(clippy::neg_cmp_op_on_partial_ord)]
        if !(lo < hi) {
            struct_out.push(format!("limits for '{n}': lo must be < hi"));
        }
        // D84: an infinite bound makes the row no limit at all.
        if let Some(msg) = crate::checker::limits_finite_violation(n, *lo, *hi) {
            struct_out.push(msg);
        }
    }
    // M3/2c-B5: ratelimits parity — mirror check_program exactly:
    // known joint, value > 0 and finite, at most one row per joint.
    // A missing ratelimit is valid (opt-in per SPEC §6).
    for (i, (n, v, ru)) in p.ratelimits.iter().enumerate() {
        match p.joints.iter().find(|(j, _)| j == n) {
            None => struct_out.push(format!("ratelimit for unknown joint '{n}'")),
            Some((_, ju)) => {
                if let Some(msg) = crate::checker::ratelimit_unit_violation(n, *v, ru, ju) {
                    struct_out.push(msg);
                }
            }
        }
        if !v.is_finite() || *v <= 0.0 {
            struct_out.push(format!("ratelimit for '{n}': must be > 0"));
        }
        if p.ratelimits[..i].iter().any(|(m, _, _)| m == n) {
            struct_out.push(format!("duplicate ratelimit for joint '{n}'"));
        }
    }
    // D72 parity with check_program: hold: zero must never command a
    // motor outside its limits (unratelimited joints whose limits miss 0).
    if p.hold_zero {
        for (n, _) in &p.joints {
            if let Some((_, lo, hi, lu)) = p.limits.iter().find(|(j, _, _, _)| j == n) {
                let ratelimited = p.ratelimits.iter().any(|(m, _, _)| m == n);
                if let Some(msg) = crate::checker::hold_zero_violation(n, *lo, *hi, lu, ratelimited) {
                    struct_out.push(msg);
                }
            }
        }
    }
    let deadline_ok = |f: &HFunc| f.deadline_s.is_finite() && f.deadline_s > 0.0;
    for f in &p.reflexes {
        if !deadline_ok(f) {
            struct_out.push(format!("reflex '{}' deadline must be >0s and finite (got {})", f.name, f.deadline_s));
        }
    }
    if let Some(t) = &p.think {
        if !deadline_ok(t) {
            struct_out.push(format!("think '{}' deadline must be >0s and finite (got {})", t.name, t.deadline_s));
        }
    }
    for f in &p.fns {
        // fn has no deadline by spec (deadline_s == 0.0 from parser);
        // a nonzero value here means a corrupt/foreign HIR, fail closed.
        if f.deadline_s != 0.0 {
            struct_out.push(format!("fn '{}' must not carry a deadline (got {})", f.name, f.deadline_s));
        }
    }

    // ---- call-graph effect summary (M3/2c-B3, closes C-HUN-03) ----
    #[derive(Clone, Copy, Default)]
    struct Eff {
        set_: bool,
        sense_: bool,
        propose_: bool,
        ai_: bool,
    }
    impl Eff {
        fn union(&mut self, o: Eff) {
            self.set_ |= o.set_;
            self.sense_ |= o.sense_;
            self.propose_ |= o.propose_;
            self.ai_ |= o.ai_;
        }
        fn fits(self, eff: Effect) -> bool {
            (!self.set_ || eff.allows_set())
                && (!self.sense_ || eff.allows_sense())
                && (!self.propose_ || eff.allows_propose())
                && !self.ai_ // ai(...) as a call is never allowed except via propose stmt
        }
        fn names(self) -> Vec<&'static str> {
            let mut v = Vec::new();
            if self.set_ { v.push("set"); }
            if self.sense_ { v.push("sense"); }
            if self.propose_ { v.push("propose"); }
            if self.ai_ { v.push("ai"); }
            v
        }
    }
    fn expr_eff(e: &HExpr, calls: &mut Vec<String>, eff: &mut Eff) {
        match &e.kind {
            HExprKind::Call(name, args) => {
                match name.as_str() {
                    "sense" => eff.sense_ = true,
                    "ai" => eff.ai_ = true,
                    _ => calls.push(name.clone()),
                }
                for a in args { expr_eff(a, calls, eff); }
            }
            HExprKind::Bin(_, l, r) => { expr_eff(l, calls, eff); expr_eff(r, calls, eff); }
            HExprKind::Index(_, i) => expr_eff(i, calls, eff),
            HExprKind::Not(x) => expr_eff(x, calls, eff),
            _ => {}
        }
    }
    fn body_eff(body: &[HStmt], calls: &mut Vec<String>, eff: &mut Eff) {
        for s in body {
            match &s.kind {
                HStmtKind::SetMotor(_, e) => { eff.set_ = true; expr_eff(e, calls, eff); }
                HStmtKind::Propose(_, _) => eff.propose_ = true,
                HStmtKind::Let(_, e) | HStmtKind::Assign(_, e) | HStmtKind::Return(e)
                | HStmtKind::Expr(e) => expr_eff(e, calls, eff),
                HStmtKind::Print(es) => { for e in es { expr_eff(e, calls, eff); } }
                HStmtKind::If(c, t, el) => { expr_eff(c, calls, eff); body_eff(t, calls, eff); body_eff(el, calls, eff); }
                HStmtKind::For(_, _, _, b) => body_eff(b, calls, eff),
                _ => {}
            }
        }
    }
    let fn_index: std::collections::HashMap<&str, usize> =
        p.fns.iter().enumerate().map(|(i, f)| (f.name.as_str(), i)).collect();
    // direct effects + direct user-fn callees per fn
    let mut direct: Vec<Eff> = Vec::with_capacity(p.fns.len());
    let mut callees: Vec<Vec<String>> = Vec::with_capacity(p.fns.len());
    for f in &p.fns {
        let mut eff = Eff::default();
        let mut calls = Vec::new();
        body_eff(&f.body, &mut calls, &mut eff);
        direct.push(eff);
        callees.push(calls);
    }
    // fixed point (monotone union; terminates even with recursion)
    let mut summary = direct.clone();
    loop {
        let mut changed = false;
        for i in 0..p.fns.len() {
            let mut s = summary[i];
            for c in &callees[i] {
                if let Some(&j) = fn_index.get(c.as_str()) {
                    let before = (s.set_, s.sense_, s.propose_, s.ai_);
                    s.union(summary[j]);
                    if (s.set_, s.sense_, s.propose_, s.ai_) != before { changed = true; }
                }
            }
            summary[i] = s;
        }
        if !changed { break; }
    }
    // cycles / reachability: a fn that (transitively) calls itself
    // inherits *all* effects of its cycle strongly-connected component,
    // which the fixed point already unions — that is the fail-closed part:
    // a recursive fn whose cycle contains set/sense/propose/ai carries
    // those effects to every call site. Pure cycles with no effects
    // (bounded by the interpreter call-depth trap, C-HUN-01) add nothing.
    let eff_of = |name: &str| -> Option<Eff> { fn_index.get(name).map(|&i| summary[i]) };

    fn walk_expr(e: &HExpr, eff: Effect, out: &mut Vec<String>, eff_of: &dyn Fn(&str) -> Option<Eff>, p: &HProgram, present: &std::collections::HashMap<String, String>) {
        // B74: an undeclared variable name must fail closed — mirror
        // checker ty_of_var. Joint/sensor/proposal_<joint> names and
        // arguments of sense/guard etc. are Var nodes too, but those
        // call arms already validate them by name; bare joint reads are
        // legal (B7b). `print(unknownvar)` previously ran ok with an
        // empty line because HIR never checked names (B64 log).
        if let HExprKind::Var(name) = &e.kind {
            let known = p.joints.iter().any(|(n, _)| n == name)
                || p.sensors.iter().any(|(n, _)| n == name)
                || (name.strip_prefix("proposal_").map(|j| p.joints.iter().any(|(n, _)| n == j)).unwrap_or(false))
                || !matches!(e.ty, crate::checker::Ty::Unknown);
            if !known {
                out.push(format!("line {}: unknown variable '{name}'", e.line));
            }
            return;
        }
        match &e.kind {
            HExprKind::Call(name, args) => {
                // B15 builtins + unknown-call parity (mirror checker
                // ty_of_call): every call in HIR must be a known builtin
                // or a declared user fn; anything else fails closed.
                // Builtin rules mirror the checker exactly:
                // sense(1 sensor var) / present(1) / guard(2: value,
                // joint var) / unwrap_untrusted(1 Untrusted) /
                // to_int(1 dimensionless F64) / ai(never a bare call) /
                // print(1). Unannotated-Unknown values stay unchecked
                // where the checker also leaves them to the next gate.
                {
                    use crate::checker::Ty;
                    const BUILTINS: &[&str] = BUILTIN_CALLS;
                    let is_user_fn = p.fns.iter().any(|f| &f.name == name);
                    if !BUILTINS.contains(&name.as_str()) && !is_user_fn {
                        out.push(format!("line {}: unknown call '{name}'", e.line));
                    }
                    match name.as_str() {
                        "sense" => {
                            if args.len() != 1 {
                                out.push(format!("line {}: sense needs exactly 1 argument", e.line));
                            } else if let HExprKind::Var(s) = &args[0].kind {
                                if !p.sensors.iter().any(|(n, _)| n == s) {
                                    out.push(format!("line {}: '{s}' is not a declared sensor", e.line));
                                }
                            } else {
                                out.push(format!("line {}: sense argument must be a sensor name", e.line));
                            }
                        }
                        "present" => {
                            if args.len() != 1 {
                                out.push(format!("line {}: present needs exactly 1 argument", e.line));
                            }
                        }
                        "guarded_ok" => {
                            // B67 mirror: exactly 1 arg naming a declared joint.
                            if args.len() != 1 {
                                out.push(format!("line {}: guarded_ok needs exactly 1 argument (a joint name)", e.line));
                            } else if let HExprKind::Var(s) = &args[0].kind {
                                if !p.joints.iter().any(|(n, _)| n == s) {
                                    out.push(format!("line {}: '{s}' is not a joint", e.line));
                                }
                            } else {
                                out.push(format!("line {}: guarded_ok argument must be a joint name", e.line));
                            }
                        }
                        "overruns" => {
                            // B70 mirror: read-only counter, takes no arguments.
                            if !args.is_empty() {
                                out.push(format!("line {}: overruns takes no arguments", e.line));
                            }
                        }
                        "guard" => {
                            if args.len() != 2 {
                                out.push(format!("line {}: guard needs (value, joint)", e.line));
                            } else {
                                match &args[0].ty {
                                    Ty::Guarded(_, _) => out.push(format!("line {}: guard value already guarded", e.line)),
                                    Ty::Untrusted(jj, u) => out.push(format!("line {}: guard cannot take Untrusted directly: use unwrap_untrusted first (got Untrusted({jj:?},{u:?}))", e.line)),
                                    Ty::Missing => out.push(format!("line {}: guard cannot take a possibly-Missing value: check present() first", e.line)),
                                    _ => {}
                                }
                                if !matches!(&args[1].kind, HExprKind::Var(_)) {
                                    out.push(format!("line {}: guard second argument must be a joint name", e.line));
                                }
                            }
                        }
                        "unwrap_untrusted" => {
                            // B44: unwrap inside a user fn is a compile
                            // error in the AST checker (provenance laundering
                            // through a declared return type). Mirror it
                            // structurally here — regardless of .ty — so
                            // no re-annotation can hide it. reflex (and
                            // main/think, already gated by their own rules)
                            // keeps the type-based checks below.
                            if eff == Effect::Fn {
                                out.push(format!("line {}: `unwrap_untrusted` is not allowed inside a user fn: proposals must be unwrapped in reflex inside present(...) (provenance cannot cross a fn boundary; SPEC §6)", e.line));
                            } else if args.len() != 1 {
                                out.push(format!("line {}: unwrap_untrusted needs 1 argument", e.line));
                            } else {
                                // M4 red-team breach 35: outside a
                                // present() branch the proposal leaf is
                                // Unknown in lower(), and the old
                                // Unknown/Missing skip let
                                // unwrap_untrusted(proposal_<j>) in main
                                // through to a runtime trap. SPEC §6:
                                // unwrap is legal ONLY on a value
                                // narrowed by present() in this block —
                                // decide structurally from the threaded
                                // `present` map, never from .ty alone.
                                let narrowed = matches!(&args[0].kind,
                                    HExprKind::Var(n) if present.contains_key(n));
                                let concrete_ok = matches!(args[0].ty, Ty::Untrusted(_, _));
                                if !narrowed && !concrete_ok {
                                    out.push(format!("line {}: unwrap_untrusted({}) outside present() branch (SPEC §6)", e.line,
                                        match &args[0].kind { HExprKind::Var(n) => n.clone(), _ => "?".to_string() }));
                                } else if !matches!(args[0].ty, Ty::Unknown)
                                    && !matches!(args[0].ty, Ty::Untrusted(_, _))
                                    && !matches!(args[0].ty, Ty::Missing) {
                                    out.push(format!("line {}: unwrap_untrusted expects Untrusted<T> (from a present proposal), got {:?}", e.line, args[0].ty));
                                }
                            }
                        }
                        "isfinite" => {
                            // D35.3 mirror: exactly 1 numeric argument.
                            if args.len() != 1 {
                                out.push(format!("line {}: isfinite needs exactly 1 argument", e.line));
                            } else if matches!(args[0].ty, Ty::Untrusted(_, _) | Ty::Guarded(_, _) | Ty::Missing | Ty::Str | Ty::Bool) {
                                out.push(format!("line {}: isfinite expects a numeric value", e.line));
                            }
                        }
                        "to_rad" | "to_deg" | "to_m" | "to_mm" => {
                            // D35.4 mirror: exactly 1 arg of the exact source unit.
                            if args.len() != 1 {
                                out.push(format!("line {}: {name} needs exactly 1 argument", e.line));
                            } else {
                                let src_u = match name.as_str() { "to_rad" => "deg", "to_deg" => "rad", "to_m" => "mm", _ => "m" };
                                if let Ty::F64(u) = &args[0].ty {
                                    if u != src_u {
                                        out.push(format!("line {}: {name} expects a {src_u} value, got F64({u:?})", e.line));
                                    }
                                } else if !matches!(args[0].ty, Ty::Unknown) {
                                    out.push(format!("line {}: {name} expects a {src_u} value", e.line));
                                }
                            }
                        }
                        "to_int" => {
                            if args.len() != 1 {
                                out.push(format!("line {}: to_int needs 1 argument", e.line));
                            } else if let Ty::F64(u) = &args[0].ty {
                                if !u.is_empty() {
                                    out.push(format!("line {}: to_int expects dimensionless f64, got F64({u:?})", e.line));
                                }
                            }
                        }
                        "print" => {
                            if args.is_empty() {
                                out.push(format!("line {}: print needs at least 1 argument", e.line));
                            }
                        }
                        "__true" | "__false" if !args.is_empty() => {
                            out.push(format!("line {}: '{name}' needs 0 arguments", e.line));
                        }
                        _ => {}
                    }
                }
                if name == "sense" && !eff.allows_sense() {
                    out.push(format!("line {}: `sense` allowed only in reflex (effect={})", e.line, eff.name()));
                }
                // D91: `present(<sensor>)` narrows the sensor to its value
                // inside the branch, so it is a sensor read and follows the
                // same context rule as `sense`. A sensor name is refused
                // here even if a local shadows it (fail closed).
                if name == "present" && !eff.allows_sense() {
                    if let Some(HExprKind::Var(v)) = args.first().map(|a| &a.kind) {
                        if p.sensors.iter().any(|(n, _)| n == v) {
                            out.push(format!("line {}: `present({v})` names sensor '{v}' and is allowed only in reflex, like `sense` (effect={}; SPEC §4, D91)", e.line, eff.name()));
                        }
                    }
                }
                if name == "ai" {
                    out.push(format!("line {}: `ai(...)` only via propose in think (effect={})", e.line, eff.name()));
                }
                // user-fn call site: callee's transitive effects must fit
                // the caller's context (SPEC §7: callable under the caller's restrictions).
                // Builtins are gated by the checks above / their own rules;
                // anything else unknown to HIR and not a user fn is left to
                // the AST checker, but a *known* user fn is checked here.
                if let Some(ce) = eff_of(name) {
                    if !ce.fits(eff) {
                        out.push(format!(
                            "line {}: call to '{name}' carries effect(s) [{}] not allowed in {} (C-HUN-03: user-fn effects follow the caller)",
                            e.line, ce.names().join(", "), eff.name()
                        ));
                    }
                }
                // B14 call-site typing (mirror checker B11): a known
                // user fn's arguments must match its DECLARED param
                // types; F64P proposal values never enter a user fn
                // (params carry no provenance). Unknown declared type
                // (unannotated) stays unchecked -> fail-closed at guard.
                if let Some(callee) = p.fns.iter().find(|f| &f.name == name) {
                    if args.len() != callee.params.len() {
                        out.push(format!("line {}: call to '{name}' needs {} argument(s), got {}", e.line, callee.params.len(), args.len()));
                    } else {
                        for (i, (a, (_, want))) in args.iter().zip(callee.params.iter()).enumerate() {
                            use crate::checker::Ty;
                            if matches!(want, Ty::Unknown) { continue; }
                            match (&a.ty, want) {
                                (Ty::F64P(u, origin), Ty::F64(wu)) if u == wu => {
                                    out.push(format!("line {}: call to '{name}': argument {} is an unwrapped proposal for '{origin}' — proposal values cannot enter a user fn (provenance would be lost; SPEC §6) [hint: inline the scaling at the guard site instead, e.g. guard(raw * 2.0, {origin}); or pass a plain value and apply the fn to ordinary data]", e.line, i + 1));
                                }
                                (got, want) if got != want && !matches!(got, Ty::Unknown) => {
                                    out.push(format!("line {}: call to '{name}': argument {} does not match declared type {:?}, got {:?}", e.line, i + 1, want, got));
                                }
                                _ => {}
                            }
                        }
                    }
                }
                for a in args {
                    walk_expr(a, eff, out, eff_of, p, present);
                }
            }
            HExprKind::Num(v, unit, is_int) => {
                // M3/2c-B6 literal parity (ty_of_expr): an integer literal
                // must fit i32. A unit-carrying literal is F64, never i32.
                if *is_int && unit.is_empty() && (*v > i32::MAX as f64 || *v < i32::MIN as f64) {
                    out.push(format!("line {}: i32 literal out of range (overflow)", e.line));
                }
            }
            HExprKind::Bin(op, l, r) => {
                // M3/2c-B6 literal parity (ty_of_bin): literal zero divisor
                // is a compile error (SPEC §3).
                if *op == "/" {
                    if let HExprKind::Num(0.0, _, _) = r.kind {
                        out.push(format!("line {}: division by literal zero", e.line));
                    }
                }
                // B13 binop parity (mirror checker ty_of_bin): wrapper
                // types (Untrusted/Guarded/Missing) never enter
                // arithmetic; '+'/'-' need same-unit numeric operands
                // (F64P provenance mixes rejected); '*'/'/' follow the
                // SPEC §3 dimension table; comparisons need matching
                // types. Decisions use the operands' annotated `.ty`
                // (lower() derives them from the checked AST), so a
                // mutated/lying annotation is still caught here.
                // Unknown operands stay unchecked (unannotated
                // param/return producers are fail-closed at guard).
                binop_violations(op, l, r, e.line, out);
                walk_expr(l, eff, out, eff_of, p, present);
                walk_expr(r, eff, out, eff_of, p, present);
            }
            HExprKind::Index(_, i) => walk_expr(i, eff, out, eff_of, p, present),
            HExprKind::Not(x) => {
                // D79: `!` takes a bool only. Unknown (an unannotated fn
                // result, an undeclared name) is not known to be a bool,
                // so it fails closed here too.
                if !matches!(x.ty, crate::checker::Ty::Bool) {
                    out.push(format!("line {}: `!` needs a bool operand, got {:?} (SPEC section 3, D79)", e.line, x.ty));
                }
                walk_expr(x, eff, out, eff_of, p, present);
            }
            _ => {}
        }
    }
    fn binop_violations(op: &str, l: &HExpr, r: &HExpr, line: usize, out: &mut Vec<String>) {
        use crate::checker::Ty;
        let (lt, rt) = (&l.ty, &r.ty);
        // Wrapper types never enter arithmetic (SPEC §6/§4), any op.
        for (t, what) in [(lt, "left"), (rt, "right")] {
            match t {
                Ty::Untrusted(_, _) => out.push(format!("line {line}: Untrusted value on {what} of '{op}': unwrap with unwrap_untrusted inside present() first")),
                Ty::Guarded(_, _) => out.push(format!("line {line}: Guarded value on {what} of '{op}': guarded values go only to set")),
                Ty::Missing => out.push(format!("line {line}: possibly-Missing value on {what} of '{op}': check present() first")),
                _ => {}
            }
        }
        fn unit_of(t: &Ty) -> Option<&str> {
            match t { Ty::F64(u) => Some(u.as_str()), Ty::F64P(u, _) => Some(u.as_str()), _ => None }
        }
        fn origin_of(t: &Ty) -> Option<&str> {
            match t { Ty::F64P(_, o) => Some(o.as_str()), _ => None }
        }
        match op {
            "+" | "-" => {
                if matches!(lt, Ty::Unknown) || matches!(rt, Ty::Unknown) { return; }
                if matches!((lt, rt), (Ty::I32, Ty::I32)) { return; }
                match (unit_of(lt), unit_of(rt)) {
                    (Some(a), Some(b)) => {
                        if a != b {
                            out.push(format!("line {line}: unit mismatch in '{op}': {a:?} vs {b:?}"));
                        } else if let (Some(o1), Some(o2)) = (origin_of(lt), origin_of(rt)) {
                            if o1 != o2 {
                                out.push(format!("line {line}: cannot mix proposals for '{o1}' and '{o2}' in '{op}': origins differ"));
                            }
                        }
                    }
                    _ => out.push(format!("line {line}: '{op}' needs matching numeric operands, got {lt:?} and {rt:?}")),
                }
            }
            "*" => {
                if matches!(lt, Ty::Unknown) || matches!(rt, Ty::Unknown) { return; }
                // K-02/D24 mirror: proposal scaled by dimensionless keeps
                // origin; proposal x proposal / physical factor rejected.
                let f64p = |t: &Ty| matches!(t, Ty::F64P(_, _));
                let dimless = |t: &Ty| matches!(t, Ty::F64(w) if w.is_empty()) || matches!(t, Ty::I32);
                if f64p(lt) && f64p(rt) {
                    out.push(format!("line {line}: '*' cannot multiply two proposal values (SPEC §6/D24)"));
                    return;
                }
                if f64p(lt) || f64p(rt) {
                    let other = if f64p(lt) { rt } else { lt };
                    if !dimless(other) {
                        out.push(format!("line {line}: proposal value may only be scaled by a dimensionless factor (SPEC §6/D24), got {other:?}"));
                    }
                    return;
                }
                let ok = match (lt, rt) {
                    (Ty::F64(a), Ty::F64(b)) => {
                        a.is_empty() || b.is_empty()
                            || (a == "N" && b == "m") || (a == "m" && b == "N")
                            || (a == "m/s" && b == "s") || (a == "s" && b == "m/s")
                            || (a == "rad/s" && b == "s") || (a == "s" && b == "rad/s")
                            || (a == "kg" && b == "m/s2") || (a == "m/s2" && b == "kg")
                            || (a == "m/s2" && b == "s") || (a == "s" && b == "m/s2")
                            || (a == "rad/s2" && b == "s") || (a == "s" && b == "rad/s2")
                            || (a == "kg/s" && b == "s") || (a == "s" && b == "kg/s")
                            || (a == "N/s" && b == "s") || (a == "s" && b == "N/s")
                    }
                    (Ty::I32, Ty::I32) => true,
                    (Ty::F64(_), Ty::I32) | (Ty::I32, Ty::F64(_)) => true,
                    _ => false,
                };
                if !ok {
                    out.push(format!("line {line}: '*' operand types {lt:?} and {rt:?} do not form a physical product (SPEC §3 v0.2)"));
                }
            }
            "/" => {
                if matches!(lt, Ty::Unknown) || matches!(rt, Ty::Unknown) { return; }
                // K-02/D24 mirror (see '*' above).
                let f64p = |t: &Ty| matches!(t, Ty::F64P(_, _));
                let dimless = |t: &Ty| matches!(t, Ty::F64(w) if w.is_empty()) || matches!(t, Ty::I32);
                if f64p(lt) {
                    if !dimless(rt) {
                        out.push(format!("line {line}: proposal value may only be divided by a dimensionless factor (SPEC §6/D24), got {rt:?}"));
                    }
                    return;
                }
                if f64p(rt) {
                    out.push(format!("line {line}: '/' cannot divide by a proposal value (SPEC §6/D24)"));
                    return;
                }
                let ok = match (lt, rt) {
                    (Ty::F64(a), Ty::F64(b)) => {
                        !(a.is_empty() && !b.is_empty())
                            && ((b == "s" && (a == "m" || a == "rad" || a == "kg" || a == "N"))
                                || (a == "kg" && b == "kg/s") || (a == "N" && b == "N/s")
                                || (a == "m" && b == "m/s") || (a == "rad" && b == "rad/s")
                                || (a == "m/s" && b == "m/s2") || (a == "rad/s" && b == "rad/s2")
                                || (a == "J" && b == "m") || (a == "J" && b == "N")
                                || (a == "m/s" && b == "s") || (a == "rad/s" && b == "s")
                                || (a == "N" && b == "kg") || (a == "N" && b == "m/s2")
                                || a == b || b.is_empty())
                    }
                    (Ty::I32, Ty::I32) => true,
                    (Ty::F64(a), Ty::I32) if a.is_empty() => true,
                    _ => false,
                };
                if !ok {
                    out.push(format!("line {line}: '/' operand types {lt:?} and {rt:?} do not form an allowed quotient (SPEC §3 v0.2)"));
                }
            }
            "&&" | "||" => {
                // D82: both operands must be bool (any type was accepted,
                // and a non-bool counted as false at run time). Wrapper
                // types are already reported above.
                for (t, what) in [(lt, "left"), (rt, "right")] {
                    if !matches!(t, Ty::Bool | Ty::Untrusted(_, _) | Ty::Guarded(_, _) | Ty::Missing) {
                        out.push(format!("line {line}: '{op}' needs bool operands, got {t:?} on the {what} (SPEC section 3, D82)"));
                    }
                }
            }
            ">" | "<" | ">=" | "<=" | "==" | "!=" => {
                if matches!(lt, Ty::Unknown) || matches!(rt, Ty::Unknown) { return; }
                // D35.2 mirror: F64P compares with same-unit F64 (either
                // order) and with same-origin F64P; cross-origin never.
                fn num_unit(t: &Ty) -> Option<(&str, Option<&str>)> {
                    match t {
                        Ty::F64(u) => Some((u.as_str(), None)),
                        Ty::F64P(u, o) => Some((u.as_str(), Some(o.as_str()))),
                        _ => None,
                    }
                }
                let ok = matches!((lt, rt), (Ty::I32, Ty::I32) | (Ty::Bool, Ty::Bool))
                    || matches!((lt, rt), (Ty::F64(a), Ty::F64(b)) if a == b)
                    || match (num_unit(lt), num_unit(rt)) {
                        (Some((ua, oa)), Some((ub, ob))) if ua == ub => match (oa, ob) {
                            (Some(_), None) | (None, Some(_)) => true,
                            (Some(x), Some(y)) => x == y,
                            (None, None) => true,
                        },
                        _ => false,
                    };
                if !ok {
                    out.push(format!("line {line}: comparison '{op}' needs matching types, got {lt:?} and {rt:?} [hint: convert with to_rad/to_m/to_deg/to_mm so both sides carry the same unit, and compare a proposal only against its own joint's values (SPEC section 3/6, D35)]"));
                }
            }
            _ => {}
        }
    }
    fn proposal_unit(name: &str, p: &HProgram) -> Option<String> {
        let j = name.strip_prefix("proposal_")?;
        p.joints.iter().find(|(n, _)| n == j).map(|(_, u)| u.clone())
    }
    fn set_guard_violations(joint: &str, e: &HExpr, line: usize, p: &HProgram, present: &std::collections::HashMap<String, String>, guarded: &std::collections::HashMap<String, String>, var_origins: &std::collections::HashMap<String, String>) -> Vec<String> {
        let mut v = Vec::new();
        let ju = match p.joints.iter().find(|(n, _)| n == joint) {
            Some((_, u)) => u.clone(),
            None => { v.push(format!("line {line}: '{joint}' is not a joint")); return v; }
        };
        // M3/2c-B7: only guard(<value in joint unit>, <joint>) may feed set.
        // One guard call, target joint == set joint, unit from the value
        // literal/type (mirrors checker's guard+set rules, no env needed).
        // B9: `let g = guard(x, j); set j = g` — a Var bound earlier in
        // this block to Guarded(j, _) feeds set for j only. walk_stmts
        // tracks those bindings in `guarded` (name -> joint); rebinding
        // a name to a non-guard RHS drops the entry (fail-closed).
        if let HExprKind::Var(name) = &e.kind {
            return match guarded.get(name) {
                Some(gj) if gj == joint => v,
                Some(gj) => {
                    v.push(format!("line {line}: guarded value for joint '{gj}' cannot set joint '{joint}': guard(x, {gj}) may only feed `set {gj}`, got Guarded({gj:?})"));
                    v
                }
                None => {
                    v.push(format!("line {line}: set needs Guarded<T> from guard(..., {joint}), got {:?}", e.ty));
                    v
                }
            };
        }
        let shaped = if let HExprKind::Call(name, args) = &e.kind {
            name == "guard" && args.len() == 2
                && matches!(&args[1].kind, HExprKind::Var(j) if j == joint)
        } else { false };
        if !shaped {
            v.push(format!("line {line}: set needs Guarded<T> from guard(..., {joint}), got {:?}", e.ty));
            return v;
        }
        if let HExprKind::Call(_, args) = &e.kind {
            // K-02/D24 close-out: a scaled proposal reaches this site as a
            // Bin node whose `.ty` is computed from operand `.ty`s — a
            // lying operand claim (e.g. raw re-annotated F64) would pass
            // under the top-level match below. Walk the value expression
            // structurally: every proposal-origin leaf under a '*'/'/'
            // must be scaled ONLY by dimensionless factors, and any
            // claimed-plain leaf must not hide an unwrap_untrusted call.
            fn scale_walk(h: &HExpr, scaled: bool, joint: &str, line: usize, var_origins: &std::collections::HashMap<String, String>, out: &mut Vec<String>) -> bool {
                fn leaf_origin(h: &HExpr, var_origins: &std::collections::HashMap<String, String>) -> Option<String> {
                    match &h.kind {
                        HExprKind::Call(n, inner) if n == "unwrap_untrusted" && inner.len() == 1 => {
                            if let HExprKind::Var(name) = &inner[0].kind {
                                if let Some(o) = name.strip_prefix("proposal_") { return Some(o.to_string()); }
                                return var_origins.get(name).cloned();
                            }
                            None
                        }
                        HExprKind::Var(name) => var_origins.get(name).cloned(),
                        _ => None,
                    }
                }
                match &h.kind {
                    HExprKind::Bin(op, l, r) if *op == "*" || *op == "/" => {
                        let lo = leaf_origin(l, var_origins);
                        let ro = leaf_origin(r, var_origins);
                        if lo.is_some() && ro.is_some() {
                            // distinguish the honest same-origin rejection from a
                            // mislabelled claim by naming both origins
                            out.push(format!("line {line}: '*'/' cannot combine two proposal values origins={lo:?},{ro:?} (SPEC §6/D24)"));
                            return false;
                        }
                        if lo.is_some() || ro.is_some() {
                            if *op == "/" && ro.is_some() {
                                out.push(format!("line {line}: '/' cannot divide by a proposal value (SPEC §6/D24)"));
                                return false;
                            }
                            // The proposal-bearing operand must itself carry
                            // F64P provenance in its annotation. An F64 claim
                            // here is a laundered type (D15/B19 pattern): the
                            // structure says proposal, the .ty says plain.
                            let prop_node = if lo.is_some() { l } else { r };
                            if !matches!(prop_node.ty, crate::checker::Ty::F64P(_, _)) {
                                out.push(format!("line {line}: proposal operand mislabelled as plain {:?} (SPEC §6/D24)", prop_node.ty));
                                return false;
                            }
                            let other = if lo.is_some() { r } else { l };
                            let dimless = matches!(&other.ty, crate::checker::Ty::F64(u) if u.is_empty()) || matches!(other.ty, crate::checker::Ty::I32);
                            if !dimless {
                                out.push(format!("line {line}: proposal value may only be scaled by a dimensionless factor (SPEC §6/D24)"));
                                return false;
                            }
                            let origin = lo.or(ro).unwrap();
                            if origin != joint {
                                out.push(format!("line {line}: proposal for joint '{origin}' cannot drive joint '{joint}' (SPEC §6/D24)"));
                                return false;
                            }
                        }
                        scale_walk(l, true, joint, line, var_origins, out) && scale_walk(r, true, joint, line, var_origins, out)
                    }
                    HExprKind::Call(n, _) if n == "unwrap_untrusted" => {
                        if scaled {
                            if let Some(origin) = leaf_origin(h, var_origins) {
                                if origin != joint {
                                    out.push(format!("line {line}: proposal for joint '{origin}' cannot drive joint '{joint}' (SPEC §6/D24)"));
                                    return false;
                                }
                            }
                        }
                        true
                    }
                    HExprKind::Bin(_, l, r) => scale_walk(l, scaled, joint, line, var_origins, out) && scale_walk(r, scaled, joint, line, var_origins, out),
                    HExprKind::Call(_, a) => a.iter().all(|x| scale_walk(x, scaled, joint, line, var_origins, out)),
                    HExprKind::Index(_, i) => scale_walk(i, scaled, joint, line, var_origins, out),
                    HExprKind::Not(x) => scale_walk(x, scaled, joint, line, var_origins, out),
                    _ => true,
                }
            }
            let mut scale_violations: Vec<String> = Vec::new();
            let scale_ok = scale_walk(&args[0], false, joint, line, var_origins, &mut scale_violations);
            if !scale_ok {
                v.extend(scale_violations);
                return v;
            }
            // B8: `Unknown` is decided structurally, never silently
            // accepted (B7 fail-open is closed). unwrap_untrusted(x)
            // yields F64(unit of x): a proposal_<joint> var carries its
            // joint's unit by name, but only inside a present() branch
            // for that exact name (walk_stmts threads it via `present`).
            // Any other Unknown here (user-fn param/return, producer
            // the checker would already have rejected, or a binop on
            // Unknown operands) has no decidable unit at this site and
            // is left to the AST checker, which remains first gate
            // until B9 (full HIR type env) lands. This is a known,
            // narrow fail-open residual, not a silent pass of the
            // proposal chain above (which B8 now decides by name).
            let value_unit: Option<String> = match &args[0].ty {
                crate::checker::Ty::F64(u) => Some(u.clone()),
                // B19: a concrete F64P carries its own unit + origin —
                // decide from the type itself (origin must equal the
                // set joint; mirror checker B10 guard rule).
                crate::checker::Ty::F64P(u, origin) => {
                    if origin != "*" && *origin != joint {
                        v.push(format!("line {line}: proposal for joint '{origin}' cannot drive joint '{joint}': guard(x, {joint}) needs a value from proposal_{joint} or an ordinary value"));
                        return v;
                    }
                    // B19b: F64P minted by unwrap_untrusted is only
                    // legitimate inside the present() branch of its
                    // source — an unwrap call whose inner var is not
                    // narrowed here is rejected even though the type
                    // looks fine (mirror checker: unwrap outside
                    // present is a compile error). Plain F64P values
                    // (let-bound aliases) are not unwrap calls and
                    // keep the origin check above only.
                    if let HExprKind::Call(n, inner) = &args[0].kind {
                        if n == "unwrap_untrusted" && inner.len() == 1 {
                            if let HExprKind::Var(name) = &inner[0].kind {
                                if !present.contains_key(name) {
                                    v.push(format!("line {line}: unwrap_untrusted({name}) outside present() branch"));
                                    return v;
                                }
                            }
                        }
                    }
                    Some(u.clone())
                }
                crate::checker::Ty::Untrusted(jj, u) => {
                    v.push(format!("line {line}: guard cannot take Untrusted directly: unwrap_untrusted first (got Untrusted({jj:?},{u:?})))"));
                    return v;
                }
                crate::checker::Ty::Unknown => match &args[0].kind {
                    HExprKind::Call(n, inner) if n == "unwrap_untrusted" && inner.len() == 1 => {
                        match &inner[0].kind {
                            HExprKind::Var(name) if present.contains_key(name) => {
                                // B8-alias: `present` maps a name to its
                                // proposal unit. Direct proposal_<joint>
                                // names resolve by joint name; a `let`
                                // alias bound earlier in this same block
                                // (walk_stmts, sequential) resolves to the
                                // unit of the proposal it was bound from.
                                // B10: source joint follows the proposal
                                // name (direct or via alias stored joint).
                                match present.get(name).cloned() {
                                    Some(enc) => {
                                        let mut it = enc.splitn(2, '\u{1}');
                                        let sj = it.next().unwrap_or("").to_string();
                                        let su = it.next().unwrap_or("").to_string();
                                        if su.is_empty() { None } else {
                                            if sj != joint {
                                                v.push(format!("line {line}: proposal for joint '{sj}' cannot drive joint '{joint}': guard(x, {joint}) needs a value from proposal_{joint} or an ordinary value"));
                                                return v;
                                            }
                                            Some(su)
                                        }
                                    }
                                    None => {
                                        let sj = name.strip_prefix("proposal_").unwrap_or("").to_string();
                                        if !sj.is_empty() && sj != joint {
                                            v.push(format!("line {line}: proposal for joint '{sj}' cannot drive joint '{joint}': guard(x, {joint}) needs a value from proposal_{joint} or an ordinary value"));
                                            return v;
                                        }
                                        proposal_unit(name, p)
                                    }
                                }
                            }
                            HExprKind::Var(name) => {
                                v.push(format!("line {line}: unwrap_untrusted({name}) outside present() branch"));
                                return v;
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                },
                other => Some(format!("{other:?}")),
            };
            if let Some(u) = value_unit {
                if u != ju {
                    v.push(format!("line {line}: unit mismatch: guard value is {u:?} but joint '{joint}' is {ju:?}"));
                }
            } else if matches!(args[0].ty, crate::checker::Ty::Unknown) {
                // B20 fail-closed: an Unknown guard value with no
                // decidable unit (not an unwrap-in-present) must not
                // silently pass to the AST checker — HIR alone now
                // rejects it, which is required before the AST checker
                // can ever be removed (B19 left this residual open).
                v.push(format!("line {line}: guard value has wrong type Unknown (fail-closed at set-site: no decidable unit for joint '{joint}')"));
            }
        }
        v
    }
    fn present_target_of(cond: &HExpr) -> Option<String> {
        // B8 narrowing target, mirrors checker present_target():
        // present(proposal_<joint>) -> Some("proposal_<joint>"),
        // present(sense <sensor>) -> Some(sensor), present(var) -> Some(var).
        if let HExprKind::Call(f, a) = &cond.kind {
            if f == "present" && a.len() == 1 {
                return match &a[0].kind {
                    HExprKind::Var(v) => Some(v.clone()),
                    HExprKind::Call(sf, sa) if sf == "sense" && sa.len() == 1 => {
                        match &sa[0].kind { HExprKind::Var(v) => Some(v.clone()), _ => None }
                    }
                    _ => None,
                };
            }
        }
        None
    }
    fn rhs_origin_assign(e: &HExpr, var_origins: &std::collections::HashMap<String, String>, ai_joints: &std::collections::HashMap<String, String>, p: &HProgram) -> Option<String> {
        // D38.2: same origin rules as the Let arm's rhs_origin, for Assign.
        match &e.kind {
            HExprKind::Call(n, inner) if n == "unwrap_untrusted" && inner.len() == 1 => {
                if let HExprKind::Var(v) = &inner[0].kind {
                    if let Some(o) = v.strip_prefix("proposal_") { return Some(o.to_string()); }
                    return var_origins.get(v).cloned();
                }
                None
            }
            HExprKind::Var(v) => {
                if let Some(o) = var_origins.get(v) { return Some(o.clone()); }
                if p.joints.iter().any(|(jn, _)| jn == v) { return ai_joints.get(v).cloned(); }
                None
            }
            HExprKind::Bin(op, l, r) if matches!(*op, "+" | "-" | "*" | "/") => {
                let lo = rhs_origin_assign(l, var_origins, ai_joints, p);
                let ro = rhs_origin_assign(r, var_origins, ai_joints, p);
                match (lo, ro) { (Some(a), None) | (None, Some(a)) => Some(a), (Some(a), Some(b)) if a == b => Some(a), _ => None }
            }
            _ => None,
        }
    }
    fn check_names(e: &HExpr, scopes: &Scopes, present: &std::collections::HashMap<String, String>, p: &HProgram, out: &mut Vec<String>) {
        match &e.kind {
            HExprKind::Var(name) => {
                let known = scopes.contains(name)
                    || present.contains_key(name)
                    || p.joints.iter().any(|(n, _)| n == name)
                    || is_bare_input(name, &p.joints, &p.sensors);
                if !known {
                    match scopes.ended_at(name) {
                        Some(l) => out.push(format!("line {}: unknown variable '{name}': it was declared at line {l} inside a block that has ended (a name bound with `let` inside if/else/for is visible only in that block; declare it before the block; SPEC section 7, D82)", e.line)),
                        None => out.push(format!("line {}: unknown variable '{name}'", e.line)),
                    }
                }
            }
            HExprKind::Bin(_, l, r) => {
                check_names(l, scopes, present, p, out);
                check_names(r, scopes, present, p, out);
            }
            HExprKind::Call(_, args) => {
                for a in args { check_names(a, scopes, present, p, out); }
            }
            HExprKind::Index(_, i) => check_names(i, scopes, present, p, out),
            HExprKind::Not(x) => check_names(x, scopes, present, p, out),
            HExprKind::Num(..) | HExprKind::StrLit(_) => {}
        }
    }
    // The walk threads each piece of checker state separately, as the AST checker does.
    #[allow(clippy::too_many_arguments)]
    fn walk_stmts(body: &[HStmt], out: &mut Vec<String>, eff_of: &dyn Fn(&str) -> Option<Eff>, p: &HProgram, present: &mut std::collections::HashMap<String, String>, guarded: &mut std::collections::HashMap<String, String>, ret_of: Option<(&str, &crate::checker::Ty)>, var_tys: &mut Scopes, var_origins: &mut std::collections::HashMap<String, String>, ai_joints: &mut std::collections::HashMap<String, String>) {
        for s in body {
            // D82: every name a statement reads must be visible here: a
            // variable in this block or an enclosing one, or a joint,
            // sensor or proposal_<joint> name. Checked first, so the
            // message names the real cause instead of a later type error.
            match &s.kind {
                HStmtKind::Let(_, e) | HStmtKind::Assign(_, e) | HStmtKind::SetMotor(_, e) | HStmtKind::Return(e) | HStmtKind::Expr(e) | HStmtKind::If(e, _, _) => {
                    check_names(e, var_tys, present, p, out);
                }
                HStmtKind::Print(es) => {
                    for e in es { check_names(e, var_tys, present, p, out); }
                }
                _ => {}
            }
            match &s.kind {
                HStmtKind::SetMotor(joint, e) => {
                    if !s.effect.allows_set() {
                        out.push(format!("line {}: think cannot `set` a motor (effect={})", s.line, s.effect.name()));
                    }
                    // D38.2 compile-time readback origin: a bare joint read
                    // (possibly via let/arith) of a joint whose current
                    // command was AI-sourced in this path may only guard
                    // that same joint. var_origins carries proposal origins
                    // from unwrap; ai_joints carries set-by-AI joints.
                    fn guard_arg_origin(e: &HExpr, var_origins: &std::collections::HashMap<String, String>, ai_joints: &std::collections::HashMap<String, String>, p: &HProgram) -> Option<String> {
                        match &e.kind {
                            HExprKind::Var(n) => {
                                if let Some(o) = var_origins.get(n) { return Some(o.clone()); }
                                if p.joints.iter().any(|(jn, _)| jn == n) { return ai_joints.get(n).cloned(); }
                                None
                            }
                            HExprKind::Bin(op, l, r) if matches!(*op, "+" | "-" | "*" | "/") => {
                                let lo = guard_arg_origin(l, var_origins, ai_joints, p);
                                let ro = guard_arg_origin(r, var_origins, ai_joints, p);
                                // D78: two different origins fail closed (the
                                // result carries both, so no joint takes it).
                                match (lo, ro) { (Some(a), None) | (None, Some(a)) => Some(a), (Some(a), Some(b)) if a == b => Some(a), (Some(a), Some(b)) => Some(crate::checker::merge_origins(&a, &b)), (None, None) => None }
                            }
                            HExprKind::Call(n, inner) if n == "unwrap_untrusted" && inner.len() == 1 => {
                                match &inner[0].kind {
                                    HExprKind::Var(v) => {
                                        if let Some(o) = v.strip_prefix("proposal_") { return Some(o.to_string()); }
                                        var_origins.get(v).cloned()
                                    }
                                    _ => None,
                                }
                            }
                            _ => None,
                        }
                    }
                    let is_guard = matches!(&e.kind, HExprKind::Call(n, a) if n == "guard" && a.len() == 2);
                    let arg_is_ai = is_guard && matches!(&e.kind, HExprKind::Call(_, a) if guard_arg_origin(&a[0], var_origins, ai_joints, p).is_some());
                    if is_guard {
                        if let HExprKind::Call(_, ga) = &e.kind {
                            if let Some(src) = guard_arg_origin(&ga[0], var_origins, ai_joints, p) {
                                if src.contains(',') {
                                    out.push(format!("line {}: value mixes the AI origins of joints {} and cannot drive joint '{joint}': a value computed from two different AI proposals may drive no joint (SPEC section 6, D78)", s.line, crate::checker::origin_list(&src)));
                                } else if src != *joint {
                                    out.push(format!("line {}: value read back from joint '{src}' (AI-sourced) cannot drive joint '{joint}': its AI origin is '{src}' (SPEC section 6, D38)", s.line));
                                }
                            }
                        }
                    }
                    out.extend(set_guard_violations(joint, e, s.line, p, present, guarded, var_origins));
                    // Record provenance of this set for later readbacks:
                    // AI arg -> this joint is AI-sourced; plain -> clears.
                    if arg_is_ai {
                        ai_joints.insert(joint.clone(), joint.clone());
                    } else {
                        ai_joints.remove(joint);
                    }
                    walk_expr(e, s.effect, out, eff_of, p, present);
                }
                HStmtKind::Propose(_, _) => {
                    if !s.effect.allows_propose() {
                        out.push(format!("line {}: `propose` allowed only in think (effect={})", s.line, s.effect.name()));
                    }
                }
                HStmtKind::Let(name, e) => {
                    use crate::checker::Ty;
                    // B22: binding a possibly-Missing value (sense/
                    // proposal outside present) is a violation —
                    // mirror checker SPEC §4. Inside present() the
                    // lowered .ty is concrete (F64/Untrusted/F64P),
                    // never Missing, so this only fires on real leaks.
                    if matches!(e.ty, Ty::Missing) {
                        let msg = format!("line {}: binding a possibly-Missing value without present() check (SPEC §4)", s.line);
                        // D82: `let x = <bare sensor or proposal_<joint>>`
                        // was typed Unknown before D82, and every use of x
                        // was already rejected ("unknown variable 'x'").
                        // Report the binding after the other rules so such
                        // programs keep their first message (as D53 does).
                        if matches!(&e.kind, HExprKind::Var(n) if is_bare_input(n, &p.joints, &p.sensors)) {
                            out.push(format!("{D82_LATE}{msg}"));
                        } else {
                            out.push(msg);
                        }
                    }
                    // D82 (invariant 5): a name keeps one type and unit for
                    // life. A second `let` of a visible name is allowed only
                    // in the same block and with exactly the same type (it
                    // rebinds the same variable). In a nested block it is an
                    // error even with the same type: the interpreter would
                    // overwrite the outer variable while the compiled binary
                    // shadowed it, so the two engines printed different values.
                    match var_tys.get(name).cloned() {
                        Some(old) => {
                            let at = var_tys.line_of(name).filter(|l| *l > 0).map(|l| format!("line {l}")).unwrap_or_else(|| "as a parameter".to_string());
                            if old != e.ty {
                                out.push(format!("line {}: '{name}' is already declared ({at}) as {old:?}; a second `let` cannot make it {:?} (a variable keeps its type and unit for life; SPEC section 7, D82)", s.line, e.ty));
                            } else if !var_tys.in_current_block(name) {
                                out.push(format!("line {}: '{name}' is already declared ({at}) in an enclosing block; a `let` in a nested block cannot declare it again (assign it with `{name} = ...`, or use a new name; SPEC section 7, D82)", s.line));
                            }
                        }
                        None => var_tys.declare(name, e.ty.clone(), s.line),
                    }
                    walk_expr(e, s.effect, out, eff_of, p, present);
                    // B9 guarded-var tracking (sequential, same block):
                    // bound to guard(x, j) -> guarded[name]=j; bound to
                    // another guarded var -> copy its joint; any other
                    // RHS (literal, binop, call, plain var) drops it.
                    match &e.kind {
                        HExprKind::Call(n, args) if n == "guard" && args.len() == 2 => {
                            if let HExprKind::Var(j) = &args[1].kind {
                                guarded.insert(name.clone(), j.clone());
                            } else {
                                guarded.remove(name);
                            }
                        }
                        HExprKind::Var(src) => {
                            match guarded.get(src).cloned() {
                                Some(gj) => { guarded.insert(name.clone(), gj); }
                                None => { guarded.remove(name); }
                            }
                        }
                        _ => { guarded.remove(name); }
                    }
                    // D24 structural origin tracking (mirror of guarded/present):
                    // name -> source joint when its RHS is (transitively, via
                    // +/- or dimensionless scaling) a proposal for that joint.
                    // Any other RHS drops the entry (fail-closed).
                    {
                        fn rhs_origin(e: &HExpr, var_origins: &std::collections::HashMap<String, String>, ai_joints: &std::collections::HashMap<String, String>, p: &HProgram) -> Option<String> {
                            match &e.kind {
                                HExprKind::Call(n, inner) if n == "unwrap_untrusted" && inner.len() == 1 => {
                                    if let HExprKind::Var(v) = &inner[0].kind {
                                        if let Some(o) = v.strip_prefix("proposal_") { return Some(o.to_string()); }
                                        return var_origins.get(v).cloned();
                                    }
                                    None
                                }
                                HExprKind::Var(v) => {
                                    if let Some(o) = var_origins.get(v) { return Some(o.clone()); }
                                    // D38.2: readback of an AI-set joint keeps origin.
                                    if p.joints.iter().any(|(jn, _)| jn == v) { return ai_joints.get(v).cloned(); }
                                    None
                                }
                                HExprKind::Bin(op, l, r) if matches!(*op, "+" | "-") => {
                                    let lo = rhs_origin(l, var_origins, ai_joints, p);
                                    let ro = rhs_origin(r, var_origins, ai_joints, p);
                                    match (lo, ro) {
                                        (Some(a), None) | (None, Some(a)) => Some(a),
                                        (Some(a), Some(b)) if a == b => Some(a),
                                        _ => None,
                                    }
                                }
                                HExprKind::Bin("*", l, r) => {
                                    let lo = rhs_origin(l, var_origins, ai_joints, p);
                                    let ro = rhs_origin(r, var_origins, ai_joints, p);
                                    let dimless = |t: &Ty| matches!(t, Ty::F64(u) if u.is_empty()) || matches!(t, Ty::I32);
                                    if lo.is_some() && ro.is_none() && dimless(&r.ty) { lo }
                                    else if ro.is_some() && lo.is_none() && dimless(&l.ty) { ro }
                                    else { None }
                                }
                                HExprKind::Bin("/", l, r) => {
                                    let lo = rhs_origin(l, var_origins, ai_joints, p);
                                    let dimless = matches!(&r.ty, Ty::F64(u) if u.is_empty()) || matches!(r.ty, Ty::I32);
                                    if lo.is_some() && dimless { lo } else { None }
                                }
                                _ => None,
                            }
                        }
                        match rhs_origin(e, var_origins, ai_joints, p) {
                            Some(o) => { var_origins.insert(name.clone(), o); }
                            None => { var_origins.remove(name); }
                        }
                    }
                    // B8-alias: sequential binding in this block. Only a
                    // direct Var bind propagates present-narrowing:
                    // `let raw = proposal_<joint>` (or another present
                    // alias) inside the branch makes `raw` present
                    // afterwards in this block. Any other RHS (binop,
                    // call, literal) drops the alias: fail-closed.
                    if let HExprKind::Var(src) = &e.kind {
                        if let Some(u) = present.get(src).cloned() {
                            if present.contains_key(src) {
                                present.insert(name.clone(), u);
                            }
                        } else if src.starts_with("proposal_") {
                            if let Some(u) = proposal_unit(src, p) {
                                let j = src.strip_prefix("proposal_").unwrap_or("");
                                present.insert(name.clone(), format!("{j}\u{1}{u}"));
                            }
                        }
                    }
                }
                HStmtKind::Assign(name, e) => {
                    use crate::checker::Ty;
                    // B22: assignment must keep the variable's type
                    // AND unit (mirror checker B9; Unknown wildcard
                    // both ways, present-narrowed names may bind).
                    // Also applies inside if/for bodies (same env).
                    if let Some(old) = var_tys.get(name).cloned() {
                        if old != e.ty && !matches!(old, Ty::Unknown) && !matches!(e.ty, Ty::Unknown) {
                            out.push(format!("line {}: assignment changes type of '{name}': was {:?}, new {:?} (types and units are fixed at first binding)", s.line, old, e.ty));
                        }
                    } else if present.contains_key(name) {
                        var_tys.declare(name, e.ty.clone(), s.line);
                    } else {
                        match var_tys.ended_at(name) {
                            Some(l) => out.push(format!("line {}: assignment to undeclared '{name}': it was declared at line {l} inside a block that has ended (D82)", s.line)),
                            None => out.push(format!("line {}: assignment to undeclared '{name}'", s.line)),
                        }
                    }
                    walk_expr(e, s.effect, out, eff_of, p, present);
                    if !var_tys.set(name, e.ty.clone()) {
                        var_tys.declare(name, e.ty.clone(), s.line);
                    }
                    // D38.2 mirror of Let origin tracking for assignment.
                    match rhs_origin_assign(e, var_origins, ai_joints, p) {
                        Some(o) => { var_origins.insert(name.clone(), o); }
                        None => { var_origins.remove(name); }
                    }
                    // B9/B8 tracking mirrors the Let arm: rebinding to
                    // a non-guard/plain RHS drops guarded/present alias.
                    match &e.kind {
                        HExprKind::Call(n, args) if n == "guard" && args.len() == 2 => {
                            if let HExprKind::Var(j) = &args[1].kind {
                                guarded.insert(name.clone(), j.clone());
                            } else {
                                guarded.remove(name);
                            }
                        }
                        HExprKind::Var(src) => {
                            match guarded.get(src).cloned() {
                                Some(gj) => { guarded.insert(name.clone(), gj); }
                                None => { guarded.remove(name); }
                            }
                            if let Some(u) = present.get(src).cloned() {
                                if present.contains_key(src) {
                                    present.insert(name.clone(), u);
                                }
                            } else if src.starts_with("proposal_") {
                                if let Some(u) = proposal_unit(src, p) {
                                    let j = src.strip_prefix("proposal_").unwrap_or("");
                                    present.insert(name.clone(), format!("{j}\u{1}{u}"));
                                }
                            }
                        }
                        _ => { guarded.remove(name); }
                    }
                }
                HStmtKind::Return(e) => {
                    // B14 return parity (mirror checker B12): inside a
                    // user fn the returned type must match the declared
                    // `->` type carried in HFunc.ret. Unknown on either
                    // side stays unchecked (fail-closed at guard).
                    if let Some((fname, want)) = ret_of {
                        use crate::checker::Ty;
                        if !matches!(want, Ty::Unknown) && !matches!(e.ty, Ty::Unknown) && *want != e.ty {
                            out.push(format!("line {}: return type mismatch in '{fname}': declared {:?}, got {:?}", e.line, want, e.ty));
                        }
                    }
                    walk_expr(e, s.effect, out, eff_of, p, present);
                }
                HStmtKind::Print(es) => {
                    // D35.5 mirror: no bare possibly-Missing print.
                    for e in es {
                        if matches!(e.ty, crate::checker::Ty::Missing) {
                            out.push(format!("line {}: cannot print a possibly-Missing value: check present(...) first, e.g. if present(shoulder) {{ print(shoulder) }} else {{ print(\"UNSET\") }} (SPEC section 4/6, D35)", e.line));
                        }
                        walk_expr(e, s.effect, out, eff_of, p, present);
                    }
                }
                HStmtKind::Expr(e) => walk_expr(e, s.effect, out, eff_of, p, present),
                HStmtKind::If(c, t, el) => {
                    // D82: the condition must be bool (it was any type, and
                    // a non-bool counted as false at run time).
                    if !matches!(c.ty, crate::checker::Ty::Bool) {
                        out.push(format!("line {}: the condition of `if` must be bool, got {:?} (compare it, e.g. `x > 0.0rad`; SPEC section 3, D82)", s.line, c.ty));
                    }
                    walk_expr(c, s.effect, out, eff_of, p, present);
                    // B8: present(x) narrows x only in the then-branch
                    // (checker: removed after then-block; else-branch is
                    // not narrowed). Nested present() accumulates.
                    let saved: Vec<String> = present.keys().cloned().collect();
                    let saved_g: Vec<(String, String)> = guarded.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                    let saved_o: Vec<String> = var_origins.keys().cloned().collect();
                    let saved_ai: Vec<String> = ai_joints.keys().cloned().collect();
                    if let Some(name) = present_target_of(c) {
                        let unit = proposal_unit(&name, p).unwrap_or_default();
                        // B10: encode source joint + unit ("joint\u{1}unit")
                        // for proposal_<joint> targets so set_guard_violations
                        // can reject cross-joint laundering here too.
                        let enc = match name.strip_prefix("proposal_") {
                            Some(j) => format!("{j}\u{1}{unit}"),
                            None => unit,
                        };
                        present.insert(name, enc);
                    }
                    var_tys.push();
                    walk_stmts(t, out, eff_of, p, present, guarded, ret_of, var_tys, var_origins, ai_joints);
                    var_tys.pop();
                    // checker: narrowing removed after then-block; block
                    // -local aliases must not leak into else/siblings.
                    present.retain(|k, _| saved.contains(k));
                    guarded.clear(); guarded.extend(saved_g.iter().cloned());
                    var_origins.retain(|k, _| saved_o.contains(k));
                    ai_joints.retain(|k, _| saved_ai.contains(k));
                    var_tys.push();
                    walk_stmts(el, out, eff_of, p, present, guarded, ret_of, var_tys, var_origins, ai_joints);
                    var_tys.pop();
                    present.retain(|k, _| saved.contains(k));
                    guarded.clear(); guarded.extend(saved_g);
                    var_origins.retain(|k, _| saved_o.contains(k));
                    ai_joints.retain(|k, _| saved_ai.contains(k));
                }
                HStmtKind::For(v, _, _, b) => {
                    let saved: Vec<String> = present.keys().cloned().collect();
                    let saved_g: Vec<(String, String)> = guarded.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                    let saved_o: Vec<String> = var_origins.keys().cloned().collect();
                    let saved_ai: Vec<String> = ai_joints.keys().cloned().collect();
                    // D82: the loop variable is a new name in the loop's
                    // block. Reusing a visible name is an error: the
                    // interpreter removes the loop variable when the loop
                    // ends, which would also remove the outer variable.
                    if let Some(old) = var_tys.get(v).cloned() {
                        let at = var_tys.line_of(v).filter(|l| *l > 0).map(|l| format!("line {l}")).unwrap_or_else(|| "as a parameter".to_string());
                        out.push(format!("line {}: '{v}' is already declared ({at}) as {old:?}; a `for` loop variable needs a new name (SPEC section 7, D82)", s.line));
                    }
                    var_tys.push();
                    var_tys.declare(v, crate::checker::Ty::I32, s.line);
                    walk_stmts(b, out, eff_of, p, present, guarded, ret_of, var_tys, var_origins, ai_joints);
                    var_tys.pop();
                    present.retain(|k, _| saved.contains(k));
                    guarded.clear(); guarded.extend(saved_g);
                    var_origins.retain(|k, _| saved_o.contains(k));
                    ai_joints.retain(|k, _| saved_ai.contains(k));
                }
                HStmtKind::Deadline(_) | HStmtKind::Break => {}
                HStmtKind::Unresolved(why) => {
                    // Fail-closed: an unresolved HIR node (e.g. `while`, which
                    // the AST checker rejects in v0.2) is a violation, never a pass.
                    out.push(format!("line {}: unresolved HIR stmt: {why} (effect={})", s.line, s.effect.name()));
                }
            }
        }
    }
    let mut out = struct_out;
    // B22: seed each function's var-type env with its DECLARED params
    // (mirror checker seeding) so Assign-to-param checks decide.
    fn seed_params(f: &HFunc) -> Scopes {
        let mut sc = Scopes::new();
        for (n, ty) in &f.params { sc.declare(n, ty.clone(), 0); }
        sc
    }
    for f in p.fns.iter().chain(p.reflexes.iter()) {
        let mut var_tys = seed_params(f);
        walk_stmts(&f.body, &mut out, &eff_of, p, &mut std::collections::HashMap::new(), &mut std::collections::HashMap::new(), Some((f.name.as_str(), &f.ret)), &mut var_tys, &mut std::collections::HashMap::new(), &mut std::collections::HashMap::new());
    }
    if let Some(t) = &p.think {
        let mut var_tys = seed_params(t);
        walk_stmts(&t.body, &mut out, &eff_of, p, &mut std::collections::HashMap::new(), &mut std::collections::HashMap::new(), Some((t.name.as_str(), &t.ret)), &mut var_tys, &mut std::collections::HashMap::new(), &mut std::collections::HashMap::new());
    }
    walk_stmts(&p.main_body, &mut out, &eff_of, p, &mut std::collections::HashMap::new(), &mut std::collections::HashMap::new(), None, &mut Scopes::new(), &mut std::collections::HashMap::new(), &mut std::collections::HashMap::new());
    // D53: implicit flow runs last so every program that an earlier rule
    // already rejected keeps its first (reported) message unchanged.
    // D89 messages come after every older message, so a program that an
    // older rule (D53 or D82 included) already refused keeps its first
    // message.
    let (late, mut out): (Vec<String>, Vec<String>) = out.into_iter().partition(|m| m.starts_with(D82_LATE));
    let (d53, d89) = implicit_flow_split(p);
    out.extend(d53);
    out.extend(late.into_iter().map(|m| m.trim_start_matches(D82_LATE).to_string()));
    out.extend(d89);
    out
}

/// D53 — AI value steering another joint through control flow.
///
/// The explicit rules above (plus the runtime origin backstop, S4/S5)
/// bind an unwrapped proposal to its source joint through let/assign/
/// arithmetic and joint readbacks. A comparison, however, yields a plain
/// `bool` (D35.2) and a branch carries no value at all, so before D53 an
/// AI value could be laundered through control flow:
/// `for i in 0..<400 { if o > x { x = x + 0.01rad } }` copied the
/// shoulder proposal onto elbow to within 0.01rad, invisible to both
/// the explicit checks and the runtime.
///
/// This pass tracks, for every variable and joint readback, two sets of
/// AI origins: `e` (explicit data flow, already enforced elsewhere) and
/// `i` (implicit: the value depends on an origin through a condition, a
/// bool/i32 derived from it, or a `return`/`break` taken under such a
/// condition, which makes every later statement conditional). Any
/// value whose type is not a unit-carrying number (bool, i32, unknown)
/// folds `e` into `i`, because the runtime keeps no origin on it.
/// A `set J` under a control context, or with a guarded value, whose
/// implicit origins include a joint other than `J` is a compile error.
/// User fns are analysed at each call site with the caller's context
/// and argument origins. Same-joint steering stays legal.
///
/// D89 closes the two one-bit channels that D53 left open:
/// `present(proposal_<j>)` (whether joint j has a proposal this round) and
/// `guarded_ok(<j>)` when j's guard outcome can depend on an AI value
/// (j guards, anywhere in the program, a value or under a condition that
/// depends on an AI proposal). The AI chooses both bits (propose or not,
/// propose inside or outside j's limits). They enter the implicit set as
/// the origin `j` tagged with `#D89`, so the same-joint rule applies
/// (they may steer j itself, the standard `present(proposal_j)` pattern
/// and a `guarded_ok(j)` fallback) and the message names D89. A D53
/// origin wins over a tagged one, and D89 messages come last, so programs
/// D53 already refused keep their message.
///
/// Still NOT taint sources (documented residuals, D53/D89): `overruns()`
/// (timing: the counter includes think overruns, so the provider's
/// response time moves it; tainting it would refuse every program that
/// reacts to overruns on another joint, a safety stop included) and
/// `present(<joint>)` (whether the joint was ever commanded: it changes at
/// most once per run; the joint's value itself carries its origins).
/// `present(<sensor>)` is not a source: sensors are host inputs (N5).
/// A comparison on the value itself is a D53 source: that is where the
/// program, not the AI, picks the question.
/// The analysis is conservative: branches join by
/// union, loops iterate to a fixed point, and a joint ever commanded from
/// an AI-dependent value anywhere is AI-dependent wherever it is read
/// back (motor state persists across rounds).
pub fn implicit_flow_violations(p: &HProgram) -> Vec<String> {
    let (mut d53, d89) = implicit_flow_split(p);
    d53.extend(d89);
    d53
}

/// D89: marks an origin that reached a value only through the presence
/// bit of a proposal or a guard outcome. Joint names are identifiers, so
/// no real origin contains `#`.
const D89_TAG: &str = "#D89";

/// D53 messages first, D89 messages second (see `implicit_flow_violations`).
fn implicit_flow_split(p: &HProgram) -> (Vec<String>, Vec<String>) {
    use std::collections::{BTreeMap, BTreeSet};
    type Set = BTreeSet<String>;

    #[derive(Clone, PartialEq, Default, Debug)]
    struct T { e: Set, i: Set }
    impl T {
        fn join(&mut self, o: &T) { self.e.extend(o.e.iter().cloned()); self.i.extend(o.i.iter().cloned()); }
        fn all(&self) -> Set { self.e.union(&self.i).cloned().collect() }
        fn under(mut self, pc: &Set) -> T { self.i.extend(pc.iter().cloned()); self }
        // bool / i32 / unknown carry no runtime origin: explicit -> implicit
        fn fold(mut self, ty: &crate::checker::Ty) -> T {
            use crate::checker::Ty;
            if !matches!(ty, Ty::F64(_) | Ty::F64P(_, _) | Ty::Untrusted(_, _) | Ty::Value(_) | Ty::Guarded(_, _)) {
                let e = std::mem::take(&mut self.e);
                self.i.extend(e);
            }
            self
        }
    }
    #[derive(Clone, PartialEq, Default)]
    struct Env { vars: BTreeMap<String, T>, joints: BTreeMap<String, T> }
    impl Env {
        fn join(&mut self, o: &Env) {
            for (k, v) in &o.vars { self.vars.entry(k.clone()).or_default().join(v); }
            for (k, v) in &o.joints { self.joints.entry(k.clone()).or_default().join(v); }
        }
    }
    struct Cx<'a> {
        p: &'a HProgram,
        global: &'a BTreeMap<String, T>, // joint -> origins, whole program, all rounds
        sets_seen: BTreeMap<String, T>,  // collected for the next global
        // D89: joint -> origins of every guard evaluated for it (value and
        // control context), whole program; `guarded_ok(j)` reads it.
        guards: &'a BTreeMap<String, T>,
        guards_seen: BTreeMap<String, T>,
        out: Vec<String>,
        out89: Vec<String>,
        report: bool,
        // inside an enclosing loop's fixed point: nested loops take one
        // pass per outer iteration (the outer fixed point only stops when
        // a full pass changes nothing, so inner loops are stable too).
        // Keeps the cost linear in nesting depth, not exponential.
        in_fix: bool,
        rets: Vec<T>,     // return-value origins of the fn being walked
        depth: usize,     // call depth of the interprocedural walk
    }
    fn is_joint(p: &HProgram, n: &str) -> bool { p.joints.iter().any(|(j, _)| j == n) }
    fn base(o: &str) -> &str { o.strip_suffix(D89_TAG).unwrap_or(o) }
    fn tagged(o: &str) -> String { format!("{}{D89_TAG}", base(o)) }
    fn is_tagged(o: &str) -> bool { o.ends_with(D89_TAG) }
    fn origin_of_ty(t: &crate::checker::Ty) -> Option<String> {
        match t {
            crate::checker::Ty::F64P(_, o) if !o.is_empty() && o != "*" => Some(o.clone()),
            crate::checker::Ty::Untrusted(j, _) if !j.is_empty() && j != "*" => Some(j.clone()),
            _ => None,
        }
    }
    fn joint_t(j: &str, env: &Env, cx: &Cx) -> T {
        let mut t = T::default();
        if let Some(v) = env.joints.get(j) { t.join(v); }
        if let Some(v) = cx.global.get(j) { t.join(v); }
        t
    }
    fn expr(e: &HExpr, env: &mut Env, pc: &Set, cx: &mut Cx) -> T {
        let mut t = T::default();
        if let Some(o) = origin_of_ty(&e.ty) { t.e.insert(o); }
        match &e.kind {
            HExprKind::Var(n) => {
                if let Some(v) = env.vars.get(n) { t.join(v); }
                if is_joint(cx.p, n) { let jt = joint_t(n, env, cx); t.join(&jt); }
                if let Some(o) = n.strip_prefix("proposal_") {
                    if is_joint(cx.p, o) { t.e.insert(o.to_string()); }
                }
            }
            HExprKind::Call(n, args) => match n.as_str() {
                // D89: whether joint j has a proposal is the AI's choice
                "present" => {
                    if let Some(HExprKind::Var(arg)) = args.first().map(|a| &a.kind) {
                        if let Some(j) = arg.strip_prefix("proposal_") {
                            if is_joint(cx.p, j) { t.i.insert(tagged(j)); }
                        }
                    }
                }
                // D89: whether j's last guard passed depends on every value
                // guarded for j and on whether that guard ran at all
                "guarded_ok" => {
                    if let Some(HExprKind::Var(j)) = args.first().map(|a| &a.kind) {
                        let mut g = T::default();
                        if let Some(v) = cx.guards.get(j) { g.join(v); }
                        if let Some(v) = cx.guards_seen.get(j) { g.join(v); }
                        for o in g.all() { t.i.insert(tagged(&o)); }
                    }
                }
                // timing: documented residual channel (D53, D89)
                "overruns" => {}
                "guard" => {
                    let mut v = T::default();
                    if let Some(a) = args.first() { v = expr(a, env, pc, cx); t.join(&v); }
                    if let Some(HExprKind::Var(j)) = args.get(1).map(|a| &a.kind) {
                        if is_joint(cx.p, j) {
                            let g = v.under(pc);
                            cx.guards_seen.entry(j.clone()).or_default().join(&g);
                        }
                    }
                }
                _ => {
                    let ats: Vec<T> = args.iter().map(|a| expr(a, env, pc, cx)).collect();
                    match cx.p.fns.iter().find(|f| &f.name == n) {
                        Some(f) => {
                            let r = call(f, &ats, env, pc, e.line, cx);
                            t.join(&r);
                        }
                        None => { for a in &ats { t.join(a); } }
                    }
                }
            },
            HExprKind::Bin(_, l, r) => {
                let lt = expr(l, env, pc, cx);
                let rt = expr(r, env, pc, cx);
                t.join(&lt); t.join(&rt);
            }
            HExprKind::Index(_, i) => { let it = expr(i, env, pc, cx); t.join(&it); }
            // D79: `!b` depends on exactly what `b` depends on (a bool:
            // fold below makes every origin implicit, as for a comparison).
            HExprKind::Not(x) => { let xt = expr(x, env, pc, cx); t.join(&xt); }
            HExprKind::Num(..) | HExprKind::StrLit(_) => {}
        }
        t.fold(&e.ty)
    }
    fn call(f: &HFunc, ats: &[T], env: &mut Env, pc: &Set, line: usize, cx: &mut Cx) -> T {
        if cx.depth >= 32 {
            // call cycles are rejected by the effect check; never loop here
            let mut t = T::default();
            for a in ats { t.i.extend(a.all()); }
            return t.under(pc);
        }
        let mut fenv = Env { vars: BTreeMap::new(), joints: env.joints.clone() };
        for ((pn, pty), a) in f.params.iter().zip(ats.iter()) {
            fenv.vars.insert(pn.clone(), a.clone().fold(pty));
        }
        let saved_rets = std::mem::take(&mut cx.rets);
        cx.depth += 1;
        let n0 = cx.out.len();
        let _ = walk(&f.body, &mut fenv, pc, cx);
        cx.depth -= 1;
        // name the call site on messages raised inside the callee
        for m in cx.out[n0..].iter_mut() {
            if !m.contains(" (in fn '") { *m = format!("{m} (in fn '{}' called at line {line})", f.name); }
        }
        let rets = std::mem::replace(&mut cx.rets, saved_rets);
        env.joints = fenv.joints;
        let mut r = T::default();
        for x in &rets { r.join(x); }
        r.fold(&f.ret)
    }
    /// Walk a block; returns the origins under which control may leave it
    /// early (return/break), which make every later statement conditional.
    fn walk(body: &[HStmt], env: &mut Env, pc: &Set, cx: &mut Cx) -> Set {
        let mut pc = pc.clone();
        let mut jumps = Set::new();
        for s in body {
            let line = s.line;
            match &s.kind {
                HStmtKind::Let(n, e) | HStmtKind::Assign(n, e) => {
                    let t = expr(e, env, &pc, cx).under(&pc);
                    env.vars.insert(n.clone(), t);
                }
                HStmtKind::SetMotor(j, e) => {
                    let v = expr(e, env, &pc, cx);
                    if cx.report {
                        // a D53 origin (the AI value itself) is reported
                        // before a D89 one (a presence or guard bit)
                        let other = |o: &&String| !is_tagged(o) && *o != j;
                        let other89 = |o: &&String| is_tagged(o) && base(o) != j;
                        if let Some(o) = pc.iter().find(other) {
                            cx.out.push(format!("line {line}: joint '{j}' is commanded under control flow (if/for/return/break) that depends on the AI proposal for '{o}': an AI value may only drive the joint it was proposed for (SPEC section 6, invariant 3, D53) [hint: branch on values of '{j}' or on sensors; use the '{o}' proposal only to command '{o}']"));
                        } else if let Some(o) = v.i.iter().find(other) {
                            cx.out.push(format!("line {line}: value guarded for joint '{j}' depends on the AI proposal for '{o}' through a condition, a bool or a counter: an AI value may only drive the joint it was proposed for (SPEC section 6, invariant 3, D53) [hint: compute '{j}' from plain values or sensors; use the '{o}' proposal only to command '{o}']"));
                        } else if let Some(o) = pc.iter().find(other89).map(|o| base(o)) {
                            cx.out89.push(format!("line {line}: joint '{j}' is commanded under control flow (if/for/return/break) that depends on present(proposal_{o}) or guarded_ok({o}): whether '{o}' has an AI proposal, and whether its guard passed, is chosen by the AI, so it may only steer '{o}' (SPEC section 6, invariant 3, D89) [hint: branch on values of '{j}' or on sensors; use present(proposal_{o}) and guarded_ok({o}) only to command '{o}']"));
                        } else if let Some(o) = v.i.iter().find(other89).map(|o| base(o)) {
                            cx.out89.push(format!("line {line}: value guarded for joint '{j}' depends on present(proposal_{o}) or guarded_ok({o}) through a condition, a bool or a counter: whether '{o}' has an AI proposal, and whether its guard passed, is chosen by the AI, so it may only steer '{o}' (SPEC section 6, invariant 3, D89) [hint: compute '{j}' from plain values or sensors; use present(proposal_{o}) and guarded_ok({o}) only to command '{o}']"));
                        }
                    }
                    let t = v.under(&pc);
                    cx.sets_seen.entry(j.clone()).or_default().join(&t);
                    env.joints.insert(j.clone(), t);
                }
                HStmtKind::Return(e) => {
                    let t = expr(e, env, &pc, cx).under(&pc);
                    cx.rets.push(t);
                    jumps.extend(pc.iter().cloned());
                }
                HStmtKind::Break => { jumps.extend(pc.iter().cloned()); }
                HStmtKind::Print(es) => { for e in es { let _ = expr(e, env, &pc, cx); } }
                HStmtKind::Expr(e) => { let _ = expr(e, env, &pc, cx); }
                HStmtKind::If(c, t, el) => {
                    let mut ipc = pc.clone();
                    ipc.extend(expr(c, env, &pc, cx).all());
                    let mut e_then = env.clone();
                    let j1 = walk(t, &mut e_then, &ipc, cx);
                    let mut e_else = env.clone();
                    let j2 = walk(el, &mut e_else, &ipc, cx);
                    e_then.join(&e_else);
                    *env = e_then;
                    for o in j1.into_iter().chain(j2) { jumps.insert(o.clone()); pc.insert(o); }
                }
                HStmtKind::For(_, _, _, b) => {
                    if cx.in_fix {
                        let mut e_body = env.clone();
                        let j = walk(b, &mut e_body, &pc, cx);
                        env.join(&e_body);
                        for o in j { jumps.insert(o.clone()); pc.insert(o); }
                        continue;
                    }
                    // fixed point: values (and early exits) of one
                    // iteration flow into the next.
                    let mut lpc = pc.clone();
                    let mut entry = env.clone();
                    let (report, nrets) = (cx.report, cx.rets.len());
                    cx.report = false;
                    cx.in_fix = true;
                    let mut iters = 0;
                    loop {
                        let mut e_body = entry.clone();
                        let j = walk(b, &mut e_body, &lpc, cx);
                        let mut next = entry.clone();
                        next.join(&e_body);
                        let mut npc = lpc.clone();
                        npc.extend(j);
                        iters += 1;
                        if (next == entry && npc == lpc) || iters > 64 { break; }
                        entry = next; lpc = npc;
                    }
                    cx.rets.truncate(nrets);
                    cx.report = report;
                    cx.in_fix = false;
                    if iters > 64 && cx.report {
                        // monotone sets over finite names always converge;
                        // if they somehow did not, refuse rather than guess.
                        cx.out.push(format!("line {line}: implicit-flow analysis did not converge for this loop (D53, fail-closed)"));
                    }
                    let mut e_body = entry.clone();
                    let j = walk(b, &mut e_body, &lpc, cx);
                    entry.join(&e_body);
                    *env = entry;
                    for o in lpc.into_iter().chain(j) {
                        if !pc.contains(&o) { jumps.insert(o.clone()); pc.insert(o); }
                    }
                }
                HStmtKind::Propose(..) | HStmtKind::Deadline(_) | HStmtKind::Unresolved(_) => {}
            }
        }
        jumps
    }

    let bodies: Vec<&[HStmt]> = p.fns.iter().map(|f| f.body.as_slice())
        .chain(p.reflexes.iter().map(|f| f.body.as_slice()))
        .chain(p.think.iter().map(|f| f.body.as_slice()))
        .chain(std::iter::once(p.main_body.as_slice()))
        .collect();
    // whole-program fixed point for joint readback origins (state
    // persists across rounds and calls), then one reporting pass.
    let mut global: BTreeMap<String, T> = BTreeMap::new();
    let mut guards: BTreeMap<String, T> = BTreeMap::new();
    for _ in 0..64 {
        let mut cx = Cx { p, global: &global, sets_seen: BTreeMap::new(), guards: &guards, guards_seen: BTreeMap::new(), out: Vec::new(), out89: Vec::new(), report: false, in_fix: false, rets: Vec::new(), depth: 0 };
        for b in &bodies { let _ = walk(b, &mut Env::default(), &Set::new(), &mut cx); }
        let mut next = global.clone();
        for (k, v) in cx.sets_seen { next.entry(k).or_default().join(&v); }
        let mut gnext = guards.clone();
        for (k, v) in cx.guards_seen { gnext.entry(k).or_default().join(&v); }
        if next == global && gnext == guards { break; }
        global = next;
        guards = gnext;
    }
    let mut cx = Cx { p, global: &global, sets_seen: BTreeMap::new(), guards: &guards, guards_seen: BTreeMap::new(), out: Vec::new(), out89: Vec::new(), report: true, in_fix: false, rets: Vec::new(), depth: 0 };
    for b in &bodies { let _ = walk(b, &mut Env::default(), &Set::new(), &mut cx); }
    let mut seen = BTreeSet::new();
    cx.out.retain(|m| seen.insert(m.clone()));
    cx.out89.retain(|m| seen.insert(m.clone()));
    (cx.out, cx.out89)
}

// Test-only count of `ty_of` calls on this thread: the unit tests in
// `hir_lower_tests.rs` use it to show lowering types each node once.
#[cfg(test)]
thread_local! {
    pub(crate) static TY_OF_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
#[path = "hir_lower_tests.rs"]
mod hir_lower_tests;

/// D82: the one block-scoped symbol table of the HIR front end.
///
/// `lower` (types for annotation) and `effect_violations` (the gate's
/// decisions) both keep their variables in a `Scopes`, push a frame for
/// every block (if/else branch, for body) and pop it when the block ends,
/// so they agree on which names are visible where. A name bound with `let`
/// inside a block is gone after it; `ended` remembers where it was
/// declared so the gate can say why the later use is an unknown name.
#[derive(Debug, Clone)]
pub(crate) struct Scopes {
    frames: Vec<std::collections::HashMap<String, (Ty, usize)>>,
    ended: std::collections::HashMap<String, usize>,
}

impl Scopes {
    pub(crate) fn new() -> Self {
        Scopes { frames: vec![std::collections::HashMap::new()], ended: std::collections::HashMap::new() }
    }
    pub(crate) fn push(&mut self) {
        self.frames.push(std::collections::HashMap::new());
    }
    pub(crate) fn pop(&mut self) {
        if self.frames.len() > 1 {
            if let Some(f) = self.frames.pop() {
                for (n, (_, line)) in f {
                    if !self.contains(&n) {
                        self.ended.insert(n, line);
                    }
                }
            }
        }
    }
    /// The visible binding of `name`, innermost block first.
    pub(crate) fn get(&self, name: &str) -> Option<&Ty> {
        self.frames.iter().rev().find_map(|f| f.get(name)).map(|(t, _)| t)
    }
    pub(crate) fn contains(&self, name: &str) -> bool {
        self.get(name).is_some()
    }
    /// Is `name` declared in the innermost block itself?
    pub(crate) fn in_current_block(&self, name: &str) -> bool {
        self.frames.last().is_some_and(|f| f.contains_key(name))
    }
    /// New binding in the innermost block.
    pub(crate) fn declare(&mut self, name: &str, ty: Ty, line: usize) {
        self.ended.remove(name);
        if let Some(f) = self.frames.last_mut() {
            f.insert(name.to_string(), (ty, line));
        }
    }
    /// Change the type of the visible binding of `name` (in the block that
    /// declared it). False when no binding is visible.
    pub(crate) fn set(&mut self, name: &str, ty: Ty) -> bool {
        for f in self.frames.iter_mut().rev() {
            if let Some(slot) = f.get_mut(name) {
                slot.0 = ty;
                return true;
            }
        }
        false
    }
    /// Line of the visible binding's `let` (0 for a parameter).
    pub(crate) fn line_of(&self, name: &str) -> Option<usize> {
        self.frames.iter().rev().find_map(|f| f.get(name)).map(|(_, l)| *l)
    }
    /// Line of the `let` of a name whose block has ended (and that is not
    /// visible again), for the error message.
    pub(crate) fn ended_at(&self, name: &str) -> Option<usize> {
        if self.contains(name) { None } else { self.ended.get(name).copied() }
    }
}

/// Lower a *checked* robot (checker already passed) into typed HIR.
/// Type annotation re-runs the checker's own type inference read-only:
/// nodes the checker would reject never reach here in the CLI/lib flow
/// (`run_source` checks first), so `Unknown` here means "checker did not
/// assign a concrete type" (user-fn returns etc.), kept visible rather
/// than guessed.
pub fn lower(r: &Robot) -> HProgram {
    // NOTE: full type re-inference needs checker internals; stage-1 HIR
    // therefore annotates with a conservative local re-derivation for the
    // common cases and `Unknown` elsewhere. Behaviour is unchanged because
    // execution still runs the AST until a later milestone switches it.
    //
    // `sub` holds the types this function gives the node's children, in
    // order (Bin: left, right; Call: the arguments; Index: the index).
    // `lower_expr` types each child once and passes them in, so lowering
    // is linear in expression size (audit A-11: re-typing every subtree
    // from every node made it quadratic in depth).
    fn ty_of(e: &Expr, sub: &[Ty], env: &Scopes, r: &Robot) -> Ty {
        #[cfg(test)]
        TY_OF_CALLS.with(|c| c.set(c.get() + 1));
        match e {
            Expr::Num(_, unit, is_int, _) => {
                if *is_int && unit.is_empty() {
                    Ty::I32
                } else {
                    Ty::F64(unit.clone())
                }
            }
            Expr::StrLit(_, _) => Ty::Str,
            Expr::Var(name, _) => {
                // D35.5: a bare joint read is Possibly-Missing (its current
                // guarded value exists only after a successful guard), so
                // lowering types it Missing outside present() — uses then
                // fail closed in binop/guard checks like sensor reads.
                // Inside present(<joint>) lower_stmts seeds env[joint] with
                // F64(unit), which the env lookup below returns first.
                if let Some(t) = env.get(name) {
                    return t.clone();
                }
                if r.joints.iter().any(|(n, _)| n == name) {
                    return Ty::Missing;
                }
                // D82: a bare sensor name or `proposal_<joint>` outside
                // present() is possibly Missing too (it was Unknown, a
                // wildcard, so it could be read in main/think/fn, printed
                // and compared). Inside present(...) the narrowed entry
                // in env is found first.
                if is_bare_input(name, &r.joints, &r.sensors) {
                    return Ty::Missing;
                }
                Ty::Unknown
            }
            Expr::Index(name, _, _) => r
                .joints
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, u)| Ty::F64(u.clone()))
                .unwrap_or(Ty::Unknown),
            Expr::Call(name, args, _) => match name.as_str() {
                "sense" => {
                    // B13: inside present(sense X) the checker narrows
                    // `sense X` to F64(unit) (checker `present` map);
                    // lower_stmts seeds env[X] in the then-branch, so
                    // mirror that here instead of always Missing.
                    let narrowed = match args.first() {
                        Some(Expr::Var(s, _)) => match env.get(s) {
                            Some(t) if !matches!(t, Ty::Unknown | Ty::Missing) => Some(t.clone()),
                            _ => None,
                        },
                        _ => None,
                    };
                    narrowed.unwrap_or(Ty::Missing)
                }
                "present" => Ty::Bool,
                "guarded_ok" => Ty::Bool,
                "overruns" => Ty::I32,
                "guard" => Ty::Unknown, // unreachable: handled in Call-kind branch below
                // B19: unwrap of a present-narrowed proposal carries
                // provenance from the env-seeded Untrusted type —
                // derived inside lower() alone (no checker pass), so
                // the HIR set-site can read F64P off the node itself.
                "unwrap_untrusted" => match (args.first(), sub.first()) {
                    (Some(_), Some(t)) => match t.clone() {
                        Ty::Untrusted(j, u) if !j.is_empty() => Ty::F64P(u, j),
                        _ => Ty::Unknown,
                    },
                    _ => Ty::Unknown,
                },
                "isfinite" => Ty::Bool,
                "to_rad" => Ty::F64("rad".into()),
                "to_deg" => Ty::F64("deg".into()),
                "to_m" => Ty::F64("m".into()),
                "to_mm" => Ty::F64("mm".into()),
                "to_int" => Ty::I32,
                "__true" | "__false" => Ty::Bool,
                // B12: a user-fn call carries its DECLARED return type
                // (mirror of the checker; the body returns were already
                // verified against it). Undeclared stays Unknown.
                other => r
                    .fns
                    .iter()
                    .find(|f| f.name == other)
                    .map(|f| crate::checker::ty_of_annotation(&f.ret))
                    .unwrap_or(Ty::Unknown),
            },
            Expr::Bin(op, _, _, _) => match *op {
                ">" | "<" | ">=" | "<=" | "==" | "!=" | "&&" | "||" => Ty::Bool,
                // B7b: mirror checker ty_of_bin result-unit rules for the
                // two ops where the result is not simply the left type.
                // Unary minus lowers to Bin("*", Num(-1, I32), e), giving
                // I32 x F64(u) -> F64(u) (same rule covers safety-tests-v2
                // danger/e17.hun: 1.0rad * dimensionless -> F64(rad)).
                // Unknown operands stay Unknown (fail-open at set-site,
                // gated by the AST checker until B8 lands).
                "*" => {
                    let (lt, rt) = (sub[0].clone(), sub[1].clone());
                    // K-02/D24: proposal scaled by dimensionless keeps origin
                    // (mirrors checker + binop_violations; anything else
                    // involving F64P stays Unknown -> fail-closed at set-site).
                    fn f64p_of(t: &Ty) -> Option<(&str, &str)> {
                        match t { Ty::F64P(u, o) => Some((u.as_str(), o.as_str())), _ => None }
                    }
                    let dimless = |t: &Ty| matches!(t, Ty::F64(w) if w.is_empty()) || matches!(t, Ty::I32);
                    if f64p_of(&lt).is_some() && f64p_of(&rt).is_some() { return Ty::Unknown; }
                    if let Some((u, o)) = f64p_of(&lt).or_else(|| f64p_of(&rt)) {
                        let other = if f64p_of(&lt).is_some() { &rt } else { &lt };
                        return if dimless(other) { Ty::F64P(u.to_string(), o.to_string()) } else { Ty::Unknown };
                    }
                    match (&lt, &rt) {
                        (Ty::F64(a), Ty::F64(b)) => {
                            if a.is_empty() { Ty::F64(b.clone()) }
                            else if b.is_empty() { Ty::F64(a.clone()) }
                            else if (a == "N" && b == "m") || (a == "m" && b == "N") { Ty::F64("J".into()) }
                            else if (a == "m/s" && b == "s") || (a == "s" && b == "m/s") { Ty::F64("m".into()) }
                            else if (a == "rad/s" && b == "s") || (a == "s" && b == "rad/s") { Ty::F64("rad".into()) }
                            else if (a == "kg" && b == "m/s2") || (a == "m/s2" && b == "kg") { Ty::F64("N".into()) }
                            else if (a == "m/s2" && b == "s") || (a == "s" && b == "m/s2") { Ty::F64("m/s".into()) }
                            else if (a == "rad/s2" && b == "s") || (a == "s" && b == "rad/s2") { Ty::F64("rad/s".into()) }
                            else { Ty::Unknown }
                        }
                        (Ty::F64(a), Ty::I32) => Ty::F64(a.clone()),
                        (Ty::I32, Ty::F64(b)) => Ty::F64(b.clone()),
                        (Ty::I32, Ty::I32) => Ty::I32,
                        _ => Ty::Unknown,
                    }
                }
                "/" => {
                    let (lt, rt) = (sub[0].clone(), sub[1].clone());
                    // K-02/D24 mirror for '/'.
                    fn f64p_of(t: &Ty) -> Option<(&str, &str)> {
                        match t { Ty::F64P(u, o) => Some((u.as_str(), o.as_str())), _ => None }
                    }
                    if let Some((u, o)) = f64p_of(&lt) {
                        let dimless = matches!(&rt, Ty::F64(w) if w.is_empty()) || matches!(rt, Ty::I32);
                        return if dimless { Ty::F64P(u.to_string(), o.to_string()) } else { Ty::Unknown };
                    }
                    if f64p_of(&rt).is_some() { return Ty::Unknown; }
                    match (&lt, &rt) {
                        // Unit rule table: one row per rule so each can be reviewed against its decision; some rows share a result.
                        #[allow(clippy::if_same_then_else)]
                        (Ty::F64(a), Ty::F64(b)) => {
                            if a.is_empty() && !b.is_empty() { Ty::Unknown }
                            else if b == "s" && (a == "m" || a == "rad" || a == "kg" || a == "N") { Ty::F64(format!("{a}/s")) }
                            else if a == "kg" && b == "kg/s" { Ty::F64("s".into()) }
                            else if a == "m" && b == "m/s" { Ty::F64("s".into()) }
                            else if a == "rad" && b == "rad/s" { Ty::F64("s".into()) }
                            else if a == "m/s" && b == "m/s2" { Ty::F64("s".into()) }
                            else if a == "rad/s" && b == "rad/s2" { Ty::F64("s".into()) }
                            else if a == "N" && b == "N/s" { Ty::F64("s".into()) }
                            else if a == "J" && b == "m" { Ty::F64("N".into()) }
                            else if a == "J" && b == "N" { Ty::F64("m".into()) }
                            else if a == "m/s" && b == "s" { Ty::F64("m/s2".into()) }
                            else if a == "rad/s" && b == "s" { Ty::F64("rad/s2".into()) }
                            else if a == "N" && b == "kg" { Ty::F64("m/s2".into()) }
                            else if a == "N" && b == "m/s2" { Ty::F64("kg".into()) }
                            else if a == b { Ty::F64(String::new()) }
                            else if b.is_empty() { Ty::F64(a.clone()) }
                            else { Ty::Unknown }
                        }
                        (Ty::I32, Ty::I32) => Ty::I32,
                        (Ty::F64(a), Ty::I32) if a.is_empty() => Ty::F64(String::new()),
                        _ => Ty::Unknown,
                    }
                }
                // B19: '+'/'-' mirror checker provenance carry — a
                // same-unit F64P operand keeps its origin, mixing two
                // origins is Unknown here (checker rejects; HIR binop
                // parity rejects the mix from operand types anyway).
                // Mismatched units also stay Unknown (checker-owned).
                "+" | "-" => {
                    let (lt, rt) = (sub[0].clone(), sub[1].clone());
                    fn unit_of(t: &Ty) -> Option<&str> {
                        match t { Ty::F64(u) => Some(u.as_str()), Ty::F64P(u, _) => Some(u.as_str()), _ => None }
                    }
                    fn origin_of(t: &Ty) -> Option<String> {
                        match t { Ty::F64P(_, o) => Some(o.clone()), _ => None }
                    }
                    if matches!((&lt, &rt), (Ty::I32, Ty::I32)) { return Ty::I32; }
                    match (unit_of(&lt), unit_of(&rt)) {
                        (Some(a), Some(b)) if a == b => match (origin_of(&lt), origin_of(&rt)) {
                            (Some(o), None) | (None, Some(o)) => Ty::F64P(a.to_string(), o),
                            (Some(o1), Some(o2)) if o1 == o2 => Ty::F64P(a.to_string(), o1),
                            (Some(_), Some(_)) => Ty::Unknown,
                            (None, None) => Ty::F64(a.to_string()),
                        },
                        _ => Ty::Unknown,
                    }
                }
                _ => sub[0].clone(),
            },
            // D79: always Bool; walk_expr rejects a non-bool operand.
            Expr::Not(_, _) => Ty::Bool,
        }
    }

    fn lower_expr(e: &Expr, env: &Scopes, r: &Robot) -> HExpr {
        lower_expr_typed(e, env, r).0
    }

    /// Lower `e` and also answer `ty_of(e)`, the type its parent reads.
    /// That differs from the node's own `ty` only for `guard(...)`, which
    /// the parent sees as Unknown (as `ty_of` always did) while the node
    /// itself carries Guarded (B9).
    fn lower_expr_typed(e: &Expr, env: &Scopes, r: &Robot) -> (HExpr, Ty) {
        let ((kind, line), sub) = match e {
            Expr::Num(v, u, i, ln) => ((HExprKind::Num(*v, u.clone(), *i), *ln), Vec::new()),
            Expr::StrLit(s, ln) => ((HExprKind::StrLit(s.clone()), *ln), Vec::new()),
            Expr::Var(n, ln) => ((HExprKind::Var(n.clone()), *ln), Vec::new()),
            Expr::Bin(op, l, rr, ln) => {
                let (hl, tl) = lower_expr_typed(l, env, r);
                let (hr, tr) = lower_expr_typed(rr, env, r);
                ((HExprKind::Bin(op, Box::new(hl), Box::new(hr)), *ln), vec![tl, tr])
            }
            Expr::Call(n, args, ln) => {
                let (hargs, targs): (Vec<HExpr>, Vec<Ty>) = args.iter().map(|a| lower_expr_typed(a, env, r)).unzip();
                ((HExprKind::Call(n.clone(), hargs), *ln), targs)
            }
            Expr::Index(n, idx, ln) => {
                let (hi, ti) = lower_expr_typed(idx, env, r);
                ((HExprKind::Index(n.clone(), Box::new(hi)), *ln), vec![ti])
            }
            Expr::Not(x, ln) => {
                let (hx, tx) = lower_expr_typed(x, env, r);
                ((HExprKind::Not(Box::new(hx)), *ln), vec![tx])
            }
        };
        let parent_ty = ty_of(e, &sub, env, r);
        let mut ty = parent_ty.clone();
        // B9: a guard(...) call node carries Guarded(joint, unit) so a
        // `let g = guard(x, elbow)` binding records the guarded joint in
        // the lowered env, and `set elbow = g` can be decided at the
        // set-site (same-joint Var accepted, wrong-joint rejected).
        if let Expr::Call(n, args, _) = e {
            if n == "guard" && args.len() == 2 {
                if let Expr::Var(j, _) = &args[1] {
                    if let Some((_, ju)) = r.joints.iter().find(|(m, _)| m == j) {
                        ty = Ty::Guarded(j.clone(), ju.clone());
                    }
                }
            }
        }
        (HExpr { ty, kind, line }, parent_ty)
    }

    fn lower_stmts(
        body: &[Stmt],
        eff: Effect,
        env: &mut Scopes,
        r: &Robot,
    ) -> Vec<HStmt> {
        let mut out = Vec::new();
        for s in body {
            let (kind, line) = match s {
                Stmt::Let(n, e, ln) => {
                    let he = lower_expr(e, env, r);
                    // D82: `let x = <bare sensor or proposal_<joint>>` is a
                    // compile error (binding a possibly-Missing value); x
                    // itself stays Unknown as before D82, so its uses are
                    // reported the way they were (see effect_violations).
                    let bound_ty = match (&he.kind, &he.ty) {
                        (HExprKind::Var(v), Ty::Missing) if is_bare_input(v, &r.joints, &r.sensors) => Ty::Unknown,
                        _ => he.ty.clone(),
                    };
                    // D82: a `let` of a name already visible rebinds that
                    // variable (the interpreter's env is flat, so it is the
                    // same storage); the gate allows that only in the same
                    // block with the same type. Otherwise it is a new name
                    // in this block.
                    if !env.set(n, bound_ty.clone()) {
                        env.declare(n, bound_ty, *ln);
                    }
                    (HStmtKind::Let(n.clone(), he), *ln)
                }
                Stmt::Assign(n, e, ln) => {
                    let he = lower_expr(e, env, r);
                    if !env.set(n, he.ty.clone()) {
                        env.declare(n, he.ty.clone(), *ln);
                    }
                    (HStmtKind::Assign(n.clone(), he), *ln)
                }
                Stmt::SetMotor(j, e, ln) => (HStmtKind::SetMotor(j.clone(), lower_expr(e, env, r)), *ln),
                Stmt::Propose(j, t, ln) => (HStmtKind::Propose(j.clone(), t.clone()), *ln),
                Stmt::If(c, t, el, ln) => {
                    // B13: mirror checker present() narrowing in lower:
                    // inside the then-branch of present(sense X) /
                    // present(proposal_<j>) / present(var), env[X]
                    // carries the narrowed type so `sense X` and
                    // proposal vars annotate concretely (was: always
                    // Missing/Unknown, which B13 binop parity then
                    // false-rejected). Removed after the then-block.
                    let cond_ty = lower_expr(c, env, r);
                    // D82: each branch is its own block; the narrowed
                    // entry lives in the then-block and ends with it.
                    env.push();
                    if let Expr::Call(f, a, _) = c {
                        if f == "present" && a.len() == 1 {
                            let target: Option<String> = match &a[0] {
                                Expr::Call(sf, sa, _) if sf == "sense" && sa.len() == 1 => match &sa[0] {
                                    Expr::Var(v, _) => Some(v.clone()),
                                    _ => None,
                                },
                                Expr::Var(v, _) => Some(v.clone()),
                                _ => None,
                            };
                            if let Some(name) = target {
                                let inner = if let Some(j) = name.strip_prefix("proposal_") {
                                    r.joints.iter().find(|(n, _)| n == j).map(|(_, u)| Ty::Untrusted(j.to_string(), u.clone()))
                                } else if let Some((_, u)) = r.sensors.iter().find(|(n, _)| n == &name) {
                                    Some(Ty::F64(u.clone()))
                                } else if let Some((_, u)) = r.joints.iter().find(|(n, _)| n == &name) {
                                    // D35.5/D38.2: present(<joint>) narrows to
                                    // F64P(unit, joint) — a readback keeps its
                                    // joint as origin (see checker mirror).
                                    Some(Ty::F64(u.clone()))
                                } else {
                                    env.get(&name).cloned()
                                };
                                if let Some(inner) = inner {
                                    env.declare(&name, inner, *ln);
                                }
                            }
                        }
                    }
                    let then_body = lower_stmts(t, eff, env, r);
                    // B13: the narrowed type holds only for the then-block
                    // (popping the block restores a narrowed plain var).
                    env.pop();
                    env.push();
                    let else_body = lower_stmts(el, eff, env, r);
                    env.pop();
                    (HStmtKind::If(cond_ty, then_body, else_body), *ln)
                }
                Stmt::For(v, start, n, b, ln) => {
                    env.push();
                    env.declare(v, Ty::I32, *ln);
                    let body = lower_stmts(b, eff, env, r);
                    env.pop();
                    (HStmtKind::For(v.clone(), *start, *n, body), *ln)
                }
                Stmt::While(_, _, ln) => (
                    HStmtKind::Unresolved("while (checker rejects in v0.2)".into()),
                    *ln,
                ),
                Stmt::Return(e) => (HStmtKind::Return(lower_expr(e, env, r)), 0),
                Stmt::Print(es) => (HStmtKind::Print(es.iter().map(|e| lower_expr(e, env, r)).collect()), 0),
                Stmt::ExprStmt(e) => (HStmtKind::Expr(lower_expr(e, env, r)), 0),
                Stmt::Deadline(v, ln) => (HStmtKind::Deadline(*v), *ln),
                Stmt::Break => (HStmtKind::Break, 0),
            };
            out.push(HStmt { effect: eff, kind, line });
        }
        out
    }

    fn lower_func(f: &Func, eff: Effect, r: &Robot) -> HFunc {
        // B11: seed declared param types so `guard(x, ...)` inside a fn
        // body can decide the set-site with x's declared unit (mirrors
        // the checker; unannotated params stay Unknown -> guard rejects
        // them fail-closed at set-site).
        let mut env = Scopes::new();
        for (i, p) in f.params.iter().enumerate() {
            let ann = f.param_tys.get(i).map(|s| s.as_str()).unwrap_or("");
            env.declare(p, crate::checker::ty_of_annotation(ann), 0);
        }
        HFunc {
            name: f.name.clone(),
            effect: eff,
            deadline_s: f.deadline_s,
            // B14: carry declared signatures into HIR for call-site checks.
            params: f.params.iter().enumerate().map(|(i, p)| {
                (p.clone(), crate::checker::ty_of_annotation(f.param_tys.get(i).map(|s| s.as_str()).unwrap_or("")))
            }).collect(),
            ret: crate::checker::ty_of_annotation(&f.ret),
            body: lower_stmts(&f.body, eff, &mut env, r),
        }
    }

    let mut main_env = Scopes::new();
    HProgram {
        robot: r.name.clone(),
        joints: r.joints.clone(),
        sensors: r.sensors.clone(),
        limits: r.limits.clone(),
        ratelimits: r.ratelimits.clone(),
        hold_zero: r.hold_zero,
        keepout: r.zones.is_some(),
        fns: r.fns.iter().map(|f| lower_func(f, Effect::Fn, r)).collect(),
        reflexes: r.reflexes.iter().map(|f| lower_func(f, Effect::Reflex, r)).collect(),
        think: r.thinks.first().map(|f| lower_func(f, Effect::Think, r)),
        main_body: lower_stmts(&r.main_body, Effect::Main, &mut main_env, r),
    }
}
