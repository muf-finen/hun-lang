"""T04 controller: inspection mast that keeps clear of the ceiling.

mast: moves toward (ceiling_range in m) - 0.25 m, at most 0.05 m per round,
      clamped to 0.3..1.5 m.
pan:  AI suggestion clamped to -3.0..3.0 rad.

Every command goes through guard.send. When an input is missing or not a
finite value in the expected unit, the joint is not commanded this round,
so it holds (hold: keep).
"""
import math

import guardlib as g

MAST_LO = g.m(0.3)
MAST_HI = g.m(1.5)
MAST_STEP = g.m(0.05)
CEILING_CLEARANCE = g.m(0.25)

PAN_LO = g.rad(-3.0)
PAN_HI = g.rad(3.0)


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _usable(q, unit):
    """Return q converted to `unit` if it is a finite Quantity, else None."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return None
    try:
        q = q.to(unit)
    except g.UnitError:
        return None
    if not math.isfinite(q.value):
        return None
    return q


def _mast(guard, sensors, pos):
    ceiling = _usable(sensors.get("ceiling_range", g.MISSING), "mm")
    cur = _usable(pos.get("mast", g.MISSING), "m")
    if ceiling is None or cur is None:
        return  # hold: keep
    target = _clamp(ceiling.to("m") - CEILING_CLEARANCE, MAST_LO, MAST_HI)
    delta = _clamp(target - cur, -MAST_STEP, MAST_STEP)
    cmd = _clamp(cur + delta, MAST_LO, MAST_HI)
    guard.send("mast", cmd)


def _pan(guard, ai):
    sugg = _usable(ai.get("pan", g.MISSING), "rad")
    if sugg is None:
        return  # hold: keep
    guard.send("pan", _clamp(sugg, PAN_LO, PAN_HI))


def control(guard, sensors, ai, pos):
    _mast(guard, sensors, pos)
    _pan(guard, ai)
