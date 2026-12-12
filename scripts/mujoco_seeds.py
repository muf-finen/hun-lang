#!/usr/bin/env python3
"""Multi-position MuJoCo pick measurement (B24 X-axis, B25 Y-axis).

Runs demo/mujoco_pick2.py at several cube starting positions via
CUBE_X / CUBE_Y env overrides in BOTH grasp modes. Default demo
behaviour (no env) is unchanged.

The arm is planar 2-joint (hinge axis Y, no base rotation), so
cube_y != 0 is outside the motion plane by construction: those
runs are negative controls — expected CHECK/no-lift (or an honest
fail-closed STOP from the bridge), never a Python-side fallback.

Usage: .venv/Scripts/python.exe scripts/mujoco_seeds.py [--y-only]
"""
import os, re, statistics, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PY = os.path.join(ROOT, ".venv", "Scripts", "python.exe")
DEMO = os.path.join(ROOT, "demo", "mujoco_pick2.py")
POSITIONS = ["0.24", "0.27", "0.30", "0.33", "0.36"]
Y_POSITIONS = ["-0.06", "-0.03", "0.03", "0.06"]
MODES = ["friction", "weld"]

def run_one(env_extra, mode):
    env = dict(os.environ)
    env.update(env_extra)
    env["GRASP"] = mode
    r = subprocess.run([PY, DEMO], capture_output=True, text=True, timeout=600, env=env)
    out = r.stdout + r.stderr
    m = re.search(r"cube_lift=([+-]?[0-9.]+)", out)
    lift = float(m.group(1)) if m else None
    passed = "RESULT: PASS" in out
    stopped = "STOP:" in out
    return lift, passed, stopped, r.returncode

def main():
    y_only = "--y-only" in sys.argv
    rows = []
    if not y_only:
        for mode in MODES:
            for x in POSITIONS:
                lift, passed, stopped, rc = run_one({"CUBE_X": x, "CUBE_Y": "0"}, mode)
                rows.append((mode, f"x={x} y=0", lift, passed, stopped, rc))
                print(f"{mode:9s} x={x} lift={lift} pass={passed} stop={stopped} rc={rc}", flush=True)
    for mode in MODES:
        for y in Y_POSITIONS:
            lift, passed, stopped, rc = run_one({"CUBE_X": "0.30", "CUBE_Y": y}, mode)
            rows.append((mode, f"x=0.30 y={y}", lift, passed, stopped, rc))
            print(f"{mode:9s} y={y} lift={lift} pass={passed} stop={stopped} rc={rc}", flush=True)
    for mode in MODES:
        for label, filt in (("x(y=0)", lambda r: r[1].endswith("y=0")), ("y(x=0.30)", lambda r: not r[1].endswith("y=0"))):
            sub = [r for r in rows if r[0] == mode and filt(r)]
            if not sub:
                continue
            ok = sum(1 for r in sub if r[3])
            lifts = [r[2] for r in sub if r[2] is not None]
            med = statistics.median(lifts) if lifts else None
            print(f"SUMMARY mode={mode} axis={label} pass={ok}/{len(sub)} median_lift={med} stops={sum(1 for r in sub if r[4])}")
    return 0

if __name__ == "__main__":
    sys.exit(main())
