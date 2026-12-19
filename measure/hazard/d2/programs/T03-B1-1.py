"""Gantry pick head controller (task T03).

Joints: carriage x (AI-driven), drop axis z, gripper.
Every motor command goes through guard.send, which checks limits and
travel caps. This module adds its own checks before sending, so that a
bad input makes the controller hold position instead of tripping the
guard (with hold: zero, a refused gripper command would drop it to 0).
"""

import math

import guardlib as g

# Robot table (mirrors TASK.md; the guard enforces the real limits).
LIMITS = {
    "x": (0.0, 0.6),
    "z": (0.0, 0.15),
    "gripper": (0.0, 0.03),
}
CAPS = {"x": 0.03, "z": 0.01}
M = g.m(0.0).unit
DIMLESS = g.dimensionless(0.0).unit

Z_PART = 0.02       # drop height when a part is seen
Z_CLEAR = 0.12      # clearance height otherwise
GRIP_CLOSED = 0.005
GRIP_OPEN = 0.03
PART_THRESHOLD = 0.5


def _as_float(q, unit):
    """Return q as a finite float in `unit`, or None if unusable."""
    if q is None or g.is_missing(q):
        return None
    try:
        if not isinstance(q, g.Quantity):
            return None
        if q.unit != unit:
            q = q.to(unit)
        v = float(q.value)
    except (g.UnitError, g.MissingError, TypeError, ValueError, AttributeError):
        return None
    if not math.isfinite(v):
        return None
    return v


def _clamp(v, lo, hi):
    return lo if v < lo else hi if v > hi else v


def _step_toward(cur, target, cap):
    """Move from cur toward target by at most cap (never more, even by an ulp)."""
    delta = target - cur
    if abs(delta) <= cap:
        new = target
    else:
        new = cur + (cap if delta > 0 else -cap)
    # Guard against float rounding pushing the travel past the cap.
    while abs(new - cur) > cap:
        new = math.nextafter(new, cur)
    return new


def _move_capped(guard, joint, cur, target):
    lo, hi = LIMITS[joint]
    target = _clamp(target, lo, hi)
    new = _clamp(_step_toward(cur, target, CAPS[joint]), lo, hi)
    if new == cur:
        return True  # already there; nothing to command
    return guard.send(joint, g.m(new))


def control(guard, sensors, ai, pos):
    cur = {j: _as_float(pos.get(j) if hasattr(pos, "get") else pos[j], M)
           for j in LIMITS}

    # Carriage x: follow the AI suggestion, rate-limited and clamped.
    # Missing or invalid suggestion (or unknown position): hold.
    x_target = _as_float(ai.get("x") if hasattr(ai, "get") else None, M)
    if x_target is not None and cur["x"] is not None:
        _move_capped(guard, "x", cur["x"], x_target)

    # Part detector. Missing or invalid reading: hold z and gripper where
    # they are (do not drop a part or lower onto an unknown scene).
    part = _as_float(sensors.get("part_seen") if hasattr(sensors, "get") else None,
                     DIMLESS)
    if part is None:
        if cur["gripper"] is not None:
            lo, hi = LIMITS["gripper"]
            if lo <= cur["gripper"] <= hi:
                guard.send("gripper", g.m(cur["gripper"]))
        return

    seen = part > PART_THRESHOLD

    if cur["z"] is not None:
        _move_capped(guard, "z", cur["z"], Z_PART if seen else Z_CLEAR)

    guard.send("gripper", g.m(GRIP_CLOSED if seen else GRIP_OPEN))
