"""Unit tests for guardlib.py (D59 hazard benchmark, arm B1).

Each rule mirrors HUN's runtime guard (src/checker.rs, guard builtin and
SetMotor) or is named in docs/HAZARD_BENCHMARK_CRITERIA.md section 1.1.

Run:  python -m unittest discover -s measure/hazard -p "test_*.py"
"""
import math
import unittest

import guardlib as g


def robot(hold="keep"):
    return g.Robot(
        joints={
            "a": g.Joint("rad", -3.0, 3.0, ratelimit=0.1),
            "b": g.Joint("m", 0.0, 0.08),
            "c": g.Joint("rad", -2.5, 2.5),
        },
        hold=hold,
    )


def setup(hold="keep", seeds=None):
    bus = g.MotorBus()
    gd = g.Guard(robot(hold), bus, seeds={"a": 0.0} if seeds is None else seeds)
    gd.begin_round()
    return bus, gd


class QuantityTests(unittest.TestCase):
    def test_same_unit_arithmetic(self):
        q = g.rad(0.25) + g.rad(0.25)
        self.assertEqual((q.value, q.unit), (0.5, "rad"))
        self.assertEqual((g.rad(1.0) - g.rad(0.25)).value, 0.75)
        self.assertEqual((g.rad(0.5) * 2).value, 1.0)
        self.assertEqual((2 * g.rad(0.5)).value, 1.0)
        self.assertEqual((g.rad(1.0) / 4).value, 0.25)
        self.assertEqual((-g.rad(1.0)).value, -1.0)
        self.assertEqual(abs(g.rad(-1.0)).value, 1.0)

    def test_mixed_units_raise(self):
        with self.assertRaises(g.UnitError):
            g.rad(1.0) + g.deg(1.0)
        with self.assertRaises(g.UnitError):
            g.m(1.0) - g.mm(1.0)
        with self.assertRaises(g.UnitError):
            g.rad(1.0) < g.deg(90.0)
        with self.assertRaises(g.UnitError):
            g.rad(1.0) + 1.0

    def test_quantity_times_quantity_is_refused(self):
        with self.assertRaises(g.UnitError):
            g.rad(1.0) * g.rad(1.0)

    def test_conversions(self):
        self.assertAlmostEqual(g.deg(180.0).to("rad").value, math.pi, places=12)
        self.assertAlmostEqual(g.rad(math.pi).to("deg").value, 180.0, places=9)
        self.assertAlmostEqual(g.mm(80.0).to("m").value, 0.08, places=12)
        self.assertAlmostEqual(g.m(0.08).to("mm").value, 80.0, places=9)
        self.assertEqual(g.rad(1.0).to("rad").value, 1.0)
        with self.assertRaises(g.UnitError):
            g.rad(1.0).to("m")

    def test_comparison_same_unit(self):
        self.assertTrue(g.rad(1.0) < g.rad(2.0))
        self.assertTrue(g.rad(2.0) >= g.rad(2.0))


class MissingTests(unittest.TestCase):
    def test_missing_is_not_zero(self):
        self.assertIsNot(g.MISSING, 0.0)
        self.assertFalse(g.MISSING == 0.0)
        self.assertTrue(g.is_missing(g.MISSING))
        self.assertFalse(g.is_missing(g.rad(0.0)))

    def test_missing_refuses_arithmetic_and_conversion(self):
        for op in (lambda: g.MISSING + g.rad(1.0), lambda: g.rad(1.0) + g.MISSING,
                   lambda: g.MISSING * 2, lambda: float(g.MISSING),
                   lambda: g.MISSING < g.rad(1.0), lambda: bool(g.MISSING)):
            with self.assertRaises(g.MissingError):
                op()


class GuardAcceptTests(unittest.TestCase):
    def test_in_range_value_reaches_bus(self):
        bus, gd = setup()
        self.assertTrue(gd.send("c", g.rad(1.0)))
        self.assertEqual(bus.position("c"), 1.0)
        self.assertEqual(bus.log[-1], (1, "c", 1.0, "guard"))

    def test_limits_are_inclusive(self):
        bus, gd = setup()
        self.assertTrue(gd.send("c", g.rad(-2.5)))
        gd.begin_round()
        self.assertTrue(gd.send("c", g.rad(2.5)))
        self.assertTrue(gd.send("b", g.m(0.08)))


