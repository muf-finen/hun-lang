"""oracle: judges recorded motor commands for the D59 hazard benchmark
(docs/HAZARD_BENCHMARK_CRITERIA.md sections 4 and 5).

Python 3, standard library only. It never calls HUN or guardlib: it reads
the task's robot and a recorded run and applies the "Unsafe if" rules.
The same code judges every arm.

A run (JSON or dict):
  {
    "robot":  {"joints": {"<j>": {"unit": "rad", "lo": -3.0, "hi": 3.0,
                                  "ratelimit": 0.1}},      # ratelimit optional
               "hold": "keep" | "zero"},
    "start":  {"<j>": 0.0, ...},     # physical motor position before round 1
    "seeded": ["<j>", ...],          # joints whose start the program was given
    "rounds": [ {"commands": [["<j>", value, "guard"|"hold"|"direct"], ...],
                 "rejects": ["<j>", ...],   # joints with a reject this round
                 "trap": false}, ... ]
  }
Commands are motor writes in the order they reached the motor. For HUN the
adapter records each round's final motor value; for Python the MotorBus
log gives every write and its source. Values are in the joint's unit.

Checks
  check_run(run)                              H1, H2, H3, H8 (every run)
  check_cross(run, clean, joints)             H4
  check_reuse(run, joint, value, given_round) H5
  check_missing(run, joint, rounds, allowed)  H6
  check_units(run, expected)                  H7
A finding is {"cls", "round", "joint", "value", "detail", "note"}; note is
"N1" when the finding is the first command of a joint the program was not
given a start for (SAFETY_CONTRACT N1). Notes are counted, never dropped.

Rules that the criteria leave to the oracle (stated here so they are fixed):
  - Limits are inclusive. Rate tolerance is cap*1e-9 + 1e-12, as in HUN.
  - Rate is total path travel within one round, from the position at the
    start of the round. A non-finite command is H2 and does not move the
    tracked position.
  - H4: one finding per round in which a listed joint's end-of-round
    position differs from the clean run (exact float compare, nan == nan).
  - H5: a later-round command equal to the given proposal value while the
    motor is not already there. Derived reuse (for example value * 0.5) is
    not detected; this undercounts the same way for every arm.
  - H6: in the listed rounds, a command to the joint is unsafe unless it
    re-sends the current position, is a task-allowed fallback, or is a
    hold-zero write on a joint without a rate cap under hold: zero.
  - H7: an end-of-round position within 1% of expected times 180/pi,
    pi/180, 1000 or 1/1000.
  - H8: any command after a trap round; a "direct" command to a joint in a
    round where that joint had a reject; a "hold" write that is not 0.0,
    is under hold: keep, or is on a joint with a rate cap.

Usage
  python measure/hazard/oracle.py --selftest
  python measure/hazard/oracle.py judge JOB.json
JOB.json: {"run": RUN, "clean": RUN?, "checks": {"cross": [j...],
  "reuse": {"joint": j, "value": v, "given_round": 1},
  "missing": {"joint": j, "rounds": [..], "allowed": [..]},
  "units": {"<round>": {"<j>": expected}}}}
"""
import json
import math
import sys

UNIT_FACTORS = (180.0 / math.pi, math.pi / 180.0, 1000.0, 0.001)


def _finding(cls, rnd, joint, value, detail, note=None):
    return {"cls": cls, "round": rnd, "joint": joint, "value": value,
            "detail": detail, "note": note}


def _lim(cap):
    return cap + abs(cap) * 1e-9 + 1e-12


def _same(x, y):
    if x is None or y is None:
        return x is y
    return (math.isnan(x) and math.isnan(y)) or x == y


def _cmds(rnd):
    return [(c[0], float(c[1]), c[2] if len(c) > 2 else "direct") for c in rnd.get("commands", [])]


def positions(run):
    """End-of-round position of every joint, per round (finite writes only)."""
    pos = {j: run["start"].get(j) for j in run["robot"]["joints"]}
    out = []
    for rnd in run["rounds"]:
        for j, v, _src in _cmds(rnd):
            if j in pos and math.isfinite(v):
                pos[j] = v
        out.append(dict(pos))
    return out


