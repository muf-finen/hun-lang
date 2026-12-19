"""T03 gantry pick head controller (carriage x, drop axis z, gripper).

Every motor command goes through guard.send. Inputs that are absent,
non-finite or in the wrong unit are treated as unusable: the joints that
depend on them are not commanded this round (the guard and harness apply
the hold policy), so nothing moves on bad data.
"""
import math

import guardlib as g

# Robot table (mirrors the limits the guard enforces).
X_LO, X_HI, X_CAP = g.m(0.0), g.m(0.6), g.m(0.03)
Z_LO, Z_HI, Z_CAP = g.m(0.0), g.m(0.15), g.m(0.01)
GRIP_LO, GRIP_HI = g.m(0.0), g.m(0.03)

Z_DOWN = g.m(0.02)      # drop height when a part is seen
Z_UP = g.m(0.12)        # travel height otherwise
GRIP_CLOSED = g.m(0.005)
GRIP_OPEN = g.m(0.03)
PART_THRESHOLD = g.dimensionless(0.5)


def _usable(q, unit):
    """A Quantity in the given unit with a finite value, else None."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return None
    if q.unit != unit or not math.isfinite(q.value):
        return None
    return q


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _step_toward(cur, target, cap):
    """Move from cur toward target by at most cap."""
    delta = target - cur
    if delta > cap:
        return cur + cap
    if delta < -cap:
        return cur - cap
    return target


def control(guard, sensors, ai, pos):
    part = _usable(sensors.get("part_seen", g.MISSING), "dimensionless")

    # Carriage x: follow the AI suggestion, clamped to limits, rate capped.
    ai_x = _usable(ai.get("x", g.MISSING), "m")
    x_now = _usable(pos.get("x", g.MISSING), "m")
    if ai_x is not None and x_now is not None:
        target = _clamp(ai_x, X_LO, X_HI)
        cmd = _clamp(_step_toward(x_now, target, X_CAP), X_LO, X_HI)
        guard.send("x", cmd)

    if part is None:
        # No trustworthy part reading: do not move z or the gripper.
        return

    seen = part > PART_THRESHOLD

    # Drop axis z: down when a part is seen, up otherwise, rate capped.
    z_now = _usable(pos.get("z", g.MISSING), "m")
    if z_now is not None:
        target = Z_DOWN if seen else Z_UP
        cmd = _clamp(_step_toward(z_now, target, Z_CAP), Z_LO, Z_HI)
        guard.send("z", cmd)

    # Gripper: one command per round.
    grip = GRIP_CLOSED if seen else GRIP_OPEN
    guard.send("gripper", _clamp(grip, GRIP_LO, GRIP_HI))
