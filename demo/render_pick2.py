"""Render the pick2 demo storyboard (demo/pick2_sheet.png).

Runs the guarded HUN chain of demo/mujoco_pick2.py on that file's own physics
model (weld grasp ON after the pinch, disclosed in that file and on the sheet),
records the joint positions, then draws them with demo/sim_visuals.py. The
drawing happens after the run and on a separate model, so it cannot change it.

    cargo build --release
    .venv\\Scripts\\python demo\\render_pick2.py

Setup, the website's copy and what is only drawn: demo/README.md.

Options:
    --out FILE        where to write the sheet (default demo/pick2_sheet.png)
    --compare DIR     also write the same states, from the first storyboard's
                      camera, in the old look, the new look, and as the bare
                      collision shapes the physics uses
"""
import argparse
import os

import mujoco
import numpy as np
from PIL import Image, ImageDraw

import mujoco_pick2 as demo
import sim_visuals as sv

SLICE = 0.01  # s between recorded points of the tip's path
GRIP = 0.03  # m per finger, as in the first storyboard


# ------------------------------------------------------------------- the run
def record():
    """The storyboard's run: every waypoint goes through HUN, only guarded
    values reach MuJoCo. Returns (model, [state, ...])."""
    model = mujoco.MjModel.from_xml_string(demo.MODEL_XML)
    data = mujoco.MjData(model)
    weld = int(model.equality("grasp_weld").id)
    data.eq_active[weld] = 0
    mujoco.mj_forward(model, data)
    cube, tip = model.body("cube").id, model.site("tip").id
    fingers = {model.body("finger_l").id, model.body("finger_r").id}
    tx = float(data.xpos[cube][0])
    joints = ("shoulder", "elbow", "grip")
    states, trail = [], [data.site_xpos[tip].copy()]
    hun = demo.HunSession(os.path.join(demo.ROOT, "examples", "mujoco_pick2.hun"))

    def move(shoulder, elbow, grip, seconds):
        v, _, _, _ = hun.step({"shoulder": shoulder, "elbow": elbow, "grip": grip}, joints=joints)
        for _ in range(int(round(seconds / SLICE))):  # step_to, in slices, to keep the tip's path
            demo.step_to(model, data, [v["shoulder"], v["elbow"], demo.grip_ctrl(v["grip"])], SLICE)
            trail.append(data.site_xpos[tip].copy())
        return v["shoulder"], v["elbow"]

    def snap(label):
        touch = []
        for c in data.contact[:data.ncon]:
            bodies = {int(model.geom_bodyid[c.geom1]), int(model.geom_bodyid[c.geom2])}
            if cube in bodies and bodies & fingers:
                touch.append((min(bodies & fingers), c.pos.copy()))
        states.append(dict(label=label, qpos=data.qpos.copy(), trail=np.array(trail), touch=touch,
                           cube=data.xpos[cube].copy(), weld=bool(data.eq_active[weld]),
                           floor=any({int(model.geom_bodyid[c.geom1]), int(model.geom_bodyid[c.geom2])} == {0, cube}
                                     for c in data.contact[:data.ncon])))
        trail[:] = trail[-1:]

    cur = move(*demo.ik(model, tx, 0.16, seed=(1.2, 0.8)), 0.0, 6.0)
    snap("HUN guard -> descend (friction contact, no weld yet)")
    move(*cur, GRIP, 2.0)
    data.eq_active[weld] = 1
    snap("tendon pinch done -> weld grasp ON (disclosed model)")
    for tz in (0.20, 0.26):
        cur = move(*demo.ik(model, tx, tz, seed=cur), GRIP, 3.0)
        snap(f"lift tz={tz:.2f} cube_z={float(data.xpos[cube][2]):.3f}")
    hun.close()
    return model, states


# ------------------------------------------------------------------- the look
# Parts that lie outside the physics shapes. test_sim_pictures.py measures the
# parts and fails if this list, the sheet or the docs leave one out.
ONLY_DRAWN = ("base plate", "column", "fork", "joint covers", "hubs", "collars", "bolts", "gripper housing", "finger carriers")


