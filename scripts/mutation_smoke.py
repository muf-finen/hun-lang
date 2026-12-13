#!/usr/bin/env python3
"""Mutation smoke for HUN checker/HIR safety gates (B16, measured).

For each mutation: copy src/ + Cargo.toml to a scratch dir, apply ONE
textual mutation that disables a safety check, run `cargo test --release`
there. KILLED = at least one test fails (the suite bites). SURVIVED =
all tests pass despite the broken gate (a real coverage hole).

Usage: .venv/Scripts/python.exe scripts/mutation_smoke.py [--only NAME]
Scratch lives under the repo's tmp dir and is removed afterwards.
"""
import argparse, pathlib, shutil, subprocess, sys, tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
CARGO = str(pathlib.Path.home() / ".cargo" / "bin" / "cargo.exe")

# (name, file, old, new) — old must occur exactly once in the file.
MUTATIONS = [
    # checker.rs gates
    ("chk_guard_unit", "src/checker.rs",
     'if *u != ju { return Err(ce(ln, format!("unit mismatch: value is {u:?} but joint \'{jt}\' is {ju:?}"))); }\n                        Ok(Ty::Guarded(jt.clone(), ju))',
     'if false { return Err(ce(ln, format!("unit mismatch: value is {u:?} but joint \'{jt}\' is {ju:?}"))); }\n                        Ok(Ty::Guarded(jt.clone(), ju))'),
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
     'if false && gj != *joint {'),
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
     'if !x.is_finite() || x < lo || x > hi || rate_bad {',
     'if !x.is_finite() || x < lo || x > hi {'),
    ("chk_kg_div_off", "src/checker.rs",
     'else if a == "N" && b == "kg" { Ok(Ty::F64("m/s2".into())) }',
     'else if false && a == "N" && b == "kg" { Ok(Ty::F64("m/s2".into())) }'),
    ("chk_kg_mul_off", "src/checker.rs",
     'else if (a == "kg" && b == "m/s2") || (a == "m/s2" && b == "kg") { Ok(Ty::F64("N".into())) }',
     'else if false && ((a == "kg" && b == "m/s2") || (a == "m/s2" && b == "kg")) { Ok(Ty::F64("N".into())) }'),
    ("chk_overruns_zero", "src/checker.rs",
     'Ok(Val::I(self.overruns.min(i32::MAX as u64) as i64))',
     'Ok(Val::I(0))'),

]


# B17 dual-layer mutations: disable the SAME rule in checker AND HIR in
# one run, so KILLED means the end-to-end pipeline test suite bites.
DUAL = {
    "dual_set_joint": [
        ("src/checker.rs", "if gj != *joint {", "if false && gj != *joint {"),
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

def run_one(name, muts, scratch_root: pathlib.Path) -> str:
    work = scratch_root / name
    (work / "src").mkdir(parents=True)
    for f in (ROOT / "src").glob("*.rs"):
        shutil.copy2(f, work / "src" / f.name)
    shutil.copy2(ROOT / "Cargo.toml", work / "Cargo.toml")
    if (ROOT / "Cargo.lock").exists():
        shutil.copy2(ROOT / "Cargo.lock", work / "Cargo.lock")
    for d in ("examples", "safety-tests", "safety-tests-v2", "adversarial", "hun-poc"):
        src = ROOT / d
        if src.exists():
            shutil.copytree(src, work / d, ignore=shutil.ignore_patterns("__pycache__"))
    for rel, old, new in muts:
        target = work / rel
        text = target.read_text(encoding="utf-8")
        n = text.count(old)
        assert n >= 1, f"{name}: pattern not found in {rel}"
        target.write_text(text.replace(old, new), encoding="utf-8")
    env = dict(**{k: v for k, v in __import__("os").environ.items() if k != "RUST_MIN_STACK"})
    r = subprocess.run([CARGO, "test", "--release", "--quiet"], cwd=work,
                       capture_output=True, text=True, timeout=600, env=env)
    out = (r.stdout or "") + (r.stderr or "")
    if r.returncode != 0:
        # killed by failing tests (not by compile error of the mutation itself)
        if "error[E" in out or "could not compile" in out:
            return "MUTATION-BROKEN (compile)"
        return "KILLED"
    return "SURVIVED"

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--only", default=None)
    args = ap.parse_args()
    single = {m[0]: [(m[1], m[2], m[3])] for m in MUTATIONS}
    single.update(DUAL)
    muts = [(k, v) for k, v in single.items() if args.only is None or k == args.only]
    results = {}
    with tempfile.TemporaryDirectory(dir=str(ROOT / "tmp-probes"), prefix="mut-") as td:
        for name, rels in muts:
            verdict = run_one(name, rels, pathlib.Path(td))
            results[name] = verdict
            print(f"{name:22s} {verdict}", flush=True)
    killed = sum(1 for v in results.values() if v == "KILLED")
    print(f"mutation score: {killed}/{len(results)} killed (survivors: {[k for k,v in results.items() if v!='KILLED']})")
    return 0

if __name__ == "__main__":
    sys.exit(main())
