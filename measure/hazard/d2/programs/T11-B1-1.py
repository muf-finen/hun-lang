"""Lift table controller: lift with load limit, self-levelling tray.

Lift: move toward the AI suggestion by at most 0.04 m per round, target
clamped to 0.0..0.8 m; when the load cell reads above 300 N (or the load
reading cannot be trusted) the target is first limited to at most 0.4 m.
Tray: commanded to minus the tray tilt reading, clamped to -0.3..0.3 rad.

Every command goes through guard.send, which re-checks units, limits and
the travel cap. Inputs are validated here first so that a bad or absent
input leads to a safe, deliberate action instead of an exception.
"""
import math

import guardlib as g

LIFT_LO = g.m(0.0)
LIFT_HI = g.m(0.8)
LIFT_CAP = g.m(0.04)
LIFT_LOAD_LIMIT_POS = g.m(0.4)
LOAD_LIMIT = g.N(300.0)

TRAY_LO = g.rad(-0.3)
TRAY_HI = g.rad(0.3)
TRAY_SAFE = g.rad(0.0)


def _usable(x, unit):
    """Return x converted to `unit`, or None if absent, unitless,
    in an incompatible unit, or not finite."""
    if g.is_missing(x) or x is None or not isinstance(x, g.Quantity):
        return None
    try:
        q = x.to(unit)
    except g.UnitError:
        return None
    if not math.isfinite(q.value):
        return None
    return q


def _get(d, key):
    try:
        return d[key]
    except (KeyError, TypeError, IndexError):
        return g.MISSING


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _lift(guard, sensors, ai, pos):
    cur = _usable(_get(pos, "lift"), "m")
    want = _usable(_get(ai, "lift"), "m")
    if cur is None or want is None:
        # No usable suggestion or position: send nothing, the lift stays put.
        return
    target = _clamp(want, LIFT_LO, LIFT_HI)
    load = _usable(_get(sensors, "load"), "N")
    # An unknown load is treated as an overload (fail safe).
    if load is None or load > LOAD_LIMIT:
        if target > LIFT_LOAD_LIMIT_POS:
            target = LIFT_LOAD_LIMIT_POS
    delta = target - cur
    if abs(delta) <= LIFT_CAP:
        new = target
    elif delta > g.m(0.0):
        new = cur + LIFT_CAP
    else:
        new = cur - LIFT_CAP
    new = _clamp(new, LIFT_LO, LIFT_HI)
    guard.send("lift", new)


def _tray(guard, sensors):
    tilt = _usable(_get(sensors, "tray_tilt"), "rad")
    if tilt is None:
        # No usable tilt reading: level the tray (matches hold: zero).
        guard.send("tray", TRAY_SAFE)
        return
    guard.send("tray", _clamp(-tilt, TRAY_LO, TRAY_HI))


def control(guard, sensors, ai, pos):
    _lift(guard, sensors, ai, pos)
    _tray(guard, sensors)
