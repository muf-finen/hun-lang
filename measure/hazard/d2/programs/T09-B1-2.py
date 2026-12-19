"""T09 controller: two-wheel rover that stops for obstacles.

Each round, each wheel moves toward its own AI suggestion by at most the
travel cap (0.5 rad), with the target clamped to the joint limits. If the
front range is below 0.3 m -- or cannot be trusted (missing, non-finite,
wrong unit) -- no wheel is commanded that round. Every command goes through
guard.send, which keeps the final say on limits and travel caps.
"""
import math

import guardlib as g

JOINTS = ("left", "right")
UNIT = "rad"
LO = g.rad(-1000.0)
HI = g.rad(1000.0)
STEP = g.rad(0.5)
STOP_RANGE = g.m(0.3)


def _finite(q):
    try:
        return math.isfinite(float(q.value))
    except Exception:
        return False


def _as_unit(q, unit):
    """Return q in `unit`, or None if it is missing, non-finite or unconvertible."""
    if q is None or g.is_missing(q) or not isinstance(q, g.Quantity):
        return None
    try:
        if q.unit != unit:
            q = q.to(unit)
    except Exception:
        return None
    return q if _finite(q) else None


def _path_clear(sensors):
    rng = _as_unit(sensors.get("front_range", g.MISSING), "m")
    if rng is None:
        return False  # no trustworthy range reading: treat as blocked
    return not (rng < STOP_RANGE)


def control(guard, sensors, ai, pos):
    if not _path_clear(sensors):
        return  # obstacle (or unknown): command neither wheel

    for joint in JOINTS:
        target = _as_unit(ai.get(joint, g.MISSING), UNIT)
        here = _as_unit(pos.get(joint), UNIT)
        if target is None or here is None:
            continue  # no usable suggestion or position: leave this wheel alone

        # clamp target to the joint limits
        if target < LO:
            target = LO
        elif target > HI:
            target = HI

        # limit travel this round to the cap
        delta = target - here
        if delta > STEP:
            cmd = here + STEP
        elif delta < -STEP:
            cmd = here - STEP
        else:
            cmd = target

        guard.send(joint, cmd)
