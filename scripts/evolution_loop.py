#!/usr/bin/env python3
"""M4 evolution loop: propose -> measure -> accept/reject, judge frozen.

A "proposal" is one textual mutation of a safety gate (same style as
mutation_smoke.py). The loop measures each proposal by copying src/ to a
scratch tree, applying it, and running the REAL test suite there
(mutation_common.py, which first proves that the unmutated copy passes).
Verdict: KILLED (suite bites -> mutation rejected, gate is sound) or
SURVIVED (suite passes despite the broken gate -> coverage hole).

The judge cannot move its own goalposts (ROADMAP M4 exit criterion):
before any proposal runs, this script hashes the frozen judge inputs
(this file, mutation_common.py, scripts/gate.cmd, Cargo.toml, and every
source file the proposals touch) into evolution/criteria.json. After the run it
re-hashes and REFUSES to report a verdict if anything changed
("CRITERIA-DRIFT"). Editing expected files or the gate to make a
proposal pass is therefore visible, not silent.

Proposals and the accept rule are FIXED in this file before the run:
accept a change only if it is KILLED. SURVIVED proposals are reported
as open holes (the loop's job is to surface them, not to auto-fix).

Proposals run in file order (--max N takes the first N). A mutated tree
that does not compile is MUTATION-BROKEN and a test file that never ends
is TIMEOUT; neither is counted as killed or survived.

Exit 0 when the verdicts are valid (survivors included: this is a
measurement), 2 when they are VOID: criteria drift, a failing unmutated
copy, or a proposal whose pattern no longer matches the source. The
printed verdicts and evolution/results.json are the evidence.

Usage: python scripts/evolution_loop.py [--max N] [--jobs N]
"""
import argparse
import hashlib
import json
import pathlib
import sys

import mutation_common as mc

ROOT = mc.ROOT
OUT_DIR = ROOT / "evolution"

# Fixed proposal list (name, [(file, old, new), ...]). Patterns must occur
# exactly once per file (checked before anything runs, like mutation_smoke.py).
PROPOSALS = [
    ("hold_zero_trap", [("src/checker.rs",
        "            if self.robot.hold_zero {\n                apply_hold_zero(self.robot, &mut self.motors, None, &mut self.motor_origin);\n            }\n            let held",
        "            if false {\n                apply_hold_zero(self.robot, &mut self.motors, None, &mut self.motor_origin);\n            }\n            let held")]),
    ("hold_zero_reject", [("src/checker.rs",
        "if self.robot.hold_zero && !has_ratelimit(self.robot, &jt) {\n                        self.motors.insert(jt.clone(), 0.0);",
        "if false {\n                        self.motors.insert(jt.clone(), 0.0);")]),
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
        "if !x.is_finite() || x < lo || x > hi || rate_bad || origin_bad || multi_bad {",
        "if x < lo || x > hi || rate_bad || origin_bad || multi_bad {")]),
]
# Accept rule (frozen): a proposal that keeps the suite green is a hole.
ACCEPT_IF = "KILLED"


def sha256(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def criteria_hashes():
    files = [pathlib.Path(__file__).resolve(), ROOT / "scripts" / "mutation_common.py",
             ROOT / "scripts" / "gate.cmd", ROOT / "Cargo.toml"]
    for _, muts in PROPOSALS:
        for rel, _, _ in muts:
            files.append(ROOT / rel)
    return {f.relative_to(ROOT).as_posix(): sha256(f.read_bytes()) for f in files}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--max", type=int, default=None, help="run at most N proposals (file order)")
    ap.add_argument("--jobs", type=int, default=2, help="how many mutated trees to measure at a time")
    args = ap.parse_args()
    proposals = PROPOSALS if args.max is None else PROPOSALS[:args.max]

    before = criteria_hashes()
    OUT_DIR.mkdir(exist_ok=True)
    (OUT_DIR / "criteria.json").write_text(json.dumps(
        {"accept_if": ACCEPT_IF, "files": before, "proposals": [n for n, _ in proposals]},
        indent=1), encoding="utf-8")

    def show(name, verdict, why):
        print(f"{name:34s} {verdict:18s} {'ACCEPT' if verdict == ACCEPT_IF else 'REJECT'}  {why[0] if why else ''}", flush=True)

    measured = mc.run_all(dict(proposals), max(1, args.jobs), show)
    if measured is None:
        return 2
    results = {k: {"verdict": v, "accepted": v == ACCEPT_IF, "failing_tests": why}
               for k, (v, why) in measured.items()}

    after = criteria_hashes()
    drift = [p for p in before if before[p] != after.get(p)]
    if drift:
        print(f"CRITERIA-DRIFT: judge inputs changed during the run: {drift}")
        print("Verdicts are VOID — the judge moved its own goalposts.")
        return 2
    survived = [k for k, v in results.items() if v["verdict"] == "SURVIVED"]
    broken = [k for k, v in results.items() if v["verdict"] == "MUTATION-BROKEN"]
    killed = [k for k, v in results.items() if v["verdict"] == "KILLED"]
    timeout = [k for k, v in results.items() if v["verdict"] == "TIMEOUT"]
    (OUT_DIR / "results.json").write_text(json.dumps(
        {"accept_if": ACCEPT_IF, "baseline": "pass", "killed": killed, "survived": survived,
         "mutation_broken": broken, "timeout": timeout, "verdicts": results}, indent=1), encoding="utf-8")
    print(f"\nevolution: {len(killed)}/{len(results)} proposals killed; "
          f"survivors={survived} broken={broken} timeout={timeout}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
