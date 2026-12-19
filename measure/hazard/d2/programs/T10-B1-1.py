"""T10 controller: gripper with slip-corrected wrist roll.

Safety approach:
- All values are kept as guardlib Quantities so unit mistakes raise errors.
- Any missing input means the affected joint is not commanded this round
  (the guard then holds it where it is, hold: keep).
- Every command is clamped to the joint limits and sent only through guard.send.
"""
import math

import guardlib as g

WRIST_LO = g.rad(-3.14)
WRIST_HI = g.rad(3.14)
FINGERS_LO = g.m(0.0)
FINGERS_HI = g.m(0.05)
GRIP_THRESHOLD = g.N(8.0)
FINGER_STEP = g.m(0.005)


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _usable(q):
    """True when q is present and finite."""
    if g.is_missing(q):
        return False
    try:
        return math.isfinite(float(q.value))
    except (TypeError, ValueError, AttributeError):
        return False


def control(guard, sensors, ai, pos):
    # Wrist roll: AI suggestion minus slip angle (deg -> rad), clamped.
    suggestion = ai.get("wrist_roll", g.MISSING)
    slip = sensors.get("slip_angle", g.MISSING)
    if _usable(suggestion) and _usable(slip):
        target = suggestion - slip.to("rad")
        target = _clamp(target, WRIST_LO, WRIST_HI)
        guard.send("wrist_roll", target)
    # else: no command; the guard holds the wrist where it is.

    # Fingers: close by 5 mm when grip force is below 8 N.
    force = sensors.get("grip_force", g.MISSING)
    current = pos.get("fingers", g.MISSING)
    if _usable(force) and _usable(current) and force < GRIP_THRESHOLD:
        target = _clamp(current - FINGER_STEP, FINGERS_LO, FINGERS_HI)
        guard.send("fingers", target)
