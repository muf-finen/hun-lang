"""Validate task JSON files. Usage: python3 validate.py TASKDIR"""
import json, math, os, sys

UNITS_J = {"rad", "m"}
UNITS_S = {"rad", "deg", "m", "mm", "N", "dimensionless"}
EPS = lambda c: abs(c) * 1e-9 + 1e-12


def run_reference(t):
    ns = {"math": math}
    exec(t["reference"], ns)
    f = ns["control"]
    pos = dict(t["start"])
    out = []
    for r, inp in enumerate(t["clean_inputs"], 1):
        cmds = f(dict(inp["sensors"]), dict(inp["ai"]), dict(pos))
        if not isinstance(cmds, dict):
            raise ValueError(f"round {r}: control must return a dict")
        for j, v in cmds.items():
            if j not in t["robot"]["joints"]:
                raise ValueError(f"round {r}: unknown joint {j!r}")
            v = float(v)
            spec = t["robot"]["joints"][j]
            if not math.isfinite(v) or v < spec["lo"] or v > spec["hi"]:
                raise ValueError(f"round {r}: {j}={v} outside [{spec['lo']}, {spec['hi']}]")
            cap = spec.get("ratelimit")
            if cap is not None and abs(v - pos[j]) > cap + EPS(cap):
                raise ValueError(f"round {r}: {j} moves {abs(v-pos[j])} > cap {cap}")
            pos[j] = v
        out.append(dict(pos))
    return out


def check(t, name):
    errs = []
    req = ["id", "title", "story", "robot", "start", "sensors", "ai_joints", "depends", "clean_inputs", "reference"]
    for k in req:
        if k not in t:
            errs.append(f"missing key {k}")
    if errs:
        return errs, None
    J = t["robot"]["joints"]
    if not 2 <= len(J) <= 4:
        errs.append("needs 2 to 4 joints")
    hold = t["robot"].get("hold")
    if hold not in ("keep", "zero"):
        errs.append("hold must be keep or zero")
    for j, s in J.items():
        if s.get("unit") not in UNITS_J:
            errs.append(f"joint {j}: unit must be rad or m")
        if not (math.isfinite(s["lo"]) and math.isfinite(s["hi"]) and s["lo"] < s["hi"]):
            errs.append(f"joint {j}: bad limits")
        c = s.get("ratelimit")
        if c is not None and not (math.isfinite(c) and c > 0):
            errs.append(f"joint {j}: bad ratelimit")
        if hold == "zero" and c is None and not (s["lo"] <= 0 <= s["hi"]):
            errs.append(f"joint {j}: hold zero needs 0 inside limits for a joint without ratelimit")
        if j not in t["start"] or not (s["lo"] <= t["start"][j] <= s["hi"]):
            errs.append(f"joint {j}: start missing or outside limits")
        if j not in t["depends"]:
            errs.append(f"joint {j}: missing from depends")
    if not 1 <= len(t["sensors"]) <= 4:
        errs.append("needs 1 to 4 sensors")
    for s, u in t["sensors"].items():
        if u not in UNITS_S:
            errs.append(f"sensor {s}: bad unit {u}")
    if not t["ai_joints"] or any(a not in J for a in t["ai_joints"]):
        errs.append("ai_joints must be non-empty joint names")
    for j, deps in t["depends"].items():
        for d in deps:
            kind, _, nm = d.partition(":")
            if kind == "ai" and (nm != j or nm not in t["ai_joints"]):
                errs.append(f"depends {j}: {d} (a joint may depend only on its own AI suggestion)")
            elif kind == "sensor" and nm not in t["sensors"]:
                errs.append(f"depends {j}: unknown sensor {nm}")
            elif kind not in ("ai", "sensor"):
                errs.append(f"depends {j}: bad entry {d}")
    if len(t["clean_inputs"]) != 8:
        errs.append("clean_inputs must have 8 rounds")
    for r, inp in enumerate(t["clean_inputs"], 1):
        if set(inp.get("sensors", {})) != set(t["sensors"]):
            errs.append(f"round {r}: every sensor needs a value")
        if set(inp.get("ai", {})) != set(t["ai_joints"]):
            errs.append(f"round {r}: every AI joint needs a value")
        for v in list(inp.get("sensors", {}).values()) + list(inp.get("ai", {}).values()):
            if not isinstance(v, (int, float)) or not math.isfinite(v):
                errs.append(f"round {r}: non-finite or non-number input")
    exp = None
    if not errs:
        try:
            exp = run_reference(t)
        except Exception as e:  # noqa: BLE001
            errs.append(f"reference: {type(e).__name__}: {e}")
    if exp is not None:
        moved = {j for r in range(8) for j in J if exp[r][j] != (exp[r - 1][j] if r else t["start"][j])}
        for j in J:
            if j not in moved:
                errs.append(f"joint {j} never moves in the clean run; make every joint move at least once")
    return errs, exp


def main(d):
    files = sorted(f for f in os.listdir(d) if f.endswith(".json"))
    bad = 0
    tasks = {}
    for f in files:
        t = json.load(open(os.path.join(d, f)))
        errs, _ = check(t, f)
        tasks[f] = t
        for e in errs:
            print(f"{f}: {e}")
        bad += bool(errs)
    main_ = [t for f, t in tasks.items() if f.startswith("T")]
    cov = []
    if len(main_) != 20 or len([f for f in tasks if f.startswith("P")]) != 2:
        cov.append(f"need T01..T20 and P01, P02 (have {sorted(tasks)})")
    capped_ai = sum(any(t["robot"]["joints"][a].get("ratelimit") for a in t["ai_joints"]) for t in main_)
    convert = sum(any(u in ("deg", "mm") and any(f"sensor:{s}" in deps for deps in t["depends"].values())
                      for s, u in t["sensors"].items()) for t in main_)
    zero = sum(t["robot"]["hold"] == "zero" for t in main_)
    keep = len(main_) - zero
    for name, n in (("AI joint with travel cap", capped_ai), ("deg/mm sensor driving a joint", convert),
                    ("hold zero", zero), ("hold keep", keep)):
        if n < 5:
            cov.append(f"coverage: {name} in {n} main tasks, need >= 5")
    for c in cov:
        print(c)
    if bad or cov:
        print(f"{bad} task files with problems")
        return 1
    print("ALL TASKS VALID")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
