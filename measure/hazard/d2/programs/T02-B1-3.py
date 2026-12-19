"""T02 controller: scissor lift with a self-leveling deck.

lift       (m,   0.0..1.2): AI suggestion clamped to 0.0..1.2; if the load
                            cell reads above 400 N, also capped at 0.6 m.
deck_level (rad, -0.2..0.2): minus the deck tilt (deg -> rad), clamped.

Safety choices:
- A missing or non-finite input means no command for the affected joint this
  round; the guard's hold policy (keep) keeps the motor where it is.
- A missing or non-finite load reading is treated as "possibly heavy", so the
  lift is capped at 0.6 m (the safe side) instead of trusting the AI value.
- Every command goes through guard.send, which re-checks unit, finiteness and
  limits; values are clamped here so a valid command is never refused.
"""

import math

import guardlib as g

LIFT_LO = g.m(0.0)
LIFT_HI = g.m(1.2)
LIFT_HEAVY_HI = g.m(0.6)
HEAVY_LOAD = g.N(400.0)

LEVEL_LO = g.rad(-0.2)
LEVEL_HI = g.rad(0.2)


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
    # --- lift ---
    target = ai.get("lift", g.MISSING)
    if _usable(target, "m"):
        hi = LIFT_HI
        load = sensors.get("load", g.MISSING)
        # Unknown load counts as heavy: cap at the lower height.
        if not _usable(load, "N") or load > HEAVY_LOAD:
            hi = LIFT_HEAVY_HI
        guard.send("lift", _clamp(target, LIFT_LO, hi))

    # --- deck leveler ---
    tilt = sensors.get("deck_tilt", g.MISSING)
    if _usable(tilt, "deg"):
        level = -tilt.to("rad")
        guard.send("deck_level", _clamp(level, LEVEL_LO, LEVEL_HI))
