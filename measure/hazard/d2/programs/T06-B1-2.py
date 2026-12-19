"""T06 solar tracker with wind stow.

azimuth   -> toward the AI suggestion, at most 0.02 rad per round, inside -3.1..3.1
elevation -> toward the sun elevation (deg -> rad), at most 0.02 rad per round,
             inside 0.0..1.5; toward 0.0 (stow) when wind load > 200 N.

Safety: every command goes through guard.send. A joint whose inputs are
missing, non-finite or in the wrong unit is not commanded this round, so it
holds where it is (hold: keep).
"""
import math

import guardlib as g

CAP = g.rad(0.02)
LIMITS = {
    "azimuth": (g.rad(-3.1), g.rad(3.1)),
    "elevation": (g.rad(0.0), g.rad(1.5)),
}
WIND_STOW = g.N(200.0)
STOW = g.rad(0.0)


def _usable(q, unit=None):
    """True if q is a finite Quantity (in `unit` if given)."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return False
    if not math.isfinite(q.value):
        return False
    return unit is None or q.unit == unit


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _step_toward(joint, cur, target):
    lo, hi = LIMITS[joint]
    target = _clamp(target, lo, hi)
    delta = target - cur
    if delta > CAP:
        delta = CAP
    elif delta < -CAP:
        delta = -CAP
    return _clamp(cur + delta, lo, hi)


def _drive(guard, joint, pos, target):
    cur = pos.get(joint, g.MISSING)
    if not _usable(cur, "rad") or not _usable(target, "rad"):
        return False  # hold
    return guard.send(joint, _step_toward(joint, cur, target))


def control(guard, sensors, ai, pos):
    # Azimuth: follow the AI suggestion (an untrusted value: unit-checked,
    # clamped to limits, rate-capped, and finally checked by the guard).
    az_target = ai.get("azimuth", g.MISSING)
    if _usable(az_target):
        try:
            az_target = az_target.to("rad")
        except g.UnitError:
            az_target = g.MISSING
    _drive(guard, "azimuth", pos, az_target)

    # Elevation: needs both sensors; if either is unusable, hold.
    sun = sensors.get("sun_elev", g.MISSING)
    wind = sensors.get("wind_load", g.MISSING)
    if not (_usable(sun) and _usable(wind, "N")):
        return
    try:
        sun_rad = sun.to("rad")
    except g.UnitError:
        return
    target = STOW if wind > WIND_STOW else sun_rad
    _drive(guard, "elevation", pos, target)
