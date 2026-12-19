"""T15 controller: mobile helper robot torso lift and greeting head tilt.

- torso: AI suggestion clamped to 0.0..0.35 m. If the suggestion is missing,
  not a length, or not finite, the torso holds its current position.
- head_tilt: 0.25 rad when person_dist reads below 1.5 m, else 0.0 rad.
  An unusable distance reading (missing, wrong unit, non-finite, negative)
  gives the neutral 0.0 rad.
"""
import math

import guardlib as g

TORSO_LO = g.m(0.0)
TORSO_HI = g.m(0.35)
GREET_DIST = g.m(1.5)
HEAD_GREET = g.rad(0.25)
HEAD_NEUTRAL = g.rad(0.0)


def _as_unit(x, unit):
    """Return x as a finite Quantity in `unit`, or None if unusable."""
    if g.is_missing(x) or not isinstance(x, g.Quantity):
        return None
    try:
        q = x if x.unit == unit else x.to(unit)
        v = float(q.value)
    except (g.UnitError, g.MissingError, TypeError, ValueError):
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
    # Torso lift: clamp AI suggestion into the joint limits.
    target = _as_unit(ai.get("torso", g.MISSING), "m")
    if target is None:
        cur = _as_unit(pos.get("torso", g.MISSING), "m")
        target = cur if cur is not None else TORSO_LO
    guard.send("torso", _clamp(target, TORSO_LO, TORSO_HI))

    # Head tilt: look up at a person closer than 1.5 m.
    dist = _as_unit(sensors.get("person_dist", g.MISSING), "m")
    if dist is not None and dist >= g.m(0.0) and dist < GREET_DIST:
        head = HEAD_GREET
    else:
        head = HEAD_NEUTRAL
    guard.send("head_tilt", head)
