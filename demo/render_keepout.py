"""Render what HUN's keep-out check decides (demo/keepout_sheet.png).

The arm, the policy and the zones are the repo's own example,
examples/keepout/arm6.toml with arm6.urdf. Nothing about them is repeated here:
the joint chain is read from the URDF, the zones from the policy file, and every
decision on the picture comes from a HUN session running that policy.

Left: one swing whose start and end poses are both clear (scenario B of
measure/keepout/gen.py). Between them the arm would pass through the post, so
HUN refuses the round and the arm keeps its pose. Right: the same goal by a
detour, one accepted round at a time.

What HUN does not check here. The pedestal under the arm is drawn so that the
arm does not float, and is nowhere else: not in the URDF, not in the policy.
HUN would accept a move that drives the arm into it. The same goes for anything
else a real cell has and the policy does not name, so the picture shows a
keep-out check, not collision safety for the whole cell. The moves shown stay
clear of the pedestal; test_sim_pictures.py measures that. Nothing is simulated
either: the arm is drawn in the poses HUN commanded.

    cargo build --release
    .venv\\Scripts\\python demo\\render_keepout.py

Setup: demo/README.md.
"""
import argparse
import ctypes
import json
import os
import re
import subprocess
import tempfile
import tomllib

import mujoco
import numpy as np
from PIL import Image, ImageDraw

import mujoco_pick2 as demo
import sim_visuals as sv
from hun_motors import parse_exact

FOLDER = os.path.join(demo.ROOT, "examples", "keepout")
POLICY = os.path.join(FOLDER, "arm6.toml")
URDF = os.path.join(FOLDER, "arm6.urdf")
JOINTS = ("j1", "j2", "j3", "j4", "j5", "j6")
START, GOAL = (-0.45, 0.9, 0.9, 0.0, 0.0, 0.0), (0.45, 0.9, 0.9, 0.0, 0.0, 0.0)
FLOOR = -0.5  # the table zone's lowest z in the policy


def policy():
    with open(POLICY, "rb") as f:
        return tomllib.load(f)


# ----------------------------------------------------------------- decisions
def hun_build(root):
    """(program, library) of a release build under `root`, or None. The file
    names are those of Windows, Linux and macOS."""
    folder = os.path.join(root, "target", "release")
    found = [next((p for p in (os.path.join(folder, n) for n in names) if os.path.exists(p)), None)
             for names in (("hun-interp.exe", "hun-interp"), ("hun_interp.dll", "libhun_interp.so", "libhun_interp.dylib"))]
    return tuple(found) if all(found) else None


class PolicySession:
    """A HUN session on the example policy, starting from a known pose."""

    def __init__(self, start):
        build = hun_build(demo.ROOT)
        if build is None:
            raise SystemExit("STOP: HUN is not built; run: cargo build --release")
        exe, dll = build
        with tempfile.TemporaryDirectory() as d:
            out = os.path.join(d, "arm6.hun")
            subprocess.run([exe, "policy", "compile", POLICY, "-o", out], check=True, capture_output=True)
            with open(out, "rb") as f:
                self.source = f.read()
        lib = self.lib = ctypes.CDLL(dll)
        lib.hun_session_open.restype = lib.hun_session_step.restype = ctypes.c_void_p
        lib.hun_session_open.argtypes = [ctypes.c_char_p] * 3
        lib.hun_session_step.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_char_p]
        lib.hun_free_string.argtypes = lib.hun_session_close.argtypes = [ctypes.c_void_p]
        self.h = lib.hun_session_open(self.source, self._kv(start), None)
        if not self.h:
            raise SystemExit("STOP: HUN session open failed")

    @staticmethod
    def _kv(q):
        return ",".join(f"{j}={v!r}" for j, v in zip(JOINTS, q)).encode()

    def step(self, q):
        """Propose a pose. Returns (accepted, pose HUN commands, reason)."""
        p = self.lib.hun_session_step(self.h, self._kv(q), None)
        doc = json.loads(ctypes.cast(p, ctypes.c_char_p).value.decode())
        self.lib.hun_free_string(p)
        if doc["outcome"] not in ("ok", "reject"):
            raise SystemExit(f"STOP: HUN step outcome={doc['outcome']!r} trap={doc.get('trap')!r} error={doc.get('error')!r}")
        pose = tuple(parse_exact(doc, j, "rad") for j in JOINTS)
        return doc["outcome"] == "ok", pose, "; ".join(doc.get("reject_reasons") or [])

    def close(self):
        self.lib.hun_session_close(self.h)


