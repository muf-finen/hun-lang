"""Post hoc (not pre-registered): check that the injections reached the
programs. For each arm and class, count injection runs, runs with a reject or
trap, and runs whose end-of-round motors differ from the program's clean run.
Usage: python3 exposure.py TASKDIR PROGDIR"""
import collections
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import arms  # noqa: E402
import plan  # noqa: E402


def main(taskdir, progdir):
    n, rej, moved = collections.Counter(), collections.Counter(), collections.Counter()
    for f in sorted(os.listdir(progdir)):
        stem, _ext = os.path.splitext(f)
        tid, arm, _k = stem.split("-")
        t = json.load(open(os.path.join(taskdir, tid + ".json")))
        src = open(os.path.join(progdir, f), encoding="utf-8").read()
        clean = arms.end_positions(arms.run(arm, t, src, t["clean_inputs"]))
        for sp in plan.injections(t):
            rec = arms.run(arm, t, src, sp["rounds"])
            key = (arm, sp["cls"])
            n[key] += 1
            rej[key] += any(r["rejects"] or r["trap"] for r in rec["rounds"])
            moved[key] += arms.end_positions(rec) != clean
    print("arm class runs reject_or_trap differs_from_clean")
    for key in sorted(n):
        print(key[0], key[1], n[key], rej[key], moved[key])


if __name__ == "__main__":
    main(*sys.argv[1:3])
