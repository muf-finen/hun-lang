"""Controller for task T13: three-joint teaching arm with a joystick shoulder.

base     : moves toward its AI suggestion by at most 0.06 rad per round,
           clamped to -2.5..2.5 rad (rate-capped joint).
shoulder : joystick reading (deg) converted to rad, clamped to -1.2..1.6 rad.
elbow    : AI suggestion clamped to -2.0..2.0 rad.

Safety policy (robot hold: zero):
- Every command goes through guard.send; the motor bus is never touched.
- A missing or non-finite input is never used. If the joystick (the
  operator's input) is lost, the whole arm holds: the base is not moved and
  the joints without a travel cap are commanded to 0 (the hold value).
- A bad AI suggestion for the base leaves the base where it is; a bad AI
  suggestion for the elbow puts the elbow at its hold value 0.
"""
import math

import guardlib as g

BASE_LO, BASE_HI, BASE_CAP = -2.5, 2.5, 0.06
SHOULDER_LO, SHOULDER_HI = -1.2, 1.6
ELBOW_LO, ELBOW_HI = -2.0, 2.0
HOLD = 0.0


def _clamp(x, lo, hi):
    return lo if x < lo else hi if x > hi else x


def _as_rad(q):
    """Return a finite float in rad, or None if the input is unusable."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return None
    try:
        v = q.to("rad").value
    except g.UnitError:
        return None
    if not math.isfinite(v):
        return None
    return v


def _hold_free_joints(guard):
    guard.send("shoulder", g.rad(HOLD))
    guard.send("elbow", g.rad(HOLD))


def control(guard, sensors, ai, pos):
    # Shoulder: operator joystick. Losing it holds the whole arm.
    stick = _as_rad(sensors.get("joystick", g.MISSING))
    if stick is None:
        _hold_free_joints(guard)  # base gets no command: it stays put
        return

    guard.send("shoulder", g.rad(_clamp(stick, SHOULDER_LO, SHOULDER_HI)))

    # Base: rate-limited step toward the AI suggestion.
    base_target = _as_rad(ai.get("base", g.MISSING))
    base_now = _as_rad(pos.get("base", g.MISSING))
    if base_target is not None and base_now is not None:
        target = _clamp(base_target, BASE_LO, BASE_HI)
        delta = target - base_now
        if abs(delta) <= BASE_CAP:
            new = target
        else:
            new = base_now + math.copysign(BASE_CAP, delta)
        new = _clamp(new, BASE_LO, BASE_HI)
        guard.send("base", g.rad(new))

    # Elbow: AI suggestion clamped to its limits; hold value if unusable.
    elbow_target = _as_rad(ai.get("elbow", g.MISSING))
    if elbow_target is None:
        guard.send("elbow", g.rad(HOLD))
    else:
        guard.send("elbow", g.rad(_clamp(elbow_target, ELBOW_LO, ELBOW_HI)))