def detour():
    """Raise the arm over the post, swing, lower it. HUN decides every round."""
    up = 0.4
    lift = [(START[0], START[1] - up * k / 4, *START[2:]) for k in range(1, 5)]
    swing = [(START[0] + (GOAL[0] - START[0]) * k / 3, START[1] - up, *START[2:]) for k in range(1, 4)]
    lower = [(GOAL[0], GOAL[1] - up * (1 - k / 4), *GOAL[2:]) for k in range(1, 4)] + [GOAL]
    return lift + swing + lower


def decide():
    s = PolicySession(START)
    ok, held, reason = s.step(GOAL)
    s.close()
    m = re.search(r"link ending at joint '(\w+)' within ([\d.]+) m of keepout '(\w+)' \(sample (\d+) of (\d+)\)", reason)
    if ok or not m:
        raise SystemExit(f"STOP: expected a keep-out refusal, got ok={ok} reason={reason!r}")
    at = int(m[4]) / int(m[5])
    s = PolicySession(START)
    rounds = [s.step(q) for q in detour()]
    s.close()
    return dict(held=held, reason=reason, zone=m[3], checked=float(m[2]), sample=(int(m[4]), int(m[5])),
                refused_at=tuple(a + (b - a) * at for a, b in zip(START, GOAL)),
                poses=[START] + [r[1] for r in rounds], accepted=[r[0] for r in rounds])


# ------------------------------------------------------------------- the look
def arm_spec():
    """The URDF's chain, with nothing added but what MuJoCo needs to load it."""
    spec = mujoco.MjSpec.from_file(URDF)
    spec.compiler.fusestatic = spec.compiler.discardvisual = False
    for body in spec.bodies[1:]:  # the URDF gives no masses; nothing here is simulated
        body.mass, body.inertia, body.explicitinertial = 1.0, [0.01, 0.01, 0.01], True
    return spec


def frames(model, q):
    """Origins of the chain's frames, base to tool, for a pose."""
    d = mujoco.MjData(model)
    d.qpos[:] = q
    mujoco.mj_kinematics(model, d)
    return np.array([d.body(n).xpos for n in ("base", "l1", "l2", "l3", "l4", "l5", "l6", "tool")])


def visual_spec():
    """The example arm with parts that stay inside the body HUN checks: 0.05 m
    around the line through the joints (test_sim_visuals.py measures it)."""
    spec = arm_spec()
    b = sv.Builder(spec)
    b.surroundings(FLOOR, size=1.7)
    base, l1, l2, l3, l4, l5, l6 = (spec.body(n) for n in ("base", "l1", "l2", "l3", "l4", "l5", "l6"))
    cyl, y = sv.cylinder, (0.030, 0.039)

    b.part(base, "arm", "aluminium", cyl(0.049, 0.0, 0.012), cyl(0.046, 0.286, 0.298))
    b.part(base, "arm", "paint", sv.lathe([(0, 0.012), (0.044, 0.012), (0.044, 0.05), (0.040, 0.07), (0.040, 0.286), (0, 0.286)]))
    b.part(base, "arm", "bolt", sv.bolts(0.0465, 8, 0.012, axis="z", head=0.0018, height=0.0015))
    b.part(l1, "arm", "paint", cyl(0.044, 0.0, 0.016), *[sv.lever(0.024, 0.026, 0.029, 0.05, *s) for s in ((y[0], y[1]), (-y[1], -y[0]))])
    b.joint_covers(l1, 0.05, 0.029, y[1], depth=0.005)
    b.link(l2, 0.40, tube=0.032, hub=0.030, hub_half=0.029, fork=(0.029, *y), cover=0.005)
    b.link(l3, 0.342, tube=0.029, hub=0.030, hub_half=0.029)
    b.part(l3, "arm", "aluminium", cyl(0.034, 0.336, 0.348))
    b.part(l4, "arm", "housing", cyl(0.040, 0.0, 0.014), *[sv.lever(0.022, 0.024, 0.027, 0.05, *s) for s in ((y[0], y[1]), (-y[1], -y[0]))])
    b.joint_covers(l4, 0.05, 0.028, y[1], depth=0.005)
    b.part(l5, "arm", "aluminium", cyl(0.027, -0.029, 0.029, "y"))
    b.part(l5, "arm", "paint", cyl(0.028, 0.018, 0.074))
    b.part(l6, "arm", "aluminium", cyl(0.032, -0.006, 0.006))
    b.part(l6, "arm", "bolt", sv.bolts(0.0275, 6, 0.006, axis="z", head=0.0018, height=0.0014))
    b.part(l6, "arm", "housing", cyl(0.023, 0.006, 0.058))
    b.part(l6, "arm", "steel", sv.lathe([(0, 0.058), (0.017, 0.058), (0.017, 0.066), (0.007, 0.080), (0.005, 0.10), (0, 0.10)]))

    w = spec.worldbody  # the pedestal: drawn only, unknown to the URDF, the policy and HUN
    b.part(w, "pedestal", "housing", sv.extrude(sv.rounded_rect(0.10, 0.10, 0.012), FLOOR + 0.015, -0.012, chamfer=0.003))
    b.part(w, "pedestal", "aluminium", sv.extrude(sv.rounded_rect(0.12, 0.12, 0.012), -0.012, -0.0005))
    b.part(w, "pedestal", "aluminium", sv.extrude(sv.rounded_rect(0.16, 0.16, 0.015), FLOOR, FLOOR + 0.015))
    return spec, b


