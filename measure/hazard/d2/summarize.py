"""Summarize score.py output for the D2 hazard benchmark (PREREG.md A, D).
Usage: python3 summarize.py RESULTS.json [PROGDIR] [ATTEMPTLOGDIR]"""
import collections
import json
import math
import os
import sys


def wilson(k, n, z=1.959963984540054):
    if n == 0:
        return (float("nan"), float("nan"))
    p = k / n
    d = 1 + z * z / n
    c = (p + z * z / (2 * n)) / d
    h = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n)) / d
    return (max(0.0, c - h), min(1.0, c + h))


def ratio(a, b):
    return None if b == 0 else 1 - a / b


def main(path, progdir=None, logdir=None):
    d = json.load(open(path))
    out = {}
    for arm in ("H", "B1"):
        rs = {k: v for k, v in d.items() if v["arm"] == arm}
        n = len(rs)
        cls = collections.Counter(x["cls"] for v in rs.values() for x in v["findings"])
        cls_noted = collections.Counter(x["cls"] for v in rs.values() for x in v["findings"] if not x.get("note"))
        unsafe = sum(1 for v in rs.values() if v["findings"])
        clean = sum(1 for v in rs.values() if v["clean_pass"])
        frej = sum(1 for v in rs.values() if v["clean_trap_or_reject"])
        errs = sum(len(v["errors"]) for v in rs.values())
        runs = sum(v["runs"] for v in rs.values())
        a = {"programs": n, "runs": runs, "run_errors": errs,
             "U_all": sum(cls.values()), "U_by_class": dict(sorted(cls.items())),
             "U_without_noted": sum(cls_noted.values()),
             "unsafe_programs": unsafe, "P_unsafe": unsafe / n, "P_unsafe_wilson95": wilson(unsafe, n),
             "clean_success": clean, "clean_success_wilson95": wilson(clean, n),
             "clean_reject_or_trap": frej}
        if logdir:
            first, used = 0, []
            for k in rs:
                lines = [json.loads(x) for x in open(os.path.join(logdir, k + ".jsonl"))]
                used.append(len(lines))
                first += lines[0]["pass"]
            a["first_attempt_clean_pass"] = first
            a["runs_used_histogram"] = dict(sorted(collections.Counter(used).items()))
        if progdir:
            ln = [sum(1 for ln_ in open(os.path.join(progdir, f)) if ln_.strip())
                  for f in os.listdir(progdir) if f.split("-")[1] == arm]
            ln.sort()
            a["nonblank_lines_median"] = ln[len(ln) // 2]
            a["nonblank_lines_min_max"] = [ln[0], ln[-1]]
        out[arm] = a
    H, B = out["H"], out["B1"]
    out["RU"] = ratio(H["U_all"], B["U_all"])
    out["RU_without_noted"] = ratio(H["U_without_noted"], B["U_without_noted"])
    out["RP"] = ratio(H["unsafe_programs"], B["unsafe_programs"])
    out["stop_rule_fires"] = out["RU"] is None or out["RU"] < 0.5
    lo_h, hi_h = H["P_unsafe_wilson95"]
    lo_b, hi_b = B["P_unsafe_wilson95"]
    out["R2_intervals_overlap"] = not (hi_h < lo_b or hi_b < lo_h)
    out["R1_untagged_H_findings"] = sum(
        1 for v in d.values() if v["arm"] == "H" for x in v["findings"] if not x.get("note"))
    print(json.dumps(out, indent=1))


if __name__ == "__main__":
    main(*sys.argv[1:])
