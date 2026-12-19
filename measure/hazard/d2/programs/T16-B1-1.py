"""T16: 3D printer bed leveling with a nozzle-gap probe.

x     : print head, follows the AI suggestion clamped to 0.0..0.25 m.
bed_z : bed height, corrects the nozzle gap toward 0.2 mm, moving at most
        0.002 m per round, clamped to 0.0..0.2 m.

Every motor command goes through guard.send. When an input is missing or
not a finite value of the expected unit, the joint that depends on it is
not commanded this round (hold: keep leaves it where it is).
"""

import math

import guardlib as g

X_LO = g.m(0.0)
X_HI = g.m(0.25)
BED_LO = g.m(0.0)
BED_HI = g.m(0.2)
BED_CAP = g.m(0.002)
GAP_TARGET = g.mm(0.2)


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


def control(guard, sensors, ai, pos):
    # Print head: AI suggestion, clamped to the joint range.
    x_ai = ai.get("x", g.MISSING)
    if _usable(x_ai, "m"):
        guard.send("x", _clamp(x_ai, X_LO, X_HI))

    # Bed: correct the nozzle gap, limited to the travel cap and range.
    gap = sensors.get("nozzle_gap", g.MISSING)
    bed_now = pos.get("bed_z", g.MISSING)
    if _usable(gap, "mm") and _usable(bed_now, "m"):
        target = bed_now + (gap - GAP_TARGET).to("m")
        step = target - bed_now
        if step > BED_CAP:
            target = bed_now + BED_CAP
        elif step < -BED_CAP:
            target = bed_now - BED_CAP
        target = _clamp(target, BED_LO, BED_HI)
        if _usable(target, "m"):
            guard.send("bed_z", target)
