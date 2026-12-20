"""Prototype: a safety policy as data, enforced by HUN's existing engine.

A policy names the robot's joints (unit, limits, optional rate cap), its
sensors, the hold policy, and for each joint the sensors its command
depends on. The host computes every command itself, in any language, and
hands it to the engine; the engine decides what reaches the motors.

Two ways to enforce the same policy, so they can be compared:

    to_hun(policy)          HUN source for the existing engine. Every joint's
                            command arrives as a proposal and passes `guard`.
                            Through `hun_session_*` (include/hun.h) nothing
                            in the engine changes.
    GuardlibEngine(policy)  the same rules on top of measure/hazard/guardlib.py.

Policy semantics, per control round:
  1. A joint is commanded only if the host sent a value for it and every
     sensor it depends on is present (a NaN or infinite reading is absent,
     as D76 does at the C ABI).
  2. A command passes guard: finite, inside limits, inside the rate cap.
     A reject applies the hold policy to that joint.
  3. If any sensor that some joint depends on is absent, the hold policy
     applies to the whole robot after the round (SPEC sections 4 and 11).

What this mode cannot do: the engine cannot tell an AI value from a value
the host computed, so provenance, consume-once and the planner/reflex
split (SAFETY_CONTRACT S4 to S7) do not protect host code. Unit and
Missing mistakes in host code are not caught at compile time.

Python 3.11+, standard library only.
"""
import math
import os
import re
import sys

try:
    import tomllib
except ImportError:  # Python < 3.11
    tomllib = None

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "hazard"))
import guardlib as g  # noqa: E402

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


def load_toml(path):
    if tomllib is None:
        raise PolicyError("reading TOML needs Python 3.11+")
    with open(path, "rb") as f:
        raw = tomllib.load(f)
    robot = raw.get("robot", {})
    return normalize({**robot, "joints": raw.get("joints"), "sensors": raw.get("sensors", {})})


def from_d2_task(task):
    """A D2 hazard task as a policy: `depends` sensors become `requires`.
    `ai:` dependencies are dropped: in policy mode every command is the
    host's, and the engine cannot tell where it came from."""
    joints = {}
    for j, spec in task["robot"]["joints"].items():
        req = [d.split(":", 1)[1] for d in task["depends"].get(j, []) if d.startswith("sensor:")]
        joints[j] = {**spec, "requires": req}
    return normalize({"name": task["id"].lower(), "hold": task["robot"]["hold"],
                      "joints": joints, "sensors": task["sensors"]})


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


def required_sensors(policy):
    out = []
    for s in policy["joints"].values():
        for x in s["requires"]:
            if x not in out:
                out.append(x)
    return out


class GuardlibEngine:
    """The same policy on top of guardlib, for parity checks."""

    def __init__(self, policy, seeds):
        self.policy = policy
        robot = g.Robot({j: g.Joint(s["unit"], s["lo"], s["hi"], ratelimit=s["ratelimit"])
                         for j, s in policy["joints"].items()}, hold=policy["hold"])
        self.bus = g.MotorBus()
        self.guard = g.Guard(robot, self.bus, seeds=seeds)

    def step(self, commands, sensors):
        """commands: {joint: float}; sensors: {sensor: float}. Absent key =
        not sent. Returns the rejects of this round."""
        present = {s for s, v in sensors.items() if math.isfinite(v)}
        self.guard.begin_round()
        for j, s in self.policy["joints"].items():
            if j in commands and all(x in present for x in s["requires"]):
                self.guard.send(j, g.Quantity(commands[j], s["unit"]))
        if any(x not in present for x in required_sensors(self.policy)):
            self.guard.hold_missing()
        return [r for r in self.guard.rejects if r.round == self.bus.round]

    def motors(self):
        return dict(self.bus._pos)
