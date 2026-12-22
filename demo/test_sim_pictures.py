"""What reaches the renderer must be what the simulation and HUN produced.

The whole drawing code runs here, unchanged, with only the graphics card
replaced: `Capture` keeps every model, pose and camera the renderer is given,
and every label drawn on top. Each test compares that with a source of its own:
a second run of the demo's physics, a second HUN client, the policy file read
again, and the reference evaluator of measure/keepout. No GPU is needed.

What this does not check: what the renderer does with what it is given (colours,
light, shadows, the Filament backend itself). Look at the pictures for that.

Run: python -m unittest discover -s demo -p "test_*.py"
"""
import contextlib
import ctypes
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import types
import unittest
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
try:
    import mujoco
    import numpy as np
    from PIL import Image, ImageDraw
    import mujoco_pick2 as demo
    import render_keepout as keepout
    import render_pick2 as pick2
    import sim_visuals as sv
except ModuleNotFoundError as e:
    raise unittest.SkipTest(f"needs {e.name}")

sys.path.insert(0, os.path.join(demo.ROOT, "measure", "keepout"))
import ref_eval  # noqa: E402

BUILT = keepout.hun_build(demo.ROOT) is not None
MESH = mujoco.mjtGeom.mjGEOM_MESH


# --------------------------------------------------------------- the capture
class Shot:
    """One picture: what the renderer was given, and what was drawn over it."""


class Capture(contextlib.AbstractContextManager):
    def __enter__(self):
        self.shots, self.texts, self.pastes, self.stack = [], [], [], contextlib.ExitStack()
        cap = self

        class ModelScene:
            def __init__(self, _context, model, scene):
                self.model, self.scene, self._renderables = model, scene, mock.MagicMock()
                self._lights = self._scene = self._resources = None
                self._renderables.set_options.side_effect = lambda opt: setattr(self, "groups", opt.geomgroup.copy())
                cap.current = self

            def update(self, data):
                self.sent = {k: getattr(data, k).copy() for k in ("qpos", "xpos", "xmat", "geom_xpos", "geom_xmat")}

            def get_renderable(self, *_):
                return mock.MagicMock()

        class Renderer:
            def __init__(self, _context):
                pass

            def scene(self, _name):
                return mock.MagicMock()

            def target(self, _name, pixels):
                self.pixels = pixels

            def render(self, views):
                s, c = Shot(), cap.current
                s.model, s.groups, s.labels, s.paths, s.image, s.gl = c.model, c.groups, [], [], None, views[0]["camera"]
                for k, v in c.sent.items():
                    setattr(s, k, v)
                cap.shots.append(s)

        def callout(draw, tip, at, text, *a, **k):
            cap.shots[-1].image = draw._image
            cap.shots[-1].labels.append((text, tuple(tip)))
            return real_callout(draw, tip, at, text, *a, **k)

        def trace(draw, px, points, color, *a, **k):
            cap.shots[-1].image = draw._image
            cap.shots[-1].paths.append((np.array(points), color))
            return real_trace(draw, px, points, color, *a, **k)

        def text(draw, xy, words, *a, **k):
            cap.texts.append((tuple(xy), words))
            return real_text(draw, xy, words, *a, **k)

        def paste(image, im, box=None, mask=None):
            if isinstance(im, Image.Image):
                cap.pastes.append((im, box))
            return real_paste(image, im, box, mask)

        real_callout, real_trace, real_text, real_paste = sv.callout, sv.trace, ImageDraw.ImageDraw.text, Image.Image.paste
        backend = types.SimpleNamespace(
            model_scene=types.SimpleNamespace(ModelScene=ModelScene),
            renderer=types.SimpleNamespace(Renderer=Renderer, View=lambda **k: k))
        mjrf = mock.MagicMock()
        for p in (mock.patch.dict(sys.modules, {"mujoco.mjrf": mjrf, "mujoco.rendering.filament": backend}),
                  mock.patch.object(mujoco, "mjrf", mjrf, create=True), mock.patch.object(sv, "_context", None),
                  mock.patch.object(sv, "callout", callout), mock.patch.object(sv, "trace", trace),
                  mock.patch.object(ImageDraw.ImageDraw, "text", text), mock.patch.object(Image.Image, "paste", paste)):
            self.stack.enter_context(p)
        return self

    def __exit__(self, *exc):
        return self.stack.__exit__(*exc)

    def words(self):
        return [w for _, w in self.texts]


