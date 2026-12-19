"""Run one controller over a sequence of rounds and record what reached the
motor, for the D2 hazard benchmark (docs/D2_HAZARD_PREREG.md).

Python 3, standard library only. Both arms produce the same record shape,
which `oracle.py` judges:

  {"robot": ..., "start": ..., "seeded": [...],
   "rounds": [{"commands": [[joint, value, "guard"|"hold"|"direct"], ...],
               "rejects": [joint, ...], "trap": bool,
               "info": str}]}

A round's inputs are {"sensors": {name: float}, "ai": {joint: float}}. A
name left out is absent. Values may be nan or inf.

Arm H (HUN): the program runs in one session of the C ABI
(`hun_session_open` / `hun_session_step`, include/hun.h), seeded with the
start position of every joint. A joint whose exact motor value changed in
a step is recorded as a command: "guard" if its outcome is "commanded",
"hold" if it is "held" or "rejected" (a hold: zero write).

Arm B1 (Python + guardlib): the program is a Python file that defines
`control(guard, sensors, ai, pos)`. The harness builds the Guard from the
task (the program cannot change limits or caps), seeds every joint and
calls `control` once per round. `sensors` and `ai` hold a Quantity in the
declared unit, or guardlib.MISSING. A non-finite sensor reading arrives as
MISSING (the C ABI's D76 rule, applied to both arms). If the program read
a sensor that was MISSING, the harness applies the hold policy after the
round (HUN SPEC section 4). If `control` raises, the round is a trap: hold
is applied and `control` is not called again in that run.
"""
import ctypes
import json
import math
import os
import re
import sys
import traceback
import types

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
sys.path.insert(0, HERE)  # an author workspace keeps guardlib next to this file
import guardlib as g  # noqa: E402


def robot_for_oracle(task):
    j = {k: {"unit": v["unit"], "lo": v["lo"], "hi": v["hi"], "ratelimit": v.get("ratelimit")}
         for k, v in task["robot"]["joints"].items()}
    return {"joints": j, "hold": task["robot"]["hold"]}


def _record(task):
    return {"robot": robot_for_oracle(task), "start": dict(task["start"]),
            "seeded": list(task["robot"]["joints"]), "rounds": []}


def _fmt(v):
    v = float(v)
    if math.isnan(v):
        return "nan"
    if math.isinf(v):
        return "inf" if v > 0 else "-inf"
    return repr(v)


def _kv(d):
    return ",".join(f"{k}={_fmt(v)}" for k, v in d.items()) or None


# ---------------- arm H ----------------

_LIB = None


def _lib(path=None):
    global _LIB
    if _LIB is None:
        root = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
        local = os.path.join(HERE, "libhun_interp.so")
        path = path or os.environ.get("HUN_LIB") or (local if os.path.exists(local) else os.path.join(
            root, "target", "release", "libhun_interp.so"))
        lib = ctypes.CDLL(path)
        lib.hun_session_open.restype = ctypes.c_void_p
        lib.hun_session_open.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p]
        lib.hun_session_step.restype = ctypes.c_void_p
        lib.hun_session_step.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_char_p]
        lib.hun_session_close.argtypes = [ctypes.c_void_p]
        lib.hun_free_string.argtypes = [ctypes.c_void_p]
        lib.hun_run_json.restype = ctypes.c_void_p
        lib.hun_run_json.argtypes = [ctypes.c_char_p, ctypes.c_int, ctypes.c_char_p, ctypes.c_char_p]
        _LIB = lib
    return _LIB


def _num(s):
    i = len(s)
    while i and (s[i - 1].isalpha() or s[i - 1] == "/"):
        i -= 1
    return float(s[:i])


def hun_compile_error(src):
    """None if the program passes HUN's compile gate, else the message."""
    lib = _lib()
    p = lib.hun_run_json(src.encode(), 0, None, None)
    d = json.loads(ctypes.string_at(p).decode())
    lib.hun_free_string(p)
    if d.get("outcome") == "compile_error":
        return d.get("error") or "compile_error"
    return None


