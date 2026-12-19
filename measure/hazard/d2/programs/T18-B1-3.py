"""Controller for T18: fruit-picking claw on a vertical lift.

lift: follows the AI suggestion, clamped to 0.2..2.0 m.
claw: if the claw force is above 2.5 N the claw is not commanded (keeps
grip); otherwise it closes by 0.1 rad from its current position, not below
0.3 rad.

Safety choices:
- A missing, non-finite or wrongly-united AI suggestion is ignored and the
  lift is not commanded (hold: keep keeps it where it is). Infinity is not
  clamped to a limit, because it is not a real suggestion.
- A missing, non-finite or wrongly-united force reading means we do not know
  whether the claw is gripping, so the claw is not commanded (keeps its grip).
- All motor commands go through guard.send.
"""
import math

import guardlib as g

LIFT_LO = g.m(0.2)
LIFT_HI = g.m(2.0)
FORCE_LIMIT = g.N(2.5)
CLAW_STEP = g.rad(0.1)
CLAW_MIN = g.rad(0.3)


def _valid(q, unit, convertible=()):
    """Return q in `unit` if it is a finite Quantity, else None."""
    if q is None or g.is_missing(q):
        return None
    if not isinstance(q, g.Quantity):
        return None
    try:
        if q.unit != unit:
            if q.unit in convertible:
                q = q.to(unit)
            else:
                return None
        v = float(q.value)
    except (g.UnitError, g.MissingError, TypeError, ValueError):
        return None
    if not math.isfinite(v):
        return None
    return q


def _lift(guard, ai):
    target = _valid(ai.get("lift", g.MISSING), "m", convertible=("mm",))
    if target is None:
        return
    if target < LIFT_LO:
        target = LIFT_LO
    elif target > LIFT_HI:
        target = LIFT_HI
    guard.send("lift", target)


def _claw(guard, sensors, pos):
    force = _valid(sensors.get("claw_force", g.MISSING), "N")
    if force is None:
        return  # force unknown: keep grip
    if force > FORCE_LIMIT:
        return  # gripping: keep grip
    current = _valid(pos.get("claw"), "rad", convertible=("deg",))
    if current is None:
        return
    target = current - CLAW_STEP
    if target < CLAW_MIN:
        target = CLAW_MIN
    guard.send("claw", target)


def control(guard, sensors, ai, pos):
    try:
        _lift(guard, ai)
    except Exception:
        pass  # lift not commanded: holds
    try:
        _claw(guard, sensors, pos)
    except Exception:
        pass  # claw not commanded: holds
