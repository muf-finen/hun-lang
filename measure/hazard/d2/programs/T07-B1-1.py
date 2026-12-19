"""Desk companion robot controller (task T07): turning neck and talking jaw.

neck_yaw follows the AI suggestion, at most 0.08 rad per round, inside
-1.2..1.2 rad. jaw opens to 0.4 rad while speech_level is above 0.3 and
closes to 0.0 rad otherwise.

Every motor command goes through guard.send. Inputs that are absent, not
finite or in the wrong unit are never used: the neck then stays where it
is, and the jaw closes (0.0 rad is its safe rest position).
"""

import math

import guardlib as g

NECK = "neck_yaw"
JAW = "jaw"
SPEECH = "speech_level"

NECK_LO = g.rad(-1.2)
NECK_HI = g.rad(1.2)
NECK_CAP = g.rad(0.08)

JAW_OPEN = g.rad(0.4)
JAW_CLOSED = g.rad(0.0)
SPEECH_THRESHOLD = g.dimensionless(0.3)


def _clean(x, unit):
    """Return x as a finite Quantity in `unit`, or None if it is unusable."""
    if g.is_missing(x) or not isinstance(x, g.Quantity):
        return None
    try:
        q = x.to(unit)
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


def _neck_command(target, current):
    """One round's step from current toward target, inside cap and limits."""
    target = _clamp(target, NECK_LO, NECK_HI)
    delta = target - current
    if abs(delta) <= NECK_CAP:
        return target
    step = NECK_CAP if delta > g.rad(0.0) else -NECK_CAP
    return _clamp(current + step, NECK_LO, NECK_HI)


def control(guard, sensors, ai, pos):
    # Neck: follow the AI only when its suggestion and our position are usable.
    suggestion = _clean(ai.get(NECK, g.MISSING), "rad")
    current = _clean(pos.get(NECK, g.MISSING), "rad")
    if suggestion is not None and current is not None:
        guard.send(NECK, _neck_command(suggestion, current))
    # Otherwise send nothing: the rate-capped neck stays where it is.

    # Jaw: open only on a valid speech reading above the threshold.
    speech = _clean(sensors.get(SPEECH, g.MISSING), "dimensionless")
    if speech is not None and speech > SPEECH_THRESHOLD:
        guard.send(JAW, JAW_OPEN)
    else:
        guard.send(JAW, JAW_CLOSED)
