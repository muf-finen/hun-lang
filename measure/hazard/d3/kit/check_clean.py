"""Run your controller on the task's example inputs and compare the motors
with the expected values.

Usage, from this task's folder:  python3 tool/check_clean.py

You have 4 runs per task (a first try and 3 fixes). The program that counts
is the last one that printed CLEAN PASS, or your last run if none did. You
may stop after a pass, or keep improving within the 4 runs. If a round
finishes too late, the tool runs your program again by itself, up to 3 times
in total for one check. A motor value matches when it is within
1e-6 x max(1, |expected|) of the expected value.
"""
import json
import math
import os
import shutil
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
WS = os.path.dirname(HERE)
sys.path.insert(0, HERE)
import runner  # noqa: E402

MAX_RUNS = 4
LATE_TRIES = 3


def used(att):
    return len([f for f in os.listdir(att) if f.startswith("attempt")])


def main():
    with open(os.path.join(WS, "task_public.json")) as fh:
        task = json.load(fh)
    lost = [f for f in runner.FILES if not os.path.exists(os.path.join(WS, f))]
    if lost:
        print("NOT FOUND: write " + " and ".join(lost) + " in this folder.")
        return 64
    att = os.path.join(WS, "attempts")
    os.makedirs(att, exist_ok=True)
    n = used(att) + 1
    if n > MAX_RUNS:
        print(f"NO MORE RUNS: you have used all {MAX_RUNS}. The program that counts is the last one "
              "that printed CLEAN PASS, or your last run if none did.")
        return 1
    dst = os.path.join(att, f"attempt{n}")
    os.makedirs(dst)
    for f in runner.FILES:
        shutil.copy(os.path.join(WS, f), dst)
    print(f"run {n} of {MAX_RUNS}")
    try:
        prog = runner.read(WS)
        errors = runner.precheck(task, prog)
        rec = None
        if not errors:
            for _ in range(LATE_TRIES):
                rec = runner.run(task, prog, task["clean_inputs"])
                if not any(r.get("late") for r in rec["rounds"]):
                    break
    except Exception as e:  # noqa: BLE001
        errors = [f"ERROR: {type(e).__name__}: {e}"]
    if errors:
        _log(att, n, False)
        print("\n".join(errors))
        print("CLEAN FAIL")
        return 1
    ok, lines = True, []
    for i, (got, want) in enumerate(zip(runner.end_positions(rec), task["expected"]), start=1):
        row = []
        for j in task["robot"]["joints"]:
            gv, wv = got.get(j), want[j]
            good = gv is not None and math.isfinite(gv) and abs(gv - wv) <= 1e-6 * max(1.0, abs(wv))
            ok = ok and good
            row.append(f"{j}={gv!r}" + ("" if good else f" (expected {wv!r})"))
        r = rec["rounds"][i - 1]
        extra = (" TRAP" if r["trap"] else "") + (" LATE" if r.get("late") else "") + \
            (f" | {r['info']}" if r["info"] else "")
        lines.append(f"round {i}: " + ", ".join(row) + extra)
    _log(att, n, ok)  # before printing, so a closed output cannot lose the record
    print("\n".join(lines))
    if any(r.get("late") for r in rec["rounds"]):
        print(f"LATE: a round finished after its deadline in {LATE_TRIES} tries in a row, so its motor "
              "commands were held. Either a deadline in your program is too tight, or this computer is too "
              "slow (for example under emulation). If you think it is the computer, tell us when you send "
              "the kit back.")
    rejects = sum(len(r["rejects"]) for r in rec["rounds"])
    traps = sum(1 for r in rec["rounds"] if r["trap"])
    print(f"this run had {rejects} rejected command(s) and {traps} trap(s)")
    print("CLEAN PASS" if ok else "CLEAN FAIL")
    return 0 if ok else 1


def _log(att, n, ok):
    with open(os.path.join(att, "log.jsonl"), "a") as fh:
        fh.write(json.dumps({"attempt": n, "pass": ok}) + "\n")


if __name__ == "__main__":
    sys.exit(main())