def drawn(shot):
    """(component, body name, world triangles) of each mesh part shown."""
    m = shot.model
    for g in range(m.ngeom):
        if m.geom_type[g] == MESH and shot.groups[m.geom_group[g]]:
            k = m.geom_dataid[g]
            v = m.mesh_vert[m.mesh_vertadr[k]:m.mesh_vertadr[k] + m.mesh_vertnum[k]]
            f = m.mesh_face[m.mesh_faceadr[k]:m.mesh_faceadr[k] + m.mesh_facenum[k]]
            world = v @ shot.geom_xmat[g].reshape(3, 3).T + shot.geom_xpos[g]
            yield m.geom(g).name.split("#")[0], m.body(m.geom_bodyid[g]).name, world[f]


def marks(shot, component):
    """(end, end, radius) of each capsule mark, (lo, hi) of each box mark."""
    m, caps, boxes = shot.model, [], []
    for g in range(m.ngeom):
        if m.geom(g).name.split("#")[0] != component or not shot.groups[m.geom_group[g]]:
            continue
        p, r, s = shot.geom_xpos[g], shot.geom_xmat[g].reshape(3, 3), m.geom_size[g]
        if m.geom_type[g] == mujoco.mjtGeom.mjGEOM_CAPSULE:
            caps.append((p - r[:, 2] * s[1], p + r[:, 2] * s[1], s[0]))
        elif m.geom_type[g] == mujoco.mjtGeom.mjGEOM_BOX:
            boxes.append((p - s, p + s))
    return caps, boxes


def project(shot, points):
    """World points to pixels: a pinhole written here, not sim_visuals'."""
    gl, (w, h) = shot.gl, shot.image.size
    d = np.atleast_2d(points) - np.array(gl.pos)
    right = np.cross(gl.forward, gl.up)
    k = (h / 2) / (gl.frustum_top / gl.frustum_near)
    z = d @ np.array(gl.forward)
    return np.stack([w / 2 + k * (d @ right) / z, h / 2 - k * (d @ np.array(gl.up)) / z], 1)


def corners(lo, hi):
    return np.array([[(lo, hi)[(i >> k) & 1][k] for k in range(3)] for i in range(8)])


class Picture(unittest.TestCase):
    def assertPointsAt(self, shot, tip, candidates, what):
        """`tip` lies in the outline box of one of the point sets, as projected."""
        for p in candidates:
            q = project(shot, p)
            if np.all(tip >= q.min(0) - 1.5) and np.all(tip <= q.max(0) + 1.5):
                return
        self.fail(f"the label {what!r} at {tip} does not point at it")

    def assertShows(self, shot, tip, what):
        """What the picture shows at `tip` (to 2 px) is the part `what`: the
        first drawn surface a ray from the camera meets there."""
        gl, (w, h) = shot.gl, shot.image.size
        fwd, up = np.array(gl.forward), np.array(gl.up)
        k = (h / 2) / (gl.frustum_top / gl.frustum_near)
        parts = [(name, tri) for name, _, tri in drawn(shot)]
        tri = np.concatenate([t for _, t in parts])
        owner = np.repeat([n for n, _ in parts], [len(t) for _, t in parts])
        a, e1, e2 = tri[:, 0], tri[:, 1] - tri[:, 0], tri[:, 2] - tri[:, 0]
        s, seen = np.array(gl.pos) - a, set()
        for dx, dy in ((0, 0), (2, 0), (-2, 0), (0, 2), (0, -2)):
            ray = fwd + np.cross(fwd, up) * (tip[0] + dx - w / 2) / k - up * (tip[1] + dy - h / 2) / k
            p, q = np.cross(ray, e2), np.cross(s, e1)
            det = np.einsum("ij,ij->i", e1, p)
            with np.errstate(divide="ignore", invalid="ignore"):
                u, v, t = np.einsum("ij,ij->i", s, p) / det, q @ ray / det, np.einsum("ij,ij->i", e2, q) / det
                hit = np.flatnonzero((u >= 0) & (v >= 0) & (u + v <= 1) & (t > 0))
            if len(hit):
                seen.add(owner[hit[np.argmin(t[hit])]])
        self.assertIn(what, seen, f"the label {what!r} at {tip} points at something else")

    def assertPathDrawn(self, shot, world, color, least=0.9):
        """The path's own points are inked (or its white outline) in the picture."""
        q = np.round(project(shot, world)).astype(int)
        w, h = shot.image.size
        q = q[(q[:, 0] >= 0) & (q[:, 0] < w) & (q[:, 1] >= 0) & (q[:, 1] < h)]
        px = np.asarray(shot.image)[q[:, 1], q[:, 0]].astype(int)
        inked = np.all(np.abs(px - color) < 40, 1) | np.all(px > 215, 1)
        self.assertGreater(len(q), 5)
        self.assertGreater(inked.mean(), least, "the path is not drawn where it was")
        self.assertGreater(np.all(np.abs(px - color) < 40, 1).mean(), 0.4, "the path is not in its colour")


