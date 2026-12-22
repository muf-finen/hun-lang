#!/usr/bin/env python3
"""Time HUN's keep-out check at the edge of its work budget (D102).

For three zone counts on the arm6 test arm, find the smallest `step` that
still compiles (so the allowed move needs close to the full budget), then
time the longest allowed move (j1 swinging through 6 rad with the arm
upright, which is clear of every zone, so every pose is checked).

    python3 -I budget_bench.py <keepout-harness> <arm6 program.hun>
"""
import os
import platform
import subprocess
import sys

H, BASE = sys.argv[1], open(sys.argv[2]).read()


def line(prog, key):
    i = prog.index(f"  {key}:")
    return prog[i:prog.index("\n", i)]


def variant(keepout=None, keepin="-1.5m..1.5m -1.5m..1.5m -0.5m..2.0m"):
    # The keep-in floor is lowered so that a coarse step's margin does not
    # make the box touch the base.
    p = BASE if keepout is None else BASE.replace(line(BASE, "keepout"), "  keepout: " + keepout)
    p = p.replace(line(BASE, "keepin"), "  keepin: " + keepin)
    # j1 may sweep its whole range in one round; the others barely move.
    p = p.replace(line(p, "ratelimits"), "  ratelimits: j1: 6.0rad, j2: 0.001rad, j3: 0.001rad, j4: 0.001rad, j5: 0.001rad, j6: 0.001rad")
    return p


def run(args, prog):
    open("/tmp/budget.hun", "w").write(prog)
    return subprocess.run([H] + args, capture_output=True, text=True)


def cpu():
    try:
        for l in open("/proc/cpuinfo"):
            if l.startswith("model name"):
                return l.split(":", 1)[1].strip()
    except OSError:
        pass
    return platform.processor() or "unknown"


rustc = subprocess.run(["rustc", "--version"], capture_output=True, text=True).stdout.strip()
print(f"platform: {platform.system()} {platform.release()} {platform.machine()}; cpu {cpu()}; {os.cpu_count()} logical cores; {rustc}; load {' '.join(f'{x:.2f}' for x in os.getloadavg()) if hasattr(os, 'getloadavg') else 'n/a'}")
print("Times are for this machine only. The budget is a count of work units, not a time.")

MOVE = "/tmp/budget-move.txt"
open(MOVE, "w").write("-3.0 0.0 0.0 0.0 0.0 0.0 | 3.0 0.0 0.0 0.0 0.0 0.0 # swing\n")
configs = [
    ("1 keep-out box + keep-in", variant("table 0.3m..1.2m -1.0m..1.0m -0.5m..0.1m")),
    ("3 keep-out boxes + keep-in", variant()),
    ("20 keep-out boxes + keep-in", variant(", ".join(f"b{i} {5 + i}.0m..{5.5 + i}m -0.5m..0.5m 0.0m..0.5m" for i in range(20)),
                                            "-30.0m..30.0m -30.0m..30.0m -0.1m..2.0m")),
]
for name, prog in configs:
    lo, hi = 0.0005, 0.05  # lo fails the budget, hi passes
    for _ in range(40):
        mid = (lo + hi) / 2
        ok = run(["eval", "/tmp/budget.hun", MOVE], prog.replace("step 0.01m", f"step {mid:.7f}m")).returncode == 0
        lo, hi = (lo, mid) if ok else (mid, hi)
    prog = prog.replace("step 0.01m", f"step {hi:.7f}m")
    v = run(["eval", "/tmp/budget.hun", MOVE], prog).stdout.strip()
    w = run(["work", "/tmp/budget.hun", MOVE], prog).stdout.strip()
    b = run(["bench", "/tmp/budget.hun", MOVE, "500"], prog).stdout.strip()
    print(f"{name}: smallest step that fits the budget {hi:.5f} m ({w}); the 6 rad swing is {v.split('#')[0].strip()}; {b}")
