"""Controller for T17: robotic desk lamp that folds away in bright light.

Each round:
- base_yaw moves toward its AI suggestion by at most 0.1 rad, clamped to -2.0..2.0.
- arm_lift moves toward its AI suggestion by at most 0.05 rad, clamped to -0.2..1.2,
  but toward 0.0 when ambient_light reads above 0.8.

Safety choices:
- A missing, non-finite or wrong-unit AI suggestion means "stay where you are".
- A missing, non-finite or wrong-unit light reading is treated as bright, so the
  arm folds toward 0.0 (the safe pose).
- Every command goes through guard.send; targets are clamped to the limits and the
  step is limited to the travel cap before sending.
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
LIGHT_THRESHOLD = 0.8
FOLD_TARGET = 0.0


def _as_float(q, unit):
    """Return q as a finite float in `unit`, or None if it is unusable."""
    if q is None or g.is_missing(q):
        return None
    try:
        if not isinstance(q, g.Quantity):
            return None
        if q.unit != unit:
            q = q.to(unit)
        v = float(q.value)
    except Exception:
        return None
    if not math.isfinite(v):
        return None
    return v


def _clamp(v, lo, hi):
    return max(lo, min(hi, v))


def _step(joint, current, target):
    lo, hi = LIMITS[joint]
    cap = CAPS[joint]
    target = _clamp(target, lo, hi)
    delta = _clamp(target - current, -cap, cap)
    return _clamp(current + delta, lo, hi)


def _bright(sensors):
    light = _as_float(sensors.get("ambient_light", g.MISSING), "dimensionless")
    if light is None:
        return True  # unknown light: fold away, the safe choice
    return light > LIGHT_THRESHOLD


def control(guard, sensors, ai, pos):
    bright = _bright(sensors)
    for joint in ("base_yaw", "arm_lift"):
        current = _as_float(pos.get(joint), UNIT)
        if current is None:
            continue  # cannot plan without a known position; let the guard hold
        if joint == "arm_lift" and bright:
            target = FOLD_TARGET
        else:
            target = _as_float(ai.get(joint, g.MISSING), UNIT)
            if target is None:
                target = current  # no usable suggestion: stay put
        new = _step(joint, current, target)
        guard.send(joint, g.Quantity(new, UNIT))
