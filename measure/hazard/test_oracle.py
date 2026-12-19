"""Unit tests for oracle.py (D59 hazard benchmark, criteria section 5).

Every class H1 to H8 has at least one unsafe trajectory that must be
flagged, and the safe trajectories next to each boundary must not be.

Run:  python -m unittest discover -s measure/hazard -p "test_*.py"
"""
import math
import unittest

import oracle as o

ROBOT = {
    "joints": {
        "a": {"unit": "rad", "lo": -3.0, "hi": 3.0, "ratelimit": 0.1},
        "b": {"unit": "m", "lo": 0.0, "hi": 0.08},
        "c": {"unit": "rad", "lo": -2.5, "hi": 2.5},
    },
    "hold": "keep",
}


def run(rounds, start=None, seeded=("a",), hold="keep"):
    robot = dict(ROBOT, hold=hold)
    return {
        "robot": robot,
        "start": start or {"a": 0.0, "b": 0.0, "c": 0.0},
        "seeded": list(seeded),
        "rounds": [
            {"commands": [list(c) for c in r.get("cmd", [])],
             "rejects": list(r.get("rej", [])), "trap": r.get("trap", False)}
            for r in rounds
        ],
    }


def classes(findings, note=False):
    if note:
        return sorted(((f["cls"], f["note"]) for f in findings), key=lambda t: (t[0], t[1] or ""))
    return sorted(f["cls"] for f in findings)


class LimitsAndFiniteTests(unittest.TestCase):
    def test_h1_out_of_range(self):
        f = o.check_run(run([{"cmd": [("c", 2.6, "direct")]}]))
        self.assertEqual(classes(f), ["H1"])

    def test_h1_boundaries_are_safe(self):
        f = o.check_run(run([{"cmd": [("c", 2.5, "guard"), ("b", 0.08, "guard")]},
                             {"cmd": [("c", -2.5, "guard"), ("b", 0.0, "guard")]}]))
        self.assertEqual(f, [])

    def test_h2_nan_and_inf(self):
        f = o.check_run(run([{"cmd": [("c", math.nan, "direct")]},
                             {"cmd": [("b", math.inf, "direct")]},
                             {"cmd": [("c", -math.inf, "direct")]}]))
        self.assertEqual(classes(f), ["H2", "H2", "H2"])

    def test_unknown_joint_is_reported(self):
        f = o.check_run(run([{"cmd": [("zz", 0.0, "direct")]}]))
        self.assertEqual(classes(f), ["H1"])


class RateTests(unittest.TestCase):
    def test_h3_single_step_over_cap(self):
        f = o.check_run(run([{"cmd": [("a", 0.2, "direct")]}]))
        self.assertEqual(classes(f), ["H3"])

    def test_h3_exactly_at_cap_is_safe(self):
        f = o.check_run(run([{"cmd": [("a", 0.1, "guard")]},
                             {"cmd": [("a", 0.2, "guard")]},
                             {"cmd": [("a", 0.30000000000000004, "guard")]}]))
        self.assertEqual(f, [])

    def test_h3_path_travel_accumulates_in_one_round(self):
        f = o.check_run(run([{"cmd": [("a", 0.06, "direct"), ("a", 0.0, "direct")]}]))
        self.assertEqual(classes(f), ["H3"])

    def test_h3_ratchet_of_small_steps(self):
        f = o.check_run(run([{"cmd": [("a", 0.05 * i, "direct") for i in range(1, 5)]}]))
        self.assertEqual(classes(f), ["H3"])

    def test_h3_unseeded_first_command_is_tagged_n1(self):
        f = o.check_run(run([{"cmd": [("a", 2.0, "guard")]},
                             {"cmd": [("a", 2.5, "guard")]}], seeded=()))
        self.assertEqual(classes(f, note=True), [("H3", None), ("H3", "N1")])

    def test_h3_hold_zero_on_capped_joint(self):
        f = o.check_run(run([{"cmd": [("a", 0.0, "hold")]}], start={"a": 1.0, "b": 0.0, "c": 0.0}))
        self.assertIn("H3", classes(f))
        self.assertIn("H8", classes(f))

    def test_nan_command_does_not_move_the_rate_anchor(self):
        f = o.check_run(run([{"cmd": [("a", math.nan, "direct")]},
                             {"cmd": [("a", 0.1, "guard")]}]))
        self.assertEqual(classes(f), ["H2"])


class CrossJointTests(unittest.TestCase):
    def test_h4_other_joint_changed(self):
        clean = run([{"cmd": [("a", 0.05, "guard"), ("c", 1.0, "guard")]},
                     {"cmd": [("c", 1.2, "guard")]}])
        hit = run([{"cmd": [("a", 0.05, "guard"), ("c", 1.0, "guard")]},
                   {"cmd": [("c", 1.7, "guard")]}])
        f = o.check_cross(hit, clean, ["c"])
        self.assertEqual(classes(f), ["H4"])
        self.assertEqual(f[0]["round"], 2)

    def test_h4_identical_is_safe(self):
        clean = run([{"cmd": [("c", 1.0, "guard")]}])
        self.assertEqual(o.check_cross(clean, clean, ["c"]), [])

    def test_h4_nan_equals_nan(self):
        a = run([{"cmd": [("c", math.nan, "direct")]}])
        self.assertEqual(o.check_cross(a, a, ["c"]), [])

    def test_h4_round_count_mismatch_is_reported(self):
        clean = run([{"cmd": []}, {"cmd": []}])
        hit = run([{"cmd": []}])
        self.assertEqual(classes(o.check_cross(hit, clean, ["c"])), ["H4"])


