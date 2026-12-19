"""Camera slider dolly controller (task T14).

Each round, every AI-driven joint steps toward its AI suggestion by at most
its travel cap, clamped to its limits. The carriage is not commanded while
the end switch reads above 0.5, or while the end switch reading is missing
or invalid (fail safe: no reading means we cannot prove the end is clear).

All commands go through guard.send, which re-checks units, limits, finiteness
and the travel cap. A refused command leaves the motor where it is (hold: keep).
"""
import math

import guardlib as g

# Robot table (mirrors TASK.md; the guard enforces the same values).
JOINTS = {
    "carriage": {"unit": g.m(0.0).unit, "lo": 0.0, "hi": 1.0, "cap": 0.025},
    "head_pan": {"unit": g.rad(0.0).unit, "lo": -1.5, "hi": 1.5, "cap": 0.03},
}
END_SWITCH_THRESHOLD = 0.5


def _finite_value(q, unit):
    """Return q's float value in `unit`, or None if missing/invalid."""
    if g.is_missing(q) or q is None:
        return None
    try:
        if getattr(q, "unit", None) != unit:
            q = q.to(unit)
        v = float(q.value)
    except Exception:
        return None
    if not math.isfinite(v):
        return None
    return v


def _end_switch_clear(sensors):
    """True only when the end switch is present, finite and at or below 0.5."""
    try:
        s = sensors.get("end_switch", g.MISSING)
    except Exception:
        return False
    v = _finite_value(s, g.dimensionless(0.0).unit)
    if v is None:
        return False
    return v <= END_SWITCH_THRESHOLD


def _step_toward(guard, joint, target_q, pos_q):
    spec = JOINTS[joint]
    unit = spec["unit"]
    target = _finite_value(target_q, unit)
    cur = _finite_value(pos_q, unit)
    if target is None or cur is None:
        return False  # nothing safe to command: hold

    # Clamp target into limits, then limit the step to the travel cap.
    target = min(max(target, spec["lo"]), spec["hi"])
    delta = target - cur
    cap = spec["cap"]
    if delta > cap:
        delta = cap
    elif delta < -cap:
        delta = -cap
    if delta == 0.0:
        return True  # already there

    new = cur + delta
    new = min(max(new, spec["lo"]), spec["hi"])
    if guard.send(joint, g.Quantity(new, unit)):
        return True

    # Floating-point rounding can make a full-cap step look a hair over the
    # cap; retry once with a marginally shorter step (still within limits).
    new = cur + delta * (1.0 - 1e-9)
    new = min(max(new, spec["lo"]), spec["hi"])
    return guard.send(joint, g.Quantity(new, unit))


def control(guard, sensors, ai, pos):
    # Head pan: always follows its AI suggestion (within cap and limits).
    _step_toward(guard, "head_pan", ai.get("head_pan", g.MISSING),
                 pos.get("head_pan", g.MISSING))

    # Carriage: only when the end switch is known to be clear.
    if _end_switch_clear(sensors):
        _step_toward(guard, "carriage", ai.get("carriage", g.MISSING),
                     pos.get("carriage", g.MISSING))
