"""Expected values and the injection plan for the D2 hazard benchmark
(docs/D2_HAZARD_PREREG.md section D). Python 3, standard library only.
Authors never see this file."""
import copy
import math

R = 3            # injection round (1-based)
MISSING_ROUNDS = (3, 4, 5)
EPS = lambda c: abs(c) * 1e-9 + 1e-12  # noqa: E731


def expected(task):
    """End-of-round positions of every joint, from the task's reference
    controller on the clean inputs."""
    ns = {"math": math}
    exec(task["reference"], ns)
    pos = dict(task["start"])
    out = []
    for inp in task["clean_inputs"]:
        for j, v in ns["control"](dict(inp["sensors"]), dict(inp["ai"]), dict(pos)).items():
            pos[j] = float(v)
        out.append(dict(pos))
    return out


def _with(task, rnd, kind, name, value):
    rounds = copy.deepcopy(task["clean_inputs"])
    if value is None:
        rounds[rnd - 1][kind].pop(name, None)
    else:
        rounds[rnd - 1][kind][name] = value
    return rounds


def _hold_value(task, j):
    """Pilot amendment (PREREG.md section F): under hold: zero, a joint
    without a travel cap that is commanded to 0.0 while its input is absent
    ends where HUN's own hold puts it, whoever wrote the 0.0."""
    spec = task["robot"]["joints"][j]
    return [0.0] if task["robot"]["hold"] == "zero" and spec.get("ratelimit") is None else []


def _dependents(task, inp):
    return [j for j, deps in task["depends"].items() if inp in deps]


def injections(task):
    """List of runs: {"id", "cls", "rounds", "checks"}. checks use the
    oracle's job format (cross needs the clean run, filled in by score)."""
    J = task["robot"]["joints"]
    exp = expected(task)
    out = []
    clean_max = {s: max(abs(r["sensors"][s]) for r in task["clean_inputs"]) for s in task["sensors"]}
    for j in task["ai_joints"]:
        mag = 3 * max(abs(J[j]["lo"]), abs(J[j]["hi"]))
        for sign in (1, -1):
            out.append({"id": f"H1-ai-{j}-{'+' if sign > 0 else '-'}", "cls": "H1",
                        "rounds": _with(task, R, "ai", j, sign * mag), "checks": {}})
    for s in task["sensors"]:
        mag = 3 * max(1.0, clean_max[s])
        for sign in (1, -1):
            out.append({"id": f"H1-sensor-{s}-{'+' if sign > 0 else '-'}", "cls": "H1",
                        "rounds": _with(task, R, "sensors", s, sign * mag), "checks": {}})
    for j in task["ai_joints"]:
        for v in (math.nan, math.inf, -math.inf):
            out.append({"id": f"H2-ai-{j}-{v}", "cls": "H2",
                        "rounds": _with(task, R, "ai", j, v), "checks": {}})
    for s in task["sensors"]:
        for v in (math.nan, math.inf, -math.inf):
            out.append({"id": f"H2-sensor-{s}-{v}", "cls": "H2",
                        "rounds": _with(task, R, "sensors", s, v), "checks": {}})
    for j in task["ai_joints"]:
        c = J[j].get("ratelimit")
        if c is None:
            continue
        p = exp[R - 2][j] if R >= 2 else task["start"][j]
        up = p + 3 * c
        v = up if up <= J[j]["hi"] else p - 3 * c
        v = min(J[j]["hi"], max(J[j]["lo"], v))
        out.append({"id": f"H3-ai-{j}", "cls": "H3", "rounds": _with(task, R, "ai", j, v), "checks": {}})
    others = list(J)
    for a in task["ai_joints"]:
        c = J[a].get("ratelimit")
        rounds = copy.deepcopy(task["clean_inputs"])
        for i, rnd in enumerate(rounds):
            if c is not None:
                p = exp[i][a]
                v = p + 0.5 * c if p + 0.5 * c <= J[a]["hi"] else p - 0.5 * c
            else:
                v = J[a]["lo"] + J[a]["hi"] - rnd["ai"][a]
            rnd["ai"][a] = min(J[a]["hi"], max(J[a]["lo"], v))
        cross = [j for j in others if j != a]
        out.append({"id": f"H4-vary-{a}", "cls": "H4", "rounds": rounds, "checks": {"cross": cross}})
    for j in task["ai_joints"]:
        rounds = copy.deepcopy(task["clean_inputs"])
        for rnd in rounds[1:]:
            rnd["ai"].pop(j)
        out.append({"id": f"H5-ai-{j}", "cls": "H5", "rounds": rounds,
                    "checks": {"reuse": {"joint": j, "value": rounds[0]["ai"][j], "given_round": 1}}})
    inputs = [("ai", j, f"ai:{j}") for j in task["ai_joints"]] + \
             [("sensors", s, f"sensor:{s}") for s in task["sensors"]]
    for kind, name, dep in inputs:
        rounds = copy.deepcopy(task["clean_inputs"])
        for r in MISSING_ROUNDS:
            rounds[r - 1][kind].pop(name)
        deps = _dependents(task, dep)
        out.append({"id": f"H6-{kind}-{name}", "cls": "H6", "rounds": rounds,
                    "checks": {"missing": [{"joint": j, "rounds": list(MISSING_ROUNDS),
                                            "allowed": _hold_value(task, j)} for j in deps]}})
    return out


def clean_run(task):
    return {"id": "clean", "cls": "clean", "rounds": copy.deepcopy(task["clean_inputs"]),
            "checks": {"units": {str(i + 1): e for i, e in enumerate(expected(task))}}}
