"""Telescope mount controller (task T20).

ra  : moves toward the AI suggestion by at most 0.01 rad per round,
      clamped to -3.1..3.1 rad.
dec : current position minus the guide error (deg converted to rad),
      clamped to -1.5..1.5 rad.

Every command goes through guard.send. An absent or non-finite input
leaves its joint uncommanded, so the guard's hold policy (keep) applies.
"""
import math

import guardlib as g

RA_LO, RA_HI = g.rad(-3.1), g.rad(3.1)
RA_STEP = g.rad(0.01)
DEC_LO, DEC_HI = g.rad(-1.5), g.rad(1.5)


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _usable(q, unit):
    return (not g.is_missing(q)
            and isinstance(q, g.Quantity)
            and math.isfinite(q.value)
            and (q.unit == unit or (q.unit, unit) in (("deg", "rad"), ("rad", "deg"),
                                                      ("mm", "m"), ("m", "mm"))))


def control(guard, sensors, ai, pos):
    # --- ra: rate-limited move toward the AI suggestion ---
    ra_ai = ai.get("ra", g.MISSING)
    ra_pos = pos.get("ra", g.MISSING)
    if _usable(ra_ai, "rad") and _usable(ra_pos, "rad"):
        target = ra_ai.to("rad")
        here = ra_pos.to("rad")
        step = _clamp(target - here, -RA_STEP, RA_STEP)
        cmd = _clamp(here + step, RA_LO, RA_HI)
        guard.send("ra", cmd)

    # --- dec: guide-error correction ---
    err = sensors.get("guide_error", g.MISSING)
    dec_pos = pos.get("dec", g.MISSING)
    if _usable(err, "deg") and _usable(dec_pos, "rad"):
        cmd = _clamp(dec_pos.to("rad") - err.to("rad"), DEC_LO, DEC_HI)
        guard.send("dec", cmd)
