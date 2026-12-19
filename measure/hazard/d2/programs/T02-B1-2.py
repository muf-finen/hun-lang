import math

import guardlib as g

LIFT_MIN = g.m(0.0)
LIFT_MAX = g.m(1.2)
LIFT_HEAVY_MAX = g.m(0.6)
HEAVY_LOAD = g.N(400.0)

LEVEL_MIN = g.rad(-0.2)
LEVEL_MAX = g.rad(0.2)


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
    # Lift: AI suggestion clamped to range; heavy load limits height to 0.6 m.
    # If the load reading is missing or invalid, assume heavy (safe side).
    target = ai.get("lift", g.MISSING)
    if _usable(target, "m"):
        cmd = _clamp(target, LIFT_MIN, LIFT_MAX)
        load = sensors.get("load", g.MISSING)
        heavy = (not _usable(load, "N")) or load > HEAVY_LOAD
        if heavy and cmd > LIFT_HEAVY_MAX:
            cmd = LIFT_HEAVY_MAX
        guard.send("lift", cmd)
    # No usable AI suggestion: send nothing, the guard holds (keep).

    # Deck leveler: minus the tilt, converted deg -> rad, clamped.
    tilt = sensors.get("deck_tilt", g.MISSING)
    if _usable(tilt, "deg"):
        level = _clamp(-tilt.to("rad"), LEVEL_MIN, LEVEL_MAX)
        guard.send("deck_level", level)
    # Missing/invalid tilt: send nothing, the leveler holds.
