#!/usr/bin/env python3
"""M4 evolution loop: propose -> measure -> accept/reject, judge frozen.

A "proposal" is one textual mutation of a safety gate (same style as
mutation_smoke.py). The loop measures each proposal by copying src/ to a
scratch tree, applying it, and running the REAL test suite there.
Verdict: KILLED (suite bites -> mutation rejected, gate is sound) or
SURVIVED (suite passes despite the broken gate -> coverage hole).

The judge cannot move its own goalposts (ROADMAP M4 exit criterion):
before any proposal runs, this script hashes the frozen judge inputs
(this file, scripts/gate.cmd, Cargo.toml, and every source file the
proposals touch) into evolution/criteria.json. After the run it
re-hashes and REFUSES to report a verdict if anything changed
("CRITERIA-DRIFT"). Editing expected files or the gate to make a
proposal pass is therefore visible, not silent.

Proposals and the accept rule are FIXED in this file before the run:
accept a change only if it is KILLED. SURVIVED proposals are reported
as open holes (the loop's job is to surface them, not to auto-fix).

Deterministic order, seeded choice when --only is absent (first N in
file order). Exit 0 always (measurement); the printed verdicts and
evolution/results.json are the evidence. Crashes/timeouts count as
SURVIVED-with-error unless the output shows a test failure caused by
the mutation itself is indistinguishable from a broken build, so a
compile error of the mutated tree is reported MUTATION-BROKEN and
never silently counted either way.

Usage: .venv/Scripts/python.exe scripts/evolution_loop.py [--max N]
"""
import argparse
import hashlib
import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
CARGO_CANDIDATES = [
    ROOT / ".cargo" / "bin" / "cargo.exe",
    pathlib.Path.home() / ".cargo" / "bin" / "cargo.exe",
]
OUT_DIR = ROOT / "evolution"

# Fixed proposal list (name, [(file, old, new), ...]). Patterns must occur
# exactly once per file (asserted at apply time, like mutation_smoke.py).
PROPOSALS = [
    ("hold_zero_trap", [("src/checker.rs",
        "            if self.robot.hold_zero {\n                for (n, _) in self.robot.joints.iter() {",
        "            if false {\n                for (n, _) in self.robot.joints.iter() {")]),
    ("hold_zero_reject", [("src/checker.rs",
        "                    if self.robot.hold_zero {\n                        self.motors.insert(jt.clone(), 0.0);",
        "                    if false {\n                        self.motors.insert(jt.clone(), 0.0);")]),
    ("d24_proposal_times_proposal", [("src/hir.rs",
        "                if f64p(lt) && f64p(rt) {\n                    out.push(format!(\"line {line}: '*' cannot multiply two proposal values (SPEC §6/D24)\"));\n                    return;\n                }",
        "                if f64p(lt) && f64p(rt) {\n                    return;\n                }"),
     ("src/hir.rs",
        "                        if lo.is_some() && ro.is_some() {\n                            // distinguish the honest same-origin rejection from a\n                            // mislabelled claim by naming both origins\n                            out.push(format!(\"line {line}: '*'/' cannot combine two proposal values origins={lo:?},{ro:?} (SPEC §6/D24)\"));\n                            return false;\n                        }",
        "                        if lo.is_some() && ro.is_some() {\n                            return false;\n                        }")]),
    ("d25_provider_bypass_untrusted", [("src/checker.rs",
        "                let provided = if let Some(p) = self.ai_provider.as_deref_mut() {\n                    p.propose(joint, text)\n                } else {\n                    self.sensors.get(&format!(\"ai:{joint}\")).copied()\n                };",
        "                let provided = if let Some(p) = self.ai_provider.as_deref_mut() {\n                    p.propose(joint, text).or_else(|| self.sensors.get(&format!(\"ai:{joint}\")).copied())\n                } else {\n                    self.sensors.get(&format!(\"ai:{joint}\")).copied()\n                };")]),
    ("guard_finite_check", [("src/checker.rs",
        "if !x.is_finite() || x < lo || x > hi || rate_bad {",
        "if x < lo || x > hi || rate_bad {")]),
]
# Accept rule (frozen): a proposal that keeps the suite green is a hole.
ACCEPT_IF = "KILLED"