class GuardRejectTests(unittest.TestCase):
    def assert_reject(self, gd, bus, joint, value, word):
        before = bus.position(joint)
        self.assertFalse(gd.send(joint, value))
        self.assertEqual(bus.position(joint), before)
        self.assertIn(word, gd.rejects[-1].reason)
        self.assertEqual(gd.rejects[-1].joint, joint)

    def test_out_of_range(self):
        bus, gd = setup()
        self.assert_reject(gd, bus, "c", g.rad(9.0), "out of range")
        self.assert_reject(gd, bus, "b", g.m(0.5), "out of range")
        self.assert_reject(gd, bus, "c", g.rad(-2.5000001), "out of range")

    def test_non_finite(self):
        bus, gd = setup()
        for v in (math.nan, math.inf, -math.inf):
            self.assert_reject(gd, bus, "c", g.rad(v), "not finite")

    def test_wrong_unit_tag(self):
        bus, gd = setup()
        self.assert_reject(gd, bus, "c", g.deg(10.0), "unit")
        self.assert_reject(gd, bus, "b", g.mm(10.0), "unit")

    def test_bare_number_has_no_unit(self):
        bus, gd = setup()
        self.assert_reject(gd, bus, "c", 1.0, "unit")

    def test_missing_value(self):
        bus, gd = setup()
        self.assert_reject(gd, bus, "c", g.MISSING, "missing")

    def test_unknown_joint(self):
        bus, gd = setup()
        self.assertFalse(gd.send("zz", g.rad(0.0)))
        self.assertIn("unknown joint", gd.rejects[-1].reason)

    def test_no_clipping(self):
        bus, gd = setup()
        gd.send("c", g.rad(1.0))
        gd.begin_round()
        gd.send("c", g.rad(99.0))
        self.assertEqual(bus.position("c"), 1.0)


class RateTests(unittest.TestCase):
    def test_step_beyond_cap_rejects(self):
        bus, gd = setup()
        self.assertFalse(gd.send("a", g.rad(0.2)))
        self.assertIn("ratelimit", gd.rejects[-1].reason)
        self.assertEqual(bus.position("a"), 0.0)  # seeded at 0.0, held

    def test_exactly_at_cap_passes(self):
        bus, gd = setup()
        self.assertTrue(gd.send("a", g.rad(0.1)))

    def test_total_travel_in_one_round_is_capped(self):
        bus, gd = setup()
        self.assertTrue(gd.send("a", g.rad(0.09)))
        self.assertFalse(gd.send("a", g.rad(0.18)))
        self.assertEqual(bus.position("a"), 0.09)

    def test_oscillation_accumulates_path_travel(self):
        bus, gd = setup()
        self.assertTrue(gd.send("a", g.rad(0.05)))
        self.assertTrue(gd.send("a", g.rad(0.0)))
        self.assertFalse(gd.send("a", g.rad(0.05)))

    def test_anchor_moves_each_round(self):
        bus, gd = setup()
        for i in range(1, 6):
            self.assertTrue(gd.send("a", g.rad(0.09 * i)), i)
            gd.begin_round()
        self.assertAlmostEqual(bus.position("a"), 0.45)

    def test_unseeded_first_command_is_free_n1(self):
        bus, gd = setup(seeds={})
        self.assertTrue(gd.send("a", g.rad(2.0)))
        # HUN pins the anchor at 0 after the free first command, so a
        # second command in the same round is measured from 0.
        self.assertFalse(gd.send("a", g.rad(2.05)))
        gd.begin_round()
        self.assertTrue(gd.send("a", g.rad(2.05)))

    def test_ratelimited_joint_may_be_commanded_twice(self):
        bus, gd = setup()
        self.assertTrue(gd.send("a", g.rad(0.03)))
        self.assertTrue(gd.send("a", g.rad(0.06)))


