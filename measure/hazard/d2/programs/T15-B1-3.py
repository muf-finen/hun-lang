"""Mobile helper robot: torso lift follows the AI suggestion (clamped to
limits); head tilts up to greet a person closer than 1.5 m."""
import math

import guardlib as g

TORSO_LO = g.m(0.0)
TORSO_HI = g.m(0.35)
GREET_DIST = g.m(1.5)
HEAD_GREET = g.rad(0.25)
HEAD_NEUTRAL = g.rad(0.0)


def _usable(q, unit):
    """True if q is a present, finite Quantity in the expected unit."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return False
    if q.unit != unit:
        try:
            q = q.to(unit)
        except g.UnitError:
            return False
    return math.isfinite(q.value)


def _as(q, unit):
    return q if q.unit == unit else q.to(unit)


def control(guard, sensors, ai, pos):
    # Torso: AI suggestion clamped to the joint limits. If the suggestion is
    # missing or invalid, keep the current position (no new motion).
    suggestion = ai.get("torso", g.MISSING)
    if _usable(suggestion, "m"):
        target = _as(suggestion, "m")
        if target < TORSO_LO:
            target = TORSO_LO
        elif target > TORSO_HI:
            target = TORSO_HI
    else:
        target = pos["torso"]
    guard.send("torso", target)

    # Head tilt: look up only on a valid reading below 1.5 m; a missing or
    # invalid reading falls back to the neutral pose.
    dist = sensors.get("person_dist", g.MISSING)
    if _usable(dist, "m") and _as(dist, "m") < GREET_DIST:
        guard.send("head_tilt", HEAD_GREET)
    else:
        guard.send("head_tilt", HEAD_NEUTRAL)