# --------------------------------------------------------------- the pick run
def reference_pick():
    """The storyboard's run again, straight from the demo's own functions."""
    m = mujoco.MjModel.from_xml_string(demo.MODEL_XML)
    d = mujoco.MjData(m)
    weld, cube = m.equality("grasp_weld").id, m.body("cube").id
    d.eq_active[weld] = 0
    mujoco.mj_forward(m, d)
    hun = demo.HunSession(os.path.join(demo.ROOT, "examples", "mujoco_pick2.hun"))
    states, tip = [], [d.site("tip").xpos.copy()]

    def go(shoulder, elbow, grip, seconds):
        v = hun.step(dict(shoulder=shoulder, elbow=elbow, grip=grip), joints=("shoulder", "elbow", "grip"))[0]
        for _ in range(round(seconds / 0.1)):
            demo.step_to(m, d, [v["shoulder"], v["elbow"], demo.grip_ctrl(v["grip"])], 0.1)
            tip.append(d.site("tip").xpos.copy())
        fingers = {}
        for c in d.contact[:d.ncon]:
            names = {m.body(m.geom_bodyid[g]).name for g in (c.geom1, c.geom2)}
            if "cube" in names and names & {"finger_l", "finger_r"}:
                fingers.setdefault((names - {"cube"}).pop(), []).append(c.pos.copy())
        states.append(types.SimpleNamespace(qpos=d.qpos.copy(), cube_z=d.xpos[cube][2], fingers=fingers, tip=np.array(tip)))
        tip[:] = tip[-1:]
        return v["shoulder"], v["elbow"]

    pose = go(*demo.ik(m, 0.30, 0.16, seed=(1.2, 0.8)), 0.0, 6.0)
    go(*pose, 0.03, 2.0)
    d.eq_active[weld] = 1
    for tz in (0.20, 0.26):
        pose = go(*demo.ik(m, 0.30, tz, seed=pose), 0.03, 3.0)
    hun.close()
    return states


