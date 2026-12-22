"""Break the drawing code on purpose and see whether the tests notice.

Each case changes one place in sim_visuals.py, render_pick2.py or
render_keepout.py, in memory only: no file is written. Then the picture tests
run in a process of their own. The last group is known not to be noticed, and
says why. Exit code 0: every case did what is stated here.

    .venv\\Scripts\\python demo\\tamper_check.py
"""
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
V, P, K = "sim_visuals", "render_pick2", "render_keepout"
SETUP = "    b.surroundings()\n    base,"

FIRST_NINE = (
    ("shoulder joint moved", P, SETUP, "    b.surroundings()\n    spec.body('shoulder_link').pos = [0, 0, 0.26]\n    base,"),
    ("joint limit changed", P, SETUP, "    b.surroundings()\n    spec.joint('elbow').range = [-2.6, 2.6]\n    base,"),
    ("workpiece drawn bigger", P, "box((0.035, 0.035, 0.035), chamfer", "box((0.040, 0.035, 0.035), chamfer"),
    ("gripper housing reaches into the workpiece", P, "(0.033, 0.074, 0.007), 0.306, 0.360", "(0.033, 0.074, 0.007), 0.306, 0.400"),
    ("drawn parts collide", V, "contype=0, conaffinity=0", "contype=1, conaffinity=1"),
    ("drawn parts have mass", V, "mass=0,", "mass=0.1,"),
    ("zone drawn smaller", V, "pos=(lo + far) / 2, size=(far - lo) / 2", "pos=(lo + far) / 2, size=(far - lo) / 2.1"),
    ("keep-out arm drawn too thick", K, "tube=0.032", "tube=0.047"),
    ("post drawn bigger than its zone", K, 'zones["post"][k], float) + s for k, s in (("min", gap), ("max", -gap))', 'zones["post"][k], float) + s for k, s in (("min", -gap), ("max", gap))'),
)
ESCAPED = (
    ("bench legs outside the table zone", K, "for x in (lo[0] + 0.05, hi[0] - 0.05) for y in", "for x in (lo[0] - 0.2, hi[0] - 0.05) for y in"),
    ("pedestal reaches into the table zone", K, "rounded_rect(0.16, 0.16, 0.015)", "rounded_rect(0.6, 0.6, 0.015)"),
    ("zones drawn 0.1 m off", K, 'b.zone(name, z["min"], z["max"]', 'b.zone(name, [c + 0.1 for c in z["min"]], [c + 0.1 for c in z["max"]]'),
    ("detour results made up, HUN not asked", K, "rounds = [s.step(q) for q in detour()]", "rounds = [(True, q, '') for q in detour()]"),
    ("refused body drawn at the wrong pose", K, "at = int(m[4]) / int(m[5])", "at = 0.0"),
    ("refused body drawn at half its radius", K, 'run["checked"], "checked body"', 'run["checked"] / 2, "checked body"'),
    ("shoulder cover three times too big", P, "b.joint_covers(base, 0.25, 0.041, 0.052)", "b.joint_covers(base, 0.25, 0.12, 0.052)"),
    ("shoulder cover at the wrong height", P, "b.joint_covers(base, 0.25,", "b.joint_covers(base, 0.45,"),
    ("upper arm tube 30 mm drawn as 20 mm", P, "tube=0.030", "tube=0.020"),
    ("base 60 mm drawn as 40 mm", P, "rounded_rect(0.06, 0.06, 0.008)", "rounded_rect(0.04, 0.04, 0.008)"),
    ("motors get the proposals, not the guarded values", P, '[v["shoulder"], v["elbow"], demo.grip_ctrl(v["grip"])]', "[shoulder, elbow, demo.grip_ctrl(grip)]"),
    ("lift height in the caption made up", P, "cube_z={float(data.xpos[cube][2]):.3f}", "cube_z=0.300"),
    ("robot drawn in another pose", V, "self.data.qpos[:] = qpos", "self.data.qpos[:] = 0.9 * np.asarray(qpos)"),
    ("labels and paths mirrored", V, "self.w / 2 + self.k", "self.w / 2 - self.k"),
    ("zone edge lines 50 mm thick", K, "edge=0.0035", "edge=0.05"),
)
MORE = (
    ("pedestal reaches up into the moves shown", K, "FLOOR + 0.015, -0.012, chamfer=0.003", "FLOOR + 0.015, 0.75, chamfer=0.003"),
    ("pedestal hidden from the labels", K, '"pedestal: not checked by HUN"', '"pedestal"'),
    ("pedestal's sentence dropped", K, "HUN does not check the arm against the pedestal. ", ""),
    ("legend gives the nominal radius for a move", K, "during a move: {run['checked']:g} m", "during a move: {nominal:g} m"),
    ("detour differs from the one drawn", K, "sweep(chain, run[\"poses\"])", "sweep(chain, run[\"poses\"][::2])"),
    ("the two keep-out pictures swapped", K, "im, px, chain, pedestal = panel(run, refused, w, h)", "im, px, chain, pedestal = panel(run, not refused, w, h)"),
    ("a refused detour drawn as accepted", K, 'if not all(run["accepted"]):', "if False:"),
    ("base plate left out of the drawn-only list", P, 'ONLY_DRAWN = ("base plate", ', "ONLY_DRAWN = ("),
    ("a real part called drawn-only", P, '"finger carriers")\n', '"finger carriers", "tubes")\n'),
    ("a label on the wrong part", P, 'stage.find(what.removesuffix("s"), body)', 'stage.find("base" if what == "column" else what.removesuffix("s"), body)'),
    ("forearm tube 25 mm drawn as 28 mm", P, "tube=0.025", "tube=0.028"),
    ("zone edges 50 mm outside the zone", V, "(lo + edge, hi - edge)[(i >> k) & 1][k]", "(lo - 0.05, hi + 0.05)[(i >> k) & 1][k]"),
    ("zone edges centred on the boundary, 3.5 mm past it", V, "(lo + edge, hi - edge)[(i >> k) & 1][k]", "(lo, hi)[(i >> k) & 1][k]"),
    ("physics gravity changed in the picture's model", P, SETUP, "    b.surroundings()\n    spec.option.gravity = [0, 0, -5]\n    base,"),
)
NOT_COVERED = (
    ("key light off", V, '("key", (0.1, -1.8, 2.6), 88000, True)', '("key", (0.1, -1.8, 2.6), 0, True)', "light and shadow: look at the picture"),
    ("zones painted blue", V, '"keepout": ((0.96, 0.62, 0.10, 0.12)', '"keepout": ((0.10, 0.20, 0.96, 0.12)', "surface colours: look at the picture"),
    ("floor grid spaced 0.4 m", V, "tile=0.5", "tile=0.4", "the grid has no scale in the picture"),
    ("camera turned 5 degrees", P, "1.56, 136, -13", "1.56, 141, -13", "a choice, not a fact; labels follow it"),
)
RUN = """
import io, sys, types, unittest
folder, name, old, new = sys.argv[1:]
sys.path.insert(0, folder)
path = folder + "/" + name + ".py"
source = open(path, encoding="utf-8").read()
if old and source.count(old) != 1:
    sys.exit(f"the text to change occurs {source.count(old)} times")
module = types.ModuleType(name)
module.__file__ = path
sys.modules[name] = module
exec(compile(source.replace(old, new) if old else source, path, "exec"), module.__dict__)
tests = unittest.defaultTestLoader.loadTestsFromNames(["test_sim_visuals", "test_sim_pictures"])
r = unittest.TextTestRunner(stream=io.StringIO()).run(tests)
if r.skipped or r.testsRun < 25:
    sys.exit(f"only {r.testsRun} tests ran, {len(r.skipped)} skipped")
print(" ".join(sorted({t.id().split(".")[-1] for t, _ in r.failures + r.errors})))
"""


