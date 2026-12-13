#!/usr/bin/env python3
"""Safety-suite checker for scripts/gate.cmd (B59).

For every .hun in safety-tests/{danger,safe} and safety-tests-v2/{danger,safe},
reads expected/<stem>.json and asserts the real pipeline outcome KIND and
process exit code match:

    kind=compile_error -> outcome compile_error, rc 2
    kind=reject        -> outcome reject,        rc 3
    kind=trap          -> outcome trap,          rc 4
    kind=value         -> outcome ok,            rc 0

Runs the binary with --json --rounds 1 (no sensor/ai injection, matching
the suites' plain-run contract). Exit 1 on ANY mismatch, missing expected
file, unparseable output, or uncontrolled exit code — never a soft pass.
"""
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXPECT = {
    "compile_error": ("compile_error", 2),
    "reject": ("reject", 3),
    "trap": ("trap", 4),
    "value": ("ok", 0),
}
SUITES = [
    os.path.join(ROOT, "safety-tests"),
    os.path.join(ROOT, "safety-tests-v2"),
]


def main():
    if len(sys.argv) != 2:
        print("usage: gate_suites.py <hun-interp-binary>", file=sys.stderr)
        return 1
    exe = sys.argv[1]
    if not os.path.exists(exe):
        print(f"GATE FAIL: binary not found: {exe}")
        return 1
    fails = 0
    total = 0
    for suite in SUITES:
        for sub in ("danger", "safe"):
            d = os.path.join(suite, sub)
            exp_dir = os.path.join(suite, "expected")
            if not os.path.isdir(d):
                continue
            for name in sorted(os.listdir(d)):
                if not name.endswith(".hun"):
                    continue
                total += 1
                stem = name[: -len(".hun")]
                exp_path = os.path.join(exp_dir, stem + ".json")
                label = f"{os.path.relpath(suite, ROOT)}/{sub}/{name}"
                if not os.path.exists(exp_path):
                    print(f"FAIL {label}: missing expected {stem}.json")
                    fails += 1
                    continue
                kind = json.load(open(exp_path, encoding="utf-8")).get("kind")
                if kind not in EXPECT:
                    print(f"FAIL {label}: unknown expected kind {kind!r}")
                    fails += 1
                    continue
                want_outcome, want_rc = EXPECT[kind]
                p = subprocess.run(
                    [exe, os.path.join(d, name), "--rounds", "1", "--json"],
                    capture_output=True, text=True, timeout=60,
                )
                try:
                    doc = json.loads(p.stdout.strip())
                    got = doc.get("outcome")
                except Exception:
                    print(f"FAIL {label}: no JSON outcome (rc={p.returncode}) out={p.stdout[:160]!r} err={p.stderr[:160]!r}")
                    fails += 1
                    continue
                if got != want_outcome or p.returncode != want_rc:
                    print(f"FAIL {label}: expected kind={kind} outcome={want_outcome} rc={want_rc}; got outcome={got} rc={p.returncode} err={doc.get('error')!r} trap={doc.get('trap')!r}")
                    fails += 1
    print(f"gate suites: {total - fails}/{total} files match expected (outcome kind + exit code)")
    if fails:
        print(f"GATE FAIL: {fails} mismatch(es)")
        return 1
    print("GATE SUITES PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
