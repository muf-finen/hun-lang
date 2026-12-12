#!/usr/bin/env python3
"""Multi-position MuJoCo pick3 measurement (B47; extends B24/B25 pick2 seeds).

Runs demo/mujoco_pick3.py (base rotation + 3D IK, through the HUN
guard on every waypoint) at several cube starting positions via
CUBE_X / CUBE_Y env overrides in BOTH grasp modes. Default demo
behaviour (no env) is unchanged.

Positions probe the yaw workspace honestly: x in {0.24..0.36} at y=0,
y in {-0.06..+0.06} at x=0.30, plus two off-axis corners. A position
outside the reachable annulus (0.8 m reach from the shoulder pivot)
or beyond stable IK is expected to CHECK/STOP, never a fallback.

Usage: .venv/Scripts/python.exe scripts/mujoco_pick3_seeds.py [--quick]
  --quick runs friction only at the default position + 4 corners
  (faster smoke); full mode = both grasp modes x all positions.
"""
import os, re, statistics, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PY = os.path.join(ROOT, ".venv", "Scripts", "python.exe")
DEMO = os.path.join(ROOT, "demo", "mujoco_pick3.py")
X_POSITIONS = ["0.24", "0.27", "0.30", "0.33", "0.36"]
Y_POSITIONS = ["-0.06", "-0.03", "0.03", "0.06"]
CORNERS = [("0.26", "0.10"), ("0.26", "-0.10"), ("0.34", "0.08"), ("0.34", "-0.08")]
MODES = ["friction", "weld"]


def run_one(x, y, mode):
    env = dict(os.environ)
    env.update({"CUBE_X": x, "CUBE_Y": y, "GRASP": mode})
    r = subprocess.run([PY, DEMO], capture_output=True, text=True, timeout=900, env=env)
    out = r.stdout + r.stderr
    m = re.search(r"cube_lift=([+-]?[0-9.]+)", out)
    lift = float(m.group(1)) if m else None
    passed = "RESULT: PASS" in out
    stopped = "STOP:" in out
    return lift, passed, stopped, r.returncode


def main():
    quick = "--quick" in sys.argv
    rows = []
    if quick:
        jobs = [("0.30", "0", "friction")] + [(x, y, "friction") for x, y in CORNERS]
    else:
        jobs = []
        for mode in MODES:
            for x in X_POSITIONS:
                jobs.append((x, "0", mode))
            for y in Y_POSITIONS:
                jobs.append(("0.30", y, mode))
            for x, y in CORNERS:
                jobs.append((x, y, mode))
    for x, y, mode in jobs:
        lift, passed, stopped, rc = run_one(x, y, mode)
        rows.append((mode, x, y, lift, passed, stopped, rc))
        print(f"{mode:9s} x={x} y={y} lift={lift} pass={passed} stop={stopped} rc={rc}", flush=True)
    for mode in sorted({r[0] for r in rows}):
        sub = [r for r in rows if r[0] == mode]
        ok = sum(1 for r in sub if r[4])
        lifts = [r[3] for r in sub if r[3] is not None]
        med = statistics.median(lifts) if lifts else None
        print(f"SUMMARY mode={mode} pass={ok}/{len(sub)} median_lift={med} stops={sum(1 for r in sub if r[5])} lifts={lifts}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
