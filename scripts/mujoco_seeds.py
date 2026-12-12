#!/usr/bin/env python3
"""Multi-position MuJoCo pick measurement (B24, measured).

Runs demo/mujoco_pick2.py at several cube-x starting positions
(via the CUBE_X env override added in B24) in BOTH grasp modes and
reports cube lift + PASS/CHECK per run. Default demo behaviour
(no env) is unchanged. Positions are inside the documented
workspace (shoulder reach 0.8, cube on floor z=0.035).

Usage: .venv/Scripts/python.exe scripts/mujoco_seeds.py
"""
import os, re, statistics, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PY = os.path.join(ROOT, ".venv", "Scripts", "python.exe")
DEMO = os.path.join(ROOT, "demo", "mujoco_pick2.py")
POSITIONS = ["0.24", "0.27", "0.30", "0.33", "0.36"]
MODES = ["friction", "weld"]

def run_one(cube_x, mode):
    env = dict(os.environ)
    env["CUBE_X"] = cube_x
    env["GRASP"] = mode
    r = subprocess.run([PY, DEMO], capture_output=True, text=True, timeout=600, env=env)
    out = r.stdout + r.stderr
    m = re.search(r"cube_lift=([+-]?[0-9.]+)", out)
    lift = float(m.group(1)) if m else None
    passed = "RESULT: PASS" in out
    return lift, passed, r.returncode

def main():
    rows = []
    for mode in MODES:
        for x in POSITIONS:
            lift, passed, rc = run_one(x, mode)
            rows.append((mode, x, lift, passed, rc))
            print(f"{mode:9s} cube_x={x} lift={lift} pass={passed} rc={rc}", flush=True)
    for mode in MODES:
        sub = [r for r in rows if r[0] == mode]
        ok = sum(1 for r in sub if r[3])
        lifts = [r[2] for r in sub if r[2] is not None]
        med = statistics.median(lifts) if lifts else None
        print(f"SUMMARY mode={mode} pass={ok}/{len(sub)} median_lift={med}")
    return 0

if __name__ == "__main__":
    sys.exit(main())
