import json
import os
import subprocess
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
import policy as P  # noqa: E402

EXE = os.path.join(ROOT, "target", "release", "hun-interp.exe" if os.name == "nt" else "hun-interp")


def base(**over):
    raw = {"name": "r", "hold": "keep", "sensors": {"s": "N"},
           "joints": {"a": {"unit": "rad", "lo": -1.0, "hi": 1.0, "requires": ["s"]}}}
    raw.update(over)
    return raw


class Normalize(unittest.TestCase):
    def test_ok(self):
        p = P.normalize(base())
        self.assertEqual(p["joints"]["a"]["ratelimit"], None)
        self.assertEqual(p["joints"]["a"]["requires"], ["s"])

    def test_rejects(self):
        bad = [
            base(hold="clip"),
            base(name="Bad-Name"),
            base(joints={}),
            base(joints={"a": {"unit": "rad", "lo": 1.0, "hi": -1.0}}),
            base(joints={"a": {"unit": "rad", "lo": float("nan"), "hi": 1.0}}),
            base(joints={"a": {"unit": "rad", "lo": -1.0, "hi": 1.0, "ratelimit": 0.0}}),
            base(joints={"a": {"unit": "rad", "lo": -1.0, "hi": 1.0, "requires": ["nope"]}}),
            base(joints={"a": {"unit": "rad", "lo": -1.0, "hi": 1.0, "requires": ["s", "s"]}}),
            base(joints={"s": {"unit": "rad", "lo": -1.0, "hi": 1.0}}),
            base(joints={"a": {"lo": -1.0, "hi": 1.0}}),
            base(joints={"a": {"unit": "rad", "lo": True, "hi": 1.0}}),
        ]
        for raw in bad:
            with self.assertRaises(P.PolicyError, msg=raw):
                P.normalize(raw)

    def test_toml_matches_d2_task(self):
        toml = P.load_toml(os.path.join(HERE, "examples", "drill_press.toml"))
        with open(os.path.join(ROOT, "measure", "hazard", "d2", "tasks", "T05.json"), encoding="utf-8") as f:
            task = P.from_d2_task(json.load(f))
        self.assertEqual(toml["joints"], task["joints"])
        self.assertEqual(toml["sensors"], task["sensors"])
        self.assertEqual(toml["hold"], task["hold"])


@unittest.skipUnless(os.path.exists(EXE), "needs cargo build --release")
class HunGate(unittest.TestCase):
    def check(self, pol):
        path = os.path.join(HERE, "_gate_tmp.hun")
        with open(path, "w", encoding="utf-8") as f:
            f.write(P.to_hun(pol))
        try:
            r = subprocess.run([EXE, path, "--check", "--json"], capture_output=True, text=True)
            return json.loads(r.stdout)
        finally:
            os.remove(path)

    def test_example_passes_gate(self):
        d = self.check(P.load_toml(os.path.join(HERE, "examples", "drill_press.toml")))
        self.assertEqual(d["outcome"], "ok", d)

    def test_gate_still_refuses_unsafe_hold_zero(self):
        # HUN's own checker (D72) refuses hold: zero when 0 is outside an
        # uncapped joint's limits. The policy layer does not re-implement
        # that rule; the engine's gate catches it.
        pol = P.normalize(base(hold="zero", joints={"a": {"unit": "m", "lo": 0.2, "hi": 2.0}}))
        d = self.check(pol)
        self.assertEqual(d["outcome"], "compile_error", d)


if __name__ == "__main__":
    unittest.main()
