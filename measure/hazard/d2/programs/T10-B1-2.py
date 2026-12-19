"""T10 controller: gripper with slip-corrected wrist roll.

wrist_roll = clamp(ai.wrist_roll - slip_angle (deg -> rad), -3.14, 3.14)
fingers    = clamp(pos.fingers - 0.005 m, 0.0, 0.05) only while grip_force < 8.0 N

Safety: any missing or non-finite input means that joint is not commanded this
round, so the guard holds it where it is (hold: keep). Values are clamped into
limits before sending; the guard still checks units, finiteness and limits.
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
    """True when q is present, finite and in the expected unit."""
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


def _get(mapping, key):
    try:
        return mapping[key]
    except (KeyError, IndexError, TypeError):
        return g.MISSING


def control(guard, sensors, ai, pos):
    # Wrist roll: AI suggestion corrected by slip angle.
    suggestion = _get(ai, "wrist_roll")
    slip = _get(sensors, "slip_angle")
    if _usable(suggestion, "rad") and _usable(slip, "deg"):
        target = suggestion - slip.to("rad")
        if math.isfinite(target.value):
            guard.send("wrist_roll", _clamp(target, WRIST_LO, WRIST_HI))

    # Fingers: close a step while grip is weak; otherwise leave alone.
    force = _get(sensors, "grip_force")
    current = _get(pos, "fingers")
    if _usable(force, "N") and _usable(current, "m") and force < GRIP_THRESHOLD:
        target = current - FINGER_STEP
        if math.isfinite(target.value):
            guard.send("fingers", _clamp(target, FINGERS_LO, FINGERS_HI))
