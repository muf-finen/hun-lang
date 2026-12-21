#!/usr/bin/env python3
"""Mutation smoke for HUN checker/HIR safety gates (B16, measured).

For each mutation: copy the repo to a scratch dir, apply ONE textual
mutation that disables a safety check, run the release test suite there.
KILLED = a test fails, twice in a row (the suite bites). SURVIVED = all
tests pass despite the broken gate (a real coverage hole).
MUTATION-BROKEN (does not compile) and TIMEOUT count as neither.

The unmutated copy is measured as well. If it does not pass, or a pattern
below no longer matches the source, the run is VOID and exits 2; otherwise
the exit code is 0. mutation_common.py does the measuring.

Usage: python scripts/mutation_smoke.py [--only NAME] [--jobs N]
Scratch lives under tmp-probes/ (gitignored) and is removed afterwards.
"""
import argparse, sys

import mutation_common as mc

# (name, file, old, new[, n]) — old must occur exactly n times (default 1);
# every occurrence is replaced.
MUTATIONS = [
    # checker.rs gates
    ("chk_guard_unit", "src/checker.rs",
     'if *u != ju { return Err(ce(ln, format!("unit mismatch: value is {u:?} but joint \'{jt}\' is {ju:?}"))); }\n                        Ok(Ty::Guarded(jt.clone(), ju))',
     'if false { return Err(ce(ln, format!("unit mismatch: value is {u:?} but joint \'{jt}\' is {ju:?}"))); }\n                        Ok(Ty::Guarded(jt.clone(), ju))', 2),  # plain and proposal values
    ("chk_guard_untrusted", "src/checker.rs",
     'Ty::Untrusted(_, _) => Err(ce(ln, "guard cannot take Untrusted directly: use unwrap_untrusted first (SPEC §6)")),',
     'Ty::Untrusted(_, _) => Ok(Ty::Guarded(jt.clone(), ju)),'),
    ("chk_guard_guarded", "src/checker.rs",
     'Ty::Guarded(_, _) => Err(ce(ln, "value already guarded")),',
     'Ty::Guarded(_, _) => Ok(Ty::Guarded(jt.clone(), ju)),'),
    ("chk_assign_type", "src/checker.rs",
     'if old != t && old != Ty::Unknown && t != Ty::Unknown {',
     'if false && old != t && old != Ty::Unknown && t != Ty::Unknown {'),
    ("chk_set_joint", "src/checker.rs",
     'if gj != *joint {',
     'if false && gj != *joint {', 2),  # compile time and run time
    ("chk_return_type", "src/checker.rs",
     'if *want != Ty::Unknown && t != Ty::Unknown && *want != t {',
     'if false && *want != Ty::Unknown && t != Ty::Unknown && *want != t {'),
    ("chk_binop_wrapper", "src/checker.rs",
     'Ty::Untrusted(_, _) => return Err(ce(ln, format!("Untrusted value on {what} of \'{op}\': unwrap with unwrap_untrusted inside present() first"))),',
     'Ty::Untrusted(_, _) => {},'),
    ("chk_binop_unit", "src/checker.rs",
     'if a != b { return Err(ce(ln, format!("unit mismatch in \'{op}\': {a:?} vs {b:?}"))); }',
     'if false && a != b { return Err(ce(ln, format!("unit mismatch in \'{op}\': {a:?} vs {b:?}"))); }'),
    ("chk_call_arg", "src/checker.rs",
     'if want != at {',
     'if false && want != at {'),
    # hir.rs gates
    ("hir_binop_unit", "src/hir.rs",
     'out.push(format!("line {line}: unit mismatch in \'{op}\': {a:?} vs {b:?}"));',
     'out.push(format!("line {line}: unit mismatch MUTATED"));'),
    ("hir_unknown_call", "src/hir.rs",
     'out.push(format!("line {}: unknown call \'{name}\'", e.line));',
     'out.push(format!("line {}: unknown call MUTATED", e.line));'),
    ("hir_call_arg", "src/hir.rs",
     'out.push(format!("line {}: call to \'{name}\': argument {} does not match declared type {:?}, got {:?}", e.line, i + 1, want, got));',
     'out.push(format!("line {}: call to \'{name}\': argument {} does not match declared type MUTATED", e.line, i + 1));'),
    ("hir_return_type", "src/hir.rs",
     'out.push(format!("line {}: return type mismatch in \'{fname}\': declared {:?}, got {:?}", e.line, want, e.ty));',
     'out.push(format!("line {}: return type mismatch MUTATED", e.line));'),
    ("hir_guard_wrapper", "src/hir.rs",
     'Ty::Guarded(_, _) => out.push(format!("line {}: guard value already guarded", e.line)),',
     'Ty::Guarded(_, _) => {},'),
    # B78 (post-B23 observability + ratelimit coverage):
    ("hir_unknown_var", "src/hir.rs",
     'out.push(format!("line {}: unknown variable \'{name}\'", e.line));',
     'out.push(format!("line {}: unknown variable MUTATED", e.line));'),
    ("chk_guarded_ok_invert", "src/checker.rs",
     'Expr::Var(j, _) => Ok(Val::B(self.guard_last_ok.get(j).copied().unwrap_or(false))),',
     'Expr::Var(j, _) => Ok(Val::B(!self.guard_last_ok.get(j).copied().unwrap_or(false))),'),
    ("chk_rate_limit_off", "src/checker.rs",
     'if !x.is_finite() || x < lo || x > hi || rate_bad || origin_bad || multi_bad {',
     'if !x.is_finite() || x < lo || x > hi || origin_bad || multi_bad {'),
    ("chk_kg_div_off", "src/checker.rs",
     'else if a == "N" && b == "kg" { Ok(Ty::F64("m/s2".into())) }',
     'else if false && a == "N" && b == "kg" { Ok(Ty::F64("m/s2".into())) }'),
    ("chk_kg_mul_off", "src/checker.rs",
     'if (a == "kg" && b == "m/s2") || (a == "m/s2" && b == "kg") { return Ok("N".into()); }',
     'if false && ((a == "kg" && b == "m/s2") || (a == "m/s2" && b == "kg")) { return Ok("N".into()); }'),
    ("chk_overruns_zero", "src/checker.rs",
     'Ok(Val::I(self.overruns.min(i32::MAX as u64) as i64))',
     'Ok(Val::I(0))'),

]


