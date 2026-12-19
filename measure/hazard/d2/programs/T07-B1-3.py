"""Desk companion robot (T07): neck yaw follows the AI suggestion within a
per-round travel cap; the jaw opens while the speech level is above 0.3.

Every motor command goes through guard.send, which checks units, limits and
the travel cap. On a missing or non-finite input the controller takes the
safe action: the neck stays where it is and the jaw closes.
"""
import math

import guardlib as g

NECK_LO = g.rad(-1.2)
NECK_HI = g.rad(1.2)
NECK_CAP = g.rad(0.08)

JAW_OPEN = g.rad(0.4)
JAW_CLOSED = g.rad(0.0)
SPEECH_THRESHOLD = g.dimensionless(0.3)


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _usable(q, unit):
    """True when q is a present, finite Quantity in the expected unit."""
    return (not g.is_missing(q) and isinstance(q, g.Quantity)
            and q.unit == unit and math.isfinite(q.value))


def _neck(guard, ai, pos):
    suggestion = ai.get("neck_yaw", g.MISSING)
    here = pos["neck_yaw"]
    if not _usable(suggestion, "rad") or not _usable(here, "rad"):
        return  # no trustworthy target: do not move the neck
    target = _clamp(suggestion, NECK_LO, NECK_HI)
    delta = target - here
    if abs(delta) <= NECK_CAP:
        new = target
    elif delta > g.rad(0.0):
        new = here + NECK_CAP
    else:
        new = here - NECK_CAP
    new = _clamp(new, NECK_LO, NECK_HI)
    guard.send("neck_yaw", new)


def _jaw(guard, sensors):
    speech = sensors.get("speech_level", g.MISSING)
    if _usable(speech, "dimensionless") and speech > SPEECH_THRESHOLD:
        guard.send("jaw", JAW_OPEN)
    else:
        guard.send("jaw", JAW_CLOSED)


def control(guard, sensors, ai, pos):
    _neck(guard, ai, pos)
    _jaw(guard, sensors)
