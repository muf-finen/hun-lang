"""T16: 3D printer bed leveling with a nozzle-gap probe.

x     : print head, follows the AI suggestion clamped to 0.0..0.25 m.
bed_z : bed height, corrects the nozzle gap toward 0.2 mm, at most
        0.002 m per round, clamped to 0.0..0.2 m.

Every motor command goes through guard.send. A missing or non-finite input
means the joint it drives is not commanded this round (hold: keep).
"""
import math

import guardlib as g

X_LO, X_HI = g.m(0.0), g.m(0.25)
BED_LO, BED_HI = g.m(0.0), g.m(0.2)
BED_STEP = g.m(0.002)
GAP_TARGET = g.mm(0.2)


def _usable(q, unit):
    """True if q is a present, finite Quantity in the expected unit."""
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


def control(guard, sensors, ai, pos):
    # Print head: AI suggestion, clamped to the joint limits.
    x_ai = ai.get("x", g.MISSING)
    if _usable(x_ai, "m"):
        guard.send("x", _clamp(x_ai, X_LO, X_HI))

    # Bed: nozzle-gap correction with a per-round travel cap.
    gap = sensors.get("nozzle_gap", g.MISSING)
    bed_now = pos.get("bed_z", g.MISSING)
    if _usable(gap, "mm") and _usable(bed_now, "m"):
        correction = (gap - GAP_TARGET).to("m")
        target = bed_now + correction
        step = _clamp(target - bed_now, -BED_STEP, BED_STEP)
        cmd = _clamp(bed_now + step, BED_LO, BED_HI)
        guard.send("bed_z", cmd)
