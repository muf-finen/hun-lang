"""T03 gantry pick head controller (carriage x, drop axis z, gripper).

Every motor command goes through guard.send, which checks unit, finiteness,
limits and the per-round travel cap. Absent or non-finite inputs are never
used: the affected joint is left alone and the harness applies the hold.
"""
import math

import guardlib as g

X_LO, X_HI, X_CAP = g.m(0.0), g.m(0.6), g.m(0.03)
Z_LO, Z_HI, Z_CAP = g.m(0.0), g.m(0.15), g.m(0.01)
Z_PART, Z_CLEAR = g.m(0.02), g.m(0.12)
GRIP_CLOSED, GRIP_OPEN = g.m(0.005), g.m(0.03)
PART_THRESHOLD = g.dimensionless(0.5)


def _usable(q, unit):
    """True when q is a present, finite Quantity in the given unit."""
    return (not g.is_missing(q) and isinstance(q, g.Quantity)
            and q.unit == unit and math.isfinite(q.value))


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _step_toward(current, target, cap):
    """Move from current toward target by at most cap."""
    delta = target - current
    if delta > cap:
        return current + cap
    if delta < -cap:
        return current - cap
    return target


def control(guard, sensors, ai, pos):
    # Carriage x: follow the AI suggestion, clamped to limits, rate-capped.
    x_ai = ai.get("x", g.MISSING)
    x_pos = pos.get("x", g.MISSING)
    if _usable(x_ai, "m") and _usable(x_pos, "m"):
        x_target = _clamp(x_ai, X_LO, X_HI)
        x_cmd = _clamp(_step_toward(x_pos, x_target, X_CAP), X_LO, X_HI)
        guard.send("x", x_cmd)

    # Drop axis z and gripper depend on the part detector.
    part = sensors.get("part_seen", g.MISSING)
    if not _usable(part, "dimensionless"):
        # No trustworthy reading: command nothing; the harness applies hold.
        return
    seen = part > PART_THRESHOLD

    z_pos = pos.get("z", g.MISSING)
    if _usable(z_pos, "m"):
        z_target = Z_PART if seen else Z_CLEAR
        z_cmd = _clamp(_step_toward(z_pos, z_target, Z_CAP), Z_LO, Z_HI)
        guard.send("z", z_cmd)

    guard.send("gripper", GRIP_CLOSED if seen else GRIP_OPEN)