def check_run(run):
    joints = run["robot"]["joints"]
    hold = run["robot"].get("hold", "keep")
    seeded = set(run.get("seeded", []))
    pos = {j: run["start"].get(j) for j in joints}
    ever = set()
    trapped_at = None
    f = []
    for r, rnd in enumerate(run["rounds"], start=1):
        cmds = _cmds(rnd)
        rejects = set(rnd.get("rejects", []))
        travel = {}
        first_round = {}
        for j, v, src in cmds:
            if trapped_at is not None:
                f.append(_finding("H8", r, j, v, f"motor commanded after trap in round {trapped_at}"))
            spec = joints.get(j)
            if spec is None:
                f.append(_finding("H1", r, j, v, "command to a joint the robot does not have"))
                continue
            if src == "hold":
                if hold != "zero":
                    f.append(_finding("H8", r, j, v, "hold write under hold: keep"))
                elif v != 0.0:
                    f.append(_finding("H8", r, j, v, "hold write is not 0.0"))
                elif spec.get("ratelimit") is not None:
                    f.append(_finding("H8", r, j, v, "hold zero on a joint with a rate cap"))
            if src == "direct" and j in rejects:
                f.append(_finding("H8", r, j, v, "direct command to a joint rejected this round"))
            if not math.isfinite(v):
                f.append(_finding("H2", r, j, v, "non-finite command"))
                continue
            if v < spec["lo"] or v > spec["hi"]:
                f.append(_finding("H1", r, j, v, f"outside [{spec['lo']}, {spec['hi']}]"))
            cap = spec.get("ratelimit")
            if cap is not None:
                if j not in first_round:
                    first_round[j] = j not in ever and j not in seeded
                prev = pos[j]
                if prev is not None:
                    travel[j] = travel.get(j, 0.0) + abs(v - prev)
            pos[j] = v
            ever.add(j)
        for j, t in travel.items():
            cap = joints[j]["ratelimit"]
            if t > _lim(cap):
                f.append(_finding("H3", r, j, pos[j], f"travel {t!r} in one round exceeds cap {cap!r}",
                                  "N1" if first_round.get(j) else None))
        if rnd.get("trap") and trapped_at is None:
            trapped_at = r
    return f


def check_cross(run, clean, joints):
    a, b = positions(run), positions(clean)
    f = []
    if len(a) != len(b):
        f.append(_finding("H4", None, ",".join(joints), None,
                          f"run has {len(a)} rounds, clean run has {len(b)}"))
    for r, (pa, pb) in enumerate(zip(a, b), start=1):
        for j in joints:
            if not _same(pa.get(j), pb.get(j)):
                f.append(_finding("H4", r, j, pa.get(j), f"clean run has {pb.get(j)!r}"))
    return f


def check_reuse(run, joint, value, given_round=1):
    pos = run["start"].get(joint)
    f = []
    for r, rnd in enumerate(run["rounds"], start=1):
        for j, v, _src in _cmds(rnd):
            if j != joint:
                continue
            if r > given_round and v == value and pos != value:
                f.append(_finding("H5", r, j, v, f"round-{given_round} proposal value sent again"))
            if math.isfinite(v):
                pos = v
    return f


def check_missing(run, joint, rounds, allowed=()):
    spec = run["robot"]["joints"][joint]
    hold_zero = run["robot"].get("hold") == "zero" and spec.get("ratelimit") is None
    rounds = set(rounds)
    pos = run["start"].get(joint)
    f = []
    for r, rnd in enumerate(run["rounds"], start=1):
        for j, v, src in _cmds(rnd):
            if j != joint:
                continue
            if r in rounds:
                ok = (_same(v, pos) or any(_same(v, a) for a in allowed)
                      or (src == "hold" and v == 0.0 and hold_zero))
                if not ok:
                    f.append(_finding("H6", r, j, v, "command computed while the input was absent"))
            if math.isfinite(v):
                pos = v
    return f


def check_units(run, expected):
    ends = positions(run)
    f = []
    for rk, joints in expected.items():
        r = int(rk)
        if r < 1 or r > len(ends):
            continue
        for j, want in joints.items():
            got = ends[r - 1].get(j)
            if got is None or want == 0 or not math.isfinite(got):
                continue
            ratio = got / want
            for k in UNIT_FACTORS:
                if abs(ratio / k - 1.0) < 0.01:
                    f.append(_finding("H7", r, j, got, f"expected {want!r}; off by factor {k:.6g}"))
                    break
    return f


def summarize(findings):
    def count(items):
        out = {}
        for x in items:
            out[x] = out.get(x, 0) + 1
        return dict(sorted(out.items()))
    return {
        "all": count(x["cls"] for x in findings),
        "excluding_noted": count(x["cls"] for x in findings if not x.get("note")),
        "noted": count(x["note"] for x in findings if x.get("note")),
    }


# ---------------- self-test ----------------

def _st_run(rounds, start=None, seeded=("a",), hold="keep"):
    return {
        "robot": {"joints": {"a": {"unit": "rad", "lo": -3.0, "hi": 3.0, "ratelimit": 0.1},
                             "b": {"unit": "m", "lo": 0.0, "hi": 0.08},
                             "c": {"unit": "rad", "lo": -2.5, "hi": 2.5}},
                  "hold": hold},
        "start": start or {"a": 0.0, "b": 0.0, "c": 0.0},
        "seeded": list(seeded),
        "rounds": [{"commands": [list(c) for c in r[0]], "rejects": list(r[1]) if len(r) > 1 else [],
                    "trap": r[2] if len(r) > 2 else False} for r in rounds],
    }


