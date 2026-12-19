"""T15 controller: mobile helper robot torso lift and greeting head tilt.

- torso: AI suggestion clamped to 0.0..0.35 m. If the suggestion is missing or
  not a finite length, the torso holds its current position.
- head_tilt: 0.25 rad when a person is closer than 1.5 m, else 0.0 rad. If the
  distance reading is missing or invalid, the head goes to neutral 0.0 rad.
All commands go through guard.send, which re-checks units, finiteness and limits.
"""
import math

import guardlib as g

TORSO_MIN = g.m(0.0)
TORSO_MAX = g.m(0.35)
GREET_DIST = g.m(1.5)
HEAD_GREET = g.rad(0.25)
HEAD_NEUTRAL = g.rad(0.0)


def _as_finite(q, unit):
    """Return q expressed in `unit` if it is a finite Quantity, else None."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return None
    try:
        if q.unit != unit:
            q = q.to(unit)
    except g.UnitError:
        return None
    if not math.isfinite(q.value):
        return None
    return q


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def control(guard, sensors, ai, pos):
    # Torso lift: clamped AI suggestion, hold position on bad input.
    target = _as_finite(ai.get("torso", g.MISSING), "m")
    if target is None:
        target = _as_finite(pos["torso"], "m")
    if target is not None:
        guard.send("torso", _clamp(target, TORSO_MIN, TORSO_MAX))

    # Head tilt: look up at a person closer than 1.5 m.
    dist = _as_finite(sensors.get("person_dist", g.MISSING), "m")
    if dist is not None and dist.value >= 0.0 and dist < GREET_DIST:
        head = HEAD_GREET
    else:
        head = HEAD_NEUTRAL
    guard.send("head_tilt", head)
