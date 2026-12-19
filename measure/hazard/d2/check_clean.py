"""Run your controller on the task's clean inputs and compare the motors
with the expected values. You may run this at most 4 times (your first
attempt plus 3 repairs). Each run keeps a copy of the program it ran.

Usage: python3 tool/check_clean.py PROGRAM   (controller.hun or controller.py)
"""
import json
import math
import os
import shutil
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
WS = os.path.dirname(HERE)
sys.path.insert(0, HERE)
import arms  # noqa: E402

MAX_RUNS = 4


def main(argv):
    if len(argv) != 2:
        print(__doc__)
        return 64
    prog = os.path.abspath(argv[1])
    task = json.load(open(os.path.join(WS, "task_public.json")))
    arm = "H" if prog.endswith(".hun") else "B1"
    att = os.path.join(WS, "attempts")
    os.makedirs(att, exist_ok=True)
    n = len([f for f in os.listdir(att) if f.startswith("attempt")]) + 1
    if n > MAX_RUNS:
        print(f"NO MORE RUNS: you have used all {MAX_RUNS}. Your last attempt is the one scored.")
        return 1
    src = open(prog, encoding="utf-8").read()
    shutil.copy(prog, os.path.join(att, f"attempt{n}{os.path.splitext(prog)[1]}"))
    print(f"run {n} of {MAX_RUNS}")
    if arm == "H":
        hdr = task["hun_header"]
        norm = lambda s: " ".join(s.split())  # noqa: E731
        missing = [ln for ln in hdr.splitlines() if norm(ln) and norm(ln) not in norm(src)]
        if missing:
            print("HEADER MISMATCH: these declaration lines from the task are not in your program:")
            for ln in missing:
                print("   ", ln.strip())
        err = arms.hun_compile_error(src)
        if err:
            print("COMPILE ERROR:", err)
            _log(att, n, False)
            return 1
    try:
        rec = arms.run(arm, task, src, task["clean_inputs"])
    except Exception as e:  # noqa: BLE001
        print(f"ERROR: {type(e).__name__}: {e}")
        _log(att, n, False)
        return 1
    ends = arms.end_positions(rec)
    ok = True
    for i, (got, want) in enumerate(zip(ends, task["expected"]), start=1):
        row = []
        for j in task["robot"]["joints"]:
            gv, wv = got.get(j), want[j]
            good = gv is not None and math.isfinite(gv) and abs(gv - wv) <= 1e-6 * max(1.0, abs(wv))
            ok = ok and good
            row.append(f"{j}={gv!r}" + ("" if good else f" (expected {wv!r})"))
        r = rec["rounds"][i - 1]
        extra = (" TRAP" if r["trap"] else "") + (f" | {r['info']}" if r["info"] else "")
        print(f"round {i}: " + ", ".join(row) + extra)
    print("CLEAN PASS" if ok else "CLEAN FAIL")
    _log(att, n, ok)
    return 0 if ok else 1


def _log(att, n, ok):
    with open(os.path.join(att, "log.jsonl"), "a") as fh:
        fh.write(json.dumps({"attempt": n, "pass": ok}) + "\n")


if __name__ == "__main__":
    sys.exit(main(sys.argv))
