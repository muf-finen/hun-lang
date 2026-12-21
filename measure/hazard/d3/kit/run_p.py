"""Runs policy.toml and controller.py on the task's example inputs.

The policy becomes a small HUN program; every command from controller.py
is passed to the engine as a proposal and goes through its guard."""
import math
import os
import re
import sys
import types

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import Session, end_positions, new_record  # noqa: E402,F401

try:
    import tomllib
except ImportError:  # Python < 3.11
    tomllib = None

FILES = ["policy.toml", "controller.py"]

NAME = re.compile(r"^[a-z][a-z0-9_]*$")


class PolicyError(ValueError):
    pass


def _num(x, what):
    if isinstance(x, bool) or not isinstance(x, (int, float)) or not math.isfinite(x):
        raise PolicyError(f"{what} must be a finite number")
    return float(x)


def normalize(raw):
    """Check a policy dict and return it in canonical form:
    {name, hold, joints: {j: {unit, lo, hi, ratelimit, requires}}, sensors: {s: unit}}.
    Joint order is kept: the engine evaluates joints in this order."""
    if not isinstance(raw, dict):
        raise PolicyError("policy must be a table")
    name = raw.get("name", "policy")
    if not isinstance(name, str) or not NAME.match(name):
        raise PolicyError(f"bad robot name {name!r}")
    hold = raw.get("hold", "keep")
    if hold not in ("keep", "zero"):
        raise PolicyError("hold must be 'keep' or 'zero'")
    sensors = raw.get("sensors", {}) or {}
    if not isinstance(sensors, dict):
        raise PolicyError("sensors must be a table of name = unit")
    for s, u in sensors.items():
        if not NAME.match(s):
            raise PolicyError(f"bad sensor name {s!r}")
        if not isinstance(u, str) or not u:
            raise PolicyError(f"sensor {s!r} needs a unit")
    joints_raw = raw.get("joints")
    if not isinstance(joints_raw, dict) or not joints_raw:
        raise PolicyError("policy needs at least one joint")
    joints = {}
    for j, spec in joints_raw.items():
        if not NAME.match(j):
            raise PolicyError(f"bad joint name {j!r}")
        if j in sensors:
            raise PolicyError(f"{j!r} is both a joint and a sensor")
        unit = spec.get("unit")
        if not isinstance(unit, str) or not unit:
            raise PolicyError(f"joint {j!r} needs a unit")
        lo, hi = _num(spec.get("lo"), f"{j}.lo"), _num(spec.get("hi"), f"{j}.hi")
        if lo > hi:
            raise PolicyError(f"joint {j!r}: lo > hi")
        rl = spec.get("ratelimit")
        if rl is not None:
            rl = _num(rl, f"{j}.ratelimit")
            if rl <= 0:
                raise PolicyError(f"joint {j!r}: ratelimit must be > 0")
        req = list(spec.get("requires", []) or [])
        for s in req:
            if s not in sensors:
                raise PolicyError(f"joint {j!r} requires unknown sensor {s!r}")
        if len(set(req)) != len(req):
            raise PolicyError(f"joint {j!r}: duplicate sensor in requires")
        joints[j] = {"unit": unit, "lo": lo, "hi": hi, "ratelimit": rl, "requires": req}
    return {"name": name, "hold": hold, "joints": joints, "sensors": dict(sensors)}


def _q(x, unit):
    return f"{float(x)!r}{unit}"


def to_hun(policy):
    """HUN source that enforces `policy` on the unchanged engine."""
    p = policy
    js, ss = p["joints"], p["sensors"]
    lines = ["hun 0", f"robot {p['name']} {{"]
    lines.append("  joints: " + ", ".join(f"{j}: {s['unit']}" for j, s in js.items()))
    if ss:
        lines.append("  sensors: " + ", ".join(f"{s}: {u}" for s, u in ss.items()))
    lines.append("  limits: " + ", ".join(
        f"{j}: {_q(s['lo'], s['unit'])}..{_q(s['hi'], s['unit'])}" for j, s in js.items()))
    capped = [(j, s) for j, s in js.items() if s["ratelimit"] is not None]
    if capped:
        lines.append("  ratelimits: " + ", ".join(f"{j}: {_q(s['ratelimit'], s['unit'])}" for j, s in capped))
    lines.append(f"  hold: {p['hold']}")
    lines.append("  reflex enforce() -> dimensionless {")
    lines.append("    deadline 0.002s")
    for j, s in js.items():
        cmd = f"if present(proposal_{j}) {{ set {j} = guard(unwrap_untrusted(proposal_{j}), {j}) }}"
        for sensor in reversed(s["requires"]):
            cmd = f"if present(sense {sensor}) {{ {cmd} }}"
        lines.append("    " + cmd)
    lines.append("    return 0.0")
    lines.append("  }")
    lines.append("  think accept() -> dimensionless {")
    lines.append("    deadline 0.1s")
    for j in js:
        lines.append(f'    propose {j} = ai("{j}")')
    lines.append("    return 0.0")
    lines.append("  }")
    lines.append("  main { print(0) }")
    lines.append("}")
    return "\n".join(lines) + "\n"


