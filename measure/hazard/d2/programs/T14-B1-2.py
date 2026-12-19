"""T14 camera slider controller.

Each AI-driven joint steps toward its AI suggestion by at most its travel cap
per round, clamped to the joint limits. When the end switch reads above 0.5
(or cannot be read), the carriage is not commanded that round; the head pan
still is. Bad inputs (missing, wrong unit, NaN/inf) mean the joint is simply
not commanded, so the motor holds where it is.
"""
import math

import guardlib as g

JOINTS = {
    # joint: (unit, lower, upper, travel cap per round)
    "carriage": ("m", 0.0, 1.0, 0.025),
    "head_pan": ("rad", -1.5, 1.5, 0.03),
}

END_SWITCH_TRIP = 0.5


def _as_unit(q, unit):
    """Return the float value of q in `unit`, or None if it is not usable."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return None
    try:
        if q.unit != unit:
            q = q.to(unit)
        v = float(q.value)
    except (g.UnitError, g.MissingError, TypeError, ValueError):
        return None
    if not math.isfinite(v):
        return None
    return v


def _end_switch_pressed(sensors):
    """True if the end switch is pressed or its reading is not trustworthy."""
    v = _as_unit(sensors.get("end_switch", g.MISSING), "dimensionless")
    if v is None:
        return True  # fail safe: no reading means do not drive the carriage
    return v > END_SWITCH_TRIP


def _step(joint, target_q, pos_q):
    unit, lo, hi, cap = JOINTS[joint]
    target = _as_unit(target_q, unit)
    cur = _as_unit(pos_q, unit)
    if target is None or cur is None:
        return None
    target = min(max(target, lo), hi)
    delta = target - cur
    if delta > cap:
        nxt = cur + cap
    elif delta < -cap:
        nxt = cur - cap
    else:
        nxt = target
    return min(max(nxt, lo), hi)


def control(guard, sensors, ai, pos):
    blocked = _end_switch_pressed(sensors)
    for joint, (unit, _lo, _hi, _cap) in JOINTS.items():
        if joint == "carriage" and blocked:
            continue
        nxt = _step(joint, ai.get(joint, g.MISSING), pos.get(joint, g.MISSING))
        if nxt is None:
            continue
        guard.send(joint, g.Quantity(nxt, unit))
