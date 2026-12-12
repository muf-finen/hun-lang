"""Render the pick2 demo storyboard (demo/pick2_sheet.png).

Re-runs the guarded HUN chain exactly like demo/mujoco_pick2.py (weld grasp
ON after pinch, disclosed in that file) and captures frames via MuJoCo
offscreen rendering + Pillow. Regenerate after any model change:

    .venv\\Scripts\\python demo\\render_pick2.py
"""
import os
import numpy as np
import mujoco
from PIL import Image, ImageDraw

_src = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "mujoco_pick2.py")).read().split('if __name__')[0]
g = {"__file__": os.path.abspath(os.path.join(os.path.dirname(__file__), "mujoco_pick2.py"))}
exec(_src, g)

model = mujoco.MjModel.from_xml_string(g["MODEL_XML"])
data = mujoco.MjData(model)
exe = g["EXE_CANDIDATES"][0]
hun = os.path.join(g["ROOT"], "examples", "mujoco_pick2.hun")
cube_id = model.body("cube").id
eq_id = int(model.equality("grasp_weld").id)
data.eq_active[eq_id] = 0
mujoco.mj_forward(model, data)
cube0 = data.xpos[cube_id].copy()
tx = float(cube0[0])
renderer = mujoco.Renderer(model, height=420, width=560)


def step(ctrl, seconds):
    data.ctrl[:] = ctrl
    for _ in range(int(seconds / model.opt.timestep)):
        mujoco.mj_step(model, data)


def snap(label):
    renderer.update_scene(data)
    im = Image.fromarray(renderer.render().copy())
    dr = ImageDraw.Draw(im)
    dr.rectangle([0, 0, 560, 22], fill=(15, 15, 15))
    dr.text((8, 5), label, fill=(255, 255, 255))
    return im


frames = []
a1, a2 = g["ik"](model, tx, 0.16, seed=(1.2, 0.8))
v, rc, _, _ = g["run_hun"](exe, hun, {"shoulder": a1, "elbow": a2, "grip": 0.0})
step([v["shoulder"], v["elbow"], 0.0], 6.0)
cur = (v["shoulder"], v["elbow"])
frames.append(snap("HUN guard -> descend (friction contact, no weld yet)"))

v, rc, _, _ = g["run_hun"](exe, hun, {"shoulder": cur[0], "elbow": cur[1], "grip": 0.03})
step([v["shoulder"], v["elbow"], g["grip_ctrl"](0.03)], 2.0)
data.eq_active[eq_id] = 1
frames.append(snap("tendon pinch done -> weld grasp ON (disclosed model)"))

for tz in (0.20, 0.26, 0.30):
    n1, n2 = g["ik"](model, tx, tz, seed=cur)
    v, rc, _, _ = g["run_hun"](exe, hun, {"shoulder": n1, "elbow": n2, "grip": 0.03})
    step([v["shoulder"], v["elbow"], g["grip_ctrl"](0.03)], 3.0)
    cur = (v["shoulder"], v["elbow"])
    frames.append(snap(f"lift tz={tz} cube_z={float(data.xpos[cube_id][2]):.3f}"))

sheet = Image.new("RGB", (560 * 2, 442 * 2), "white")
for i, im in enumerate(frames):
    sheet.paste(im, ((i % 2) * 560, (i // 2) * 442))
out = os.path.join(g["ROOT"], "demo", "pick2_sheet.png")
sheet.save(out)
c = data.xpos[cube_id]
print(f"wrote {out} frames={len(frames)} final_cube_z={float(c[2]):.3f} lift={float(c[2]-cube0[2]):+.3f}")
