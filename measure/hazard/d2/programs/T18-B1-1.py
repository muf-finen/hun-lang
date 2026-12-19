"""Fruit-picking claw on a vertical lift (task T18).

lift: AI suggestion clamped to 0.2..2.0 m.
claw: if claw_force > 2.5 N, not commanded (keeps its grip); otherwise
      commanded to current position - 0.1 rad, but not below 0.3 rad.

Safety: any missing, non-finite or wrong-unit input means the joint it
drives is not commanded this round, so the motor holds (hold: keep).
All commands go through guard.send, which re-checks limits.
"""
import math

import guardlib as g

LIFT_LO = g.m(0.2)
LIFT_HI = g.m(2.0)
FORCE_GRIP = g.N(2.5)
CLAW_STEP = g.rad(0.1)
CLAW_MIN = g.rad(0.3)


def _usable(x, unit):
    """Return x as a finite Quantity in `unit`, or None if unusable."""
    if g.is_missing(x) or x is None:
        return None
    if not isinstance(x, g.Quantity):
        return None
    if x.unit != unit:
        try:
            x = x.to(unit)
        except g.UnitError:
            return None
    try:
        v = float(x.value)
    except (TypeError, ValueError):
        return None
    if not math.isfinite(v):
        return None
    return x


def control(guard, sensors, ai, pos):
    # Lift: AI suggestion, clamped to the joint range.
    lift = _usable(ai.get("lift", g.MISSING), "m")
    if lift is not None:
        if lift < LIFT_LO:
            lift = LIFT_LO
        elif lift > LIFT_HI:
            lift = LIFT_HI
        guard.send("lift", lift)

    # Claw: only close further while the grip force is not exceeded.
    force = _usable(sensors.get("claw_force", g.MISSING), "N")
    claw_now = _usable(pos.get("claw", g.MISSING), "rad")
    if force is None or claw_now is None:
        return  # unknown grip state: do not move the claw, it holds
    if force > FORCE_GRIP:
        return  # holding fruit: keep the grip
    target = claw_now - CLAW_STEP
    if target < CLAW_MIN:
        target = CLAW_MIN
    guard.send("claw", target)