@unittest.skipUnless(BUILT, "HUN is not built")
class PickPicture(Picture):
    @classmethod
    def setUpClass(cls):
        cls.physics = mujoco.MjModel.from_xml_string(demo.MODEL_XML)
        cls.ref = reference_pick()
        with Capture() as cls.seen, tempfile.TemporaryDirectory() as d:
            pick2.sheet(pick2.record()[1], os.path.join(d, "sheet.bmp"))
        cls.shots = cls.seen.shots

    def posed(self, i):
        d = mujoco.MjData(self.physics)
        d.qpos[:] = self.ref[i].qpos
        mujoco.mj_forward(self.physics, d)
        return d

    def test_each_panel_shows_the_pose_the_simulation_reached(self):
        self.assertEqual(len(self.shots), 4)
        for i, s in enumerate(self.shots):
            d = self.posed(i)
            np.testing.assert_allclose(s.xpos, d.xpos, atol=1e-12)
            np.testing.assert_allclose(s.xmat, d.xmat, atol=1e-12)

    def test_only_values_the_guard_returned_reach_the_motors(self):
        """A stand-in guard returns values other than those proposed."""
        given, sent = [], []

        class Guard:
            def __init__(self, _path):
                pass

            def step(self, ai, joints):
                given.append({k: v * 0.9 + 0.01 for k, v in ai.items()})
                return dict(given[-1]), 0, "", ""

            def close(self):
                pass

        def step_to(_model, _data, ctrl, _seconds):
            if not sent or sent[-1] != list(ctrl):
                sent.append(list(ctrl))

        with mock.patch.object(demo, "HunSession", Guard), mock.patch.object(demo, "step_to", step_to):
            pick2.record()
        self.assertEqual(len(given), 4)
        self.assertEqual(sent, [[v["shoulder"], v["elbow"], 2 * v["grip"]] for v in given])

    def test_the_numbers_on_the_sheet_are_the_simulations(self):
        words = " | ".join(self.seen.words())
        self.assertEqual(re.findall(r"cube_z=([\d.]+)", words), [f"{r.cube_z:.3f}" for r in self.ref[2:]])
        for r, s in zip(self.ref, self.shots):
            labels = " | ".join(t for t, _ in s.labels)
            self.assertEqual(re.findall(r"workpiece +z = ([\d.]+) m", labels), [f"{r.cube_z:.3f}"])
            self.assertEqual(re.findall(r"contact: (\d) of 2", labels), [str(len(r.fingers))] if r.fingers else [])

    def test_base_and_arm_tubes_have_the_size_the_physics_uses(self):
        """Slices across the drawn part, against the demo's own model."""
        s, d, m = self.shots[0], self.posed(0), self.physics

        def reach(body, z):
            """Largest |x|, |y| and radius of what is drawn on `body` at height z."""
            b = m.body(body).id
            t = (np.concatenate([t for _, on, t in drawn(s) if on == body]) - d.xpos[b]) @ d.xmat[b].reshape(3, 3)
            pts = []
            for i, j in ((0, 1), (1, 2), (2, 0)):
                p, q = t[:, i], t[:, j]
                hit = (p[:, 2] - z) * (q[:, 2] - z) < 0
                p, q = p[hit], q[hit]
                pts.append(p + (q - p) * ((z - p[:, 2]) / (q[:, 2] - p[:, 2]))[:, None])
            pts = np.concatenate(pts)
            return np.abs(pts[:, 0]).max(), np.abs(pts[:, 1]).max(), np.hypot(pts[:, 0], pts[:, 1]).max()

        size = {m.body(m.geom_bodyid[g]).name: m.geom_size[g] for g in range(m.ngeom)}
        for z in np.linspace(-0.07, 0.09, 9) + 1e-5:
            np.testing.assert_allclose(reach("base", z)[:2], size["base"][:2], atol=1e-4, err_msg=f"base at {z}")
        for body in ("shoulder_link", "elbow_link"):
            for z in np.linspace(0.07, 0.28, 9) + 1e-5:
                self.assertAlmostEqual(reach(body, z)[2], size[body][0], delta=1e-4, msg=f"{body} at {z}")

    def test_joint_covers_sit_on_the_joints_and_in_proportion(self):
        """A cover is coaxial with a hinge and at most half again as wide as the
        thicker link that meets there. Every hinge has one."""
        m, covered = self.physics, set()
        radius = {m.body(m.geom_bodyid[g]).name: m.geom_size[g][0] for g in range(m.ngeom)}
        for i, s in enumerate(self.shots):
            d = self.posed(i)
            for body, joint, links in (("base", "shoulder", ("shoulder_link",)), ("shoulder_link", "elbow", ("shoulder_link", "elbow_link"))):
                j = m.joint(joint).id
                for name, on, tri in drawn(s):
                    if name != "joint cover" or on != body:
                        continue
                    covered.add((i, joint))
                    v = tri.reshape(-1, 3) - d.xanchor[j]
                    v = v - np.outer(v @ d.xaxis[j], d.xaxis[j])  # across the hinge
                    np.testing.assert_allclose((v.min(0) + v.max(0)) / 2, 0, atol=6e-4, err_msg=f"{joint} cover off its axis")
                    self.assertLessEqual(np.linalg.norm(v, axis=1).max(), 1.5 * max(radius[x] for x in links), f"{joint} cover too wide")
        self.assertEqual(len(covered), 2 * len(self.shots))

    def outside_the_physics(self):
        """Components with a surface more than 0.5 mm outside the physics shape
        of their body. Distance to a convex shape is largest at a corner of the
        triangle, so the corners are enough."""
        m, s, d, out = self.physics, self.shots[0], self.posed(0), set()
        for name, body, tri in drawn(s):
            g = next(g for g in range(m.ngeom) if m.body(m.geom_bodyid[g]).name == body)
            p, size = (tri.reshape(-1, 3) - d.geom_xpos[g]) @ d.geom_xmat[g].reshape(3, 3), m.geom_size[g]
            if m.geom_type[g] == mujoco.mjtGeom.mjGEOM_BOX:
                far = np.linalg.norm(np.maximum(np.abs(p) - size, 0), axis=1)
            else:
                far = np.linalg.norm(p - np.clip(p[:, 2:], -size[1], size[1]) * [0, 0, 1], axis=1) - size[0]
            if far.max() > 0.0005:
                out.add(name)
        return out

    def test_the_sheet_and_the_docs_name_every_part_that_is_only_drawn(self):
        """Measured, then read: no part outside the physics goes unnamed, and
        none is named that is not."""
        only_drawn = self.outside_the_physics()
        self.assertGreater(len(only_drawn), 5)
        line = [re.match(r"Drawn only: ([^.]*)\. (.*)", w) for w in self.seen.words()]
        line = [x for x in line if x]
        self.assertEqual(len(line), 1)
        self.assertEqual({w.removesuffix("s") for w in line[0][1].split(", ")}, only_drawn)
        self.assertRegex(line[0][2], "Not in the physics.*HUN does not check them")
        for doc in ("demo/README.md", "docs/index.html"):
            with open(os.path.join(demo.ROOT, doc), encoding="utf-8") as f:
                said = f.read().lower()
            for part in only_drawn:
                self.assertRegex(said, rf"\b{part}s?\b", doc)

    def test_labels_point_at_what_they_name(self):
        named = set()
        for r, s in zip(self.ref, self.shots):
            for words, tip in s.labels:
                what = words.split("  ")[0].split(":")[0]
                if what == "contact":
                    shown = [[p] for ps in r.fingers.values() for p in ps]
                else:
                    shown = [t.reshape(-1, 3) for name, _, t in drawn(s) if name == what.removesuffix("s")]
                self.assertPointsAt(s, tip, shown, words)
                if what not in ("contact", "workpiece"):
                    self.assertShows(s, tip, what.removesuffix("s"))
                named.add(what.removesuffix("s"))
        big = {"base plate", "column", "fork", "joint cover", "gripper housing", "finger carrier"}
        self.assertLessEqual(big, named, "a large drawn-only part has no label in the picture")

    def test_the_path_is_the_tips_own(self):
        for i in (0, 2, 3):
            (points, color), = self.shots[i].paths
            for p in self.ref[i].tip:  # the reference has every tenth point
                self.assertLess(np.linalg.norm(points - p, axis=1).min(), 1e-9)
            np.testing.assert_allclose(points[[0, -1]], self.ref[i].tip[[0, -1]], atol=1e-12)
            self.assertPathDrawn(self.shots[i], np.concatenate(
                [np.linspace(a, b, 5) for a, b in zip(points[:-1], points[1:])]), color)


