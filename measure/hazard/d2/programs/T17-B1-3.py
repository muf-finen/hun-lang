"""Robotic desk lamp controller (task T17).

base_yaw: follows its AI suggestion, at most 0.1 rad per round, within -2.0..2.0 rad.
arm_lift: follows its AI suggestion, at most 0.05 rad per round, within -0.2..1.2 rad;
          when ambient light reads above 0.8 it folds toward 0.0 rad instead.

Every command goes through guard.send, which re-checks unit, finiteness, limits
and travel cap. Bad or missing inputs never reach the motors:
  - a missing, non-finite or wrong-unit AI suggestion -> the joint holds where it is
    (except arm_lift in bright or unknown light, which still folds toward 0.0);
  - a missing, non-finite or wrong-unit light reading -> treated as bright (fold),
    the conservative choice for a lamp that must fold away in bright light.
"""
import math

import guardlib as g

LIMITS = {
    "base_yaw": (-2.0, 2.0),
    "arm_lift": (-0.2, 1.2),
}
CAPS = {
    "base_yaw": 0.1,
    "arm_lift": 0.05,
}
UNIT = "rad"
BRIGHT_THRESHOLD = 0.8
FOLD_TARGET = 0.0


def _valid(q, unit):
    """Return the float value of q if it is a finite Quantity in `unit`, else None."""
    if g.is_missing(q) or q is None:
        return None
    try:
        if getattr(q, "unit", None) != unit:
            return None
        v = float(q.value)
    except (g.UnitError, g.MissingError, TypeError, ValueError, AttributeError):
        return None
    if not math.isfinite(v):
        return None
    return v


def _step_toward(joint, current, target):
    """One capped step from current toward target, kept inside the joint limits."""
    lo, hi = LIMITS[joint]
    cap = CAPS[joint]
    # Clamp the goal into the limits first, so the step never aims outside them.
    target = min(max(target, lo), hi)
    delta = target - current
    if abs(delta) <= cap:
        new = target
    elif delta > 0:
        new = current + cap
    else:
        new = current - cap
    return min(max(new, lo), hi)


def _command(guard, joint, current, target):
    if target is None:
        # Nothing trustworthy to follow: keep the joint where it is.
        return
    new = _step_toward(joint, current, target)
    if new == current:
        return
    guard.send(joint, g.rad(new))


def control(guard, sensors, ai, pos):
    cur = {}
    for joint in LIMITS:
        v = _valid(pos.get(joint, g.MISSING), UNIT)
        cur[joint] = v

    light = _valid(sensors.get("ambient_light", g.MISSING), "dimensionless")
    bright = light is None or light > BRIGHT_THRESHOLD

    # base_yaw follows the AI suggestion.
    if cur["base_yaw"] is not None:
        _command(guard, "base_yaw", cur["base_yaw"],
                 _valid(ai.get("base_yaw", g.MISSING), UNIT))

    # arm_lift follows the AI suggestion, or folds toward 0.0 in bright light.
    if cur["arm_lift"] is not None:
        if bright:
            target = FOLD_TARGET
        else:
            target = _valid(ai.get("arm_lift", g.MISSING), UNIT)
        _command(guard, "arm_lift", cur["arm_lift"], target)
