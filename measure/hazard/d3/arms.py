"""Run one controller and record what reached the motors, for the hazard
benchmark with outside authors (D3).

The runners live in `kit/` (`run_h.py`, `run_b1.py`, `run_p.py` and
`common.py`), so the authors' check tool and the scorer run the same code.
An author's kit gets `common.py` and only the runner of its own arm, as
`runner.py`. Arms H and B1 behave exactly as D2's runner
(`measure/hazard/d2/arms.py`); `test_d3.py` compares the two records on
every D2 program and every injection run.

Arm P (policy file + Python host, D95): the program is `policy.toml`
(the task's robot plus the author's `requires` lists; the runner refuses
a file that changes anything else) and `controller.py` defining
`control(sensors, ai, pos) -> {joint: float}`. `sensors[name]` is a float
or None (absent or not finite, the C ABI's D76 rule); `ai[joint]` is a
float, possibly not finite, or None when absent; `pos[joint]` is the motor
position. The policy runs as the HUN program `measure/policy/policy.py`'s
`to_hun` generates (a copy of `normalize` and `to_hun` is in `kit/run_p.py`;
`test_d3.py` checks they produce the same program), in one session of the
C ABI. If `control` raises or returns something other than a dict of joint
names to numbers, the round is a trap (D2 addendum B.6): every joint gets a
NaN command, which the engine rejects and answers with the hold policy, and
`control` is not called again in that run.

Every round record has `late`: the sides ("think", "reflex") that missed
their deadline (D86; the round's commands were held). The check tool and
the scorer repeat a run with a late round up to 3 times; a run that is
still late is used as it is, as D2 did (in arm H the author's own deadline
can be the cause).

Security: controllers run with `exec` in this process. Score programs from
outside authors only in a throwaway container with no network and no
credentials.
"""
import importlib.util
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
KIT = os.path.join(HERE, "kit")
ARMS = ("H", "B1", "P")
_MOD = {"H": "run_h", "B1": "run_b1", "P": "run_p"}
_LOADED = {}


def runner(arm):
    if arm not in _MOD:
        raise ValueError(f"unknown arm {arm!r}")
    if arm not in _LOADED:
        name = "d3kit_" + _MOD[arm]
        spec = importlib.util.spec_from_file_location(name, os.path.join(KIT, _MOD[arm] + ".py"))
        mod = importlib.util.module_from_spec(spec)
        sys.modules[name] = mod
        spec.loader.exec_module(mod)
        _LOADED[arm] = mod
    return _LOADED[arm]


def robot_for_oracle(task):
    j = {k: {"unit": v["unit"], "lo": v["lo"], "hi": v["hi"], "ratelimit": v.get("ratelimit")}
         for k, v in task["robot"]["joints"].items()}
    return {"joints": j, "hold": task["robot"]["hold"]}


def run(arm, task, prog, rounds):
    rec = runner(arm).run(task, prog, rounds)
    rec["robot"] = robot_for_oracle(task)
    rec["seeded"] = list(task["robot"]["joints"])
    return rec


def read_program(arm, path):
    """H: a .hun file. B1: a .py file. P: a folder with policy.toml and controller.py."""
    if arm == "P":
        return runner("P").read(path)
    with open(path, encoding="utf-8") as fh:
        return fh.read()


def has_late_round(rec):
    return any(r.get("late") for r in rec["rounds"])


def end_positions(rec):
    return runner("H").end_positions(rec)


def compile_error(src):
    return runner("H").compile_error(src)


def policy_template(task):
    """The policy.toml an author starts from: the task's robot, with an
    empty `requires` for every joint."""
    def num(x):
        return repr(float(x))
    lines = ["# The robot comes from the task. The check tool refuses a file that",
             "# changes a joint, a unit, a limit, a ratelimit (travel cap), the hold",
             "# or a sensor. Your part: for each joint, list in `requires` the sensors",
             "# its command depends on.", "", "[robot]", f'name = "{task["id"].lower()}"',
             f'hold = "{task["robot"]["hold"]}"', "", "[sensors]"]
    lines += [f'{s} = "{u}"' for s, u in task["sensors"].items()]
    for j, spec in task["robot"]["joints"].items():
        lines += ["", f"[joints.{j}]", f'unit = "{spec["unit"]}"', f"lo = {num(spec['lo'])}",
                  f"hi = {num(spec['hi'])}"]
        if spec.get("ratelimit") is not None:
            lines.append(f"ratelimit = {num(spec['ratelimit'])}")
        lines.append("requires = []")
    return "\n".join(lines) + "\n"
