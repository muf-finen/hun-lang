//! HUN parser. Grammar follows SPEC.md §2/§5/§6/§8 exactly.
//! Parse errors are compile errors (SPEC §9).

use crate::lexer::{lex, Tok, Token};

#[derive(Debug, Clone)]
pub enum Expr {
    Num(f64, String, bool, usize),
    StrLit(String, usize),
    Var(String, usize),
    Bin(&'static str, Box<Expr>, Box<Expr>, usize),
    Call(String, Vec<Expr>, usize), // sense/present/ai/guard/unwrap_untrusted/to_int/print/fn...
    Index(String, Box<Expr>, usize), // joint[i] / name[i]
    Not(Box<Expr>, usize),           // D79: prefix `!`, bool -> bool
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Let(String, Expr, usize),
    Assign(String, Expr, usize),
    SetMotor(String, Expr, usize),       // set <joint> = <expr>
    Propose(String, String, usize),      // propose <joint> = ai("...")
    If(Expr, Vec<Stmt>, Vec<Stmt>, usize),
    For(String, u32, u32, Vec<Stmt>, usize),  // for i in A..<B (A,B const ints, D32); count = B-A
    While(Expr, Vec<Stmt>, usize),       // parsed; checker rejects (SPEC §7)
    Return(Expr),
    Print(Vec<Expr>),  // D32: one or more values, space-joined on one line
    ExprStmt(Expr),
    Deadline(f64, usize),
    Break,
}

#[derive(Debug, Clone, Default)]
pub struct Robot {
    pub name: String,
    pub joints: Vec<(String, String)>,                 // name, unit
    pub sensors: Vec<(String, String)>,
    pub limits: Vec<(String, f64, f64, String)>,       // joint, lo, hi, shared limit unit
    pub ratelimits: Vec<(String, f64, String)>,         // joint, max |delta| per guard call, cap unit; absent = no cap
    pub hold_zero: bool,                               // SPEC §11, default keep=false
    pub min_period_s: Option<f64>,                     // D67: shortest time between session steps, seconds; absent = not checked
    pub zones: Option<crate::keepout::Zones>,          // D102: chain/body/keepout/keepin; absent = no zone check
    pub reflexes: Vec<Func>,
    pub thinks: Vec<Func>,
    pub main_body: Vec<Stmt>,
    pub fns: Vec<Func>,
}

#[derive(Debug, Clone)]
pub struct Func {
    pub name: String,
    pub params: Vec<String>,
    // B11: declared parameter types parallel to `params` (empty string =
    // unannotated). Previously discarded, which forced every param to
    // `Unknown` in the checker and made guard(x, ...) reject even
    // correct-unit calls.
    pub param_tys: Vec<String>,
    pub ret: String,
    pub deadline_s: f64,
    pub body: Vec<Stmt>,
    pub line: usize,
}

pub struct Program { pub robot: Robot }

pub struct P<'a> {
    toks: &'a [Token],
    pos: usize,
    /// Nesting depth guard (C-HUN-02): recursive-descent parse calls are
    /// bounded so a deeply nested file is a compile error, never a stack
    /// overflow of the host process.
    depth: usize,
    /// How many `parse_expr` calls are active; 0 means the next one parses
    /// a whole statement-level expression, whose tree depth is checked.
    expr_nest: usize,
}

const MAX_PARSE_DEPTH: usize = 128;
/// Max operands in one flat binary chain (e.g. `1+1+...+1`). Left-assoc
/// chains build a deep left spine; past this the AST itself overflows the
/// host stack on drop/eval even though parsing is iterative (H-HUN-05,
/// found by the M2 memory/unwrap PoC). Exceeding it is a compile error.
const MAX_CHAIN_OPERANDS: usize = 512;
/// Max depth of one expression tree (audit A-11). The two limits above
/// still allowed 128 nested parentheses each holding a 511-operand chain,
/// a tree about 65,000 levels deep, which overflowed the 64 MiB worker
/// stack in the checker or the interpreter (from about 7,000 levels in a
/// debug build). Every pass walks expressions recursively, so the whole
/// tree is bounded here, once, right after it is parsed.
const MAX_EXPR_DEPTH: usize = 4096;

/// Depth of an expression tree, counted without recursion (the tree
/// being measured may be too deep to recurse over).
fn expr_depth(e: &Expr) -> usize {
    let mut max = 0;
    let mut stack: Vec<(&Expr, usize)> = vec![(e, 1)];
    while let Some((e, d)) = stack.pop() {
        max = max.max(d);
        match e {
            Expr::Bin(_, l, r, _) => {
                stack.push((l, d + 1));
                stack.push((r, d + 1));
            }
            Expr::Call(_, args, _) => stack.extend(args.iter().map(|a| (a, d + 1))),
            Expr::Index(_, i, _) => stack.push((i, d + 1)),
            Expr::Not(x, _) => stack.push((x, d + 1)),
            Expr::Num(..) | Expr::StrLit(..) | Expr::Var(..) => {}
        }
    }
    max
}

impl<'a> P<'a> {
    fn cur(&self) -> &Tok { &self.toks[self.pos.min(self.toks.len() - 1)].tok }
    fn line(&self) -> usize { self.toks[self.pos.min(self.toks.len() - 1)].line }
    fn col(&self) -> usize { self.toks[self.pos.min(self.toks.len() - 1)].col }
    /// B86: "line:col" of the current token for error messages.
    fn lc(&self) -> String { format!("{}:{}", self.line(), self.col()) }
    fn bump(&mut self) -> Token { let t = self.toks[self.pos.min(self.toks.len() - 1)].clone(); if self.pos < self.toks.len() - 1 { self.pos += 1; } t }
    fn is_id(&self, w: &str) -> bool { matches!(self.cur(), Tok::Ident(s) if s == w) }
    fn is_sym(&self, w: &str) -> bool { matches!(self.cur(), Tok::Sym(s) if s == w) }
    fn eat_id(&mut self, w: &str) -> bool { if self.is_id(w) { self.bump(); true } else { false } }
    fn eat_sym(&mut self, w: &str) -> bool { if self.is_sym(w) { self.bump(); true } else { false } }
    fn expect_id(&mut self, w: &str) -> Result<(), String> {
        if self.eat_id(w) { Ok(()) } else { Err(format!("line {}: expected '{w}', found {:?}", self.lc(), self.cur())) }
    }
    fn expect_sym(&mut self, w: &str) -> Result<(), String> {
        if self.eat_sym(w) { Ok(()) } else { Err(format!("line {}: expected '{w}', found {:?}", self.lc(), self.cur())) }
    }
    fn ident(&mut self) -> Result<(String, usize), String> {
        match self.cur().clone() {
            Tok::Ident(s) => { let l = self.line(); self.bump(); Ok((s, l)) }
            t => Err(format!("line {}: expected identifier, found {:?}", self.lc(), t)),
        }
    }
    fn skip_semi(&mut self) { while self.eat_sym(";") {} }