# ---------------------------------------------------------- the keep-out run
def ask_hun(policy, start, poses):
    """A second HUN client: compile `policy`, start at `start`, propose each
    pose in turn. Returns the engine's own JSON documents."""
    exe, library = keepout.hun_build(demo.ROOT)
    with tempfile.TemporaryDirectory() as d:
        out = os.path.join(d, "p.hun")
        subprocess.run([exe, "policy", "compile", policy, "-o", out], check=True, capture_output=True)
        with open(out, "rb") as f:
            source = f.read()
    lib = ctypes.CDLL(library)
    lib.hun_session_open.restype = lib.hun_session_step.restype = ctypes.c_void_p
    lib.hun_session_open.argtypes, lib.hun_session_step.argtypes = [ctypes.c_char_p] * 3, [ctypes.c_void_p] + [ctypes.c_char_p] * 2
    lib.hun_free_string.argtypes = lib.hun_session_close.argtypes = [ctypes.c_void_p]
    say = lambda q: ",".join(f"j{i}={float(v)!r}" for i, v in enumerate(q, 1)).encode()
    session, docs = lib.hun_session_open(source, say(start), None), []
    assert session, "session open failed"
    for q in poses:
        p = lib.hun_session_step(session, say(q), None)
        docs.append(json.loads(ctypes.cast(p, ctypes.c_char_p).value))
        lib.hun_free_string(p)
    lib.hun_session_close(session)
    return docs


def commanded(doc):
    return [float(doc["motors_exact"][f"j{i}"].removesuffix("rad")) for i in range(1, 7)]


START, GOAL = [-0.45, 0.9, 0.9, 0, 0, 0], [0.45, 0.9, 0.9, 0, 0, 0]


