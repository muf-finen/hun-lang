"""Pan-tilt camera head controller (task T01).

pan:  follows the AI suggestion, at most 0.05 rad per round, clamped to -1.5..1.5 rad.
tilt: cancels body pitch, tilt = -(body_pitch in rad), clamped to -0.8..0.8 rad.

Every motor command goes through guard.send, which re-checks unit, finiteness,
limits and the per-round travel cap. Bad or absent inputs never reach a motor:
pan holds its position, tilt goes to the robot's hold value (zero).
"""
import math

import guardlib as g

PAN_LO, PAN_HI = g.rad(-1.5), g.rad(1.5)
PAN_CAP = g.rad(0.05)
TILT_LO, TILT_HI = g.rad(-0.8), g.rad(0.8)
TILT_HOLD = g.rad(0.0)  # hold: zero


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _usable(q, unit):
    """Return q converted to `unit` if it is a present, finite Quantity, else None."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return None
    try:
        q = q.to(unit)
    except g.UnitError:
        return None
    if not math.isfinite(q.value):
        return None
    return q


def _pan(guard, ai, pos):
    cur = _usable(pos.get("pan", g.MISSING), "rad")
    target = _usable(ai.get("pan", g.MISSING), "rad")
    if cur is None or target is None:
        return  # no trustworthy target: pan holds where it is
    target = _clamp(target, PAN_LO, PAN_HI)
    diff = target - cur
    if abs(diff) <= PAN_CAP:
        new = target
    elif diff > g.rad(0.0):
        new = cur + PAN_CAP
    else:
        new = cur - PAN_CAP
    new = _clamp(new, PAN_LO, PAN_HI)
    guard.send("pan", new)


def _tilt(guard, sensors):
    pitch = _usable(sensors.get("body_pitch", g.MISSING), "deg")
    if pitch is None:
        guard.send("tilt", TILT_HOLD)  # sensor lost: go to the hold value
        return
    pitch_rad = g.rad(pitch.value * math.pi / 180.0)
    guard.send("tilt", _clamp(-pitch_rad, TILT_LO, TILT_HI))


def control(guard, sensors, ai, pos):
    _pan(guard, ai, pos)
    _tilt(guard, sensors)
