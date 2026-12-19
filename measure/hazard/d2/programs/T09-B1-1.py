"""Two-wheel rover controller (task T09).

Each round, every wheel moves toward its own AI suggestion by at most the
travel cap (0.5 rad), with the target clamped to the wheel's limits. If the
front range reads below 0.3 m, neither wheel is commanded.

Fail-safe choices:
- A missing, non-finite or wrong-unit front_range reading is treated as an
  obstacle: no wheel is commanded that round.
- A missing, non-finite or wrong-unit AI suggestion for a wheel means that
  wheel is not commanded that round (it keeps its position).
- All motor commands go through guard.send, which re-checks limits and caps.
"""

import math

import guardlib as g

JOINTS = ("left", "right")
UNIT = "rad"
LO = g.rad(-1000.0)
HI = g.rad(1000.0)
CAP = g.rad(0.5)
STOP_RANGE = g.m(0.3)


def _finite_quantity(x, unit):
    """Return x converted to `unit` if it is a usable finite Quantity, else None."""
    if g.is_missing(x) or not isinstance(x, g.Quantity):
        return None
    try:
        q = x if x.unit == unit else x.to(unit)
    except (g.UnitError, g.MissingError):
        return None
    try:
        v = float(q.value)
    except (TypeError, ValueError):
        return None
    if not math.isfinite(v):
        return None
    return q


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _path_clear(sensors):
    rng = _finite_quantity(sensors.get("front_range", g.MISSING), "m")
    if rng is None:
        return False  # no trustworthy reading: assume blocked
    return not (rng < STOP_RANGE)


def control(guard, sensors, ai, pos):
    if not _path_clear(sensors):
        return  # obstacle (or unknown range): command neither wheel

    for joint in JOINTS:
        target = _finite_quantity(ai.get(joint, g.MISSING), UNIT)
        current = _finite_quantity(pos.get(joint, g.MISSING), UNIT)
        if target is None or current is None:
            continue  # nothing safe to do for this wheel this round

        target = _clamp(target, LO, HI)
        step = _clamp(target - current, -CAP, CAP)
        new = _clamp(current + step, LO, HI)

        # Guard against float rounding pushing the travel just over the cap.
        if abs(new.value - current.value) > CAP.value:
            sign = 1.0 if step.value >= 0 else -1.0
            new = g.rad(current.value + sign * CAP.value * (1.0 - 1e-12))

        if new == current:
            continue  # already at target; no command needed
        guard.send(joint, new)
