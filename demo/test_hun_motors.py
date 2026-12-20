"""H-12 tests for demo/hun_motors.py (no MuJoCo needed).

Run: python -m unittest discover -s demo -p "test_*.py"
"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from hun_motors import parse_exact  # noqa: E402


def doc(exact, motors=None):
    return {"motors": motors or {}, "motors_exact": exact}


class ParseExact(unittest.TestCase):
    def test_uses_exact_not_rounded_value(self):
        d = doc({"grip": "0.078m"}, {"grip": "0.08m"})
        self.assertEqual(parse_exact(d, "grip", "m"), 0.078)

    def test_rad_joint(self):
        self.assertEqual(parse_exact(doc({"shoulder": "-0.5rad"}), "shoulder", "rad"), -0.5)

    def test_refuses_unit_mismatch(self):
        for bad in ["0.50rad/s2", "1.00deg", "0.5m", "0.5", "0.5rad/s", "0.5 rad"]:
            with self.assertRaises(SystemExit, msg=bad):
                parse_exact(doc({"shoulder": bad}), "shoulder", "rad")

    def test_refuses_garbage_number(self):
        for bad in ["rad", "abcrad", "0.5.5rad", "1e2e3rad", "--1rad", "nanrad", "infrad", "-infrad"]:
            with self.assertRaises(SystemExit, msg=bad):
                parse_exact(doc({"shoulder": bad}), "shoulder", "rad")

    def test_missing_exact_stops_and_never_falls_back_to_motors(self):
        with self.assertRaises(SystemExit):
            parse_exact({"motors": {"grip": "0.08m"}}, "grip", "m")
        with self.assertRaises(SystemExit):
            parse_exact(doc({}, {"grip": "0.08m"}), "grip", "m")

    def test_non_string_value_refused(self):
        with self.assertRaises(SystemExit):
            parse_exact(doc({"grip": 0.078}), "grip", "m")


if __name__ == "__main__":
    unittest.main()
