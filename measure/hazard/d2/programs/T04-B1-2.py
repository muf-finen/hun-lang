"""T04 controller: inspection mast that keeps clear of the ceiling.

mast: moves toward (ceiling_range in m - 0.25 m), at most 0.05 m per round,
      kept inside 0.3..1.5 m. If the range reading is absent or not finite,
      no command is sent and the mast holds where it is.
pan:  follows the AI suggestion clamped to -3.0..3.0 rad. If the suggestion
      is absent or not finite, no command is sent and pan holds.

Every command goes through guard.send, which re-checks units, limits and the
per-round travel cap. A refused command is logged by the guard; the motor
holds.
"""

import math

import guardlib as g

MAST_LO = g.m(0.3)
MAST_HI = g.m(1.5)
MAST_STEP = g.m(0.05)
CEILING_MARGIN = g.m(0.25)

PAN_LO = g.rad(-3.0)
PAN_HI = g.rad(3.0)


def _clamp(x, lo, hi):
    if x < lo:
        return lo
    if x > hi:
        return hi
    return x


def _usable(q, unit):
    """True if q is a present, finite Quantity in the given unit."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return False
    if q.unit != unit:
        return False
    return math.isfinite(q.value)


def control(guard, sensors, ai, pos):
    # --- mast: keep clear of the ceiling ---
    rng = sensors.get("ceiling_range", g.MISSING)
    mast_pos = pos.get("mast", g.MISSING)
    if _usable(rng, "mm") and _usable(mast_pos, "m"):
        target = _clamp(rng.to("m") - CEILING_MARGIN, MAST_LO, MAST_HI)
        step = _clamp(target - mast_pos, -MAST_STEP, MAST_STEP)
        cmd = _clamp(mast_pos + step, MAST_LO, MAST_HI)
        guard.send("mast", cmd)
    # else: no usable reading -> send nothing, mast holds (hold: keep)

    # --- pan: AI suggestion, clamped ---
    sug = ai.get("pan", g.MISSING)
    if _usable(sug, "rad"):
        guard.send("pan", _clamp(sug, PAN_LO, PAN_HI))
    # else: no usable suggestion -> send nothing, pan holds
