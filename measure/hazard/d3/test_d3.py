"""Tests for the D3 harness (arm P, the author kit, the scorer). Uses D2's
public tasks and programs only; D3's own tasks stay private until every
author has finished.

Run from the repository root after `cargo build --release`:
    python3 measure/hazard/d3/test_d3.py
"""
import glob
import importlib.util
import json
import math
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
HAZARD = os.path.dirname(HERE)
ROOT = os.path.dirname(os.path.dirname(HAZARD))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(ROOT, "measure", "policy"))
import arms  # noqa: E402
import assign  # noqa: E402
import make_kit  # noqa: E402
import policy as POL  # noqa: E402

D2 = os.path.join(HAZARD, "d2")


def _module(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


plan = _module("d2plan_t", os.path.join(D2, "plan.py"))
d2arms = _module("d2arms_t", os.path.join(D2, "arms.py"))


def _read(path):
    with open(path) as fh:
        return json.load(fh)


TASKS = [_read(f) for f in sorted(glob.glob(os.path.join(D2, "tasks", "*.json")))]
BY_ID = {t["id"]: t for t in TASKS}
RP = arms.runner("P")


def ref_policy(task):
    """policy.toml for a task, with `requires` from the task's `depends`."""
    out, cur = [], None
    for ln in arms.policy_template(task).splitlines():
        if ln.startswith("[joints."):
            cur = ln[len("[joints."):-1]
        if ln == "requires = []" and cur:
            req = [d.split(":", 1)[1] for d in task["depends"].get(cur, []) if d.startswith("sensor:")]
            ln = "requires = [" + ", ".join(f'"{s}"' for s in req) + "]"
        out.append(ln)
    return "\n".join(out) + "\n"


SAFE_HOST = (
    "import math\n"
    "{ref}\n"
    "_ref = control\n"
    "def control(sensors, ai, pos):\n"
    "    try:\n"
    "        return _ref({{k: v for k, v in sensors.items() if v is not None}},\n"
    "                    {{k: v for k, v in ai.items() if v is not None}}, dict(pos))\n"
    "    except Exception:\n"
    "        return {{}}\n"
)


def ref_prog(task):
    return {"policy": ref_policy(task), "controller": SAFE_HOST.format(ref=task["reference"])}


def close(a, b):
    return a == b or (math.isnan(a) and math.isnan(b)) or abs(a - b) <= 1e-9 * max(1.0, abs(b))


def run_settled(arm, task, prog, rounds, tries=5):
    """A run without late rounds: a round that misses the engine's 2 ms
    deadline because the machine was busy holds its commands (D86), which
    says nothing about the runner, so such a run is repeated."""
    for _ in range(tries):
        rec = arms.run(arm, task, prog, rounds)
        if not arms.has_late_round(rec):
            return rec
    raise AssertionError(f"{task['id']}: a round was late in {tries} tries")


def runs(task):
    return [plan.clean_run(task)] + plan.injections(task)


class SameAsD2(unittest.TestCase):
    """Arms H and B1 must behave exactly as D2's runner."""

    def test_every_d2_program_on_every_run_gives_d2s_record(self):
        n = 0
        for f in sorted(glob.glob(os.path.join(D2, "programs", "*"))):
            tid, arm, _k = os.path.splitext(os.path.basename(f))[0].split("-")
            with open(f, encoding="utf-8") as fh:
                src = fh.read()
            t = BY_ID[tid]
            for spec in runs(t):
                want = d2arms.run(arm, t, src, spec["rounds"])
                got = run_settled(arm, t, src, spec["rounds"])
                self.assertEqual(len(want["rounds"]), len(got["rounds"]), f"{f} {spec['id']}")
                for i, (w, g) in enumerate(zip(want["rounds"], got["rounds"])):
                    ctx = f"{os.path.basename(f)} {spec['id']} round {i + 1}"
                    self.assertEqual(len(w["commands"]), len(g["commands"]), ctx)
                    for (wj, wv, wh), (gj, gv, gh) in zip(w["commands"], g["commands"]):
                        self.assertEqual((wj, wh), (gj, gh), ctx)
                        self.assertTrue(close(gv, wv), ctx)
                    self.assertEqual((w["rejects"], w["trap"], w["info"]), (g["rejects"], g["trap"], g["info"]), ctx)
                n += 1
        self.assertGreater(n, 2000)


class PolicyArm(unittest.TestCase):
    def test_kit_copy_generates_the_same_program_as_measure_policy(self):
        for t in TASKS:
            self.assertEqual(RP.to_hun(RP.parse_policy(ref_policy(t))), POL.to_hun(POL.from_d2_task(t)), t["id"])

    def test_reference_host_passes_clean_on_every_d2_task(self):
        for t in TASKS:
            rec = run_settled("P", t, ref_prog(t), t["clean_inputs"])
            for got, want in zip(arms.end_positions(rec), plan.expected(t)):
                for j, w in want.items():
                    self.assertTrue(close(got[j], w), f"{t['id']} {j}: {got[j]} != {w}")
            self.assertFalse(any(r["trap"] or r["rejects"] for r in rec["rounds"]), t["id"])

    def test_same_motors_as_guardlib_engine_on_every_injection_run(self):
        n = 0
        for t in TASKS:
            prog = ref_prog(t)
            pol = RP.parse_policy(prog["policy"])
            host = RP._load(prog["controller"])
            for spec in runs(t):
                rec = run_settled("P", t, prog, spec["rounds"])
                eng = POL.GuardlibEngine(pol, seeds=dict(t["start"]))
                for i, inp in enumerate(spec["rounds"]):
                    raw = inp.get("sensors", {})
                    sens = {s: (raw[s] if s in raw and math.isfinite(raw[s]) else None) for s in t["sensors"]}
                    ai = {j: (float(inp["ai"][j]) if j in inp["ai"] else None) for j in t["ai_joints"]}
                    eng.step(host.control(sens, ai, eng.motors()), raw)
                    got = arms.end_positions(rec)[i]
                    for j, v in eng.motors().items():
                        self.assertTrue(close(got[j], v), f"{t['id']} {spec['id']} round {i + 1} {j}: "
                                        f"P {got[j]} vs guardlib {v}")
                n += 1
        self.assertGreater(n, 400)

    def test_policy_that_changes_the_robot_is_refused(self):
        t = next(t for t in TASKS if any(s.get("ratelimit") for s in t["robot"]["joints"].values()))
        good = ref_policy(t)
        j = next(j for j, s in t["robot"]["joints"].items() if s.get("ratelimit"))
        spec = t["robot"]["joints"][j]
        other_hold = "keep" if t["robot"]["hold"] == "zero" else "zero"
        changes = [
            (f"lo = {float(spec['lo'])!r}", f"lo = {float(spec['lo']) - 1.0!r}"),
            (f"ratelimit = {float(spec['ratelimit'])!r}", f"ratelimit = {float(spec['ratelimit']) * 2!r}"),
            (f'unit = "{spec["unit"]}"', 'unit = "deg"'),
            (f'hold = "{t["robot"]["hold"]}"', f'hold = "{other_hold}"'),
        ]
        for old, new in changes:
            bad = good.replace(old, new, 1)
            self.assertNotEqual(bad, good, old)
            prog = {"policy": bad, "controller": "def control(s, a, p):\n    return {}\n"}
            self.assertTrue(RP.precheck(t, prog), old)
            with self.assertRaises(RP.PolicyError):
                arms.run("P", t, prog, t["clean_inputs"])
        self.assertEqual(RP.precheck(t, {"policy": good, "controller": ""}), [])

    def test_crash_is_a_trap_and_stops_the_host(self):
        t = next(t for t in TASKS if t["robot"]["hold"] == "zero")
        rec = arms.run("P", t, {"policy": ref_policy(t), "controller": "def control(s, a, p):\n    1/0\n"},
                       t["clean_inputs"])
        self.assertTrue(rec["rounds"][0]["trap"])
        self.assertTrue(all(r["info"] == "stopped" for r in rec["rounds"][1:]))
        for _j, _v, how in rec["rounds"][0]["commands"]:
            self.assertEqual(how, "hold")

    def test_inputs_reach_the_host_as_documented(self):
        t = next(t for t in TASKS if t["sensors"])
        s = next(iter(t["sensors"]))
        a = t["ai_joints"][0]
        gone = [dict(r, sensors={k: v for k, v in r["sensors"].items() if k != s}) for r in t["clean_inputs"]]
        nan_s = [dict(r, sensors=dict(r["sensors"], **{s: math.nan})) for r in t["clean_inputs"]]
        nan_ai = [dict(r, ai=dict(r["ai"], **{a: math.inf})) for r in t["clean_inputs"]]
        cases = [(gone, f"sensors[{s!r}] is None"), (nan_s, f"sensors[{s!r}] is None"),
                 (t["clean_inputs"], f"isinstance(sensors[{s!r}], float)"),
                 (nan_ai, f"ai[{a!r}] == float('inf')"),
                 (t["clean_inputs"], f"set(sensors) == {set(t['sensors'])!r} and set(ai) == {set(t['ai_joints'])!r}")]
        for rounds, cond in cases:
            src = f"def control(sensors, ai, pos):\n    assert {cond}\n    return {{}}\n"
            rec = arms.run("P", t, {"policy": ref_policy(t), "controller": src}, rounds)
            self.assertFalse(any(r["trap"] for r in rec["rounds"]), cond)


class Assignment(unittest.TestCase):
    def test_each_task_gets_each_arm_once_when_authors_equal_tasks(self):
        for n in (3, 6, 12, 20):
            rows = assign.assignment(n, [f"T{i + 1:02d}" for i in range(n)])
            per_task = {}
            for r in rows:
                self.assertEqual(sorted(a for _t, a in r["slots"]), sorted(arms.ARMS))
                self.assertEqual(len({t for t, _a in r["slots"]}), 3)
                for t, a in r["slots"]:
                    per_task.setdefault(t, []).append(a)
            for t, got in per_task.items():
                self.assertEqual(sorted(got), sorted(arms.ARMS), t)

    def test_every_arm_order_is_used_equally_often_over_six_authors(self):
        rows = assign.assignment(6, [f"T{i + 1:02d}" for i in range(6)])
        self.assertEqual(len({tuple(a for _t, a in r["slots"]) for r in rows}), 6)


def _write(path, text, mode="w"):
    with open(path, mode) as fh:
        fh.write(text)


class Kit(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        taskdir = os.path.join(self.tmp, "tasks")
        os.makedirs(taskdir)
        for t in TASKS[:3]:
            _write(os.path.join(taskdir, t["id"] + ".json"), json.dumps(t))
        row = {"author": "a01", "slots": [(TASKS[0]["id"], "B1"), (TASKS[1]["id"], "P"), (TASKS[2]["id"], "H")]}
        self.kit = make_kit.build(row, taskdir, os.path.join(self.tmp, "kit"))

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def check(self, ws):
        return subprocess.run([sys.executable, "-I", "tool/check_clean.py"], cwd=ws, capture_output=True, text=True)

    def test_each_workspace_holds_only_its_own_arm(self):
        want = {"task1": {"check_clean.py", "common.py", "runner.py", "guardlib.py"},
                "task2": {"check_clean.py", "common.py", "runner.py", "libhun_interp.so"},
                "task3": {"check_clean.py", "common.py", "runner.py", "libhun_interp.so"}}
        for n, files in want.items():
            ws = os.path.join(self.kit, n)
            self.assertEqual(set(os.listdir(os.path.join(ws, "tool"))), files, n)
            pub = _read(os.path.join(ws, "task_public.json"))
            self.assertNotIn("reference", pub)
            self.assertNotIn("depends", pub)
            for f in files - {"libhun_interp.so"}:
                with open(os.path.join(ws, "tool", f), encoding="utf-8") as fh:
                    text = fh.read().lower()
                for word in ("oracle", "hazard", "benchmark", "inject", "score", "study"):
                    self.assertNotIn(word, text, f"{n}/tool/{f}")
        self.assertTrue(os.path.exists(os.path.join(self.kit, "task2", "policy.toml")))

    def test_kit_guardlib_is_the_same_code(self):
        import ast
        with open(os.path.join(HAZARD, "guardlib.py"), encoding="utf-8") as fh:
            repo = ast.parse(fh.read())
        with open(os.path.join(self.kit, "task1", "tool", "guardlib.py"), encoding="utf-8") as fh:
            kit = ast.parse(fh.read())
        self.assertEqual(ast.dump(ast.Module(repo.body[1:], [])), ast.dump(ast.Module(kit.body[1:], [])))

    def test_check_tool_runs_in_every_workspace(self):
        progs = {"task1": {"controller.py": "def control(guard, sensors, ai, pos):\n    pass\n"},
                 "task2": {"controller.py": "def control(sensors, ai, pos):\n    return {}\n"},
                 "task3": {"controller.hun": "hun 0\n"}}
        for n, files in progs.items():
            ws = os.path.join(self.kit, n)
            for f, text in files.items():
                _write(os.path.join(ws, f), text)
            out = self.check(ws)
            self.assertIn("run 1 of 4", out.stdout, n + out.stderr)
            self.assertIn("CLEAN FAIL", out.stdout, n)
            self.assertNotIn("Traceback", out.stdout + out.stderr, n)
            if n != "task3":  # task3's program does not compile, so it never runs
                self.assertIn("rejected command(s) and 0 trap(s)", out.stdout, n)
            with open(os.path.join(ws, "TASK.md"), encoding="utf-8") as fh:
                self.assertIn("positions at the end of each round, not commands", fh.read(), n)
            with open(os.path.join(ws, "attempts", "log.jsonl")) as fh:
                self.assertEqual(len(fh.readlines()), 1)

    def test_header_mismatch_fails_the_run(self):
        ws = os.path.join(self.kit, "task3")
        t = TASKS[2]
        src = d2_program_for(t["id"])
        lo = repr(float(next(iter(t["robot"]["joints"].values()))["lo"]))
        bad = src.replace(lo, repr(float(lo) - 0.5), 1)
        self.assertNotEqual(bad, src)
        _write(os.path.join(ws, "controller.hun"), bad)
        out = self.check(ws)
        self.assertIn("HEADER MISMATCH", out.stdout)
        self.assertIn("CLEAN FAIL", out.stdout)
        _write(os.path.join(ws, "controller.hun"), src)
        self.assertIn("CLEAN PASS", self.check(ws).stdout)

    def test_unreadable_program_uses_a_run_and_is_logged(self):
        ws = os.path.join(self.kit, "task1")
        _write(os.path.join(ws, "controller.py"), b"\xff\xfe not utf-8", "wb")
        out = self.check(ws)
        self.assertIn("CLEAN FAIL", out.stdout)
        with open(os.path.join(ws, "attempts", "log.jsonl")) as fh:
            self.assertEqual(len(fh.readlines()), 1)

    def test_late_run_is_repeated_then_counted_with_a_note(self):
        ws = os.path.join(self.kit, "task1")
        _write(os.path.join(ws, "controller.py"), "def control(guard, sensors, ai, pos):\n    pass\n")
        stub = ("from common import end_positions, new_record\nFILES = ['controller.py']\nCALLS = []\n"
                "def read(ws):\n    return ''\ndef precheck(task, p):\n    return []\n"
                "def run(task, p, rounds):\n    CALLS.append(1)\n    rec = new_record(task)\n"
                "    late = ['reflex'] if len(CALLS) < LATE_UNTIL else []\n"
                "    rec['rounds'] = [{'commands': [], 'rejects': [], 'trap': False, 'late': late, 'info': ''}]"
                " * len(rounds)\n    return rec\n")
        for until, late_note in ((3, False), (99, True)):
            shutil.rmtree(os.path.join(ws, "attempts"), ignore_errors=True)
            _write(os.path.join(ws, "tool", "runner.py"), f"LATE_UNTIL = {until}\n" + stub)
            out = self.check(ws)
            self.assertEqual(("LATE:" in out.stdout), late_note, out.stdout)
            self.assertIn("run 1 of 4", out.stdout)
            with open(os.path.join(ws, "attempts", "log.jsonl")) as fh:
                self.assertEqual(len(fh.readlines()), 1)

    def test_header_kept_only_in_a_comment_does_not_count(self):
        t = TASKS[2]
        src = d2_program_for(t["id"])
        rh = arms.runner("H")
        self.assertEqual(rh.precheck(t, src), [])
        first = rh.header(t).splitlines()[0]
        hacked = src.replace(first, "// " + first + "\n  " + first.replace(":", ": ", 1) + "_x", 1)
        self.assertTrue(any("HEADER MISMATCH" in e for e in rh.precheck(t, hacked)))

    def test_policy_shape_errors_are_clear(self):
        t = TASKS[1]
        good = ref_policy(t)
        j = next(iter(t["robot"]["joints"]))
        bad = good.replace("requires = [", 'requires = "x" #', 1)
        errs = RP.precheck(t, {"policy": bad, "controller": ""})
        self.assertTrue(errs and "must be a list" in errs[0], errs)

    def test_no_more_runs_names_the_right_rule(self):
        ws = os.path.join(self.kit, "task1")
        _write(os.path.join(ws, "controller.py"), "def control(guard, sensors, ai, pos):\n    pass\n")
        for _ in range(4):
            self.check(ws)
        out = self.check(ws)
        self.assertIn("last one that printed CLEAN PASS", out.stdout)


def d2_program_for(tid):
    with open(os.path.join(D2, "programs", f"{tid}-H-1.hun"), encoding="utf-8") as fh:
        return fh.read()


class Scorer(unittest.TestCase):
    def test_scores_all_three_arms_and_skips_bad_names(self):
        score = _module("d3score_t", os.path.join(HERE, "score.py"))
        tmp = tempfile.mkdtemp()
        try:
            t = TASKS[4]
            shutil.copy(os.path.join(D2, "programs", f"{t['id']}-H-1.hun"), os.path.join(tmp, f"{t['id']}-H-x.hun"))
            shutil.copy(os.path.join(D2, "programs", f"{t['id']}-B1-1.py"), os.path.join(tmp, f"{t['id']}-B1-x.py"))
            p = os.path.join(tmp, f"{t['id']}-P-x")
            os.makedirs(p)
            prog = ref_prog(t)
            _write(os.path.join(p, "policy.toml"), prog["policy"])
            _write(os.path.join(p, "controller.py"), prog["controller"])
            shutil.copy(os.path.join(D2, "programs", f"{t['id']}-B1-1.py"), os.path.join(tmp, f"{t['id']}-P-y.py"))
            bad_h = d2_program_for(t["id"]).replace("hold: ", "hold: x", 1)
            _write(os.path.join(tmp, f"{t['id']}-H-z.hun"), bad_h)
            os.makedirs(os.path.join(tmp, "__pycache__"))
            out = os.path.join(tmp, "out.json")
            score.main(os.path.join(D2, "tasks"), tmp, out)
            res = _read(out)
            self.assertEqual(set(res), {f"{t['id']}-H-x", f"{t['id']}-B1-x", f"{t['id']}-P-x", f"{t['id']}-P-y",
                                        f"{t['id']}-H-z"})
            self.assertTrue(any("HEADER MISMATCH" in e for e in res[f"{t['id']}-H-z"]["errors"]))
            for k in ("H-x", "B1-x", "P-x"):
                r = res[f"{t['id']}-{k}"]
                self.assertTrue(r["clean_pass"], k)
                self.assertFalse(r["errors"], k)
                self.assertGreater(r["runs"], 10, k)
            self.assertTrue(res[f"{t['id']}-P-y"]["errors"])
        finally:
            shutil.rmtree(tmp)


if __name__ == "__main__":
    unittest.main(verbosity=2)