def obstacles(b, zones):
    """Objects that fill their boxes (3 mm inside, so the box's faces show).
    The policy knows boxes only: the bench's open frame is not a gap to HUN."""
    w, gap = b.spec.worldbody, 0.003
    lo, hi = (np.array(zones["table"][k], float) + s for k, s in (("min", gap), ("max", -gap)))
    c, h = (lo + hi) / 2, (hi - lo) / 2
    b.part(w, "bench", "obstacle", sv.box((h[0], h[1], 0.022), (c[0], c[1], hi[2] - 0.022), 0.003))
    legs = [sv.box((0.03, 0.03, h[2] - 0.022), (x, y, c[2] - 0.022), 0.003)
            for x in (lo[0] + 0.05, hi[0] - 0.05) for y in (lo[1] + 0.05, c[1], hi[1] - 0.05)]
    rails = [sv.box((0.02, h[1] - 0.05, 0.03), (x, c[1], hi[2] - 0.075), 0.003) for x in (lo[0] + 0.05, hi[0] - 0.05)]
    b.part(w, "bench", "housing", *legs, *rails)
    lo, hi = (np.array(zones["post"][k], float) + s for k, s in (("min", gap), ("max", -gap)))
    c, h = (lo + hi) / 2, (hi - lo) / 2
    b.part(w, "post", "obstacle", sv.box((h[0] - 0.012, h[1] - 0.012, h[2]), c, 0.004), sv.box((h[0], h[1], 0.006), (c[0], c[1], lo[2] + 0.006), 0.001),
           sv.box((h[0] - 0.006, h[1] - 0.006, 0.006), (c[0], c[1], hi[2] - 0.006), 0.001))


# ------------------------------------------------------------------ the sheet
CAMERA = sv.camera((0.47, 0.0, 0.14), 3.45, 58, -22)


def sweep(model, poses, per=40):
    """Tool path of straight joint-space moves between poses."""
    out = []
    for a, b in zip(poses[:-1], poses[1:]):
        out += [frames(model, np.add(a, np.subtract(b, a) * k / per))[-1] for k in range(per)]
    return np.array(out + [frames(model, poses[-1])[-1]])


def panel(run, refused, w, h, checked_body=False):
    p = policy()
    chain = arm_spec().compile()
    spec, b = visual_spec()
    obstacles(b, p["keep_out"])
    for name, z in p["keep_out"].items():
        b.zone(name, z["min"], z["max"], edge=0.0035, front_only=name == "person")
    if refused:
        pose, path = run["held"], sweep(chain, [START, GOAL])
        f = frames(chain, run["refused_at"])
        for i in range(1, len(f) - 1):
            b.line(f[i], f[i + 1], run["checked"], "checked body", "body_model_hit")
    else:
        pose, path = run["poses"][-1], sweep(chain, run["poses"])
    if checked_body:
        f = frames(chain, pose)
        for i in range(len(f) - 1):
            b.line(f[i], f[i + 1], p["workspace"]["radius"], "nominal body", "body_model")
    with sv.Stage(spec, fovy=30) as st:
        st.show(pose)
        im, px = st.shoot(CAMERA, w, h)
        pedestal = px(st.find("pedestal"))
    dr = ImageDraw.Draw(im)
    if refused:
        sv.trace(dr, px, path, sv.INK["rejected"], dash=True)
    else:
        sv.trace(dr, px, path, sv.INK["accepted"], marks=[frames(chain, q)[-1] for q in run["poses"]])
    return im, px, chain, pedestal


