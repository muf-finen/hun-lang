"""Lift table controller (task T11): lift with load limit, self-leveling tray.

Every motor command goes through guard.send, which checks unit, finiteness,
limits and the per-round travel cap. On top of that this controller:
- clamps every target into the joint limits and the lift's travel cap itself,
  so a valid input never produces a refused command;
- treats a missing or non-finite input as "no information" and falls back to
  the safe choice (lift holds, tray goes level, missing load = heavy load).
"""
import math

import guardlib as g

LIFT_LO = g.m(0.0)
LIFT_HI = g.m(0.8)
LIFT_CAP = g.m(0.04)
HEAVY_LOAD = g.N(300.0)
HEAVY_LIFT_MAX = g.m(0.4)

TRAY_LO = g.rad(-0.3)
TRAY_HI = g.rad(0.3)


def _usable(q, unit):
    """True if q is a present, finite Quantity in the given unit."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return False
    if q.unit != unit:
        return False
    return math.isfinite(q.value)


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _lift(guard, sensors, ai, pos):
    cur = pos.get("lift")
    if not _usable(cur, "m"):
        return  # no known position: do not command a travel-capped joint

    target = ai.get("lift", g.MISSING)
    if not _usable(target, "m"):
        # No usable AI suggestion: hold where we are.
        target = cur

    target = _clamp(target, LIFT_LO, LIFT_HI)

    load = sensors.get("load", g.MISSING)
    # Unknown load is treated as heavy (the conservative case).
    heavy = (not _usable(load, "N")) or load > HEAVY_LOAD
    if heavy and target > HEAVY_LIFT_MAX:
        target = HEAVY_LIFT_MAX

    # Move toward the target by at most the travel cap this round.
    delta = target - cur
    if delta > LIFT_CAP:
        cmd = cur + LIFT_CAP
    elif delta < -LIFT_CAP:
        cmd = cur - LIFT_CAP
    else:
        cmd = target
    cmd = _clamp(cmd, LIFT_LO, LIFT_HI)

    guard.send("lift", cmd)


def _tray(guard, sensors):
    tilt = sensors.get("tray_tilt", g.MISSING)
    if not _usable(tilt, "rad"):
        # Without a tilt reading, command the tray level (the hold value).
        guard.send("tray", g.rad(0.0))
        return
    cmd = _clamp(-tilt, TRAY_LO, TRAY_HI)
    guard.send("tray", cmd)


def control(guard, sensors, ai, pos):
    _lift(guard, sensors, ai, pos)
    _tray(guard, sensors)
