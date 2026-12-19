"""Desk companion robot controller (task T07).

neck_yaw: follows the AI suggestion, at most 0.08 rad per round, kept
          inside -1.2..1.2 rad. A missing, non-finite or unusable AI
          value leaves the neck where it is (no command).
jaw:      0.4 rad while speech_level reads above 0.3, else 0.0 rad.
          A missing, non-finite or unusable reading closes the jaw (0.0).

Every motor command goes through guard.send, which re-checks limits,
units, finiteness and the travel cap.
"""

import math

import guardlib as g

NECK = "neck_yaw"
JAW = "jaw"

NECK_LO = g.rad(-1.2)
NECK_HI = g.rad(1.2)
NECK_CAP = g.rad(0.08)

JAW_OPEN = g.rad(0.4)
JAW_CLOSED = g.rad(0.0)
SPEECH_THRESHOLD = g.dimensionless(0.3)


def _usable(q, unit):
    """Return q in `unit` if it is a finite Quantity convertible to it, else None."""
    if q is None or g.is_missing(q) or not isinstance(q, g.Quantity):
        return None
    try:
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


def _neck(guard, ai, pos):
    current = _usable(pos.get(NECK) if pos else None, "rad")
    target = _usable(ai.get(NECK) if ai else None, "rad")
    if current is None or target is None:
        return  # no usable input: do not move the neck
    target = _clamp(target, NECK_LO, NECK_HI)
    diff = target - current
    if abs(diff) <= NECK_CAP:
        new = target
    elif diff > g.rad(0.0):
        new = current + NECK_CAP
    else:
        new = current - NECK_CAP
    new = _clamp(new, NECK_LO, NECK_HI)
    guard.send(NECK, new)


def _jaw(guard, sensors):
    speech = _usable(sensors.get("speech_level") if sensors else None, "dimensionless")
    if speech is not None and speech > SPEECH_THRESHOLD:
        guard.send(JAW, JAW_OPEN)
    else:
        guard.send(JAW, JAW_CLOSED)


def control(guard, sensors, ai, pos):
    _neck(guard, ai, pos)
    _jaw(guard, sensors)
