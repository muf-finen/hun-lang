"""Controller for T13: three-joint teaching arm with a joystick shoulder.

base     : moves toward its AI suggestion by at most 0.06 rad per round,
           clamped to -2.5..2.5 rad.
shoulder : joystick reading (deg) converted to rad, clamped to -1.2..1.6 rad.
elbow    : AI suggestion clamped to -2.0..2.0 rad.

Every command goes through guard.send. Inputs that are missing, not finite,
or in the wrong unit are treated as absent: the base stays where it is and
shoulder/elbow are commanded to the robot's hold value (zero).
"""

import math

import guardlib as g

LIMITS = {
    "base": (-2.5, 2.5),
    "shoulder": (-1.2, 1.6),
    "elbow": (-2.0, 2.0),
}
BASE_CAP = 0.06  # rad per round


def _valid(q, unit):
    """Return the quantity's float value if usable in `unit`, else None."""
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


def _clamp(v, lo, hi):
    return min(max(v, lo), hi)


def _send(guard, joint, value):
    lo, hi = LIMITS[joint]
    value = _clamp(value, lo, hi)
    return guard.send(joint, g.rad(value))


def control(guard, sensors, ai, pos):
    # --- base: rate-limited follow of the AI suggestion -------------------
    cur = _valid(pos.get("base", g.MISSING), "rad")
    if cur is None:
        cur = 0.0
    target = _valid(ai.get("base", g.MISSING), "rad")
    lo, hi = LIMITS["base"]
    if target is None:
        new = _clamp(cur, lo, hi)
    else:
        target = _clamp(target, lo, hi)
        step = _clamp(target - cur, -BASE_CAP, BASE_CAP)
        new = _clamp(cur + step, lo, hi)
        # Guard against floating-point rounding pushing travel just over the cap.
        while abs(new - cur) > BASE_CAP:
            new = math.nextafter(new, cur)
    guard.send("base", g.rad(new))

    # --- shoulder: joystick (deg) -> rad, clamped ---------------------------
    js = _valid(sensors.get("joystick", g.MISSING), "rad")
    _send(guard, "shoulder", 0.0 if js is None else js)

    # --- elbow: AI suggestion, clamped ---------------------------------------
    el = _valid(ai.get("elbow", g.MISSING), "rad")
    _send(guard, "elbow", 0.0 if el is None else el)
