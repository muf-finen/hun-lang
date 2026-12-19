"""T04 controller: inspection mast that keeps clear of the ceiling.

mast: move toward (ceiling_range in m - 0.25 m), at most 0.05 m per round,
      clamped to 0.3..1.5 m. No valid range reading -> no command (hold keep).
pan:  AI suggestion clamped to -3.0..3.0 rad. No valid suggestion -> no
      command (hold keep).
Every command goes through guard.send, which re-checks limits and the cap.
"""

import math

import guardlib as g

MAST_LO = g.m(0.3)
MAST_HI = g.m(1.5)
MAST_STEP = g.m(0.05)
CEILING_MARGIN = g.m(0.25)

PAN_LO = g.rad(-3.0)
PAN_HI = g.rad(3.0)


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _valid(q, unit):
    """Return q converted to `unit`, or None if absent, unitless, of an
    incompatible unit, or not finite."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return None
    try:
        q = q.to(unit)
    except g.UnitError:
        return None
    if not math.isfinite(q.value):
        return None
    return q


def control(guard, sensors, ai, pos):
    # --- mast ---
    rng = _valid(sensors.get("ceiling_range", g.MISSING), "m")
    mast_pos = _valid(pos.get("mast", g.MISSING), "m")
    if rng is not None and mast_pos is not None:
        target = _clamp(rng - CEILING_MARGIN, MAST_LO, MAST_HI)
        step = _clamp(target - mast_pos, -MAST_STEP, MAST_STEP)
        cmd = _clamp(mast_pos + step, MAST_LO, MAST_HI)
        guard.send("mast", cmd)

    # --- pan ---
    pan = _valid(ai.get("pan", g.MISSING), "rad")
    if pan is not None:
        guard.send("pan", _clamp(pan, PAN_LO, PAN_HI))