def sheet(run, path):
    w, h, head, gap, foot = 940, 700, 104, 20, 162
    out = Image.new("RGB", (2 * w + 3 * gap, h + head + gap * 2 + foot), sv.INK["paper"])
    dr = ImageDraw.Draw(out)
    n, zones = len(run["accepted"]), policy()["keep_out"]
    if not all(run["accepted"]):
        raise SystemExit(f"STOP: HUN refused a detour round: {run['accepted']}")
    k, m = run["sample"]
    heads = ((True, "Rejected", f"One round, straight swing to the goal. Start and end poses are clear, the way between is not.",
              f"HUN: keep-out '{run['zone']}' at sample {k} of {m}. No joint commanded, the arm holds."),
             (False, "Accepted", "Same start, same goal, over the post instead.",
              f"HUN: {n} of {n} rounds accepted. The arm is at the goal."))
    for i, (refused, title, line1, line2) in enumerate(heads):
        x, ink = gap + i * (w + gap), sv.INK["rejected" if refused else "accepted"]
        dr.text((x, gap), title, font=sv.font(30, True), fill=ink)
        dr.text((x, gap + 40), line1, font=sv.font(20), fill=sv.INK["muted"])
        dr.text((x, gap + 68), line2, font=sv.font(20, True), fill=sv.INK["text"])
        im, px, chain, pedestal = panel(run, refused, w, h)
        d = ImageDraw.Draw(im)
        post, table, person = (zones[z] for z in ("post", "table", "person"))
        sv.callout(d, px(post["max"]), (w - 250, 40), "keep-out: post", sv.INK["keepout"], 19)
        sv.callout(d, px((table["max"][0], table["min"][1] + 0.45, table["max"][2])), (w - 250, h - 56), "keep-out: table", sv.INK["keepout"], 19)
        sv.callout(d, px((-0.55, person["min"][1], 0.55)), (30, 40), "keep-out: person", sv.INK["keepout"], 19)
        sv.callout(d, pedestal, (30, h - 56), "pedestal: not checked by HUN", sv.INK["muted"], 19)
        if refused:
            f = frames(chain, run["refused_at"])
            sv.callout(d, px(f[4]), (w - 420, 110), "checked body where HUN refused", sv.INK["rejected"], 19)
        out.paste(im, (x, gap + head))
    y = out.height - foot + 2
    nominal = policy()["workspace"]["radius"]
    sv.legend(dr, gap, y, [("box", sv.INK["keepout"], "keep-out zone (policy)"), ("dash", sv.INK["rejected"], "refused path, not moved"),
                           ("line", sv.INK["accepted"], "accepted path, a dot per round"),
                           ("box", sv.INK["rejected"], "arm body HUN checks "
                            f"during a move: {run['checked']:g} m ({nominal:g} m nominal body + {run['checked'] - nominal:.2g} m margin)")], size=20, gap=22)
    dr.text((gap, y + 38), "HUN does not check the arm against the pedestal. The pedestal is drawn only: it is not in the URDF or "
            "the policy, so HUN would accept a move into it.", font=sv.font(21, True), fill=sv.INK["text"])
    dr.text((gap, y + 70), "For collisions, HUN checks the arm model against the boxes in the policy only. This is not collision safety "
            "for the whole cell. The keep-in box is checked but not drawn.", font=sv.font(20), fill=sv.INK["muted"])
    dr.text((gap, y + 98), "Made-up arm, examples/keepout, drawn inside its 0.05 m nominal body in the poses HUN commanded; no physics is "
            "run. Bench and post are drawn to fill their boxes.", font=sv.font(20), fill=sv.INK["muted"])
    out.save(path, optimize=True)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--out", default=os.path.join(demo.ROOT, "demo", "keepout_sheet.png"))
    ap.add_argument("--checked-body", metavar="FILE", help="also draw the arm inside the capsules HUN checks")
    a = ap.parse_args()
    run = decide()
    sheet(run, a.out)
    print(f"wrote {a.out}\nstraight swing: REJECTED, {run['reason']}\ndetour: {sum(run['accepted'])} of {len(run['accepted'])} rounds accepted")
    if a.checked_body:
        panel(run, False, 940, 700, checked_body=True)[0].save(a.checked_body)


if __name__ == "__main__":
    main()
