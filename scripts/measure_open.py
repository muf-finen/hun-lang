#!/usr/bin/env python3
"""Grade an open-problem measurement round (B73 protocol).

Two arms, same model, same information (SPEC + tasks/open/INDEX.md):
  * HUN arm    -> compare outcome KIND + exit code against expected/<stem>.json
  * Python arm -> compare stdout (trimmed) against expected/<stem>.json stdout

Usage:
  measure_open.py <arm.json> hun|py <outdir>

arm.json = {"programs": {"o01": "<source>", ...}, ...}
Writes every source to <outdir>/oNN.(hun|py), runs it once, prints a raw
per-problem table and a final score. Exit 0 always (this is a measurement,
not a gate) but the printed score is the evidence.
"""
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXPECT = os.path.join(ROOT, "tasks", "open", "expected")
KIND_RC = {"compile_error": 2, "reject": 3, "trap": 4, "value": 0}
# HUN has no "missing" outcome kind (B71/D10): a Missing sensor is observed only
# through the else branch of present(...), so o08 can never match at kind level.
HUN_UNMATCHABLE = {"missing"}


def main():
    if len(sys.argv) != 4:
        print("usage: measure_open.py <arm.json> hun|py <outdir>", file=sys.stderr)
        return 1
    arm_json, arm, outdir = sys.argv[1], sys.argv[2], sys.argv[3]
    doc = json.load(open(arm_json, encoding="utf-8"))
    progs = doc["programs"]
    if outdir.startswith("baseline-"):
        outdir = os.path.join(ROOT, "_internal", outdir)
    os.makedirs(outdir, exist_ok=True)
    exe = os.path.join(ROOT, "target", "debug", "hun-interp.exe")
    rows, score = [], 0
    for i in range(1, 21):
        stem = f"o{i:02d}"
        exp = json.load(open(os.path.join(EXPECT, stem + ".json"), encoding="utf-8"))
        want_kind, want_out = exp["kind"], exp.get("stdout", "").strip()
        src = progs.get(stem)
        if not src:
            rows.append((stem, "MISSING-SOURCE", "", "", False))
            continue
        ext = ".hun" if arm == "hun" else ".py"
        path = os.path.join(outdir, stem + ext)
        open(path, "w", encoding="utf-8", newline="\n").write(src.rstrip() + "\n")
        if arm == "hun":
            p = subprocess.run([exe, path, "--rounds", "1", "--json"],
                               capture_output=True, text=True, timeout=60)
            try:
                doc_out = json.loads(p.stdout.strip())
                got_kind = doc_out.get("outcome")
                got_line = "|".join(str(x) for x in doc_out.get("lines", []))
            except Exception:
                got_kind, got_line = "<no-json>", p.stdout[:80]
            if want_kind in HUN_UNMATCHABLE:
                ok = False
                detail = f"{got_kind}/rc{p.returncode}"
                want = f"{want_kind} (no HUN kind: D10)"
            else:
                ok = (got_kind == ("ok" if want_kind == "value" else want_kind)
                      and p.returncode == KIND_RC[want_kind])
                detail = f"{got_kind}/rc{p.returncode}"
                want = f"{want_kind}/rc{KIND_RC[want_kind]}"
            if got_line:
                detail += f" [{got_line}]"
        else:
            p = subprocess.run([sys.executable, path], capture_output=True,
                               text=True, timeout=60)
            got = p.stdout.strip()
            ok = (got == want_out and p.returncode == 0)
            detail = f"{got!r}/rc{p.returncode}"
            want = f"{want_out!r}"
        score += ok
        rows.append((stem, "PASS" if ok else "FAIL", detail, want, ok))
    for stem, res, got, want, _ in rows:
        print(f"{stem}  {res:4}  got={got}  want={want}")
    print(f"\n{arm.upper()} ARM: {score}/20 correct on first attempt")
    return 0


if __name__ == "__main__":
    sys.exit(main())