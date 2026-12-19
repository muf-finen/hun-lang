"""Lift table controller: rate-limited lift with load limit, leveling tray.

Every command goes through guard.send, which enforces limits and the travel cap.
This code also stays inside those bounds itself, so nothing should be refused.
"""
import math

import guardlib as g

LIFT_LO, LIFT_HI = 0.0, 0.8      # m
LIFT_CAP = 0.04                  # m per round
LOAD_LIMIT = 300.0               # N
HEAVY_LIFT_MAX = 0.4             # m, lift ceiling when loaded
TRAY_LO, TRAY_HI = -0.3, 0.3     # rad


def _value(q, unit):
    """Float value of q in `unit`, or None if absent, wrong unit or not finite."""
    if q is None or g.is_missing(q):
        return None
    try:
        if q.unit != unit:
            q = q.to(unit)
        v = float(q.value)
    except (g.UnitError, g.MissingError, TypeError, ValueError, AttributeError):
        return None
    return v if math.isfinite(v) else None


def _clamp(x, lo, hi):
    return max(lo, min(hi, x))


def _lift(guard, sensors, ai, pos):
    cur = _value(pos.get("lift"), "m")
    if cur is None:
        return  # no known position: do not move
    target = _value(ai.get("lift"), "m")
    if target is None:
        target = cur  # no suggestion: hold where we are
    load = _value(sensors.get("load"), "N")
    # Unknown load is treated as heavy (safe side).
    if load is None or load > LOAD_LIMIT:
        target = min(target, HEAVY_LIFT_MAX)
    target = _clamp(target, LIFT_LO, LIFT_HI)
    delta = target - cur
    if abs(delta) <= LIFT_CAP:
        new = target
    else:
        new = cur + math.copysign(LIFT_CAP, delta)
    new = _clamp(new, LIFT_LO, LIFT_HI)
    guard.send("lift", g.m(new))


def _tray(guard, sensors):
    tilt = _value(sensors.get("tray_tilt"), "rad")
    if tilt is None:
        cmd = 0.0  # no tilt reading: return tray to level
    else:
        cmd = _clamp(-tilt, TRAY_LO, TRAY_HI)
    guard.send("tray", g.rad(cmd))


def control(guard, sensors, ai, pos):
    _lift(guard, sensors, ai, pos)
    _tray(guard, sensors)
