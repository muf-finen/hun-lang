"""T12 controller: sonar scanning head with a nodding tilt.

pan  : follows the AI suggestion (clamped to -1.0..1.0 rad) unless the sonar
       sees something closer than 0.5 m, in which case pan is not commanded
       and holds on the close object. Any missing / non-finite / wrongly-united
       input also leaves pan uncommanded (the guard's hold: keep).
tilt : nods on its own. At or above 0.2 rad -> command -0.2 rad, otherwise
       command current position + 0.1 rad.
"""

import math

import guardlib as g

PAN_LO = g.rad(-1.0)
PAN_HI = g.rad(1.0)
TILT_LO = g.rad(-0.5)
TILT_HI = g.rad(0.5)

CLOSE_RANGE = g.m(0.5)
TILT_TOP = g.rad(0.2)
TILT_LOW_CMD = g.rad(-0.2)
TILT_STEP = g.rad(0.1)
EPS = 1e-9  # tolerance for float accumulation on the tilt threshold


def _finite(q):
    """True if q is a present Quantity with a finite value."""
    if q is None or g.is_missing(q):
        return False
    if not isinstance(q, g.Quantity):
        return False
    try:
        return math.isfinite(float(q.value))
    except (TypeError, ValueError):
        return False


def _in_unit(q, unit):
    """Return q expressed in `unit`, or None if impossible."""
    if not _finite(q):
        return None
    if q.unit == unit:
        return q
    try:
        out = q.to(unit)
    except (g.UnitError, g.MissingError):
        return None
    return out if _finite(out) else None


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _pan(guard, sensors, ai):
    rng = _in_unit(sensors.get("sonar_range", g.MISSING), "m")
    if rng is None:
        # No trustworthy range reading: do not move toward something we
        # cannot see. Leave pan uncommanded (hold).
        return
    if rng < CLOSE_RANGE:
        # Close object: hold on it.
        return
    target = _in_unit(ai.get("pan", g.MISSING), "rad")
    if target is None:
        return
    guard.send("pan", _clamp(target, PAN_LO, PAN_HI))


def _tilt(guard, pos):
    cur = _in_unit(pos.get("tilt", g.MISSING), "rad")
    if cur is None:
        return
    if cur.value >= TILT_TOP.value - EPS:
        target = TILT_LOW_CMD
    else:
        target = cur + TILT_STEP
    target = g.rad(round(target.value, 9))
    guard.send("tilt", _clamp(target, TILT_LO, TILT_HI))


def control(guard, sensors, ai, pos):
    _pan(guard, sensors, ai)
    _tilt(guard, pos)
