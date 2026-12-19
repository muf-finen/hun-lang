"""Two-wheel rover controller: follow AI wheel targets, stop for obstacles.

Safety rules:
- If the front range is missing, non-finite, or below 0.3 m, no wheel is
  commanded this round (both wheels hold where they are).
- Each wheel moves toward its AI suggestion by at most 0.5 rad per round,
  clamped to the joint limits -1000..1000 rad.
- A missing, non-finite or wrong-unit AI suggestion leaves that wheel uncommanded.
"""
import math

import guardlib as g

WHEELS = ("left", "right")
LOWER = g.rad(-1000.0)
UPPER = g.rad(1000.0)
STEP = g.rad(0.5)
STOP_DISTANCE = g.m(0.3)


def _as_unit(q, unit):
    """Return q converted to `unit`, or None if missing/invalid."""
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


def _path_clear(sensors):
    rng = _as_unit(sensors.get("front_range", g.MISSING), "m")
    if rng is None:
        return False  # no trustworthy range reading: treat as blocked
    return rng >= STOP_DISTANCE


def control(guard, sensors, ai, pos):
    if not _path_clear(sensors):
        return
    for joint in WHEELS:
        target = _as_unit(ai.get(joint, g.MISSING), "rad")
        current = _as_unit(pos.get(joint, g.MISSING), "rad")
        if target is None or current is None:
            continue
        # Clamp the goal into limits first, then limit travel this round.
        if target < LOWER:
            target = LOWER
        elif target > UPPER:
            target = UPPER
        delta = target - current
        if delta > STEP:
            cmd = current + STEP
        elif delta < -STEP:
            cmd = current - STEP
        else:
            cmd = target
        if cmd < LOWER:
            cmd = LOWER
        elif cmd > UPPER:
            cmd = UPPER
        guard.send(joint, cmd)