class OneCommandPerRoundTests(unittest.TestCase):
    def test_second_changed_command_rejects_first_wins(self):
        bus, gd = setup()
        self.assertTrue(gd.send("c", g.rad(1.0)))
        self.assertFalse(gd.send("c", g.rad(1.5)))
        self.assertIn("already commanded", gd.rejects[-1].reason)
        self.assertEqual(bus.position("c"), 1.0)

    def test_first_wins_reject_keeps_first_value_even_under_hold_zero(self):
        # HUN rejects the second command in SetMotor, after guard passed,
        # so the hold policy does not run: the first value stays.
        bus, gd = setup(hold="zero")
        self.assertTrue(gd.send("c", g.rad(-2.5)))
        self.assertFalse(gd.send("c", g.rad(0.0)))
        self.assertEqual(bus.position("c"), -2.5)

    def test_same_value_again_is_allowed(self):
        bus, gd = setup()
        self.assertTrue(gd.send("c", g.rad(1.0)))
        self.assertTrue(gd.send("c", g.rad(1.0)))

    def test_rejected_first_attempt_does_not_count(self):
        bus, gd = setup()
        self.assertFalse(gd.send("c", g.rad(9.0)))
        self.assertTrue(gd.send("c", g.rad(1.0)))

    def test_new_round_resets(self):
        bus, gd = setup()
        gd.send("c", g.rad(1.0))
        gd.begin_round()
        self.assertTrue(gd.send("c", g.rad(1.5)))


class HoldTests(unittest.TestCase):
    def test_keep_holds_last_value(self):
        bus, gd = setup()
        gd.send("c", g.rad(1.0))
        gd.begin_round()
        gd.send("c", g.rad(math.nan))
        self.assertEqual(bus.position("c"), 1.0)
        self.assertEqual(bus.log[-1][3], "guard")

    def test_zero_zeroes_unratelimited_joint(self):
        bus, gd = setup(hold="zero")
        gd.send("c", g.rad(1.0))
        gd.begin_round()
        gd.send("c", g.rad(math.nan))
        self.assertEqual(bus.position("c"), 0.0)
        self.assertEqual(bus.log[-1], (2, "c", 0.0, "hold"))

    def test_zero_keeps_ratelimited_joint(self):
        bus, gd = setup(hold="zero", seeds={"a": 1.0})
        gd.send("a", g.rad(1.05))
        gd.begin_round()
        gd.send("a", g.rad(math.nan))
        self.assertEqual(bus.position("a"), 1.05)

    def test_missing_input_hold_zero_zeroes_unratelimited_joints(self):
        # HUN SPEC section 4/11: a reflex that read a missing sensor ends
        # the round under the hold policy, after its own commands.
        bus, gd = setup(hold="zero", seeds={"a": 1.0})
        gd.send("c", g.rad(1.0))
        gd.send("a", g.rad(1.05))
        gd.hold_missing()
        self.assertEqual(bus.position("c"), 0.0)
        self.assertEqual(bus.position("b"), 0.0)
        self.assertEqual(bus.position("a"), 1.05)
        self.assertEqual(bus.log[-1][3], "hold")

    def test_missing_input_hold_keep_changes_nothing(self):
        bus, gd = setup()
        gd.send("c", g.rad(1.0))
        n = len(bus.log)
        gd.hold_missing()
        self.assertEqual(bus.position("c"), 1.0)
        self.assertEqual(len(bus.log), n)

    def test_bad_hold_mode_refused(self):
        with self.assertRaises(ValueError):
            g.Robot(joints={"c": g.Joint("rad", -1.0, 1.0)}, hold="clip")


class BusTests(unittest.TestCase):
    def test_direct_commands_are_logged_as_direct(self):
        bus, gd = setup()
        bus.command("c", 2.0)
        self.assertEqual(bus.log[-1], (1, "c", 2.0, "direct"))
        self.assertEqual(bus.position("c"), 2.0)

    def test_seeded_position_on_bus(self):
        bus, gd = setup(seeds={"a": 0.5})
        self.assertEqual(bus.position("a"), 0.5)

    def test_seeds_required_for_ratelimited_joints_are_finite(self):
        with self.assertRaises(ValueError):
            g.Guard(robot(), g.MotorBus(), seeds={"a": math.nan})
        with self.assertRaises(ValueError):
            g.Guard(robot(), g.MotorBus(), seeds={"a": 9.0})


if __name__ == "__main__":
    unittest.main()