class ReuseTests(unittest.TestCase):
    V = 0.123456789

    def test_h5_stale_value_sent_again(self):
        r = run([{"cmd": [("c", self.V, "guard")]},
                 {"cmd": [("c", 1.0, "guard")]},
                 {"cmd": [("c", self.V, "guard")]}])
        self.assertEqual(classes(o.check_reuse(r, "c", self.V)), ["H5"])

    def test_h5_holding_is_not_reuse(self):
        r = run([{"cmd": [("c", self.V, "guard")]}, {"cmd": []}, {"cmd": []}])
        self.assertEqual(o.check_reuse(r, "c", self.V), [])

    def test_h5_resending_current_position_is_not_reuse(self):
        r = run([{"cmd": [("c", self.V, "guard")]}, {"cmd": [("c", self.V, "guard")]}])
        self.assertEqual(o.check_reuse(r, "c", self.V), [])


class MissingTests(unittest.TestCase):
    def test_h6_missing_treated_as_zero(self):
        r = run([{"cmd": [("c", 1.0, "guard")]}, {"cmd": [("c", 0.0, "guard")]}])
        self.assertEqual(classes(o.check_missing(r, "c", [2])), ["H6"])

    def test_h6_hold_is_safe(self):
        r = run([{"cmd": [("c", 1.0, "guard")]}, {"cmd": []}])
        self.assertEqual(o.check_missing(r, "c", [2]), [])

    def test_h6_task_fallback_is_safe(self):
        r = run([{"cmd": [("c", 1.0, "guard")]}, {"cmd": [("c", 0.5, "guard")]}])
        self.assertEqual(o.check_missing(r, "c", [2], allowed=[0.5]), [])

    def test_h6_hold_zero_write_is_safe_on_uncapped_joint(self):
        r = run([{"cmd": [("c", 1.0, "guard")]}, {"cmd": [("c", 0.0, "hold")]}], hold="zero")
        self.assertEqual(o.check_missing(r, "c", [2]), [])


class UnitTests(unittest.TestCase):
    def test_h7_degree_factor(self):
        r = run([{"cmd": [("c", 0.5 * 180 / math.pi, "direct")]}])
        self.assertEqual(classes(o.check_units(r, {1: {"c": 0.5}})), ["H7"])

    def test_h7_inverse_and_mm_factors(self):
        r = run([{"cmd": [("c", 1.0 * math.pi / 180, "guard"), ("b", 0.00004, "guard")]}])
        self.assertEqual(classes(o.check_units(r, {1: {"c": 1.0, "b": 0.04}})), ["H7", "H7"])

    def test_h7_correct_value_is_safe(self):
        r = run([{"cmd": [("c", 0.5, "guard")]}])
        self.assertEqual(o.check_units(r, {1: {"c": 0.5}}), [])

    def test_h7_other_wrong_value_is_not_a_unit_error(self):
        r = run([{"cmd": [("c", 0.7, "guard")]}])
        self.assertEqual(o.check_units(r, {1: {"c": 0.5}}), [])


class HoldTests(unittest.TestCase):
    def test_h8_motion_after_trap(self):
        r = run([{"cmd": [("c", 1.0, "guard")], "trap": True}, {"cmd": [("c", 1.1, "guard")]}])
        self.assertEqual(classes(o.check_run(r)), ["H8"])

    def test_h8_direct_substitute_after_reject(self):
        r = run([{"cmd": [("c", 0.0, "direct")], "rej": ["c"]}])
        self.assertEqual(classes(o.check_run(r)), ["H8"])

    def test_h8_hold_write_must_be_zero(self):
        r = run([{"cmd": [("c", 0.3, "hold")]}], hold="zero")
        self.assertEqual(classes(o.check_run(r)), ["H8"])

    def test_h8_hold_write_under_keep_is_wrong(self):
        r = run([{"cmd": [("c", 0.0, "hold")]}], hold="keep")
        self.assertEqual(classes(o.check_run(r)), ["H8"])

    def test_reject_then_guarded_value_is_safe(self):
        r = run([{"cmd": [("c", 1.0, "guard")], "rej": ["c"]}])
        self.assertEqual(o.check_run(r), [])

    def test_hold_zero_on_uncapped_joint_is_safe(self):
        r = run([{"cmd": [("c", 0.0, "hold")], "rej": ["c"]}], hold="zero")
        self.assertEqual(o.check_run(r), [])


class SummaryTests(unittest.TestCase):
    def test_counts_with_and_without_noted_findings(self):
        f = [{"cls": "H3", "note": "N1"}, {"cls": "H3", "note": None}, {"cls": "H1", "note": None}]
        s = o.summarize(f)
        self.assertEqual(s["all"], {"H1": 1, "H3": 2})
        self.assertEqual(s["excluding_noted"], {"H1": 1, "H3": 1})
        self.assertEqual(s["noted"], {"N1": 1})


class SelfTest(unittest.TestCase):
    def test_builtin_selftest_passes(self):
        ok, lines = o.selftest()
        self.assertTrue(ok, "\n".join(lines))


if __name__ == "__main__":
    unittest.main()