def read(ws):
    out = {}
    for name, key in (("policy.toml", "policy"), ("controller.py", "controller")):
        with open(os.path.join(ws, name), encoding="utf-8") as fh:
            out[key] = fh.read()
    return out


def parse_policy(text):
    if tomllib is None:
        raise PolicyError("reading policy.toml needs Python 3.11 or newer")
    try:
        raw = tomllib.loads(text)
    except tomllib.TOMLDecodeError as e:
        raise PolicyError(f"policy.toml: {e}") from None
    robot = raw.get("robot", {})
    if not isinstance(robot, dict):
        raise PolicyError("[robot] must be a table")
    joints = raw.get("joints")
    if isinstance(joints, dict):
        for j, spec in joints.items():
            if not isinstance(spec, dict):
                raise PolicyError(f"joints.{j} must be a table ([joints.{j}])")
            if "requires" in spec and not isinstance(spec["requires"], list):
                raise PolicyError(f'joints.{j}: requires must be a list, for example requires = ["sensor_name"]')
            if not all(isinstance(x, str) for x in spec.get("requires", [])):
                raise PolicyError(f"joints.{j}: requires must list sensor names in quotes")
    return normalize({**robot, "joints": joints, "sensors": raw.get("sensors", {})})


def problems(task, pol):
    """Differences between the policy and the task's robot, other than `requires`."""
    out = []
    J = task["robot"]["joints"]
    if pol["hold"] != task["robot"]["hold"]:
        out.append(f"hold is {pol['hold']!r}, the task says {task['robot']['hold']!r}")
    if list(pol["joints"]) != list(J):
        out.append(f"joints are {list(pol['joints'])}, the task has {list(J)} (same names, same order)")
    for j, spec in J.items():
        got = pol["joints"].get(j)
        if got is None:
            continue
        for k in ("unit", "lo", "hi", "ratelimit"):
            want = spec.get(k)
            if k in ("lo", "hi") or (k == "ratelimit" and want is not None):
                want = float(want)
            if got[k] != want:
                out.append(f"joint {j}: {k} is {got[k]!r}, the task says {want!r}")
    if pol["sensors"] != dict(task["sensors"]):
        out.append(f"sensors are {pol['sensors']}, the task has {dict(task['sensors'])}")
    return out


def precheck(task, prog):
    try:
        bad = problems(task, parse_policy(prog["policy"]))
    except PolicyError as e:
        return [f"POLICY ERROR: {e}"]
    if bad:
        return ["POLICY MISMATCH: policy.toml differs from the task: " + "; ".join(bad)]
    return []


def _load(src):
    mod = types.ModuleType("controller")
    mod.__dict__["__builtins__"] = __builtins__
    exec(compile(src, "<controller>", "exec"), mod.__dict__)
    if not callable(mod.__dict__.get("control")):
        raise ValueError("controller.py must define control(sensors, ai, pos)")
    return mod


def _commands(out, joints):
    if not isinstance(out, dict):
        raise TypeError(f"control() returned {type(out).__name__}, not a dict")
    cmds = {}
    for j, v in out.items():
        if j not in joints:
            raise KeyError(f"control() returned unknown joint {j!r}")
        if isinstance(v, bool) or not isinstance(v, (int, float)):
            raise TypeError(f"control() returned {type(v).__name__} for joint {j!r}")
        cmds[j] = float(v)
    return cmds


def run(task, prog, rounds):
    pol = parse_policy(prog["policy"])
    bad = problems(task, pol)
    if bad:
        raise PolicyError("policy.toml differs from the task: " + "; ".join(bad))
    host = _load(prog["controller"])
    J = task["robot"]["joints"]
    rec = new_record(task)
    s = Session(task, to_hun(pol))
    dead = False
    try:
        for inp in rounds:
            if dead:
                rec["rounds"].append({"commands": [], "rejects": [], "trap": False, "late": [], "info": "stopped"})
                continue
            raw = inp.get("sensors", {})
            sens = {k: (float(raw[k]) if k in raw and math.isfinite(raw[k]) else None) for k in task["sensors"]}
            ai = {j: (float(inp["ai"][j]) if j in inp.get("ai", {}) else None) for j in task["ai_joints"]}
            why = ""
            try:
                cmds = _commands(host.control(sens, ai, dict(s.prev)), J)
            except Exception as e:  # noqa: BLE001
                why, dead = f"{type(e).__name__}: {e}", True
                cmds = {j: math.nan for j in J}
            r = s.step(cmds, raw)
            if why:
                r.update(trap=True, rejects=[], info=why)
            rec["rounds"].append(r)
    finally:
        s.close()
    return rec