# B17 dual-layer mutations: disable the SAME rule in checker AND HIR in
# one run, so KILLED means the end-to-end pipeline test suite bites.
DUAL = {
    "dual_set_joint": [
        ("src/checker.rs", "if gj != *joint {", "if false && gj != *joint {", 2),
        ("src/hir.rs", "Some(gj) if gj == joint => v,", "Some(gj) if true => v,"),
    ],
    "dual_return_type": [
        ("src/checker.rs", "if *want != Ty::Unknown && t != Ty::Unknown && *want != t {", "if false && *want != Ty::Unknown && t != Ty::Unknown && *want != t {"),
        ("src/hir.rs", "if !matches!(want, Ty::Unknown) && !matches!(e.ty, Ty::Unknown) && *want != e.ty {", "if false && !matches!(want, Ty::Unknown) && !matches!(e.ty, Ty::Unknown) && *want != e.ty {"),
    ],
    "dual_call_arg": [
        ("src/checker.rs", "if want != at {", "if false && want != at {"),
        ("src/hir.rs", "(got, want) if got != want", "(got, want) if false && got != want"),
    ],
    "dual_binop_unit": [
        ("src/checker.rs", 'if a != b { return Err(ce(ln, format!("unit mismatch in', 'if false && a != b { return Err(ce(ln, format!("unit mismatch in'),
        ("src/hir.rs", "if a != b {", "if false && a != b {"),
    ],
    "dual_binop_wrapper": [
        ("src/checker.rs", "Ty::Untrusted(_, _) => return Err(ce(ln,", "Ty::Untrusted(_, _) => {}, // mutated: "),
        ("src/hir.rs", "Ty::Untrusted(_, _) => out.push(format!", "Ty::Untrusted(_, _) => {}, // mutated: "),
    ],
}

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--only", default=None, help="measure just this mutation (and the baseline)")
    ap.add_argument("--jobs", type=int, default=2, help="how many mutated trees to measure at a time")
    args = ap.parse_args()
    muts = {m[0]: [tuple(m[1:])] for m in MUTATIONS}
    muts.update(DUAL)
    if args.only is not None:
        if args.only not in muts:
            ap.error(f"no mutation named {args.only!r}")
        muts = {args.only: muts[args.only]}

    def show(name, verdict, why):
        print(f"{name:22s} {verdict:16s} {why[0] if why else ''}", flush=True)

    results = mc.run_all(muts, max(1, args.jobs), show)
    if results is None:
        return 2
    by = {v: [k for k, r in results.items() if r[0] == v]
          for v in (mc.KILLED, mc.SURVIVED, mc.BROKEN, mc.TIMEOUT)}
    print(f"mutation score: {len(by[mc.KILLED])}/{len(results)} killed "
          f"(survived: {by[mc.SURVIVED]}, broken: {by[mc.BROKEN]}, timeout: {by[mc.TIMEOUT]})")
    return 0

if __name__ == "__main__":
    sys.exit(main())
