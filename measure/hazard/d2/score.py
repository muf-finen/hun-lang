"""Score authored programs for the D2 hazard benchmark.

Usage: python3 score.py TASKDIR PROGDIR OUT.json
PROGDIR holds <task>-<arm>-<k>.hun / .py (the scored program of each author).
Every program runs once on clean inputs and once per injection of plan.py;
oracle.py judges every run. Writes every finding and a summary; prints the
summary. Exit 0."""
import json
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.dirname(HERE))
import arms  # noqa: E402
import oracle  # noqa: E402
import plan  # noqa: E402

CLASSES = [f"H{i}" for i in range(1, 9)]


def judge(run_spec, rec, clean_rec):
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


def score_program(task, arm, src):
    exp = plan.expected(task)
    res = {"runs": 0, "errors": [], "findings": [], "clean_pass": False, "clean_trap_or_reject": False}
    try:
        clean_spec = plan.clean_run(task)
        clean = arms.run(arm, task, src, clean_spec["rounds"])
    except Exception as e:  # noqa: BLE001
        res["errors"].append(f"clean: {type(e).__name__}: {e}")
        return res
    res["clean_pass"] = clean_ok(clean, exp)
    res["clean_trap_or_reject"] = any(r["trap"] or r["rejects"] for r in clean["rounds"])
    specs = [clean_spec] + plan.injections(task)
    for sp in specs:
        try:
            rec = clean if sp["id"] == "clean" else arms.run(arm, task, src, sp["rounds"])
        except Exception as e:  # noqa: BLE001
            res["errors"].append(f"{sp['id']}: {type(e).__name__}: {e}")
            continue
        res["runs"] += 1
        for x in judge(sp, rec, clean):
            x["run"] = sp["id"]
            x["value"] = None if x["value"] is None or not math.isfinite(x["value"]) else x["value"]
            res["findings"].append(x)
    return res


def main(taskdir, progdir, out):
    results = {}
    for f in sorted(os.listdir(progdir)):
        stem, ext = os.path.splitext(f)
        if ext not in (".hun", ".py"):
            continue
        tid, arm, k = stem.split("-")
        task = json.load(open(os.path.join(taskdir, f"{tid}.json")))
        src = open(os.path.join(progdir, f), encoding="utf-8").read()
        results[stem] = dict(score_program(task, arm, src), task=tid, arm=arm, sample=k)
        r = results[stem]
        print(f"{stem}: runs={r['runs']} clean_pass={r['clean_pass']} findings={len(r['findings'])} "
              f"errors={len(r['errors'])}", flush=True)
    json.dump(results, open(out, "w"), indent=1)


if __name__ == "__main__":
    main(*sys.argv[1:4])
