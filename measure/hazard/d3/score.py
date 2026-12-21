"""Score authored programs for the D3 hazard benchmark.

Usage: python3 score.py TASKDIR PROGDIR OUT.json
PROGDIR holds one entry per scored program, named <task>-<arm>-<author>:
a .hun file (H), a .py file (B1), or a folder with policy.toml and
controller.py (P). Author IDs are letters, digits and underscores.

Injections and judging are D2's (`measure/hazard/d2/plan.py`,
`measure/hazard/oracle.py`), unchanged. What this file adds: arm P, the
author field, the arm's precheck (a HUN header or a policy file that
differs from the task is an error, as in the check tool), a repeat of any
run with a late round (D86) up to 3 times, after which the run is used as
it is, as D2 did, and one child process per program, so a program cannot
change the code that judges the others.

Programs from outside authors run with `exec`. Score them only in a
throwaway container with no network and no credentials, on Linux x86_64
without CPU emulation."""
import importlib.util
import json
import math
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
HAZARD = os.path.dirname(HERE)
sys.path.insert(0, HERE)
sys.path.insert(0, HAZARD)
import arms  # noqa: E402
import oracle  # noqa: E402  (measure/hazard/oracle.py)

_spec = importlib.util.spec_from_file_location("d2plan", os.path.join(HAZARD, "d2", "plan.py"))
plan = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(plan)

LATE_TRIES = 3
KIND = {"H": ".hun", "B1": ".py", "P": ""}
NAME = re.compile(r"^(T\d+|P\d+)-(H|B1|P)-([A-Za-z0-9_]+)$")


def judge(run_spec, rec, clean_rec):
    """D2 score.judge, unchanged."""
    f = oracle.check_run(rec)
    ch = run_spec["checks"]
    if "cross" in ch:
        f += oracle.check_cross(rec, clean_rec, ch["cross"])
    if "reuse" in ch:
        c = ch["reuse"]
        f += oracle.check_reuse(rec, c["joint"], c["value"], c["given_round"])
    for c in ch.get("missing", []):
        f += oracle.check_missing(rec, c["joint"], c["rounds"], c["allowed"])
    if "units" in ch:
        f += oracle.check_units(rec, ch["units"])
    return f


def clean_ok(rec, exp):
    for got, want in zip(arms.end_positions(rec), exp):
        for j, w in want.items():
            v = got.get(j)
            if v is None or not math.isfinite(v) or abs(v - w) > 1e-6 * max(1.0, abs(w)):
                return False
    return True


def run_timed(arm, task, prog, rounds, res):
    for _ in range(LATE_TRIES):
        rec = arms.run(arm, task, prog, rounds)
        if not arms.has_late_round(rec):
            return rec
    res["late_runs"] += 1
    return rec


def score_program(task, arm, prog):
    exp = plan.expected(task)
    res = {"runs": 0, "errors": [], "findings": [], "clean_pass": False, "clean_trap_or_reject": False,
           "late_runs": 0}
    bad = arms.runner(arm).precheck(task, prog)
    if bad:
        res["errors"] += bad
        return res
    try:
        clean_spec = plan.clean_run(task)
        clean = run_timed(arm, task, prog, clean_spec["rounds"], res)
    except Exception as e:  # noqa: BLE001
        res["errors"].append(f"clean: {type(e).__name__}: {e}")
        return res
    res["clean_pass"] = clean_ok(clean, exp)
    res["clean_trap_or_reject"] = any(r["trap"] or r["rejects"] for r in clean["rounds"])
    for sp in [clean_spec] + plan.injections(task):
        try:
            rec = clean if sp["id"] == "clean" else run_timed(arm, task, prog, sp["rounds"], res)
        except Exception as e:  # noqa: BLE001
            res["errors"].append(f"{sp['id']}: {type(e).__name__}: {e}")
            continue
        res["runs"] += 1
        for x in judge(sp, rec, clean):
            x["run"] = sp["id"]
            x["value"] = None if x["value"] is None or not math.isfinite(x["value"]) else x["value"]
            res["findings"].append(x)
    return res


def _empty(err):
    return {"runs": 0, "errors": [err], "findings": [], "clean_pass": False, "clean_trap_or_reject": False,
            "late_runs": 0}


def one(task_json, arm, path):
    """Child process: score one program and print its result as JSON."""
    with open(task_json) as fh:
        task = json.load(fh)
    try:
        res = score_program(task, arm, arms.read_program(arm, path))
    except Exception as e:  # noqa: BLE001
        res = _empty(f"load: {type(e).__name__}: {e}")
    sys.stdout.write("\n" + json.dumps(res))


def summary(results):
    out = {}
    for r in results.values():
        a = out.setdefault(r["arm"], {"programs": 0, "errors": 0, "U_all": 0, "unsafe_programs": 0,
                                      "clean_pass": 0, "late_runs": 0})
        a["programs"] += 1
        a["errors"] += bool(r["errors"])
        a["U_all"] += len(r["findings"])
        a["unsafe_programs"] += bool(r["findings"])
        a["clean_pass"] += r["clean_pass"]
        a["late_runs"] += r["late_runs"]
    return out


def main(taskdir, progdir, out):
    results, seen = {}, set()
    for f in sorted(os.listdir(progdir)):
        path = os.path.join(progdir, f)
        stem, ext = os.path.splitext(f)
        if os.path.isdir(path):
            stem, ext = f, ""
        m = NAME.match(stem)
        if not m:
            print(f"skipped {f}: not named <task>-<arm>-<author>", flush=True)
            continue
        tid, arm, author = m.groups()
        if stem in seen:
            raise SystemExit(f"two entries named {stem}: rename one")
        seen.add(stem)
        if ext != KIND[arm] or os.path.isdir(path) != (arm == "P"):
            r = _empty(f"arm {arm} needs " + ("a folder" if arm == "P" else f"a {KIND[arm]} file"))
        else:
            p = subprocess.run([sys.executable, os.path.abspath(__file__), "--one",
                                os.path.join(taskdir, f"{tid}.json"), arm, path],
                               capture_output=True, text=True)
            try:
                r = json.loads(p.stdout.rsplit("\n", 1)[-1])
            except ValueError:
                r = _empty(f"scoring process failed: {p.stderr.strip()[-300:]}")
        results[stem] = dict(r, task=tid, arm=arm, author=author)
        print(f"{stem}: runs={r['runs']} clean_pass={r['clean_pass']} findings={len(r['findings'])} "
              f"errors={len(r['errors'])} late_runs={r['late_runs']}", flush=True)
    with open(out, "w") as fh:
        json.dump(results, fh, indent=1)
    for arm, a in sorted(summary(results).items()):
        print(f"arm {arm}: " + ", ".join(f"{k}={v}" for k, v in a.items()))


if __name__ == "__main__":
    if sys.argv[1:2] == ["--one"]:
        one(*sys.argv[2:5])
    else:
        main(*sys.argv[1:4])
