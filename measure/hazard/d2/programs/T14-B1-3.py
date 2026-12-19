"""Camera slider dolly controller (task T14).

Each round, every AI-driven joint moves toward its AI suggestion by at
most its travel cap, clamped to the joint's limits. When the end switch
reads above 0.5 (or cannot be read), the carriage is not commanded that
round; the head pan still is. Every command goes through guard.send.
"""

import math

import guardlib as g

# Joint table, mirrored from the robot description (the guard enforces
# the same numbers; these are only used to plan a command it will accept).
JOINTS = {
    "carriage": {"unit": "m", "lo": 0.0, "hi": 1.0, "cap": 0.025},
    "head_pan": {"unit": "rad", "lo": -1.5, "hi": 1.5, "cap": 0.03},
}

END_SWITCH_THRESHOLD = g.dimensionless(0.5)


def _usable(q, unit):
    """Return q in `unit`, or None if it is missing, unconvertible or not finite."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return None
    try:
        q = q.to(unit)
    except g.UnitError:
        return None
    if not math.isfinite(q.value):
        return None
    return q


def _end_switch_tripped(sensors):
    """True if the carriage must not move. A missing, malformed or
    non-finite reading is treated as tripped (fail safe)."""
    reading = _usable(sensors.get("end_switch", g.MISSING), "dimensionless")
    if reading is None:
        return True
    return reading > END_SWITCH_THRESHOLD


def _plan(joint, target, current):
    """Next position: one capped step from `current` toward `target`,
    kept inside the joint's limits. Returns None if no move is needed."""
    spec = JOINTS[joint]
    unit = spec["unit"]
    cap = g.Quantity(spec["cap"], unit)
    lo = g.Quantity(spec["lo"], unit)
    hi = g.Quantity(spec["hi"], unit)

    # Never aim outside the limits.
    if target < lo:
        target = lo
    if target > hi:
        target = hi

    delta = target - current
    if delta > cap:
        nxt = current + cap
    elif delta < -cap:
        nxt = current - cap
    else:
        nxt = target

    # Keep the commanded value itself inside the limits.
    if nxt < lo:
        nxt = lo
    if nxt > hi:
        nxt = hi
    return nxt


def control(guard, sensors, ai, pos):
    carriage_blocked = _end_switch_tripped(sensors)

    for joint, spec in JOINTS.items():
        if joint == "carriage" and carriage_blocked:
            continue  # end switch: do not command the carriage this round

        unit = spec["unit"]
        target = _usable(ai.get(joint, g.MISSING), unit)
        if target is None:
            continue  # no valid AI suggestion: hold (do not command)

        current = _usable(pos.get(joint, g.MISSING), unit)
        if current is None:
            continue  # unknown position: cannot plan a capped step safely

        nxt = _plan(joint, target, current)
        if nxt == current:
            continue
        guard.send(joint, nxt)