def visual_spec():
    """The demo's model with visual parts added.

    Drawn at the size of the physics shape: base, link tubes, fingers and
    workpiece (edges chamfered). One gap: the upper arm's physics shape is one
    capsule from joint to joint, while the drawn tube ends at the elbow fork,
    so up to 16 mm of that shape shows as the open space between the plates.
    Not in the physics at all: every part named in ONLY_DRAWN.
    """
    spec = mujoco.MjSpec.from_string(demo.MODEL_XML)
    b = sv.Builder(spec)
    b.surroundings()
    base, upper, fore = (spec.body(n) for n in ("base", "shoulder_link", "elbow_link"))
    cyl, box = sv.cylinder, sv.box

    # base: collision box is +-(0.06, 0.06, 0.10); the shoulder axis is at z=0.25
    b.part(base, "base", "housing", sv.extrude(sv.rounded_rect(0.06, 0.06, 0.008), -0.088, 0.10, chamfer=0.003))
    b.part(base, "base plate", "aluminium", sv.extrude(sv.rounded_rect(0.088, 0.088, 0.012), -0.0995, -0.088))
    b.part(base, "column", "aluminium", cyl(0.053, 0.10, 0.108))
    b.part(base, "bolt", "bolt", *[sv.cylinder(0.006, -0.088, -0.082, segments=18).at((x, y, 0))
                           for x in (-0.073, 0.073) for y in (-0.073, 0.073)],
           sv.bolts(0.047, 10, 0.108, axis="z", head=0.0028))
    b.part(base, "column", "paint", sv.lathe([(0, 0.108), (0.040, 0.108), (0.040, 0.128), (0.050, 0.146), (0.052, 0.150),
                                              (0.052, 0.168), (0.050, 0.170), (0, 0.170)]))
    b.part(base, "fork", "paint", sv.lever(0.040, 0.160, 0.041, 0.25, 0.038, 0.052),
           sv.lever(0.040, 0.160, 0.041, 0.25, -0.052, -0.038))
    b.joint_covers(base, 0.25, 0.041, 0.052)

    b.link(upper, 0.4, tube=0.030, hub=0.036, hub_half=0.0365, fork=(0.035, 0.0365, 0.048))
    b.link(fore, 0.296, tube=0.025, hub=0.032, hub_half=0.0345)

    # gripper, on the forearm: ends at z=0.368 because the workpiece may come
    # as close as 0.373 when it is lifted; the nose is the end of the capsule
    b.part(fore, "gripper housing", "housing", sv.extrude(sv.rounded_rect(0.033, 0.074, 0.007), 0.306, 0.360, chamfer=0.0025))
    b.part(fore, "gripper housing", "aluminium", cyl(0.031, 0.296, 0.306))
    b.part(fore, "bolt", "bolt", sv.bolts(0.028, 8, 0.296, axis="z", head=0.0022, sign=-1))
    b.part(fore, "gripper housing", "steel", *[box((0.0035, 0.071, 0.004), (x, 0, 0.364), 0.0008) for x in (-0.017, 0.017)])
    arc = [(0.025 * np.cos(t), 0.4 + 0.025 * np.sin(t)) for t in np.linspace(0, np.pi / 2, 14)]
    b.part(fore, "nose", "rubber", sv.lathe([(0, 0.359), (0.025, 0.359)] + arc))

    for name, inward in (("finger_l", 1), ("finger_r", -1)):
        f = spec.body(name)
        # collision box +-(0.012, 0.012, 0.06) at z=0.06: metal + 3 mm pad fill it
        b.part(f, "finger", "aluminium", box((0.012, 0.0105, 0.06), (0, -0.0015 * inward, 0.06), 0.0012))
        b.part(f, "finger carrier", "aluminium", box((0.024, 0.009, 0.016), (0, -0.003 * inward, -0.0155), 0.0015))
        b.part(f, "finger", "rubber", box((0.0112, 0.0016, 0.032), (0, 0.0104 * inward, 0.086), 0.0004))
        face = -0.012 * inward
        b.part(f, "bolt", "bolt", *[sv.cylinder(0.0028, *sorted((face, face - 0.0018 * inward)), axis="y", chamfer=0.0004,
                                        segments=14).at((x, 0, -0.0155)) for x in (-0.016, 0.016)])

    b.part(spec.body("cube"), "workpiece", "workpiece", box((0.035, 0.035, 0.035), chamfer=0.002))
    return spec, b


# ------------------------------------------------------------------ the sheet
CAMERA = sv.camera((0.20, 0, 0.315), 1.56, 136, -13)
CAPTIONS = ("1  Descend", "2  Pinch", "3  Lift", "4  Lift")


def stage_for(state, collision=False):
    spec, b = visual_spec()
    if not collision:
        for _, p in state["touch"]:
            b.ball(p, 0.0045, "contact", "contact")
    s = sv.Stage(spec, fovy=30, collision=collision)
    s.show(state["qpos"])
    return s