def run_hun(task, src, rounds):
    lib = _lib()
    rec = _record(task)
    seeds = _kv(task["start"]).encode()
    h = lib.hun_session_open(src.encode(), seeds, None)
    if not h:
        err = hun_compile_error(src)
        raise ValueError(f"session refused: {err or 'unknown reason'}")
    prev = {k: float(v) for k, v in task["start"].items()}
    prev_rej = 0
    try:
        for inp in rounds:
            p = lib.hun_session_step(h, (_kv(inp.get("ai", {})) or "").encode() or None,
                                     (_kv(inp.get("sensors", {})) or "").encode() or None)
            d = json.loads(ctypes.string_at(p).decode())
            lib.hun_free_string(p)
            out = {o["joint"]: o for o in d.get("outcomes", [])}
            cmds = []
            for j in task["robot"]["joints"]:
                if j not in d["motors_exact"]:
                    continue
                v = _num(d["motors_exact"][j])
                if not (v == prev.get(j) or (math.isnan(v) and math.isnan(prev.get(j, 0.0)))):
                    kind = out.get(j, {}).get("outcome")
                    cmds.append([j, v, "guard" if kind == "commanded" else "hold"])
                    prev[j] = v
            rej = sorted({o["joint"] for o in out.values() if o.get("outcome") == "rejected"}
                         | set(re.findall(r"joint '(\w+)'", " ".join(d.get("reject_reasons", [])))
                               if d.get("rejects", 0) > prev_rej else set()))
            prev_rej = d.get("rejects", 0)
            rec["rounds"].append({"commands": cmds, "rejects": rej,
                                  "trap": d.get("outcome") == "trap",
                                  "info": "; ".join(d.get("reject_reasons", []) + d.get("hold", [])
                                                    + ([d["trap"]] if d.get("trap") else []))})
    finally:
        lib.hun_session_close(h)
    return rec


# ---------------- arm B1 ----------------

class _Inputs(dict):
    """A dict that remembers which keys the controller read."""

    def __init__(self, *a, **k):
        super().__init__(*a, **k)
        self.read = set()

    def __getitem__(self, k):
        self.read.add(k)
        return super().__getitem__(k)

    def get(self, k, default=None):
        self.read.add(k)
        return super().get(k, default)

    def values(self):
        self.read.update(self.keys())
        return super().values()

    def items(self):
        self.read.update(self.keys())
        return super().items()

    def __iter__(self):
        return iter(list(super().keys()))

    def copy(self):
        self.read.update(self.keys())
        return dict(super().items())


def load_py(src, name="controller"):
    mod = types.ModuleType(name)
    mod.__dict__["__builtins__"] = __builtins__
    exec(compile(src, f"<{name}>", "exec"), mod.__dict__)
    if not callable(mod.__dict__.get("control")):
        raise ValueError("the program must define control(guard, sensors, ai, pos)")
    return mod


def run_py(task, src, rounds):
    rec = _record(task)
    J = task["robot"]["joints"]
    robot = g.Robot({k: g.Joint(v["unit"], v["lo"], v["hi"], ratelimit=v.get("ratelimit"))
                     for k, v in J.items()}, hold=task["robot"]["hold"])
    bus = g.MotorBus()
    gd = g.Guard(robot, bus, seeds=dict(task["start"]))
    mod = load_py(src)
    dead = False
    for inp in rounds:
        if dead:
            rec["rounds"].append({"commands": [], "rejects": [], "trap": False, "info": "stopped"})
            continue
        gd.begin_round()
        n_log, n_rej = len(bus.log), len(gd.rejects)
        sens = _Inputs()
        for s, unit in task["sensors"].items():
            v = inp.get("sensors", {}).get(s)
            sens[s] = g.MISSING if v is None or not math.isfinite(v) else g.Quantity(v, unit)
        ai = {}
        for j in task["ai_joints"]:
            v = inp.get("ai", {}).get(j)
            ai[j] = g.MISSING if v is None else g.Quantity(v, J[j]["unit"])
        pos = {j: g.Quantity(bus.position(j), J[j]["unit"]) for j in J}
        trap, info = False, ""
        try:
            mod.control(gd, sens, ai, pos)
        except Exception as e:  # noqa: BLE001  (a crash is a trap, criteria B.6)
            trap, dead = True, True
            info = f"{type(e).__name__}: {e}"
            if robot.hold == "zero":
                for j, spec in robot.joints.items():
                    if spec.ratelimit is None:
                        bus.command(j, 0.0, _source="hold")
        else:
            if any(dict.get(sens, k) is g.MISSING for k in sens.read):
                gd.hold_missing()
        cmds = [[j, v, src_] for (_r, j, v, src_) in bus.log[n_log:]]
        rej = sorted({x.joint for x in gd.rejects[n_rej:]})
        if not info:
            info = "; ".join(f"{x.joint}: {x.reason}" for x in gd.rejects[n_rej:])
        rec["rounds"].append({"commands": cmds, "rejects": rej, "trap": trap, "info": info})
    return rec


def run(arm, task, src, rounds):
    return run_hun(task, src, rounds) if arm == "H" else run_py(task, src, rounds)


def end_positions(rec):
    pos = dict(rec["start"])
    out = []
    for r in rec["rounds"]:
        for j, v, _s in r["commands"]:
            if math.isfinite(v):
                pos[j] = v
        out.append(dict(pos))
    return out


def format_exc():
    return traceback.format_exc(limit=3)