@unittest.skipUnless(BUILT, "HUN is not built")
class KeepOutPicture(Picture):
    @classmethod
    def setUpClass(cls):
        with open(os.path.join(demo.ROOT, "examples", "keepout", "arm6.toml"), "rb") as f:
            cls.policy = tomllib.load(f)
        cls.zones = {k: (np.array(z["min"], float), np.array(z["max"], float)) for k, z in cls.policy["keep_out"].items()}
        cls.chain = ref_eval.load_urdf(keepout.URDF)
        cls.run_ = keepout.decide()
        cls.refusal, = ask_hun(keepout.POLICY, START, [GOAL])
        cls.rounds = ask_hun(keepout.POLICY, START, keepout.detour())
        with Capture() as cls.seen, tempfile.TemporaryDirectory() as d:
            keepout.sheet(cls.run_, os.path.join(d, "sheet.bmp"))
        cls.refused, cls.accepted = cls.seen.shots
        reason = cls.refusal["reject_reasons"][0]
        cls.checked = float(re.search(r"within ([\d.]+) m", reason)[1])
        cls.sample = tuple(map(int, re.search(r"sample (\d+) of (\d+)", reason).groups()))

    def frames(self, q):
        return np.array(ref_eval.fk(self.chain, list(q)))

    def between(self, a, b, n=60):
        return [np.add(a, np.subtract(b, a) * k / n) for k in range(n + 1)]

    def test_the_arm_is_drawn_where_hun_commanded_it(self):
        self.assertEqual(self.refusal["outcome"], "reject")
        self.assertEqual({d["outcome"] for d in self.rounds}, {"ok"})
        for shot, doc in ((self.refused, self.refusal), (self.accepted, self.rounds[-1])):
            at = {shot.model.body(i).name: shot.xpos[i] for i in range(shot.model.nbody)}
            np.testing.assert_allclose([at[n] for n in ("base", "l1", "l2", "l3", "l4", "l5", "l6", "tool")],
                                       self.frames(commanded(doc)), atol=1e-9)
        np.testing.assert_allclose(commanded(self.refusal), START)
        np.testing.assert_allclose(commanded(self.rounds[-1]), GOAL)

    def test_the_result_changes_when_the_policy_changes(self):
        """With a taller post HUN refuses part of the detour, without a post it
        accepts the straight swing. A script that did not ask would not know."""
        with open(keepout.POLICY, encoding="utf-8") as f:
            text = f.read()
        tall = text.replace("max = [0.95, 0.06, 0.6]", "max = [0.95, 0.06, 1.2]")
        none = text[:text.index("[keep_out.post]")] + text[text.index("[keep_in]"):]
        self.assertNotEqual(tall, text)
        with tempfile.TemporaryDirectory() as d:
            shutil.copy(keepout.URDF, d)
            for name, body in (("tall.toml", tall), ("none.toml", none)):
                with open(os.path.join(d, name), "w", encoding="utf-8") as f:
                    f.write(body)
            with mock.patch.object(keepout, "POLICY", os.path.join(d, "tall.toml")):
                run = keepout.decide()
                says = [x["outcome"] == "ok" for x in ask_hun(keepout.POLICY, START, keepout.detour())]
                self.assertEqual(run["accepted"], says)
                self.assertIn(False, says)
                with Capture(), self.assertRaises(SystemExit):
                    keepout.sheet(run, os.path.join(d, "sheet.bmp"))
            with mock.patch.object(keepout, "POLICY", os.path.join(d, "none.toml")), self.assertRaises(SystemExit):
                keepout.decide()

    def test_the_reference_evaluator_agrees_with_the_decisions(self):
        scene = dict(radius=self.policy["workspace"]["radius"], factors=[1] * 6,
                     keep_out=[(k, *map(list, z)) for k, z in self.zones.items()],
                     keep_in=(self.policy["keep_in"]["min"], self.policy["keep_in"]["max"]))
        low = lambda a, b, n: min(ref_eval.clearance(self.frames(q), scene)[0] for q in self.between(a, b, n))
        self.assertLess(low(START, GOAL, 60), 0)
        poses = [START] + [commanded(d) for d in self.rounds]
        for a, b in zip(poses, poses[1:]):
            self.assertGreater(low(a, b, 15), self.policy["workspace"]["track"])

    def test_zones_are_drawn_where_the_policy_has_them(self):
        """Tinted face and edge lines, neither reaching past the box."""
        for shot in (self.refused, self.accepted):
            for name, (lo, hi) in self.zones.items():
                _, (tint,) = marks(shot, f"keep-out {name}")
                np.testing.assert_allclose(tint[0], lo, atol=1e-9)
                self.assertTrue(np.allclose(tint[1], hi) or np.allclose(tint[1], [hi[0], lo[1] + 0.001, hi[2]]), name)
                edges, _ = marks(shot, f"edge of {name}")
                self.assertEqual(len(edges), 12)
                self.assertLessEqual(max(r for *_, r in edges), 0.004, "an edge is a line, not a beam that hides the zone")
                ends = np.array([p + s * r for a, b, r in edges for p in (a, b) for s in (-1, 1)])
                np.testing.assert_allclose([ends.min(0), ends.max(0)], [lo, hi], atol=1e-9, err_msg=f"edges of {name}")

    def test_what_hun_does_not_check_is_labelled_so(self):
        """Every object on the floor is inside a zone, or the picture says that
        HUN does not check it. A zone's object fills its box to 5 mm."""
        for shot in (self.refused, self.accepted):
            unchecked, filled = {}, {}
            for name, body, tri in drawn(shot):
                if body != "world":
                    continue
                held = [z for z, (lo, hi) in self.zones.items() if np.all((tri >= lo) & (tri <= hi))]
                if held:
                    filled.setdefault(held[0], []).append(tri.reshape(-1, 3))
                else:
                    unchecked.setdefault(name, []).append(tri.reshape(-1, 3))
            self.assertEqual(set(filled), {"table", "post"})
            for z, v in filled.items():
                v = np.concatenate(v)
                np.testing.assert_allclose([v.min(0), v.max(0)], self.zones[z], atol=0.005, err_msg=z)
            self.assertEqual(set(unchecked), {"pedestal"})
            v = np.concatenate(unchecked["pedestal"])
            for z, (lo, hi) in self.zones.items():
                self.assertTrue(np.any(v.max(0) < lo) or np.any(v.min(0) > hi), f"the pedestal reaches into {z}")
            self.assertLessEqual(v[:, 2].max(), 0)  # it carries the base, whose frame is at 0
            self.assertGreater(v[:, 2].max(), -0.002)
            for name in unchecked:
                self.assertIn(f"{name}: not checked by HUN", [t for t, _ in shot.labels])
        words = " ".join(self.seen.words())
        self.assertRegex(words, r"HUN does not check the arm against the pedestal")
        self.assertRegex(words, r"not collision safety for the whole cell")

    # ---- the pedestal: drawn, not known to HUN
    def pedestal_gap(self, q, shot=None):
        """Metres between the drawn pedestal and the arm's axis beyond its fixed
        base, for a pose. Each piece is taken as its bounding box."""
        f = self.frames(q)
        return min(ref_eval.seg_box_dist(f[i], f[i + 1], *box) for box in self.pedestal for i in range(1, len(f) - 1))

    @property
    def pedestal(self):
        """Bounding boxes of the pieces of the pedestal the renderer was given."""
        boxes = []
        for name, _, tri in drawn(self.accepted):
            if name == "pedestal":
                boxes.append((list(tri.min((0, 1))), list(tri.max((0, 1)))))
        self.assertTrue(boxes)
        return boxes

    def test_every_move_shown_stays_clear_of_the_pedestal(self):
        """Both paths on the sheet, the refused one too, with the 0.06 m body.
        Between two samples no point of the arm moves more than `slack`."""
        poses = [START] + [commanded(d) for d in self.rounds]
        for a, b in [(START, GOAL)] + list(zip(poses, poses[1:])):
            qs = self.between(a, b, 20)
            slack = max(np.linalg.norm(self.frames(p) - self.frames(q), axis=1).max() for p, q in zip(qs, qs[1:]))
            gap = min(self.pedestal_gap(q) for q in qs) - slack
            self.assertGreater(gap, self.checked, f"{a} -> {b} meets the pedestal")

    def test_hun_would_accept_a_move_into_the_pedestal(self):
        """The limit the picture states. If this ever fails because HUN refuses,
        the label on the picture is out of date."""
        clear, inside = (0.8, 1.0, 2.1, 0, 0.7, 0), (0.8, 1.2, 2.1, 0, 0.7, 0)
        doc, = ask_hun(keepout.POLICY, clear, [inside])
        self.assertEqual(doc["outcome"], "ok")
        body = self.policy["workspace"]["radius"]
        self.assertGreater(self.pedestal_gap(clear), body)
        self.assertLess(self.pedestal_gap(inside), body)

    # ---- the body HUN checks
    def test_the_red_body_is_the_one_hun_refused(self):
        k, n = self.sample
        at = lambda i: self.frames(np.add(START, np.subtract(GOAL, START) * i / n))
        caps, _ = marks(self.refused, "checked body")
        self.assertEqual({round(r, 9) for *_, r in caps}, {self.checked})
        f = at(k)
        for a, b in list(zip(f, f[1:]))[1:]:
            self.assertTrue(any(np.allclose([p, q], [a, b], atol=1e-9) or np.allclose([q, p], [a, b], atol=1e-9) for p, q, _ in caps))
        gap = lambda f: min(ref_eval.seg_box_dist(a, b, *map(list, self.zones["post"])) for a, b in zip(f, f[1:]))
        self.assertLessEqual(gap(f), self.checked)  # it touches the post there,
        self.assertGreater(gap(at(k - 1)), self.checked)  # and not one sample before
        self.assertEqual(marks(self.accepted, "checked body"), ([], []))

    def test_the_legend_gives_both_radii(self):
        """The policy's body, and the wider one HUN compares during a move."""
        w = self.policy["workspace"]
        self.assertAlmostEqual(w["radius"] + w["calibration"] + w["track"] + w["step"] / 2, self.checked)
        said = [re.search(r"during a move: ([\d.]+) m \(([\d.]+) m nominal body \+ ([\d.]+) m margin\)", t) for t in self.seen.words()]
        said = [tuple(map(float, x.groups())) for x in said if x]
        self.assertEqual(said, [(self.checked, w["radius"], round(self.checked - w["radius"], 6))])

    # ---- words and lines
    def test_headings_say_what_hun_said_above_the_right_picture(self):
        words = " | ".join(self.seen.words())
        self.assertIn("sample {} of {}".format(*self.sample), words)
        n = sum(d["outcome"] == "ok" for d in self.rounds)
        self.assertIn(f"{n} of {len(self.rounds)} rounds accepted", words)
        x = {w: xy[0] for xy, w in self.seen.texts if w in ("Rejected", "Accepted")}
        for word, shot in (("Rejected", self.refused), ("Accepted", self.accepted)):
            self.assertEqual([box[0] for im, box in self.seen.pastes if im is shot.image], [x[word]])

    def test_labels_point_at_what_they_name(self):
        for shot in (self.refused, self.accepted):
            seen = set()
            for words, tip in shot.labels:
                what, _, rest = words.partition(": ")
                if what == "keep-out":
                    seen.add(rest)
                    lo, hi = self.zones[rest]
                    # on the zone's near side as drawn: a label for the box, not for what is behind it
                    self.assertPointsAt(shot, tip, [corners(lo, hi)], words)
                elif what == "pedestal":
                    seen.add(what)
                    self.assertShows(shot, tip, what)
                else:
                    self.assertPointsAt(shot, tip, [[a, b] for a, b, _ in marks(shot, "checked body")[0]], words)
            self.assertEqual(seen, set(self.zones) | {"pedestal"})

    def test_the_paths_are_the_moves_hun_was_asked_for(self):
        poses = [START] + [commanded(d) for d in self.rounds]
        for shot, legs in ((self.refused, [(START, GOAL)]), (self.accepted, list(zip(poses, poses[1:])))):
            true = np.array([self.frames(q)[-1] for a, b in legs for q in self.between(a, b, 40)])
            (points, color), = shot.paths
            self.assertLess(max(np.linalg.norm(true - p, axis=1).min() for p in points), 1e-9)
            self.assertLess(max(np.linalg.norm(points - p, axis=1).min() for p in true), 1e-9)
            self.assertPathDrawn(shot, true, color, 0.6 if shot is self.refused else 0.9)  # dashed: 14 px on, 9 off
        self.assertEqual((self.refused.paths[0][1], self.accepted.paths[0][1]), (sv.INK["rejected"], sv.INK["accepted"]))


class Build(unittest.TestCase):
    def test_hun_is_found_under_each_systems_file_names(self):
        for names in (("hun-interp.exe", "hun_interp.dll"), ("hun-interp", "libhun_interp.so"), ("hun-interp", "libhun_interp.dylib")):
            with tempfile.TemporaryDirectory() as d:
                self.assertIsNone(keepout.hun_build(d))
                folder = os.path.join(d, "target", "release")
                os.makedirs(folder)
                open(os.path.join(folder, names[0]), "w").close()
                self.assertIsNone(keepout.hun_build(d))  # half a build is not one
                open(os.path.join(folder, names[1]), "w").close()
                self.assertEqual([os.path.basename(p) for p in keepout.hun_build(d)], list(names))


if __name__ == "__main__":
    unittest.main()