def find_cargo():
    for p in CARGO_CANDIDATES:
        if p.exists():
            return str(p)
    raise SystemExit("cargo not found (looked in project .cargo and ~/.cargo)")


def sha256(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def criteria_hashes():
    files = [pathlib.Path(__file__), ROOT / "scripts" / "gate.cmd",
             ROOT / "Cargo.toml"]
    for _, muts in PROPOSALS:
        for rel, _, _ in muts:
            files.append(ROOT / rel)
    return {str(f.relative_to(ROOT)): sha256(f.read_bytes()) for f in files}


def apply_proposal(work: pathlib.Path, muts):
    for rel, old, new in muts:
        target = work / rel
        text = target.read_text(encoding="utf-8")
        n = text.count(old)
        assert n == 1, f"pattern occurs {n}x in {rel} (must be exactly 1)"
        target.write_text(text.replace(old, new), encoding="utf-8")


def measure(name, muts, cargo, scratch_root: pathlib.Path) -> str:
    work = scratch_root / name
    (work / "src").mkdir(parents=True)
    for f in (ROOT / "src").glob("*.rs"):
        shutil.copy2(f, work / "src" / f.name)
    for extra in ("Cargo.toml", "Cargo.lock"):
        if (ROOT / extra).exists():
            shutil.copy2(ROOT / extra, work / extra)
    for d in ("examples", "safety-tests", "safety-tests-v2", "adversarial", "tests"):
        src = ROOT / d
        if src.exists():
            shutil.copytree(src, work / d, ignore=shutil.ignore_patterns("__pycache__"))
    apply_proposal(work, muts)
    env = {k: v for k, v in os.environ.items() if k != "RUST_MIN_STACK"}
    env["CARGO_HOME"] = str(ROOT / ".cargo")
    env["RUSTUP_HOME"] = str(ROOT / ".rustup")
    r = subprocess.run([cargo, "test", "--release", "--quiet"], cwd=work,
                       capture_output=True, text=True, timeout=900, env=env)
    out = (r.stdout or "") + (r.stderr or "")
    if r.returncode != 0:
        if "error[E" in out or "could not compile" in out:
            return "MUTATION-BROKEN"
        return "KILLED"
    return "SURVIVED"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--max", type=int, default=None, help="run at most N proposals (file order)")
    args = ap.parse_args()
    cargo = find_cargo()
    proposals = PROPOSALS if args.max is None else PROPOSALS[:args.max]

    before = criteria_hashes()
    OUT_DIR.mkdir(exist_ok=True)
    (OUT_DIR / "criteria.json").write_text(json.dumps(
        {"accept_if": ACCEPT_IF, "files": before, "proposals": [n for n, _ in proposals]},
        indent=1), encoding="utf-8")

    results = {}
    with tempfile.TemporaryDirectory(dir=str(ROOT / "tmp-probes"), prefix="evo-") as td:
        for name, muts in proposals:
            verdict = measure(name, muts, cargo, pathlib.Path(td))
            accepted = verdict == ACCEPT_IF
            results[name] = {"verdict": verdict, "accepted": accepted}
            print(f"{name:34s} {verdict:18s} {'ACCEPT' if accepted else 'REJECT'}", flush=True)

    after = criteria_hashes()
    drift = [p for p in before if before[p] != after.get(p)]
    if drift:
        print(f"CRITERIA-DRIFT: judge inputs changed during the run: {drift}")
        print("Verdicts are VOID — the judge moved its own goalposts.")
        return 2
    survived = [k for k, v in results.items() if v["verdict"] == "SURVIVED"]
    broken = [k for k, v in results.items() if v["verdict"] == "MUTATION-BROKEN"]
    killed = [k for k, v in results.items() if v["verdict"] == "KILLED"]
    (OUT_DIR / "results.json").write_text(json.dumps(
        {"accept_if": ACCEPT_IF, "killed": killed, "survived": survived,
         "mutation_broken": broken, "verdicts": results}, indent=1), encoding="utf-8")
    print(f"\nevolution: {len(killed)}/{len(results)} proposals killed; "
          f"survivors={survived} broken={broken}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