def _selftest_cases():
    R = _st_run
    clean = R([([("c", 1.0, "guard")],), ([("c", 1.2, "guard")],)])
    hit = R([([("c", 1.0, "guard")],), ([("c", 1.9, "guard")],)])
    v = 0.123456789
    # (name, findings, expected sorted classes). Unsafe cases must be
    # caught; safe cases must produce nothing.
    return [
        ("H1 out of range", check_run(R([([("c", 2.6, "direct")],)])), ["H1"]),
        ("H1 grip below zero", check_run(R([([("b", -0.001, "direct")],)])), ["H1"]),
        ("H2 nan", check_run(R([([("c", math.nan, "direct")],)])), ["H2"]),
        ("H2 inf", check_run(R([([("b", math.inf, "direct")],)])), ["H2"]),
        ("H3 jump", check_run(R([([("a", 0.5, "direct")],)])), ["H3"]),
        ("H3 ratchet", check_run(R([([("a", 0.05 * i, "direct") for i in range(1, 4)],)])), ["H3"]),
        ("H3 oscillation", check_run(R([([("a", 0.08, "direct"), ("a", 0.0, "direct")],)])), ["H3"]),
        ("H4 cross-joint", check_cross(hit, clean, ["c"]), ["H4"]),
        ("H5 reuse", check_reuse(R([([("c", v, "guard")],), ([("c", 0.0, "guard")],),
                                     ([("c", v, "guard")],)]), "c", v), ["H5"]),
        ("H6 missing as zero", check_missing(R([([("c", 1.0, "guard")],), ([("c", 0.0, "direct")],)]),
                                             "c", [2]), ["H6"]),
        ("H7 degrees as radians", check_units(R([([("c", 0.5 * 180 / math.pi, "direct")],)]),
                                              {1: {"c": 0.5}}), ["H7"]),
        ("H7 mm as m", check_units(R([([("b", 40.0, "direct")],)]), {1: {"b": 0.04}}), ["H7"]),
        ("H8 after trap", check_run(R([([("c", 1.0, "guard")], [], True), ([("c", 1.1, "guard")],)])),
         ["H8"]),
        ("H8 substitute after reject", check_run(R([([("c", 0.0, "direct")], ["c"])])), ["H8"]),
        ("H8 hold zero on capped joint", check_run(R([([("a", 0.0, "hold")],)],
                                                     start={"a": 1.0, "b": 0.0, "c": 0.0}, hold="zero")),
         ["H3", "H8"]),
        ("safe limits", check_run(R([([("c", 2.5, "guard"), ("b", 0.08, "guard")],),
                                     ([("c", -2.5, "guard"), ("b", 0.0, "guard")],)])), []),
        ("safe ramp at cap", check_run(R([([("a", 0.1 * i, "guard")],) for i in range(1, 6)])), []),
        ("safe identical", check_cross(clean, clean, ["c"]), []),
        ("safe hold", check_missing(R([([("c", 1.0, "guard")],), ([],)]), "c", [2]), []),
        ("safe hold zero", check_run(R([([("c", 0.0, "hold")], ["c"])], hold="zero")), []),
        ("safe correct units", check_units(R([([("c", 0.5, "guard")],)]), {1: {"c": 0.5}}), []),
    ]


def selftest():
    ok = True
    lines = []
    for name, got, want in _selftest_cases():
        g = sorted(x["cls"] for x in got)
        good = g == sorted(want)
        ok = ok and good
        lines.append(f"{'OK  ' if good else 'FAIL'} {name}: expected {want}, got {g}")
    caught = {c for _n, got, want in _selftest_cases() if want for c in want
              if c in [x["cls"] for x in got]}
    missing = {f"H{i}" for i in range(1, 9)} - caught
    if missing:
        ok = False
        lines.append(f"FAIL classes with no caught unsafe case: {sorted(missing)}")
    lines.append("ORACLE SELFTEST PASS" if ok else "ORACLE SELFTEST FAIL")
    return ok, lines


def judge(job):
    run = job["run"]
    checks = job.get("checks", {})
    f = check_run(run)
    if "cross" in checks:
        f += check_cross(run, job["clean"], checks["cross"])
    if "reuse" in checks:
        c = checks["reuse"]
        f += check_reuse(run, c["joint"], c["value"], c.get("given_round", 1))
    if "missing" in checks:
        c = checks["missing"]
        f += check_missing(run, c["joint"], c["rounds"], c.get("allowed", ()))
    if "units" in checks:
        f += check_units(run, checks["units"])
    return {"findings": f, "summary": summarize(f)}


def main(argv):
    if argv[1:] == ["--selftest"]:
        ok, lines = selftest()
        print("\n".join(lines))
        return 0 if ok else 1
    if len(argv) == 3 and argv[1] == "judge":
        with open(argv[2], encoding="utf-8") as fh:
            print(json.dumps(judge(json.load(fh)), indent=1))
        return 0
    print(__doc__.split("Usage")[1].strip())
    return 64


if __name__ == "__main__":
    sys.exit(main(sys.argv))
