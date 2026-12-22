"""The pictures' looks must not change what they show. No GPU is needed.

Run: python -m unittest discover -s demo -p "test_*.py"
Skipped without mujoco; the tests that ask HUN are skipped until
`cargo build --release` has run.
"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
try:
    import mujoco
    import numpy as np
    import mujoco_pick2 as demo
    import render_keepout as keepout
    import render_pick2 as pick2
    import sim_visuals as sv
except ModuleNotFoundError as e:
    raise unittest.SkipTest(f"needs {e.name}")

sys.path.insert(0, os.path.join(demo.ROOT, "measure", "keepout"))
import ref_eval  # noqa: E402

BUILT = keepout.hun_build(demo.ROOT) is not None


GRID = np.array([(i, j, 8 - i - j) for i in range(9) for j in range(9 - i)]) / 8


def visual_points(model, data, body=None, material=None):
    """World positions spread over the added mesh parts' faces, corners
    included: a large flat face can cut something its corners miss."""
    out = []
    for g in range(model.ngeom):
        if model.geom_type[g] != mujoco.mjtGeom.mjGEOM_MESH:
            continue
        if body is not None and model.geom_bodyid[g] != model.body(body).id:
            continue
        if material and model.material(model.geom_matid[g]).name not in material:
            continue
        m = model.geom_dataid[g]
        v = model.mesh_vert[model.mesh_vertadr[m]:model.mesh_vertadr[m] + model.mesh_vertnum[m]]
        f = model.mesh_face[model.mesh_faceadr[m]:model.mesh_faceadr[m] + model.mesh_facenum[m]]
        v = np.einsum("gk,fkx->fgx", GRID, v[f]).reshape(-1, 3)
        out.append(v @ data.geom_xmat[g].reshape(3, 3).T + data.geom_xpos[g])
    return np.concatenate(out)


def distance_to_segment(p, a, b):
    t = np.clip((p - a) @ (b - a) / max((b - a) @ (b - a), 1e-18), 0, 1)
    return np.linalg.norm(p - a - t[:, None] * (b - a), axis=1)


class Pick2(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.physics = mujoco.MjModel.from_xml_string(demo.MODEL_XML)
        cls.visual = pick2.visual_spec()[0].compile()

    def test_bodies_joints_and_actuators_are_the_demos(self):
        a, b = self.physics, self.visual
        self.assertEqual([a.body(i).name for i in range(a.nbody)], [b.body(i).name for i in range(b.nbody)])
        prefixes = ("body_", "jnt_", "dof_", "actuator_", "eq_", "tendon_", "wrap_", "site_")
        # The three that must differ: how many geoms a body has and where they
        # start, and dof_length, a size MuJoCo derives from all geoms and uses
        # only to decide when a body may sleep.
        skip = {"dof_length", "body_geomnum", "body_geomadr"}
        compared = 0
        for name in dir(a):
            x = getattr(a, name)
            if name.startswith(prefixes) and name not in skip and isinstance(x, np.ndarray):
                np.testing.assert_array_equal(x, getattr(b, name), err_msg=name)
                compared += 1
        self.assertGreater(compared, 60)
        np.testing.assert_array_equal(a.qpos0, b.qpos0)
        options = [n for n in dir(a.opt) if not n.startswith("_") and not callable(getattr(a.opt, n))]
        self.assertGreater(len(options), 20)
        for name in options:
            np.testing.assert_array_equal(getattr(a.opt, name), getattr(b.opt, name), err_msg=f"option {name}")

    def test_original_geoms_are_untouched_and_added_ones_are_inert(self):
        a, b = self.physics, self.visual
        used = set()
        for g in range(a.ngeom):
            same = [h for h in range(b.ngeom) if h not in used and b.geom_group[h] == sv.COLLISION_GROUP
                    and all(np.array_equal(getattr(a, f)[g], getattr(b, f)[h]) for f in (
                        "geom_type", "geom_bodyid", "geom_pos", "geom_quat", "geom_size", "geom_contype", "geom_conaffinity",
                        "geom_condim", "geom_friction", "geom_solref", "geom_solimp", "geom_margin", "geom_rgba"))]
            self.assertTrue(same, f"geom {g} changed")
            used.add(same[0])
        for h in set(range(b.ngeom)) - used:
            self.assertEqual((b.geom_group[h], b.geom_contype[h], b.geom_conaffinity[h]), (sv.VISUAL_GROUP, 0, 0))

    def test_the_visual_model_would_even_simulate_the_same(self):
        """Not something the renderer does; it shows the parts add no mass and
        no contact. Same commands, contacts included, bit for bit."""
        ends = []
        for m in (self.physics, self.visual):
            d = mujoco.MjData(m)
            d.eq_active[:] = 0
            demo.step_to(m, d, [1.0, 2.22, 0.0], 4.0)
            demo.step_to(m, d, [1.0, 2.22, 0.06], 1.0)
            ends.append((d.qpos.copy(), d.qvel.copy(), d.ncon))
        self.assertGreater(ends[0][2], 4)  # the fingers hold the cube
        np.testing.assert_array_equal(ends[0][0], ends[1][0])
        np.testing.assert_array_equal(ends[0][1], ends[1][1])

    def test_what_touches_is_drawn_at_its_real_size(self):
        d = mujoco.MjData(self.visual)
        mujoco.mj_forward(self.visual, d)
        cube = visual_points(self.visual, d, "cube") - d.body("cube").xpos
        np.testing.assert_allclose([cube.min(0), cube.max(0)], [[-0.035] * 3, [0.035] * 3], atol=1e-6)
        for name in ("finger_l", "finger_r"):
            v = visual_points(self.visual, d, name) - d.body(name).xpos
            v = v[v[:, 2] > 0.001]  # below the carrier
            np.testing.assert_allclose([v.min(0), v.max(0)], [[-0.012, -0.012, v[:, 2].min()], [0.012, 0.012, 0.12]], atol=1e-6)

    @unittest.skipUnless(BUILT, "HUN is not built")
    def test_the_storyboard_shows_no_overlap_the_physics_does_not_have(self):
        """With the weld on, the demo's physics lets the workpiece sink into the
        forearm's end (24 mm). The picture shows that on the part drawn for that
        end, the rubber nose. No other part may touch the workpiece at all."""
        _, states = pick2.record()
        a, d = mujoco.MjData(self.physics), mujoco.MjData(self.visual)
        for s in states:
            for m, x in ((self.physics, a), (self.visual, d)):
                x.qpos[:] = s["qpos"]
                mujoco.mj_forward(m, x)
            c, cube = d.body("cube"), self.physics.body("cube").id
            housing = tuple(k for k in sv.MATERIALS if k != "rubber")
            for body, material in (("elbow_link", ("rubber",)), ("elbow_link", housing), ("finger_l", None), ("finger_r", None)):
                pair = {cube, self.physics.body(body).id}
                physics = max([-k.dist for k in a.contact[:a.ncon]
                               if {int(self.physics.geom_bodyid[k.geom1]), int(self.physics.geom_bodyid[k.geom2])} == pair
                               and material != housing], default=0.0)
                v = visual_points(self.visual, d, body, material)
                drawn = (0.035 - np.abs((v - c.xpos) @ c.xmat.reshape(3, 3)).max(1)).max()
                self.assertLess(drawn, physics + 0.0005, f"{body} in {s['label']}")
                self.assertGreater(v[:, 2].min(), -0.001, f"{body} in {s['label']}")


class KeepOut(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.policy = keepout.policy()
        cls.radius = cls.policy["workspace"]["radius"]
        cls.spec, cls.builder = keepout.visual_spec()
        keepout.obstacles(cls.builder, cls.policy["keep_out"])
        cls.model = cls.spec.compile()
        cls.poses = [keepout.START, keepout.GOAL, (0,) * 6, (1.1, -0.8, 1.9, 2.0, -1.5, 0.7), (-2.0, 1.4, -2.2, -1.0, 1.9, -3.0)]

    def test_kinematics_match_the_reference_evaluator(self):
        chain = ref_eval.load_urdf(keepout.URDF)
        for q in self.poses:
            t, angles = ref_eval.transl(0, 0, 0), iter(q)
            points = [[0, 0, 0]]
            for j in chain:
                self.assertEqual(j["rpy"], [0, 0, 0])
                t = ref_eval.matmul(t, ref_eval.transl(*j["xyz"]))
                points.append([t[i][3] for i in range(3)])
                if j["kind"] != "fixed":
                    r = np.eye(4)
                    r[:3, :3] = sv.rot("xyz"[int(np.argmax(j["axis"]))], next(angles))
                    t = ref_eval.matmul(t, r.tolist())
            np.testing.assert_allclose(keepout.frames(self.model, q), points, atol=1e-12)

    def test_the_drawn_arm_stays_inside_the_body_hun_checks(self):
        links = ("base", "l1", "l2", "l3", "l4", "l5", "l6")
        for q in self.poses:
            f, d = keepout.frames(self.model, q), mujoco.MjData(self.model)
            d.qpos[:] = q
            mujoco.mj_forward(self.model, d)
            v = np.concatenate([visual_points(self.model, d, n) for n in links])
            far = np.min([distance_to_segment(v, a, b) for a, b in zip(f[:-1], f[1:])], axis=0)
            self.assertLessEqual(far.max(), self.radius)

    def test_zones_are_the_policys_and_objects_fill_them_from_inside(self):
        spec, b = keepout.visual_spec()
        for z in self.policy["keep_out"].values():
            b.zone("any", z["min"], z["max"])
        m = spec.compile()
        drawn = sorted((tuple(np.round(m.geom_pos[g] - m.geom_size[g], 9)), tuple(np.round(m.geom_pos[g] + m.geom_size[g], 9)))
                       for g in range(m.ngeom) if m.geom_matid[g] >= 0 and m.material(m.geom_matid[g]).name == "keepout")
        self.assertEqual(drawn, sorted((tuple(z["min"]), tuple(z["max"])) for z in self.policy["keep_out"].values()))
        d = mujoco.MjData(self.model)
        mujoco.mj_forward(self.model, d)
        v = visual_points(self.model, d, "world", ("obstacle",))
        table, post = (self.policy["keep_out"][k] for k in ("table", "post"))
        within = [np.all((v >= z["min"]) & (v <= z["max"]), axis=1) for z in (table, post)]
        self.assertTrue(np.all(within[0] | within[1]))

    @unittest.skipUnless(BUILT, "HUN is not built")
    def test_the_picture_repeats_huns_decisions(self):
        run = keepout.decide()
        self.assertEqual(run["held"], keepout.START)
        self.assertEqual(run["zone"], "post")
        self.assertTrue(all(run["accepted"]))
        self.assertEqual(run["poses"][-1], keepout.GOAL)


if __name__ == "__main__":
    unittest.main()
