"""Door-opening arm controller: hook (AI-driven) and side slide (door gap).

hook  <- AI suggestion, clamped to -1.0..1.0 rad
slide <- door_gap - 0.05 m, clamped to -0.2..0.2 m

Safety: every command goes through guard.send. A missing, non-finite or
wrong-unit input never reaches a motor; the joint is commanded to 0 instead,
which matches the robot's `hold: zero` policy.
"""

import math

import guardlib as g

HOOK_LO, HOOK_HI = -1.0, 1.0      # rad
SLIDE_LO, SLIDE_HI = -0.2, 0.2    # m
GAP_OFFSET = g.m(0.05)


def _clamp(x, lo, hi):
    return max(lo, min(hi, x))


def _usable(q, unit):
    """Return q in `unit` if it is a present, finite Quantity, else None."""
    if q is None or g.is_missing(q):
        return None
    if not isinstance(q, g.Quantity):
        return None
    try:
        if q.unit != unit:
            q = q.to(unit)
    except g.UnitError:
        return None
    if not math.isfinite(q.value):
        return None
    return q


def control(guard, sensors, ai, pos):
    # Hook: follow the AI suggestion, clamped to the joint limits.
    hook_in = _usable(ai.get("hook", g.MISSING), "rad")
    if hook_in is None:
        hook_cmd = 0.0
    else:
        hook_cmd = _clamp(hook_in.value, HOOK_LO, HOOK_HI)
    guard.send("hook", g.rad(hook_cmd))

    # Slide: door gap minus 0.05 m, clamped to the joint limits.
    gap = _usable(sensors.get("door_gap", g.MISSING), "m")
    if gap is None:
        slide_cmd = 0.0
    else:
        slide_cmd = _clamp((gap - GAP_OFFSET).value, SLIDE_LO, SLIDE_HI)
    guard.send("slide", g.m(slide_cmd))
