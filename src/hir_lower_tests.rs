// Audit A-11: HIR lowering is linear in expression size. Before, every
// node called `ty_of` on its whole subtree, so a chain N levels deep cost
// about N*N/2 calls (a 4,000-deep chain: about 8 million calls and over
// 3 s in a debug build). These tests count the calls instead of timing
// them, so they cannot flake on a slow machine.

use super::TY_OF_CALLS;
use crate::parser::{parse, Expr, Stmt};

fn program(expr: &str) -> String {
    format!(
        "hun 0\nrobot r {{\n  joints: shoulder: rad\n  limits: shoulder: -3.0rad..3.0rad\n  reflex control() -> rad {{\n    deadline 0.002s\n    return 0.0rad\n  }}\n  think plan() -> dimensionless {{\n    deadline 0.1s\n    return 0.0\n  }}\n  main {{\n    let k = {expr}\n    set shoulder = guard(-k * 0.0rad, shoulder)\n  }}\n}}\n"
    )
}

fn nested_chains(levels: usize, ops: usize) -> String {
    let mut e = String::from("1.0");
    for _ in 0..levels {
        e = format!("({e}{})", "+1.0".repeat(ops));
    }
    e
}

/// Expression nodes in the program (every body), counted without
/// recursion.
fn expr_nodes(stmts: &[Stmt]) -> usize {
    let mut exprs: Vec<&Expr> = Vec::new();
    let mut todo: Vec<&[Stmt]> = vec![stmts];
    while let Some(b) = todo.pop() {
        for s in b {
            match s {
                Stmt::Let(_, e, _) | Stmt::Assign(_, e, _) | Stmt::SetMotor(_, e, _) | Stmt::Return(e) | Stmt::ExprStmt(e) => exprs.push(e),
                Stmt::Print(es) => exprs.extend(es.iter()),
                Stmt::If(c, t, el, _) => {
                    exprs.push(c);
                    todo.push(t);
                    todo.push(el);
                }
                Stmt::For(_, _, _, b, _) => todo.push(b),
                _ => {}
            }
        }
    }
    let mut n = 0;
    while let Some(e) = exprs.pop() {
        n += 1;
        match e {
            Expr::Bin(_, l, r, _) => {
                exprs.push(l);
                exprs.push(r);
            }
            Expr::Call(_, a, _) => exprs.extend(a.iter()),
            Expr::Index(_, i, _) => exprs.push(i),
            _ => {}
        }
    }
    n
}

/// (ty_of calls while lowering, expression nodes in the program).
fn lower_counting(src: String) -> (usize, usize) {
    // Deep trees need the same big stack the real entry points use.
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || {
            let prog = parse(&src).expect("parse");
            let r = &prog.robot;
            let mut nodes = expr_nodes(&r.main_body);
            for f in r.fns.iter().chain(r.reflexes.iter()).chain(r.thinks.iter()) {
                nodes += expr_nodes(&f.body);
            }
            TY_OF_CALLS.with(|c| c.set(0));
            let h = super::lower(r);
            assert!(super::effect_violations(&h).is_empty(), "test program must pass the HIR gate");
            (TY_OF_CALLS.with(|c| c.get()), nodes)
        })
        .expect("spawn")
        .join()
        .expect("lowering panicked")
}

#[test]
fn lowering_types_each_expression_node_once() {
    for (levels, ops) in [(1, 10), (4, 500), (8, 510)] {
        let (calls, nodes) = lower_counting(program(&nested_chains(levels, ops)));
        assert_eq!(calls, nodes, "levels {levels} x {ops}: {calls} ty_of calls for {nodes} nodes");
    }
    // The deepest case is about 4,090 levels deep: quadratic lowering
    // made millions of calls here.
    let (calls, _) = lower_counting(program(&nested_chains(8, 510)));
    assert!(calls < 10_000, "{calls} ty_of calls");
}

#[test]
fn lowering_cost_grows_linearly_with_depth() {
    let (small, _) = lower_counting(program(&nested_chains(2, 500)));
    let (big, _) = lower_counting(program(&nested_chains(8, 500)));
    // 4x the depth costs about 4x the calls (quadratic would be about 16x).
    assert!(big <= small * 5, "small {small}, big {big}");
}