    fn parse_unit(&mut self) -> Result<String, String> {
        // unit written as ident(s): rad | m | s | N | m/s | rad/s
        if self.eat_id("rad") {
            if self.eat_sym("/") {
                if self.eat_id("s2") { return Ok("rad/s2".into()); }
                self.expect_id("s")?;
                if self.eat_sym("2") { return Ok("rad/s2".into()); }
                return Ok("rad/s".into());
            }
            return Ok("rad".into());
        }
        // D27: dimensionless joint/sensor (limit literals carry no unit suffix)
        if self.eat_id("dimensionless") { return Ok(String::new()); }
        if self.eat_id("m") {
            if self.eat_sym("/") {
                // B88: declarations write `m/s2` as ONE ident token (`s2`),
                // while literals carry the unit in the lexer. Accept both
                // `s2` (ident) and `s` followed by `2` (sym).
                if self.eat_id("s2") { return Ok("m/s2".into()); }
                self.expect_id("s")?;
                if self.eat_sym("2") { return Ok("m/s2".into()); }
                return Ok("m/s".into());
            }
            return Ok("m".into());
        }
        if self.eat_id("kg") {
            if self.eat_sym("/") { self.expect_id("s")?; return Ok("kg/s".into()); }
            return Ok("kg".into());
        }
        if self.eat_id("N") {
            if self.eat_sym("/") { self.expect_id("s")?; return Ok("N/s".into()); }
            return Ok("N".into());
        }
        // D35.4: deg/mm are checked units of their own (same dimension
        // as rad/m, never interchangeable without to_rad/to_m etc.).
        if self.eat_id("deg") { return Ok("deg".into()); }
        if self.eat_id("mm") { return Ok("mm".into()); }
        if self.eat_id("s") { return Ok("s".into()); }
        if self.eat_id("J") { return Ok("J".into()); }
        Err(format!("line {}: expected unit", self.lc()))
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, String> {
        self.depth += 1;
        if self.depth > MAX_PARSE_DEPTH {
            self.depth -= 1;
            return Err(format!("line {}: nesting too deep (limit {MAX_PARSE_DEPTH})", self.lc()));
        }
        let r = self.parse_block_inner();
        self.depth -= 1;
        r
    }

    fn parse_block_inner(&mut self) -> Result<Vec<Stmt>, String> {
        self.expect_sym("{")?;
        let mut v = Vec::new();
        loop {
            self.skip_semi();
            if self.eat_sym("}") { break; }
            if matches!(self.cur(), Tok::Eof) { return Err(format!("line {}: unclosed block", self.lc())); }
            v.push(self.parse_stmt()?);
            self.skip_semi();
        }
        Ok(v)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, String> {
        let ln = self.line();
        if self.eat_id("deadline") {
            match self.cur().clone() {
                Tok::Num(v, u, _) if u == "s" => { self.bump(); return Ok(Stmt::Deadline(v, ln)); }
                t => return Err(format!("line {ln}: deadline needs seconds like 0.002s, found {:?}", t)),
            }
        }
        if self.eat_id("let") {
            let (name, _) = self.ident()?;
            if self.eat_sym(":") { let _ = self.parse_type_ann()?; }
            self.expect_sym("=")?;
            let e = self.parse_expr()?;
            return Ok(Stmt::Let(name, e, ln));
        }
        if self.eat_id("set") {
            let (name, _) = self.ident()?;
            self.expect_sym("=")?;
            let e = self.parse_expr()?;
            return Ok(Stmt::SetMotor(name, e, ln));
        }
        if self.eat_id("propose") {
            let (name, _) = self.ident()?;
            self.expect_sym("=")?;
            // right side must be ai("...") — parser records; checker validates form (SPEC §6)
            let e = self.parse_expr()?;
            // encode: Propose(joint, arg-string, line) only if Call ai with StrLit
            match e {
                Expr::Call(f, args, cl) if f == "ai" && args.len() == 1 => {
                    if let Expr::StrLit(s, _) = &args[0] {
                        return Ok(Stmt::Propose(name, s.clone(), cl));
                    }
                    return Err(format!("line {cl}: propose needs ai(\"<text>\")"));
                }
                _ => return Err(format!("line {ln}: propose right side must be ai(\"<text>\")")),
            }
        }
        if self.eat_id("if") {
            let cond = self.parse_expr()?;
            let then = self.parse_block()?;
            let els = if self.eat_id("else") { self.parse_block()? } else { Vec::new() };
            return Ok(Stmt::If(cond, then, els, ln));
        }
        if self.eat_id("while") {
            let cond = self.parse_expr()?;
            let body = self.parse_block()?;
            return Ok(Stmt::While(cond, body, ln));
        }
        if self.eat_id("for") {
            let (var, _) = self.ident()?;
            self.expect_id("in")?;
            // D32: <A>..<N> with constant integer bounds (A defaults to the
            // classic 0..<N> spelling). Bounds stay literal integers so the
            // trip count is known at compile time (SPEC s5/s7).
            let start = match self.cur().clone() {
                Tok::Num(v, u, isint) if u.is_empty() && isint => { self.bump(); v as i64 }
                t => return Err(format!("line {ln}: for bound must be an integer, found {:?}", t)),
            };
            self.expect_sym("..<")?;
            let end = match self.cur().clone() {
                Tok::Num(v, u, isint) if u.is_empty() && isint => { self.bump(); v as i64 }
                t => return Err(format!("line {ln}: for bound must be an integer, found {:?}", t)),
            };
            // A-23 (RT-6): integers are i32 (SPEC s3). A bound outside i32
            // is the same compile error as any other integer literal out of
            // range. Without this, bounds near u32::MAX wrapped (the loop
            // was skipped in release builds and panicked in debug builds)
            // and the loop variable could leave i32.
            if start > i32::MAX as i64 || end > i32::MAX as i64 {
                return Err(format!("line {ln}: i32 literal out of range (overflow) in for bound {start}..<{end}"));
            }
            if end < start { return Err(format!("line {ln}: for range {start}..<{end} is empty/reversed")); }
            let body = self.parse_block()?;
            return Ok(Stmt::For(var, start as u32, (end - start) as u32, body, ln));
        }
        if self.eat_id("return") {
            let e = self.parse_expr()?;
            return Ok(Stmt::Return(e));
        }
        if self.eat_id("print") {
            self.expect_sym("(")?;
            let mut args = vec![self.parse_expr()?];
            while self.eat_sym(",") { args.push(self.parse_expr()?); }
            self.expect_sym(")")?;
            return Ok(Stmt::Print(args));
        }
        if self.eat_id("break") { return Ok(Stmt::Break); }
        // assignment `name = expr` (only plain var targets in v0.1)
        let save = self.pos;
        if let Tok::Ident(name) = self.cur().clone() {
            // lookahead: Ident followed by `=` but not `==`
            let nxt_is_eq = matches!(self.toks.get(self.pos + 1).map(|t| &t.tok), Some(Tok::Sym(s)) if s == "=");
            if nxt_is_eq {
                self.bump(); self.bump();
                let e = self.parse_expr()?;
                return Ok(Stmt::Assign(name, e, ln));
            }
            let _ = save;
        }
        let e = self.parse_expr()?;
        Ok(Stmt::ExprStmt(e))
    }

    fn parse_type_ann(&mut self) -> Result<String, String> {
        // permissive: consume idents/slashes until a token that cannot be in a type
        let mut s = String::new();
        loop {
            match self.cur().clone() {
                Tok::Ident(w) => { s.push_str(&w); self.bump(); }
                Tok::Sym(x) if x == "/" => { s.push('/'); self.bump(); }
                _ => break,
            }
        }
        if s.is_empty() { return Err(format!("line {}: empty type", self.lc())); }
        Ok(s)
    }

    fn parse_expr(&mut self) -> Result<Expr, String> {
        let top = self.expr_nest == 0;
        let at = if top { self.lc() } else { String::new() };
        self.expr_nest += 1;
        let r = self.parse_or();
        self.expr_nest -= 1;
        let e = r?;
        if top && expr_depth(&e) > MAX_EXPR_DEPTH {
            return Err(format!("line {at}: expression tree too deep (limit {MAX_EXPR_DEPTH} levels)"));
        }
        Ok(e)
    }
    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut l = self.parse_and()?;
        let mut n = 0usize;
        while self.eat_sym("||") {
            n += 1;
            if n > MAX_CHAIN_OPERANDS { return Err(format!("line {}: operator chain too long (limit {MAX_CHAIN_OPERANDS} operands)", self.lc())); }
            let ln = self.line(); let r = self.parse_and()?; l = Expr::Bin("||", Box::new(l), Box::new(r), ln);
        }
        Ok(l)
    }
    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut l = self.parse_cmp()?;
        let mut n = 0usize;
        while self.eat_sym("&&") {
            n += 1;
            if n > MAX_CHAIN_OPERANDS { return Err(format!("line {}: operator chain too long (limit {MAX_CHAIN_OPERANDS} operands)", self.lc())); }
            let ln = self.line(); let r = self.parse_cmp()?; l = Expr::Bin("&&", Box::new(l), Box::new(r), ln);
        }
        Ok(l)
    }
    fn parse_cmp(&mut self) -> Result<Expr, String> {
        let mut l = self.parse_add()?;
        let mut n = 0usize;
        loop {
            let (op, ln): (&'static str, usize) = if self.is_sym(">") { (">", self.line()) }
                else if self.is_sym("<") { ("<", self.line()) }
                else if self.is_sym(">=") { (">=", self.line()) }
                else if self.is_sym("<=") { ("<=", self.line()) }
                else if self.is_sym("==") { ("==", self.line()) }
                else if self.is_sym("!=") { ("!=", self.line()) }
                else { break; };
            self.bump();
            n += 1;
            if n > MAX_CHAIN_OPERANDS { return Err(format!("line {ln}: operator chain too long (limit {MAX_CHAIN_OPERANDS} operands)")); }
            let r = self.parse_add()?;
            l = Expr::Bin(op, Box::new(l), Box::new(r), ln);
        }
        Ok(l)
    }
    fn parse_add(&mut self) -> Result<Expr, String> {
        let mut l = self.parse_mul()?;
        let mut n = 0usize;
        loop {
            if self.is_sym("+") { n += 1; if n > MAX_CHAIN_OPERANDS { return Err(format!("line {}: operator chain too long (limit {MAX_CHAIN_OPERANDS} operands)", self.lc())); } let ln = self.line(); self.bump(); let r = self.parse_mul()?; l = Expr::Bin("+", Box::new(l), Box::new(r), ln); }
            else if self.is_sym("-") { n += 1; if n > MAX_CHAIN_OPERANDS { return Err(format!("line {}: operator chain too long (limit {MAX_CHAIN_OPERANDS} operands)", self.lc())); } let ln = self.line(); self.bump(); let r = self.parse_mul()?; l = Expr::Bin("-", Box::new(l), Box::new(r), ln); }
            else { break; }
        }
        Ok(l)
    }
    fn parse_mul(&mut self) -> Result<Expr, String> {
        let mut l = self.parse_unary()?;
        let mut n = 0usize;
        loop {
            if self.is_sym("*") { n += 1; if n > MAX_CHAIN_OPERANDS { return Err(format!("line {}: operator chain too long (limit {MAX_CHAIN_OPERANDS} operands)", self.lc())); } let ln = self.line(); self.bump(); let r = self.parse_unary()?; l = Expr::Bin("*", Box::new(l), Box::new(r), ln); }
            else if self.is_sym("/") { n += 1; if n > MAX_CHAIN_OPERANDS { return Err(format!("line {}: operator chain too long (limit {MAX_CHAIN_OPERANDS} operands)", self.lc())); } let ln = self.line(); self.bump(); let r = self.parse_unary()?; l = Expr::Bin("/", Box::new(l), Box::new(r), ln); }
            else { break; }
        }
        Ok(l)
    }
    /// A prefix operator recurses once per operator, so each one counts
    /// against the same nesting limit as a parenthesis (audit A-11): a
    /// long run of `-` or `!` is a compile error, never a stack overflow.
    fn parse_unary(&mut self) -> Result<Expr, String> {
        if !self.is_sym("-") && !self.is_sym("!") {
            return self.parse_atom();
        }
        self.depth += 1;
        if self.depth > MAX_PARSE_DEPTH {
            self.depth -= 1;
            return Err(format!("line {}: expression nesting too deep (limit {MAX_PARSE_DEPTH})", self.lc()));
        }
        let r = self.parse_unary_inner();
        self.depth -= 1;
        r
    }

    fn parse_unary_inner(&mut self) -> Result<Expr, String> {
        if self.eat_sym("-") {
            let ln = self.line();
            let e = self.parse_unary()?;
            return Ok(Expr::Bin("*", Box::new(Expr::Num(-1.0, String::new(), true, ln)), Box::new(e), ln));
        }
        if self.eat_sym("!") {
            // D79: logical NOT. Before D79 the `!` was read and dropped,
            // so `!x` meant `x` (audit A-03). The operand must be bool;
            // the HIR gate rejects anything else.
            let ln = self.line();
            let e = self.parse_unary()?;
            return Ok(Expr::Not(Box::new(e), ln));
        }
        self.parse_atom()
    }
    fn parse_atom(&mut self) -> Result<Expr, String> {
        self.depth += 1;
        if self.depth > MAX_PARSE_DEPTH {
            self.depth -= 1;
            return Err(format!("line {}: expression nesting too deep (limit {MAX_PARSE_DEPTH})", self.lc()));
        }
        let r = self.parse_atom_inner();
        self.depth -= 1;
        r
    }

    fn parse_atom_inner(&mut self) -> Result<Expr, String> {
        let ln = self.line();
        match self.cur().clone() {
            Tok::Num(v, u, isint) => { self.bump(); Ok(Expr::Num(v, u, isint, ln)) }
            Tok::Str(s) => { self.bump(); Ok(Expr::StrLit(s, ln)) }
            Tok::Ident(name) => {
                self.bump();
                // SPEC §8 form: `sense <sensor>` without parentheses
                if name == "sense" {
                    let (sensor, _) = self.ident()?;
                    return Ok(Expr::Call("sense".into(), vec![Expr::Var(sensor, ln)], ln));
                }
                if self.eat_sym("(") {
                    let mut args = Vec::new();
                    if !self.is_sym(")") {
                        loop { args.push(self.parse_expr()?); if !self.eat_sym(",") { break; } }
                    }
                    self.expect_sym(")")?;
                    return Ok(Expr::Call(name, args, ln));
                }
                if self.eat_sym("[") {
                    let idx = self.parse_expr()?;
                    self.expect_sym("]")?;
                    return Ok(Expr::Index(name, Box::new(idx), ln));
                }
                if name == "true" { return Ok(Expr::Call("__true".into(), vec![], ln)); }
                if name == "false" { return Ok(Expr::Call("__false".into(), vec![], ln)); }
                Ok(Expr::Var(name, ln))
            }
            Tok::Sym(s) if s == "(" => {
                self.bump();
                let e = self.parse_expr()?;
                self.expect_sym(")")?;
                Ok(e)
            }
            t => Err(format!("line {ln}: expression expected, found {:?}", t)),
        }
    }

    fn parse_func(&mut self, kind: &str) -> Result<Func, String> {
        let ln = self.line();
        let (name, _) = self.ident()?;
        self.expect_sym("(")?;
        let mut params = Vec::new();
        let mut param_tys = Vec::new();
        if !self.is_sym(")") {
            loop {
                let (pn, _) = self.ident()?;
                let pt = if self.eat_sym(":") { self.parse_type_ann()? } else { String::new() };
                params.push(pn);
                param_tys.push(pt);
                if !self.eat_sym(",") { break; }
            }
        }
        self.expect_sym(")")?;
        let mut ret = String::new();
        if self.eat_sym("->") { ret = self.parse_type_ann()?; }
        let body = self.parse_block()?;
        // deadline must be first statement (SPEC §5)
        let (deadline_s, found) = match body.first() {
            Some(Stmt::Deadline(v, _)) => (*v, true),
            _ => (0.0, false),
        };
        if !found {
            return Err(format!("line {ln}: {kind} '{name}' must start with `deadline <value>s` (SPEC §5)"));
        }
        Ok(Func { name, params, param_tys, ret, deadline_s, body, line: ln })
    }
}

pub fn parse(src: &str) -> Result<Program, String> {
    let toks = lex(src)?;
    let mut p = P { toks: &toks, pos: 0, depth: 0, expr_nest: 0 };
    // line 1: `hun 0`
    if !p.eat_id("hun") { return Err(format!("line {}: first line must be `hun 0`", p.lc())); }
    match p.cur().clone() {
        Tok::Num(v, u, _) if v == 0.0 && u.is_empty() => { p.bump(); }
        t => return Err(format!("line {}: first line must be `hun 0`, found {:?}", p.lc(), t)),
    }
    p.expect_id("robot")?;
    let (rname, _) = p.ident()?;
    p.expect_sym("{")?;
    let mut robot = Robot { name: rname.clone(), ..Default::default() };
    let mut stage = 0; // 0 joints,1 sensors,2 limits,3 hold,4 funcs,5 think,6 main,7 done
    loop {
        p.skip_semi();
        if p.eat_sym("}") { break; }
        if matches!(p.cur(), Tok::Eof) { return Err(format!("line {}: unclosed robot block", p.lc())); }
        if p.is_id("joints") {
            if stage > 0 { return Err(format!("line {}: `joints` out of order (SPEC §2)", p.lc())); }
            stage = 1; p.bump(); p.expect_sym(":")?;
            loop {
                let (n, _) = p.ident()?;
                p.expect_sym(":")?;
                let u = p.parse_unit()?;
                robot.joints.push((n, u));
                if !p.eat_sym(",") { break; }
            }
        } else if p.is_id("sensors") {
            if stage > 1 { return Err(format!("line {}: `sensors` out of order (SPEC §2)", p.lc())); }
            stage = 2; p.bump(); p.expect_sym(":")?;
            loop {
                let (n, _) = p.ident()?;
                p.expect_sym(":")?;
                let u = p.parse_unit()?;
                robot.sensors.push((n, u));
                if !p.eat_sym(",") { break; }
            }
        } else if p.is_id("limits") {
            if stage > 2 { return Err(format!("line {}: `limits` out of order (SPEC §2)", p.lc())); }
            stage = 3; p.bump(); p.expect_sym(":")?;
            loop {
                let (n, _) = p.ident()?;
                p.expect_sym(":")?;
                // -3.0rad..3.0rad  (negative allowed on lo)
                // D27: a dimensionless joint declares unitless limits
                // (-100.0..100.0); lu=="" must equal the joint unit.
                let neg_lo = p.eat_sym("-");
                let (lo, lu) = match p.cur().clone() {
                    Tok::Num(v, u, _) => { p.bump(); (if neg_lo { -v } else { v }, u) }
                    t => return Err(format!("line {}: limit low expected number, found {:?}", p.lc(), t)),
                };
                p.expect_sym("..")?;
                let neg_hi = p.eat_sym("-");
                let (hi, hu) = match p.cur().clone() {
                    Tok::Num(v, u, _) => { p.bump(); (if neg_hi { -v } else { v }, u) }
                    t => return Err(format!("line {}: limit high expected number, found {:?}", p.lc(), t)),
                };
                if hu != lu { return Err(format!("line {}: limit units differ for '{n}'", p.lc())); }
                robot.limits.push((n, lo, hi, lu));
                if !p.eat_sym(",") { break; }
            }
        } else if p.is_id("ratelimits") {
            if stage != 3 || robot.min_period_s.is_some() || robot.zones.is_some() { return Err(format!("line {}: `ratelimits` out of order (SPEC §2)", p.lc())); }
            p.bump(); p.expect_sym(":")?;
            loop {
                let (n, _) = p.ident()?;
                p.expect_sym(":")?;
                let (v, u) = match p.cur().clone() {
                    Tok::Num(v, u, _) => { p.bump(); (v, u) }
                    t => return Err(format!("line {}: rate limit for '{n}' expected number, found {:?}", p.lc(), t)),
                };
                if u.is_empty() { return Err(format!("line {}: rate limit for '{n}' needs a unit", p.lc())); }
                robot.ratelimits.push((n, v, u));
                if !p.eat_sym(",") { break; }
            }
        } else if p.is_id("min_period") {
            // D67: optional, after limits/ratelimits and before hold.
            if stage != 3 || robot.zones.is_some() { return Err(format!("line {}: `min_period` out of order (SPEC §2)", p.lc())); }
            if robot.min_period_s.is_some() { return Err(format!("line {}: `min_period` declared twice", p.lc())); }
            p.bump(); p.expect_sym(":")?;
            let secs = match p.cur().clone() {
                Tok::Num(v, u, _) if u == "s" => { p.bump(); v }
                t => return Err(format!("line {}: min_period needs seconds like 0.02s, found {:?}", p.lc(), t)),
            };
            if !(secs.is_finite() && secs > 0.0) {
                return Err(format!("line {}: min_period must be a finite time greater than 0", p.lc()));
            }
            // A minimum step period above an hour is a typo, and a huge
            // value would overflow `Duration` in hosts that read it.
            if secs > 3600.0 {
                return Err(format!("line {}: min_period must be at most 3600s (one hour)", p.lc()));
            }
            robot.min_period_s = Some(secs);
        } else if p.is_id("chain") || p.is_id("body") || p.is_id("keepout") || p.is_id("keepin") {
            // D102: keep-out zones, after limits/ratelimits/min_period and
            // before hold, in the order chain, body, keepout, keepin.
            if stage != 3 { return Err(format!("line {}: keep-out lines (`chain`, `body`, `keepout`, `keepin`) go after `limits` and before `hold` (SPEC §2, D102)", p.lc())); }
            parse_zone_line(&mut p, robot.zones.get_or_insert_with(Default::default))?;
        } else if p.is_id("hold") {
            if stage > 3 { return Err(format!("line {}: `hold` out of order (SPEC §2)", p.lc())); }
            stage = 4; p.bump(); p.expect_sym(":")?;
            if p.eat_id("keep") { robot.hold_zero = false; }
            else if p.eat_id("zero") { robot.hold_zero = true; }
            else { return Err(format!("line {}: hold must be keep|zero", p.lc())); }
        } else if p.is_id("fn") {
            if stage > 4 { return Err(format!("line {}: `fn` after think/main (SPEC §2)", p.lc())); }
            stage = 4; p.bump();
            // fn has no deadline; parse like func but allow no deadline stmt
            let ln = p.line();
            let (name, _) = p.ident()?;
            // D80: one name, one fn. The effect check, the call typing,
            // the interpreter and the compiled binary must all mean the
            // same body, so a second fn with the same name, or a fn named
            // like a builtin (the builtin always wins the call), is refused.
            if let Some(first) = robot.fns.iter().find(|f| f.name == name) {
                return Err(format!(
                    "line {ln}: duplicate fn '{name}': already declared at line {} (D80: each fn needs its own name)",
                    first.line
                ));
            }
            if crate::hir::BUILTIN_CALLS.contains(&name.as_str()) {
                return Err(format!(
                    "line {ln}: fn '{name}' uses the name of a builtin; a call to '{name}' always runs the builtin, so rename the fn (D80)"
                ));
            }
            p.expect_sym("(")?;
            let mut params = Vec::new();
            let mut param_tys = Vec::new();
            if !p.is_sym(")") {
                loop {
                    let (pn, _) = p.ident()?;
                    let pt = if p.eat_sym(":") { p.parse_type_ann()? } else { String::new() };
                    params.push(pn);
                    param_tys.push(pt);
                    if !p.eat_sym(",") { break; }
                }
            }
            p.expect_sym(")")?;
            let mut ret = String::new();
            if p.eat_sym("->") { ret = p.parse_type_ann()?; }
            let body = p.parse_block()?;
            robot.fns.push(Func { name, params, param_tys, ret, deadline_s: 0.0, body, line: ln });
        } else if p.is_id("reflex") {
            if stage < 3 { return Err(format!("line {}: 'reflex' needs joints/limits first (SPEC §2)", p.lc())); }
            if stage > 5 { return Err(format!("line {}: 'reflex' after think/main (SPEC §2)", p.lc())); }
            stage = 5; p.bump();
            robot.reflexes.push(p.parse_func("reflex")?);
        } else if p.is_id("think") {
            if stage != 5 && stage < 3 { return Err(format!("line {}: 'think' before limits (SPEC §2)", p.lc())); }
            if stage > 5 { return Err(format!("line {}: duplicate/out-of-order 'think' (SPEC §2)", p.lc())); }
            stage = 6; p.bump();
            robot.thinks.push(p.parse_func("think")?);
        } else if p.is_id("main") {
            if stage != 6 && stage < 3 { return Err(format!("line {}: 'main' before think (SPEC §2)", p.lc())); }
            if stage > 6 { return Err(format!("line {}: duplicate 'main' (SPEC §2)", p.lc())); }
            stage = 7; p.bump();
            robot.main_body = p.parse_block()?;
        } else {
            return Err(format!("line {}: unexpected token {:?} in robot (expected joints/sensors/limits/hold/fn/reflex/think/main)", p.lc(), p.cur()));
        }
    }
    if !matches!(p.cur(), Tok::Eof) {
        return Err(format!("line {}: trailing tokens after robot: {:?}", p.lc(), p.cur()));
    }
    // D102: every path (run_source, Session, the typed API, the C ABI, the
    // CLI) parses, so zones that cannot be checked never reach a run.
    if let Some(msg) = crate::keepout::declaration_violation(&robot) {
        return Err(msg);
    }
    Ok(Program { robot })
}

/// D102: one of the `chain:`, `body:`, `keepout:` and `keepin:` lines.
fn parse_zone_line(p: &mut P, z: &mut crate::keepout::Zones) -> Result<(), String> {
    use crate::keepout::{Body, ChainLink, LinkKind, Zone};
    let order = |w: &str| ["chain", "body", "keepout", "keepin"].iter().position(|x| *x == w).unwrap_or(0);
    let (word, _) = p.ident()?;
    let last = if z.keepin.is_some() { 3 } else if !z.keepout.is_empty() { 2 } else if z.body.is_some() { 1 } else if !z.chain.is_empty() { 0 } else { usize::MAX };
    if last != usize::MAX && order(&word) <= last {
        return Err(format!("line {}: `{word}` out of order or declared twice: the order is chain, body, keepout, keepin, one line each (D102)", p.lc()));
    }
    p.expect_sym(":")?;
    let num = |p: &mut P, unit: &str, what: &str| -> Result<f64, String> {
        let neg = p.eat_sym("-");
        match p.cur().clone() {
            Tok::Num(v, u, _) if u == unit => { p.bump(); Ok(if neg { -v } else { v }) }
            t => {
                let want = if unit.is_empty() { "a plain number".to_string() } else { format!("a number in {unit}") };
                Err(format!("line {}: {what} needs {want}, found {:?} (D102)", p.lc(), t))
            }
        }
    };
    match word.as_str() {
        "chain" => loop {
            let line = p.line();
            let (first, _) = p.ident()?;
            let (joint, kind) = if first == "fixed" && !matches!(p.cur(), Tok::Ident(_)) {
                (None, LinkKind::Fixed)
            } else {
                let (k, _) = p.ident()?;
                let kind = match k.as_str() {
                    "revolute" => LinkKind::Revolute,
                    "prismatic" => LinkKind::Prismatic,
                    _ => return Err(format!("line {}: chain link '{first}' must be revolute or prismatic, found '{k}' (D102)", p.lc())),
                };
                (Some(first), kind)
            };
            let mut xyz = [0.0; 3];
            for v in xyz.iter_mut() { *v = num(p, "m", "chain offset")?; }
            let mut rpy = [0.0; 3];
            for v in rpy.iter_mut() { *v = num(p, "rad", "chain rotation")?; }
            let mut axis = [0.0; 3];
            if kind != LinkKind::Fixed {
                for v in axis.iter_mut() { *v = num(p, "", "chain axis")?; }
            }
            z.chain.push(ChainLink { joint, kind, xyz, rpy, axis, line });
            if !p.eat_sym(",") { break Ok(()); }
        },
        "body" => {
            let (mut radius, mut calibration, mut track, mut step, mut urdf) = (None, None, None, None, None);
            loop {
                let (key, _) = p.ident()?;
                let slot = match key.as_str() {
                    "radius" => &mut radius,
                    "calibration" => &mut calibration,
                    "track" => &mut track,
                    "step" => &mut step,
                    "urdf" => {
                        if urdf.is_some() { return Err(format!("line {}: body: urdf given twice (D102)", p.lc())); }
                        match p.cur().clone() {
                            Tok::Str(s) => { p.bump(); urdf = Some(s); }
                            t => return Err(format!("line {}: body: urdf needs \"sha256:<hex>\" in quotes, found {:?} (D102)", p.lc(), t)),
                        }
                        if !p.eat_sym(",") { break; }
                        continue;
                    }
                    _ => return Err(format!("line {}: body: unknown key '{key}': body has radius, calibration, track, step and urdf (D102)", p.lc())),
                };
                if slot.is_some() { return Err(format!("line {}: body: {key} given twice (D102)", p.lc())); }
                *slot = Some(num(p, "m", &format!("body: {key}"))?);
                if !p.eat_sym(",") { break; }
            }
            let need = |v: Option<f64>, k: &str| v.ok_or_else(|| format!("line {}: body: {k} is required (D102)", p.lc()));
            z.body = Some(Body { radius: need(radius, "radius")?, calibration: need(calibration, "calibration")?, track: need(track, "track")?, step: need(step, "step")?, urdf });
            Ok(())
        }
        _ => {
            let read_box = |p: &mut P, name: String| -> Result<Zone, String> {
                let (mut lo, mut hi) = ([0.0; 3], [0.0; 3]);
                for k in 0..3 {
                    lo[k] = num(p, "m", "a box bound")?;
                    p.expect_sym("..")?;
                    hi[k] = num(p, "m", "a box bound")?;
                }
                Ok(Zone { name, lo, hi })
            };
            if word == "keepin" {
                z.keepin = Some(read_box(p, "keepin".into())?);
                return Ok(());
            }
            loop {
                let (name, _) = p.ident()?;
                z.keepout.push(read_box(p, name)?);
                if !p.eat_sym(",") { break Ok(()); }
            }
        }
    }
}

/// B84 (Phase D): canonical reprint of a parsed program. Lossy by design
/// in exactly three ways, all semantics-preserving: comments and original
/// spacing are dropped, numeric literals are re-rendered from their f64
/// value, and parentheses are reprinted only where precedence needs them.
/// Everything the checker/HIR can observe (declared types, ratelimits,
/// hold mode, deadlines, structure, every expression tree) is preserved;
/// tests/fmt_parens.rs checks that re-parsing the output gives the same tree.
pub fn format_program(p: &Program) -> String {
    fn num(v: f64, unit: &str, is_int: bool) -> String {
        if v.is_nan() {
            return format!("NaN{unit}");
        }
        if v.is_infinite() {
            return format!("{}{unit}", if v < 0.0 { "-inf" } else { "inf" });
        }
        if is_int && unit.is_empty() {
            format!("{}", v as i64)
        } else if v == v.trunc() && v.abs() < 1e15 {
            format!("{v:.1}{unit}")
        } else {
            format!("{v}{unit}")
        }
    }
    /// D102: the zone lines, in the order the parser takes them.
    fn zone_lines(z: &crate::keepout::Zones, out: &mut String) {
        use crate::keepout::LinkKind;
        let n3 = |v: &[f64; 3], u: &str| v.iter().map(|x| num(*x, u, false)).collect::<Vec<_>>().join(" ");
        if !z.chain.is_empty() {
            let links: Vec<String> = z.chain.iter().map(|l| {
                let head = match (&l.joint, l.kind) {
                    (Some(j), LinkKind::Revolute) => format!("{j} revolute "),
                    (Some(j), LinkKind::Prismatic) => format!("{j} prismatic "),
                    _ => "fixed ".to_string(),
                };
                let axis = if l.kind == LinkKind::Fixed { String::new() } else { format!(" {}", n3(&l.axis, "")) };
                format!("{head}{} {}{axis}", n3(&l.xyz, "m"), n3(&l.rpy, "rad"))
            }).collect();
            out.push_str(&format!("  chain: {}\n", links.join(", ")));
        }
        if let Some(b) = &z.body {
            let urdf = b.urdf.as_ref().map(|h| format!(", urdf {h:?}")).unwrap_or_default();
            out.push_str(&format!("  body: radius {}, calibration {}, track {}, step {}{urdf}\n", num(b.radius, "m", false), num(b.calibration, "m", false), num(b.track, "m", false), num(b.step, "m", false)));
        }
        let bx = |b: &crate::keepout::Zone| (0..3).map(|k| format!("{}..{}", num(b.lo[k], "m", false), num(b.hi[k], "m", false))).collect::<Vec<_>>().join(" ");
        if !z.keepout.is_empty() {
            let zs: Vec<String> = z.keepout.iter().map(|b| format!("{} {}", b.name, bx(b))).collect();
            out.push_str(&format!("  keepout: {}\n", zs.join(", ")));
        }
        if let Some(k) = &z.keepin {
            out.push_str(&format!("  keepin: {}\n", bx(k)));
        }
    }
    /// Binding strength of an operator, as the parser climbs it:
    /// `||` < `&&` < comparisons < `+ -` < `* /` < prefix `-` and `!`.
    fn prec(op: &str) -> u8 {
        match op {
            "||" => 1,
            "&&" => 2,
            ">" | "<" | ">=" | "<=" | "==" | "!=" => 3,
            "+" | "-" => 4,
            "*" | "/" => 5,
            _ => 6,
        }
    }
    /// Unary minus parses to Bin("*", -1, e). Printing that back literally
    /// re-parses as (-1) * 1 * e each round (not idempotent), so it prints
    /// as the prefix form `-e`; this returns the operand when `e` is one.
    fn neg_operand(e: &Expr) -> Option<&Expr> {
        if let Expr::Bin("*", l, r, _) = e {
            if let Expr::Num(v, u, i, _) = &**l {
                if *v == -1.0 && u.is_empty() && *i {
                    return Some(r);
                }
            }
        }
        None
    }
    /// How tightly `e` binds when printed: 7 for anything that is not an
    /// operator (atoms, calls, indexing), 6 for prefix `-` and `!`.
    fn strength(e: &Expr) -> u8 {
        match e {
            Expr::Bin(op, ..) => if neg_operand(e).is_some() { 6 } else { prec(op) },
            Expr::Not(..) => 6,
            _ => 7,
        }
    }
    /// Print `e`, in parentheses when it binds less tightly than `min`.
    fn sub(e: &Expr, min: u8, out: &mut String) {
        if strength(e) < min {
            out.push('(');
            expr(e, out);
            out.push(')');
        } else {
            expr(e, out);
        }
    }
    // Every binary operator is left-associative, so the left operand needs
    // parentheses only when it binds less tightly than the operator, and
    // the right operand also when it binds equally (`a - (b - c)`).
    // Without this, `(1 + 2) * 3` printed as `1 + 2 * 3` (audit follow-up).
    fn expr(e: &Expr, out: &mut String) {
        match e {
            Expr::Num(v, u, i, _) => out.push_str(&num(*v, u, *i)),
            Expr::StrLit(s, _) => {
                out.push('"');
                for c in s.chars() {
                    match c {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        c => out.push(c),
                    }
                }
                out.push('"');
            }
            Expr::Var(n, _) => out.push_str(n),
            Expr::Bin(op, l, r, _) => {
                if let Some(x) = neg_operand(e) {
                    out.push('-');
                    sub(x, 6, out);
                    return;
                }
                let p = prec(op);
                sub(l, p, out);
                out.push_str(&format!(" {op} "));
                sub(r, p + 1, out);
            }
            Expr::Call(n, args, _) if n == "sense" && args.len() == 1 => {
                // SPEC form is `sense <sensor>` (no parens); sense(x) does not parse.
                out.push_str("sense ");
                expr(&args[0], out);
            }
            Expr::Call(n, args, _) => {
                out.push_str(n);
                out.push('(');
                for (i, a) in args.iter().enumerate() {
                    if i > 0 { out.push_str(", "); }
                    expr(a, out);
                }
                out.push(')');
            }
            Expr::Index(n, idx, _) => {
                out.push_str(n);
                out.push('[');
                expr(idx, out);
                out.push(']');
            }
            Expr::Not(x, _) => {
                // D79: `!` binds like prefix `-`, tighter than every binary
                // operator, so a binary operand needs its parentheses back.
                out.push('!');
                sub(x, 6, out);
            }
        }
    }
    fn stmts(body: &[Stmt], indent: usize, out: &mut String) {
        let pad = "  ".repeat(indent);
        for s in body {
            match s {
                Stmt::Let(n, e, _) => { out.push_str(&format!("{pad}let {n} = ")); expr(e, out); out.push('\n'); }
                Stmt::Assign(n, e, _) => { out.push_str(&format!("{pad}{n} = ")); expr(e, out); out.push('\n'); }
                Stmt::SetMotor(j, e, _) => { out.push_str(&format!("{pad}set {j} = ")); expr(e, out); out.push('\n'); }
                Stmt::Propose(j, t, _) => { out.push_str(&format!("{pad}propose {j} = ai(\"{t}\")\n")); }
                Stmt::If(c, t, el, _) => {
                    out.push_str(&format!("{pad}if ")); expr(c, out); out.push_str(" {\n");
                    stmts(t, indent + 1, out);
                    if el.is_empty() {
                        out.push_str(&format!("{pad}}}\n"));
                    } else {
                        out.push_str(&format!("{pad}}} else {{\n"));
                        stmts(el, indent + 1, out);
                        out.push_str(&format!("{pad}}}\n"));
                    }
                }
                Stmt::For(v, start, n, b, _) => {
                    out.push_str(&format!("{pad}for {v} in {start}..<{} {{\n", start + *n));
                    stmts(b, indent + 1, out);
                    out.push_str(&format!("{pad}}}\n"));
                }
                Stmt::While(c, b, _) => {
                    out.push_str(&format!("{pad}while ")); expr(c, out); out.push_str(" {\n");
                    stmts(b, indent + 1, out);
                    out.push_str(&format!("{pad}}}\n"));
                }
                Stmt::Return(e) => { out.push_str(&format!("{pad}return ")); expr(e, out); out.push('\n'); }
                Stmt::Print(es) => { out.push_str(&format!("{pad}print(")); for (i, e) in es.iter().enumerate() { if i > 0 { out.push_str(", "); } expr(e, out); } out.push_str(")\n"); }
                Stmt::ExprStmt(e) => { out.push_str(&pad); expr(e, out); out.push('\n'); }
                Stmt::Deadline(v, _) => { out.push_str(&format!("{pad}deadline {v}s\n")); }
                Stmt::Break => { out.push_str(&format!("{pad}break\n")); }
            }
        }
    }
    fn func(kind: &str, f: &Func, out: &mut String) {
        let params: Vec<String> = f.params.iter().enumerate().map(|(i, p)| {
            let t = f.param_tys.get(i).map(|s| s.as_str()).unwrap_or("");
            if t.is_empty() { p.clone() } else { format!("{p}: {t}") }
        }).collect();
        out.push_str(&format!("  {kind} {}({}) -> {} {{\n", f.name, params.join(", "), f.ret));
        stmts(&f.body, 2, out);
        out.push_str("  }\n");
    }
    let r = &p.robot;
    let mut out = String::from("hun 0\n");
    out.push_str(&format!("robot {} {{\n", r.name));
    let ju = |u: &str| if u.is_empty() { "dimensionless".to_string() } else { u.to_string() };
    let js: Vec<String> = r.joints.iter().map(|(n, u)| format!("{n}: {}", ju(u))).collect();
    out.push_str(&format!("  joints: {}\n", js.join(", ")));
    if !r.sensors.is_empty() {
        let ss: Vec<String> = r.sensors.iter().map(|(n, u)| format!("{n}: {}", ju(u))).collect();
        out.push_str(&format!("  sensors: {}\n", ss.join(", ")));
    }
    let ls: Vec<String> = r.limits.iter().map(|(n, lo, hi, u)| format!("{n}: {}..{}", num(*lo, u, false), num(*hi, u, false))).collect();
    out.push_str(&format!("  limits: {}\n", ls.join(", ")));
    if !r.ratelimits.is_empty() {
        let rs: Vec<String> = r.ratelimits.iter().map(|(n, v, u)| format!("{n}: {}", num(*v, u, false))).collect();
        out.push_str(&format!("  ratelimits: {}\n", rs.join(", ")));
    }
    if let Some(mp) = r.min_period_s {
        out.push_str(&format!("  min_period: {}\n", num(mp, "s", false)));
    }
    if let Some(z) = &r.zones {
        zone_lines(z, &mut out);
    }
    out.push_str(if r.hold_zero { "  hold: zero\n" } else { "  hold: keep\n" });
    for f in &r.fns { func("fn", f, &mut out); }
    for f in &r.reflexes { func("reflex", f, &mut out); }
    for f in &r.thinks { func("think", f, &mut out); }
    out.push_str("  main {\n");
    stmts(&r.main_body, 2, &mut out);
    out.push_str("  }\n}\n");
    out
}