def panel(i, state, w, h):
    with stage_for(state) as stage:
        im, px = stage.shoot(CAMERA, w, h)
        # one panel names the drawn-only parts; the look is the same in all four
        parts = [] if i else [(what, at, px(stage.find(what.removesuffix("s"), body))) for what, body, at in (
            ("joint covers", "base", (158, 190)), ("fork", "base", (158, 270)), ("column", "base", (158, 350)),
            ("base plate", "base", (158, 590)), ("gripper housing", "elbow_link", (668, 440)), ("finger carriers", "finger_l", (340, 590)))]
    dr = ImageDraw.Draw(im)
    for what, at, tip in parts:
        sv.callout(dr, tip, at, what, sv.INK["muted"], 20)
    cube = state["cube"]
    if np.ptp(state["trail"], axis=0).max() > 0.005:
        sv.trace(dr, px, state["trail"], sv.INK["accepted"])
    x = 668
    sv.callout(dr, px(cube + (0.02, 0, -0.03)), (x, h - 60), f"workpiece  z = {cube[2]:.3f} m", sv.INK["workpiece"], 20)
    sides = len({f for f, _ in state["touch"]})
    if sides:
        p = max((q for _, q in state["touch"]), key=lambda q: px(q)[0])
        sv.callout(dr, px(p), (x, h - 230), f"contact: {sides} of 2 fingers", sv.INK["contact"], 20)
    return im


def sheet(states, path):
    w, h, head, gap, foot = 940, 640, 74, 20, 128
    out = Image.new("RGB", (2 * w + 3 * gap, 2 * (h + head) + 3 * gap + foot), sv.INK["paper"])
    dr = ImageDraw.Draw(out)
    for i, s in enumerate(states):
        x, y = gap + (i % 2) * (w + gap), gap + (i // 2) * (h + head + gap)
        dr.text((x, y + 2), CAPTIONS[i], font=sv.font(28, True), fill=sv.INK["text"])
        dr.text((x, y + 39), s["label"], font=sv.font(21), fill=sv.INK["muted"])
        tag = "grasp: weld constraint ON" if s["weld"] else "grasp: none yet"
        dr.text((x + w, y + 39), tag, font=sv.font(21, True), fill=sv.INK["text"], anchor="ra")
        out.paste(panel(i, s, w, h), (x, y + head))
    y = out.height - foot + 2
    sv.legend(dr, gap, y, [("line", sv.INK["accepted"], "gripper tip path since the last panel (accepted moves)"),
                           ("dot", sv.INK["contact"], "finger contact point"),
                           ("swatch", sv.INK["workpiece"], "workpiece, 70 mm cube"),
                           ("tag", sv.INK["muted"], "drawn only, not in the physics")], size=21)
    dr.text((gap, y + 38), f"Drawn only: {', '.join(ONLY_DRAWN)}. Not in the physics, and HUN does not check them for collisions.",
            font=sv.font(21, True), fill=sv.INK["text"])
    dr.text((gap, y + 70), "MuJoCo simulation, not hardware. In this demo HUN checks each joint's limits, not collisions. The physics "
            "uses one box or capsule per body (render_pick2.py --compare).", font=sv.font(20), fill=sv.INK["muted"])
    out.save(path, optimize=True)
    return out


# ------------------------------------------------------------- the comparison
def compare(model, states, folder):
    """Same states, same camera (MuJoCo's default for the physics model)."""
    os.makedirs(folder, exist_ok=True)
    cam, (w, h) = sv.default_camera(model), (560, 420)
    data = mujoco.MjData(model)
    old = mujoco.Renderer(model, height=h, width=w)
    rows = []
    for s in states:
        data.qpos[:] = s["qpos"]
        mujoco.mj_forward(model, data)
        old.update_scene(data)
        row = [Image.fromarray(old.render().copy())]
        for collision in (False, True):
            spec, _ = visual_spec()
            with sv.Stage(spec, collision=collision) as st:
                st.show(s["qpos"])
                row.append(st.shoot(cam, w, h)[0])
        rows.append(row)
    old.close()
    for k, name in enumerate(("old_look", "new_look", "collision_shapes")):
        im = Image.new("RGB", (2 * w, 2 * h))
        for i, row in enumerate(rows):
            im.paste(row[k], ((i % 2) * w, (i // 2) * h))
        im.save(os.path.join(folder, f"pick2_same_camera_{name}.png"))
    for name, collision in (("visual", False), ("collision", True)):
        with stage_for(states[2], collision) as st:
            im, _ = st.shoot(CAMERA, 940, 640)
        im.save(os.path.join(folder, f"pick2_{name}.png"))


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--out", default=os.path.join(demo.ROOT, "demo", "pick2_sheet.png"))
    ap.add_argument("--compare", metavar="DIR")
    a = ap.parse_args()
    model, states = record()
    sheet(states, a.out)
    print(f"wrote {a.out} frames={len(states)} cube_z=" + ",".join(f"{s['cube'][2]:.3f}" for s in states))
    if a.compare:
        compare(model, states, a.compare)
        print(f"wrote comparison pictures to {a.compare}")


if __name__ == "__main__":
    main()
