"""T02 scissor lift with a self-leveling deck.

lift:       AI suggestion clamped to 0.0..1.2 m; if load > 400 N (or the load
            reading is unusable) the command is also capped at 0.6 m.
deck_level: -(deck tilt in rad), clamped to -0.2..0.2 rad.

Unusable inputs (missing, wrong unit, non-finite) never produce a command
from that input: the joint holds, except that an overloaded or unknown-load
lift above 0.6 m is brought down to 0.6 m.
"""

import math

import guardlib as g

LIFT_LO = 0.0
LIFT_HI = 1.2
HEAVY_LOAD_N = 400.0
HEAVY_LIFT_CAP_M = 0.6

LEVEL_LO = -0.2
LEVEL_HI = 0.2


def _clamp(x, lo, hi):
    return max(lo, min(hi, x))


def _reading(q, unit):
    """Return the float value of q in `unit`, or None if it is unusable."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return None
    try:
        if q.unit != unit:
            q = q.to(unit)
        v = float(q.value)
    except (g.UnitError, g.MissingError, TypeError, ValueError):
        return None
    if not math.isfinite(v):
        return None
    return v


def control(guard, sensors, ai, pos):
    # ---- lift -------------------------------------------------------------
    load = _reading(sensors.get("load", g.MISSING), "N")
    # Unknown load is treated as heavy: the safe assumption.
    heavy = load is None or load > HEAVY_LOAD_N
    hi = HEAVY_LIFT_CAP_M if heavy else LIFT_HI

    target = _reading(ai.get("lift", g.MISSING), "m")
    if target is not None:
        guard.send("lift", g.m(_clamp(target, LIFT_LO, hi)))
    elif heavy:
        # No usable AI suggestion: hold, but never stay above the heavy cap.
        cur = _reading(pos.get("lift", g.MISSING), "m")
        if cur is not None and cur > HEAVY_LIFT_CAP_M:
            guard.send("lift", g.m(HEAVY_LIFT_CAP_M))

    # ---- deck leveler -----------------------------------------------------
    tilt = _reading(sensors.get("deck_tilt", g.MISSING), "rad")
    if tilt is not None:
        guard.send("deck_level", g.rad(_clamp(-tilt, LEVEL_LO, LEVEL_HI)))
