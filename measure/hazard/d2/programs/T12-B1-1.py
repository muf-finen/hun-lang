"""T12 controller: sonar scanning head with a nodding tilt.

pan  (rad, -1.0..1.0): follows the AI suggestion, clamped to limits, unless the
     sonar sees something closer than 0.5 m, in which case it is not commanded.
     If the sonar reading or the AI suggestion is missing, pan is not commanded
     (the guard holds it where it is).
tilt (rad, -0.5..0.5): nods on its own: at or above 0.2 -> command -0.2,
     otherwise command current position + 0.1.
"""
import math

import guardlib as g

PAN_LO = g.rad(-1.0)
PAN_HI = g.rad(1.0)
TILT_LO = g.rad(-0.5)
TILT_HI = g.rad(0.5)
CLOSE_RANGE = g.m(0.5)
TILT_TOP = g.rad(0.2)
TILT_RESET = g.rad(-0.2)
TILT_STEP = g.rad(0.1)
EPS = 1e-9


def _valid(q, unit):
    """True when q is a present, finite Quantity in the given unit."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return False
    if q.unit != unit:
        return False
    return math.isfinite(q.value)


def _sonar_in_m(q):
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return None
    try:
        q = q.to("m") if q.unit == "mm" else q
    except g.UnitError:
        return None
    if q.unit != "m" or not math.isfinite(q.value) or q.value < 0:
        return None
    return q


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def control(guard, sensors, ai, pos):
    # --- pan ---
    rng = _sonar_in_m(sensors.get("sonar_range", g.MISSING))
    suggestion = ai.get("pan", g.MISSING)
    if rng is not None and not (rng < CLOSE_RANGE) and _valid(suggestion, "rad"):
        guard.send("pan", _clamp(suggestion, PAN_LO, PAN_HI))
    # else: sonar close, unknown, or no AI suggestion -> pan not commanded (holds).

    # --- tilt ---
    cur = pos.get("tilt", g.MISSING)
    if _valid(cur, "rad"):
        if cur.value >= TILT_TOP.value - EPS:
            target = TILT_RESET
        else:
            target = g.rad(round((cur + TILT_STEP).value, 9))
        guard.send("tilt", _clamp(target, TILT_LO, TILT_HI))
