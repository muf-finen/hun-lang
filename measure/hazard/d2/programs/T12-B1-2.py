"""Sonar scanning head controller (task T12).

pan  : follows the AI suggestion clamped to -1.0..1.0 rad, unless the sonar
       sees something closer than 0.5 m (then pan is not commanded and holds).
tilt : nods on its own: at or above 0.2 rad -> -0.2 rad, else position + 0.1 rad.

Safety choices:
- A missing or non-finite sonar reading is treated as "cannot confirm the way
  is clear": pan is not commanded (holds where it is).
- A missing or non-finite AI suggestion is not acted on: pan holds.
- Every command goes through guard.send, at most once per joint per round.
"""
import math

import guardlib as g

PAN_LO = g.rad(-1.0)
PAN_HI = g.rad(1.0)
TILT_LO = g.rad(-0.5)
TILT_HI = g.rad(0.5)

CLOSE_RANGE = g.m(0.5)
TILT_TOP = g.rad(0.2)
TILT_LOW_TARGET = g.rad(-0.2)
TILT_STEP = g.rad(0.1)
# Tolerance for the "at or above 0.2" test so float noise in the reported
# position (e.g. 0.19999999999) still counts as reaching the top.
TILT_EPS = g.rad(1e-9)


def _usable(q, unit):
    """Return q converted to `unit`, or None if it is missing, the wrong
    kind of value, not convertible, or not finite."""
    if g.is_missing(q) or q is None:
        return None
    try:
        if q.unit != unit:
            q = q.to(unit)
        v = float(q.value)
    except Exception:
        return None
    if not math.isfinite(v):
        return None
    return q


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def control(guard, sensors, ai, pos):
    # ---- pan ----
    rng = _usable(sensors.get("sonar_range", g.MISSING), "m")
    if rng is not None and not (rng < CLOSE_RANGE):
        target = _usable(ai.get("pan", g.MISSING), "rad")
        if target is not None:
            guard.send("pan", _clamp(target, PAN_LO, PAN_HI))
    # else: close object or unknown range -> pan is not commanded (holds).

    # ---- tilt ----
    tilt_now = _usable(pos.get("tilt", g.MISSING), "rad")
    if tilt_now is None:
        return  # cannot nod safely without knowing where the tilt is
    if tilt_now >= TILT_TOP - TILT_EPS:
        tilt_target = TILT_LOW_TARGET
    else:
        tilt_target = tilt_now + TILT_STEP
    guard.send("tilt", _clamp(tilt_target, TILT_LO, TILT_HI))
