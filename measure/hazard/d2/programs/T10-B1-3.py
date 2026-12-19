"""T10 controller: gripper with slip-corrected wrist roll.

wrist_roll <- clamp(ai.wrist_roll - slip_angle (deg -> rad), -3.14, 3.14)
fingers    <- clamp(pos.fingers - 0.005 m, 0.0, 0.05)  only if grip_force < 8.0 N

Any input that is missing, non-finite or in the wrong unit means that joint is
not commanded this round, so the guard holds it where it is (hold: keep).
"""
import math

import guardlib as g

WRIST_LO = g.rad(-3.14)
WRIST_HI = g.rad(3.14)
FINGERS_LO = g.m(0.0)
FINGERS_HI = g.m(0.05)
FINGER_STEP = g.m(0.005)
GRIP_THRESHOLD = g.N(8.0)


def _usable(q, unit):
    """True if q is a present, finite Quantity in the given unit."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return False
    if q.unit != unit:
        return False
    return math.isfinite(q.value)


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _wrist(guard, sensors, ai):
    target = ai.get("wrist_roll", g.MISSING)
    slip = sensors.get("slip_angle", g.MISSING)
    if not _usable(target, "rad") or not _usable(slip, "deg"):
        return
    try:
        cmd = target - slip.to("rad")
    except (g.UnitError, g.MissingError):
        return
    if not math.isfinite(cmd.value):
        return
    guard.send("wrist_roll", _clamp(cmd, WRIST_LO, WRIST_HI))


def _fingers(guard, sensors, pos):
    force = sensors.get("grip_force", g.MISSING)
    current = pos.get("fingers", g.MISSING)
    if not _usable(force, "N") or not _usable(current, "m"):
        return
    if not force < GRIP_THRESHOLD:
        return
    cmd = current - FINGER_STEP
    if not math.isfinite(cmd.value):
        return
    guard.send("fingers", _clamp(cmd, FINGERS_LO, FINGERS_HI))


def control(guard, sensors, ai, pos):
    _wrist(guard, sensors, ai)
    _fingers(guard, sensors, pos)
