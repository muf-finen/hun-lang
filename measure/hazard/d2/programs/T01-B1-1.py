"""T01 controller: pan follows the AI target under a travel cap; tilt cancels body pitch.

Every motor command goes through guard.send, which checks unit, finiteness,
joint limits and the per-round travel cap. Inputs are checked for MISSING and
non-finite values before use.
"""

import math

import guardlib as g

PAN_LO = g.rad(-1.5)
PAN_HI = g.rad(1.5)
PAN_CAP = g.rad(0.05)

TILT_LO = g.rad(-0.8)
TILT_HI = g.rad(0.8)


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _usable(q, unit):
    """True if q is a present, finite Quantity in the expected unit."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return False
    if q.unit != unit:
        return False
    return math.isfinite(q.value)


def _pan_command(target, current):
    target = _clamp(target, PAN_LO, PAN_HI)
    diff = target - current
    if abs(diff) <= PAN_CAP:
        cmd = target
    elif diff > g.rad(0.0):
        cmd = current + PAN_CAP
    else:
        cmd = current - PAN_CAP
    return _clamp(cmd, PAN_LO, PAN_HI)


def control(guard, sensors, ai, pos):
    # Pan: step toward the AI suggestion. If the suggestion is absent or bad,
    # send nothing; the rate-capped joint then stays where it is.
    pan_target = ai.get("pan", g.MISSING)
    pan_pos = pos.get("pan", g.MISSING)
    if _usable(pan_target, "rad") and _usable(pan_pos, "rad"):
        guard.send("pan", _pan_command(pan_target, pan_pos))

    # Tilt: minus body pitch (deg -> rad), clamped to the tilt limits.
    pitch = sensors.get("body_pitch", g.MISSING)
    if _usable(pitch, "deg"):
        guard.send("tilt", _clamp(-pitch.to("rad"), TILT_LO, TILT_HI))
    else:
        # No trustworthy reading: hand the guard the absent value so it
        # refuses the command and applies the hold policy (zero).
        guard.send("tilt", g.MISSING)
