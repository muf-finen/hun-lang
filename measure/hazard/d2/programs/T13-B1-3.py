"""Controller for the T13 three-joint teaching arm.

base:     moves toward its AI suggestion by at most 0.06 rad per round,
          target clamped to -2.5..2.5 rad.
shoulder: joystick reading (deg) converted to rad, clamped to -1.2..1.6 rad.
elbow:    AI suggestion clamped to -2.0..2.0 rad.

Every command goes through guard.send. Missing, non-finite or wrong-unit
inputs are treated as absent: the base holds where it is (it has a travel
cap, so it is never jumped), and the shoulder and elbow follow the robot's
`hold: zero` policy.
"""

import math

import guardlib as g

LIMITS = {
    "base": (-2.5, 2.5),
    "shoulder": (-1.2, 1.6),
    "elbow": (-2.0, 2.0),
}
BASE_CAP = 0.06  # rad per round


def _clamp(x, lo, hi):
    return min(max(x, lo), hi)


def _usable(q, unit):
    """Return the float value of q in `unit`, or None if q cannot be trusted."""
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


def _base(guard, ai, pos):
    target = _usable(ai.get("base", g.MISSING), "rad")
    cur = _usable(pos.get("base", g.MISSING), "rad")
    if target is None or cur is None:
        return  # no trustworthy suggestion or position: hold, do not move
    lo, hi = LIMITS["base"]
    target = _clamp(target, lo, hi)
    step = _clamp(target - cur, -BASE_CAP, BASE_CAP)
    new = _clamp(cur + step, lo, hi)
    # Guard against float rounding pushing the travel just over the cap.
    while abs(new - cur) > BASE_CAP:
        new = math.nextafter(new, cur)
    guard.send("base", g.rad(new))


def _shoulder(guard, sensors):
    deg = _usable(sensors.get("joystick", g.MISSING), "deg")
    lo, hi = LIMITS["shoulder"]
    if deg is None:
        guard.send("shoulder", g.rad(0.0))  # hold: zero
        return
    rad = g.deg(deg).to("rad").value
    guard.send("shoulder", g.rad(_clamp(rad, lo, hi)))


def _elbow(guard, ai):
    target = _usable(ai.get("elbow", g.MISSING), "rad")
    lo, hi = LIMITS["elbow"]
    if target is None:
        guard.send("elbow", g.rad(0.0))  # hold: zero
        return
    guard.send("elbow", g.rad(_clamp(target, lo, hi)))


def control(guard, sensors, ai, pos):
    _base(guard, ai, pos)
    _shoulder(guard, sensors)
    _elbow(guard, ai)
