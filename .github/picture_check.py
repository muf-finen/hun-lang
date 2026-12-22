"""TEMPORARY, not for main: draw both sheets on this machine and compare them
with the committed ones. Prints what drew them, and leaves each script's full
output and a difference picture (8 times amplified) next to it. Exit 1 if a sheet was not
drawn, has another size, or is far from the committed picture."""
import os
import re
import subprocess
import sys

import numpy as np
from PIL import Image

root, out = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
os.makedirs(out, exist_ok=True)
SHEETS = (("render_pick2.py", "pick2_sheet.png", ((20, 94, 940, 640), (980, 94, 940, 640), (20, 828, 940, 640), (980, 828, 940, 640)), "cube_z=0.035,0.035,0.184,0.240"),
          ("render_keepout.py", "keepout_sheet.png", ((20, 124, 940, 700), (980, 124, 940, 700)), "detour: 11 of 11 rounds accepted"))
bad = 0
for script, name, panels, must in SHEETS:
    log = os.path.join(out, script + ".log")
    with open(log, "w") as f:
        try:
            code = subprocess.run([sys.executable, os.path.join(root, "demo", script), "--out", os.path.join(out, name)],
                                  stdout=f, stderr=subprocess.STDOUT, timeout=180).returncode
        except subprocess.TimeoutExpired:
            code = "none, stopped after 180 s"
    with open(log, errors="replace") as f:
        said = f.read()
    print(f"== {script}: exit {code}")
    print("\n".join("   " + x for x in said.splitlines() if re.search(r"backend: |^\[|wrote|REJECTED|detour|Error|STOP|rror:|terminat|assert", x)))
    if code != 0 or must not in said:
        print("\n".join("   | " + x for x in said.splitlines()[-15:]))
        bad += 1
        continue
    a, b = (np.asarray(Image.open(f).convert("RGB")).astype(int) for f in (os.path.join(out, name), os.path.join(root, "demo", name)))
    if a.shape != b.shape:
        print(f"   size {a.shape}, committed {b.shape}")
        bad += 1
        continue
    d = np.abs(a - b).max(2)
    Image.fromarray(np.minimum(d * 8, 255).astype(np.uint8)).save(os.path.join(out, "difference_" + name))
    for x, y, w, h in panels:
        q, mean, spread = d[y:y + h, x:x + w], np.abs(a - b)[y:y + h, x:x + w].mean(), a[y:y + h, x:x + w].std()
        ok = mean < 6 and spread > 15  # 15: not one flat colour
        bad += not ok
        print(f"   picture at {x},{y}: mean difference {mean:.2f} of 255, {100 * (q > 24).mean():.2f}% of pixels differ by more than 24, max {q.max()}{'' if ok else '  <-- too far'}")
print("picture_check", "FAIL" if bad else "PASS")
sys.exit(bool(bad))
