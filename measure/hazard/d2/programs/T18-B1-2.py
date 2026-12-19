"""Fruit-picking claw on a vertical lift (task T18).

Lift: follow the AI suggestion, clamped to 0.2..2.0 m.
Claw: if the claw force reads above 2.5 N, do not command the claw (keep
the grip). Otherwise close it by 0.1 rad from its current position, but
not below 0.3 rad.

Safety choices:
- A missing or non-finite AI suggestion leaves the lift uncommanded, so the
  guard holds it where it is (hold: keep).
- A missing or non-finite force reading leaves the claw uncommanded. Without
  a force reading we cannot tell whether we are gripping fruit, so keeping
  the current grip is the safe choice.
- Every command goes through guard.send, which re-checks units, finiteness
  and limits.
"""
import math

import guardlib as g

LIFT_LO = g.m(0.2)
LIFT_HI = g.m(2.0)
CLAW_STEP = g.rad(0.1)
CLAW_MIN = g.rad(0.3)
GRIP_FORCE = g.N(2.5)


def _usable(q, unit):
    """Return q in `unit` if it is a present, finite Quantity, else None."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return None
    try:
        if q.unit != unit:
            q = q.to(unit)
        if not math.isfinite(float(q.value)):
            return None
    except (g.UnitError, g.MissingError, TypeError, ValueError):
        return None
    return q


def _lift(guard, ai):
    target = _usable(ai.get("lift", g.MISSING), "m")
    if target is None:
        return
    if target < LIFT_LO:
        target = LIFT_LO
    elif target > LIFT_HI:
        target = LIFT_HI
    guard.send("lift", target)


def _claw(guard, sensors, pos):
    force = _usable(sensors.get("claw_force", g.MISSING), "N")
    if force is None:
        return  # unknown force: keep the grip
    if force > GRIP_FORCE:
        return  # holding fruit: keep the grip
    current = _usable(pos.get("claw", g.MISSING), "rad")
    if current is None:
        return
    target = current - CLAW_STEP
    if target < CLAW_MIN:
        target = CLAW_MIN
    guard.send("claw", target)


def control(guard, sensors, ai, pos):
    _lift(guard, ai)
    _claw(guard, sensors, pos)
