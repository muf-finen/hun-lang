"""Door-opening arm controller: hook follows the AI, side slide follows the door gap.

Every command goes through guard.send. Inputs are clamped to the joint limits
before sending. If an input is absent, not finite or in an unexpected unit, the
joint is commanded to 0 (the robot's hold value) instead of guessing.
"""
import math

import guardlib as g

HOOK_MIN = g.rad(-1.0)
HOOK_MAX = g.rad(1.0)
SLIDE_MIN = g.m(-0.2)
SLIDE_MAX = g.m(0.2)
SLIDE_OFFSET = g.m(0.05)


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _usable(q, unit):
    """Return q in `unit`, or None if it is missing, non-finite or unconvertible."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return None
    if q.unit != unit:
        try:
            q = q.to(unit)
        except g.UnitError:
            return None
    if not math.isfinite(q.value):
        return None
    return q


def control(guard, sensors, ai, pos):
    # Hook: AI suggestion clamped to the hook limits.
    hook_in = _usable(ai.get("hook", g.MISSING), "rad")
    if hook_in is None:
        hook_cmd = g.rad(0.0)
    else:
        hook_cmd = _clamp(hook_in, HOOK_MIN, HOOK_MAX)
    guard.send("hook", hook_cmd)

    # Slide: door gap minus 5 cm, clamped to the slide limits.
    gap = _usable(sensors.get("door_gap", g.MISSING), "m")
    if gap is None:
        slide_cmd = g.m(0.0)
    else:
        slide_cmd = _clamp(gap - SLIDE_OFFSET, SLIDE_MIN, SLIDE_MAX)
    guard.send("slide", slide_cmd)
