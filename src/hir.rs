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
//!           under Fn rules in the checker (its body is re-checked per call
//!           site only insofar as the AST checker already does).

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
    For(String, u32, Vec<HStmt>),
    Return(HExpr),
    Print(HExpr),
    Expr(HExpr),
    Deadline(f64),
    Break,
    /// A statement whose type could not be resolved by the checker
    /// (kept explicit so a future HIR executor can never silently run it).
    Unresolved(String),
}

#[derive(Debug, Clone)]
pub struct HFunc {
    pub name: String,
    pub effect: Effect,
    pub deadline_s: f64,
    pub body: Vec<HStmt>,
}

#[derive(Debug, Clone)]
pub struct HProgram {
    pub robot: String,
    pub joints: Vec<(String, String)>,
    pub sensors: Vec<(String, String)>,
    pub limits: Vec<(String, f64, f64)>,
    pub hold_zero: bool,
    pub fns: Vec<HFunc>,
    pub reflexes: Vec<HFunc>,
    pub think: Option<HFunc>,
    pub main_body: Vec<HStmt>,
}

/// Count every HIR node (expressions + statements, recursively).
/// Used by tests to prove annotation actually covers the whole program.
pub fn count_nodes(p: &HProgram) -> usize {
    fn ce(e: &HExpr) -> usize {
        1 + match &e.kind {
            HExprKind::Bin(_, l, r) => ce(l) + ce(r),
            HExprKind::Call(_, args) => args.iter().map(ce).sum(),
            HExprKind::Index(_, i) => ce(i),
            _ => 0,
        }
    }
    fn cs(s: &HStmt) -> usize {
        1 + match &s.kind {
            HStmtKind::Let(_, e) | HStmtKind::Assign(_, e) | HStmtKind::SetMotor(_, e)
            | HStmtKind::Return(e) | HStmtKind::Print(e) | HStmtKind::Expr(e) => ce(e),
            HStmtKind::If(c, t, el) => {
                ce(c) + t.iter().map(cs).sum::<usize>() + el.iter().map(cs).sum::<usize>()
            }
            HStmtKind::For(_, _, b) => b.iter().map(cs).sum(),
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
pub fn effect_violations(p: &HProgram) -> Vec<String> {
    fn walk_expr(e: &HExpr, eff: Effect, out: &mut Vec<String>) {
        match &e.kind {
            HExprKind::Call(name, args) => {
                if name == "sense" && !eff.allows_sense() {
                    out.push(format!("line {}: `sense` allowed only in reflex (effect={})", e.line, eff.name()));
                }
                if name == "ai" {
                    out.push(format!("line {}: `ai(...)` only via propose in think (effect={})", e.line, eff.name()));
                }
                for a in args {
                    walk_expr(a, eff, out);
                }
            }
            HExprKind::Bin(_, l, r) => {
                walk_expr(l, eff, out);
                walk_expr(r, eff, out);
            }
            HExprKind::Index(_, i) => walk_expr(i, eff, out),
            _ => {}
        }
    }
    fn walk_stmts(body: &[HStmt], out: &mut Vec<String>) {
        for s in body {
            match &s.kind {
                HStmtKind::SetMotor(_, e) => {
                    if !s.effect.allows_set() {
                        out.push(format!("line {}: think cannot `set` a motor (effect={})", s.line, s.effect.name()));
                    }
                    walk_expr(e, s.effect, out);
                }
                HStmtKind::Propose(_, _) => {
                    if !s.effect.allows_propose() {
                        out.push(format!("line {}: `propose` allowed only in think (effect={})", s.line, s.effect.name()));
                    }
                }
                HStmtKind::Let(_, e) | HStmtKind::Assign(_, e) | HStmtKind::Return(e)
                | HStmtKind::Print(e) | HStmtKind::Expr(e) => walk_expr(e, s.effect, out),
                HStmtKind::If(c, t, el) => {
                    walk_expr(c, s.effect, out);
                    walk_stmts(t, out);
                    walk_stmts(el, out);
                }
                HStmtKind::For(_, _, b) => walk_stmts(b, out),
                HStmtKind::Deadline(_) | HStmtKind::Break | HStmtKind::Unresolved(_) => {}
            }
        }
    }
    let mut out = Vec::new();
    for f in p.fns.iter().chain(p.reflexes.iter()) {
        walk_stmts(&f.body, &mut out);
    }
    if let Some(t) = &p.think {
        walk_stmts(&t.body, &mut out);
    }
    walk_stmts(&p.main_body, &mut out);
    out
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
    fn ty_of(e: &Expr, env: &std::collections::HashMap<String, Ty>, r: &Robot) -> Ty {
        match e {
            Expr::Num(_, unit, is_int, _) => {
                if *is_int && unit.is_empty() {
                    Ty::I32
                } else {
                    Ty::F64(unit.clone())
                }
            }
            Expr::StrLit(_, _) => Ty::Str,
            Expr::Var(name, _) => env.get(name).cloned().unwrap_or(Ty::Unknown),
            Expr::Index(name, _, _) => r
                .joints
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, u)| Ty::F64(u.clone()))
                .unwrap_or(Ty::Unknown),
            Expr::Call(name, _, _) => match name.as_str() {
                "sense" => Ty::Missing,
                "present" => Ty::Bool,
                "guard" => Ty::Unknown, // unit resolved at set-site (checker does this)
                "unwrap_untrusted" => Ty::Unknown,
                "to_int" => Ty::I32,
                "__true" | "__false" => Ty::Bool,
                _ => Ty::Unknown,
            },
            Expr::Bin(op, l, _, _) => match *op {
                ">" | "<" | ">=" | "<=" | "==" | "!=" | "&&" | "||" => Ty::Bool,
                _ => ty_of(l, env, r),
            },
        }
    }

    fn lower_expr(e: &Expr, env: &std::collections::HashMap<String, Ty>, r: &Robot) -> HExpr {
        let ty = ty_of(e, env, r);
        let (kind, line) = match e {
            Expr::Num(v, u, i, ln) => (HExprKind::Num(*v, u.clone(), *i), *ln),
            Expr::StrLit(s, ln) => (HExprKind::StrLit(s.clone()), *ln),
            Expr::Var(n, ln) => (HExprKind::Var(n.clone()), *ln),
            Expr::Bin(op, l, rr, ln) => (
                HExprKind::Bin(op, Box::new(lower_expr(l, env, r)), Box::new(lower_expr(rr, env, r))),
                *ln,
            ),
            Expr::Call(n, args, ln) => (
                HExprKind::Call(n.clone(), args.iter().map(|a| lower_expr(a, env, r)).collect()),
                *ln,
            ),
            Expr::Index(n, idx, ln) => (
                HExprKind::Index(n.clone(), Box::new(lower_expr(idx, env, r))),
                *ln,
            ),
        };
        HExpr { ty, kind, line }
    }

    fn lower_stmts(
        body: &[Stmt],
        eff: Effect,
        env: &mut std::collections::HashMap<String, Ty>,
        r: &Robot,
    ) -> Vec<HStmt> {
        let mut out = Vec::new();
        for s in body {
            let (kind, line) = match s {
                Stmt::Let(n, e, ln) => {
                    let he = lower_expr(e, env, r);
                    env.insert(n.clone(), he.ty.clone());
                    (HStmtKind::Let(n.clone(), he), *ln)
                }
                Stmt::Assign(n, e, ln) => {
                    let he = lower_expr(e, env, r);
                    env.insert(n.clone(), he.ty.clone());
                    (HStmtKind::Assign(n.clone(), he), *ln)
                }
                Stmt::SetMotor(j, e, ln) => (HStmtKind::SetMotor(j.clone(), lower_expr(e, env, r)), *ln),
                Stmt::Propose(j, t, ln) => (HStmtKind::Propose(j.clone(), t.clone()), *ln),
                Stmt::If(c, t, el, ln) => (
                    HStmtKind::If(
                        lower_expr(c, env, r),
                        lower_stmts(t, eff, env, r),
                        lower_stmts(el, eff, env, r),
                    ),
                    *ln,
                ),
                Stmt::For(v, n, b, ln) => {
                    env.insert(v.clone(), Ty::I32);
                    let body = lower_stmts(b, eff, env, r);
                    env.remove(v);
                    (HStmtKind::For(v.clone(), *n, body), *ln)
                }
                Stmt::While(_, _, ln) => (
                    HStmtKind::Unresolved("while (checker rejects in v0.2)".into()),
                    *ln,
                ),
                Stmt::Return(e) => (HStmtKind::Return(lower_expr(e, env, r)), 0),
                Stmt::Print(e) => (HStmtKind::Print(lower_expr(e, env, r)), 0),
                Stmt::ExprStmt(e) => (HStmtKind::Expr(lower_expr(e, env, r)), 0),
                Stmt::Deadline(v, ln) => (HStmtKind::Deadline(*v), *ln),
                Stmt::Break => (HStmtKind::Break, 0),
            };
            out.push(HStmt { effect: eff, kind, line });
        }
        out
    }

    fn lower_func(f: &Func, eff: Effect, r: &Robot) -> HFunc {
        let mut env = std::collections::HashMap::new();
        HFunc {
            name: f.name.clone(),
            effect: eff,
            deadline_s: f.deadline_s,
            body: lower_stmts(&f.body, eff, &mut env, r),
        }
    }

    let mut main_env = std::collections::HashMap::new();
    HProgram {
        robot: r.name.clone(),
        joints: r.joints.clone(),
        sensors: r.sensors.clone(),
        limits: r.limits.clone(),
        hold_zero: r.hold_zero,
        fns: r.fns.iter().map(|f| lower_func(f, Effect::Fn, r)).collect(),
        reflexes: r.reflexes.iter().map(|f| lower_func(f, Effect::Reflex, r)).collect(),
        think: r.thinks.first().map(|f| lower_func(f, Effect::Think, r)),
        main_body: lower_stmts(&r.main_body, Effect::Main, &mut main_env, r),
    }
}
