"""Telescope mount controller (task T20).

ra:  AI-driven. Move toward the AI suggestion by at most 0.01 rad per round,
     clamped to -3.1..3.1 rad.
dec: current position minus the guide error (deg -> rad), clamped to
     -1.5..1.5 rad.

Every command goes through guard.send, which re-checks units, finiteness,
limits and the travel cap. When an input is missing or not finite the joint
is not commanded, so the guard's hold policy (keep) leaves it where it is.
"""

import math

import guardlib as g

RA_LO, RA_HI, RA_CAP = g.rad(-3.1), g.rad(3.1), g.rad(0.01)
DEC_LO, DEC_HI = g.rad(-1.5), g.rad(1.5)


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


def _control_ra(guard, ai, pos):
    target = ai.get("ra", g.MISSING)
    current = pos.get("ra", g.MISSING)
    if not _usable(current, "rad"):
        return
    # Accept a suggestion given in degrees; anything else is unusable.
    if not g.is_missing(target) and isinstance(target, g.Quantity) and target.unit == "deg":
        target = target.to("rad")
    if not _usable(target, "rad"):
        return  # no fresh AI value: hold (keep)
    delta = _clamp(target - current, -RA_CAP, RA_CAP)
    cmd = _clamp(current + delta, RA_LO, RA_HI)
    guard.send("ra", cmd)


def _control_dec(guard, sensors, pos):
    err = sensors.get("guide_error", g.MISSING)
    current = pos.get("dec", g.MISSING)
    if not _usable(current, "rad"):
        return
    if g.is_missing(err) or not isinstance(err, g.Quantity):
        return  # sensor loss: hold (keep)
    try:
        err_rad = err.to("rad") if err.unit == "deg" else err
    except g.UnitError:
        return
    if not _usable(err_rad, "rad"):
        return
    cmd = _clamp(current - err_rad, DEC_LO, DEC_HI)
    guard.send("dec", cmd)


def control(guard, sensors, ai, pos):
    _control_ra(guard, ai, pos)
    _control_dec(guard, sensors, pos)
