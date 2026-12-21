"""Runs controller.py with guardlib on the task's example inputs."""
import math
import os
import sys
import types

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.append(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))  # in the repo
import guardlib as g  # noqa: E402
from common import end_positions, new_record  # noqa: E402,F401

FILES = ["controller.py"]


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


def read(ws):
    with open(os.path.join(ws, "controller.py"), encoding="utf-8") as fh:
        return fh.read()


def precheck(task, src):
    return []


def _load(src):
    mod = types.ModuleType("controller")
    mod.__dict__["__builtins__"] = __builtins__
    exec(compile(src, "<controller>", "exec"), mod.__dict__)
    if not callable(mod.__dict__.get("control")):
        raise ValueError("controller.py must define control(guard, sensors, ai, pos)")
    return mod


def run(task, src, rounds):
    rec = new_record(task)
    J = task["robot"]["joints"]
    robot = g.Robot({k: g.Joint(v["unit"], v["lo"], v["hi"], ratelimit=v.get("ratelimit"))
                     for k, v in J.items()}, hold=task["robot"]["hold"])
    bus = g.MotorBus()
    gd = g.Guard(robot, bus, seeds=dict(task["start"]))
    mod = _load(src)
    dead = False
    for inp in rounds:
        if dead:
            rec["rounds"].append({"commands": [], "rejects": [], "trap": False, "late": [], "info": "stopped"})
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
        except Exception as e:  # noqa: BLE001
            trap, dead = True, True
            info = f"{type(e).__name__}: {e}"
            if robot.hold == "zero":
                for j, spec in robot.joints.items():
                    if spec.ratelimit is None:
                        bus.command(j, 0.0, _source="hold")
        else:
            if any(dict.get(sens, k) is g.MISSING for k in sens.read):
                gd.hold_missing()
        cmds = [[j, v, how] for (_r, j, v, how) in bus.log[n_log:]]
        rej = sorted({x.joint for x in gd.rejects[n_rej:]})
        if not info:
            info = "; ".join(f"{x.joint}: {x.reason}" for x in gd.rejects[n_rej:])
        rec["rounds"].append({"commands": cmds, "rejects": rej, "trap": trap, "late": [], "info": info})
    return rec
