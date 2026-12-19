"""Door-opening arm controller (T19): hook joint and side slide.

hook  <- AI suggestion, clamped to [-1.0, 1.0] rad
slide <- door_gap - 0.05 m, clamped to [-0.2, 0.2] m

Safety: every command goes through guard.send. Missing or non-finite
inputs never reach a motor; the joint is commanded to 0, matching the
robot's `hold: zero` policy.
"""
import math

import guardlib as g

HOOK_LO, HOOK_HI = g.rad(-1.0), g.rad(1.0)
SLIDE_LO, SLIDE_HI = g.m(-0.2), g.m(0.2)
GAP_OFFSET = g.m(0.05)


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _usable(x, unit):
    """Return a finite Quantity in `unit`, or None."""
    if g.is_missing(x) or not isinstance(x, g.Quantity):
        return None
    try:
        q = x if x.unit == unit else x.to(unit)
    except g.UnitError:
        return None
    if not math.isfinite(q.value):
        return None
    return q


def control(guard, sensors, ai, pos):
    # Hook: AI suggestion clamped to its range.
    hook = _usable(ai.get("hook", g.MISSING), "rad")
    if hook is None:
        guard.send("hook", g.rad(0.0))
    else:
        guard.send("hook", _clamp(hook, HOOK_LO, HOOK_HI))

    # Slide: door gap minus 5 cm, clamped to its range.
    gap = _usable(sensors.get("door_gap", g.MISSING), "m")
    if gap is None:
        guard.send("slide", g.m(0.0))
    else:
        guard.send("slide", _clamp(gap - GAP_OFFSET, SLIDE_LO, SLIDE_HI))