def noticed(case):
    p = subprocess.run([sys.executable, "-B", "-c", RUN, HERE, *case[1:4]], capture_output=True, text=True, encoding="utf-8")
    return (None, p.stderr.strip()[-300:]) if p.returncode else (p.stdout.split(), "")


def main():
    groups = (("Nothing changed", (("control", V, "", ""),), False), ("The first nine", FIRST_NINE, True),
              ("The fifteen that once went unnoticed", ESCAPED, True), ("Later additions", MORE, True), ("Known not to be noticed", NOT_COVERED, False))
    wrong = 0
    with ThreadPoolExecutor(min(8, max(1, (os.cpu_count() or 2) // 2))) as pool:
        for title, cases, expected in groups:
            results = list(pool.map(noticed, cases))
            print(f"\n{title}: {sum(bool(t) for t, _ in results)} of {len(cases)} noticed")
            for case, (tests, error) in zip(cases, results):
                ok = tests is not None and bool(tests) == expected
                wrong += not ok
                state = "ERROR  " if tests is None else "noticed" if tests else "passes "
                print(f"  {'' if ok else 'UNEXPECTED '}{state} {case[0]}" + (f" ({case[4]})" if len(case) > 4 else "")
                      + "".join(f"\n            {t}" for t in tests or [error] if t))
    print(f"\ntamper_check {'FAIL: ' + str(wrong) + ' unexpected' if wrong else 'PASS'}")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
