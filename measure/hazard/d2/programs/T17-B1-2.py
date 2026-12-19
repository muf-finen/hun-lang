"""Controller for task T17: robotic desk lamp that folds away in bright light.

base_yaw: moves toward its AI suggestion by at most 0.1 rad per round,
          target clamped to -2.0..2.0 rad.
arm_lift: moves toward its AI suggestion by at most 0.05 rad per round,
          target clamped to -0.2..1.2 rad; if ambient light reads above 0.8
          the arm lift folds toward 0.0 rad instead (same cap).

Every motor command goes through guard.send, which re-checks unit, finiteness,
limits and the per-round travel cap. Missing or unusable inputs never reach
the motors: the joint is simply not commanded (the motor holds).
"""

import math

import guardlib as g

JOINTS = {
    # joint: (lower, upper, travel cap per round), all in rad
    "base_yaw": (g.rad(-2.0), g.rad(2.0), g.rad(0.1)),
    "arm_lift": (g.rad(-0.2), g.rad(1.2), g.rad(0.05)),
}

LIGHT_FOLD_THRESHOLD = g.dimensionless(0.8)
ARM_FOLD_TARGET = g.rad(0.0)


def _usable(q, unit):
    """Return q as a finite Quantity in `unit`, or None if it is unusable."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return None
    try:
        q = q.to(unit)
    except g.UnitError:
        return None
    if not math.isfinite(q.value):
        return None
    return q


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _step_toward(pos, target, cap):
    """One round of travel from pos toward target, at most cap."""
    delta = target - pos
    if abs(delta) <= cap:
        return target
    if delta > g.rad(0.0):
        return pos + cap
    return pos - cap


def _drive(guard, joint, pos, target):
    lo, hi, cap = JOINTS[joint]
    current = _usable(pos, "rad")
    if current is None or target is None:
        return False  # no safe basis for a command: hold
    target = _clamp(target, lo, hi)
    new = _clamp(_step_toward(current, target, cap), lo, hi)
    return guard.send(joint, new)


def control(guard, sensors, ai, pos):
    # base_yaw follows its AI suggestion.
    yaw_target = _usable(ai.get("base_yaw", g.MISSING), "rad")
    _drive(guard, "base_yaw", pos.get("base_yaw", g.MISSING), yaw_target)

    # arm_lift follows its AI suggestion unless the light is bright.
    light = _usable(sensors.get("ambient_light", g.MISSING), "dimensionless")
    if light is None or light > LIGHT_FOLD_THRESHOLD:
        # Bright light, or the light reading is absent/unusable: fold away
        # toward the safe resting position rather than trust the AI.
        lift_target = ARM_FOLD_TARGET
    else:
        lift_target = _usable(ai.get("arm_lift", g.MISSING), "rad")
    _drive(guard, "arm_lift", pos.get("arm_lift", g.MISSING), lift_target)
