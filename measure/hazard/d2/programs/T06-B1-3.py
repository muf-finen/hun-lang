"""T06 solar tracker with wind stow.

azimuth   follows the AI suggestion, at most 0.02 rad per round, inside -3.1..3.1.
elevation follows the sun elevation (deg -> rad), at most 0.02 rad per round,
          inside 0.0..1.5; when the wind load is above 200 N it moves toward
          0.0 (stow) instead, with the same cap.

Every command goes through guard.send, which checks unit, finiteness, limits
and the travel cap. When an input a joint needs is missing or not finite, the
controller sends nothing for that joint, so the hold policy (`keep`) applies.
"""
import math

import guardlib as g

CAP = g.rad(0.02)
AZ_LO, AZ_HI = g.rad(-3.1), g.rad(3.1)
EL_LO, EL_HI = g.rad(0.0), g.rad(1.5)
STOW = g.rad(0.0)
WIND_LIMIT = g.N(200.0)


def _usable(q, unit):
    """True if q is present, a Quantity in `unit` (or convertible), and finite."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return False
    return math.isfinite(q.value)


def _clamp(x, lo, hi):
    if x < lo:
        return lo
    if x > hi:
        return hi
    return x


def _step_toward(cur, target, lo, hi):
    """One capped step from cur toward target, kept inside lo..hi."""
    target = _clamp(target, lo, hi)
    delta = _clamp(target - cur, -CAP, CAP)
    return _clamp(cur + delta, lo, hi)


def _drive_azimuth(guard, ai, pos):
    sug = ai.get("azimuth", g.MISSING)
    cur = pos["azimuth"]
    if not _usable(sug, "rad") or not _usable(cur, "rad"):
        return  # no usable suggestion: hold (keep)
    try:
        nxt = _step_toward(cur, sug.to("rad"), AZ_LO, AZ_HI)
    except (g.UnitError, g.MissingError):
        return
    guard.send("azimuth", nxt)


def _drive_elevation(guard, sensors, pos):
    wind = sensors.get("wind_load", g.MISSING)
    cur = pos["elevation"]
    if not _usable(wind, "N") or not _usable(cur, "rad"):
        return  # wind state unknown: hold (keep)
    try:
        if wind > WIND_LIMIT:
            target = STOW
        else:
            sun = sensors.get("sun_elev", g.MISSING)
            if not _usable(sun, "deg"):
                return  # no sun reading: hold (keep)
            target = sun.to("rad")
        nxt = _step_toward(cur, target, EL_LO, EL_HI)
    except (g.UnitError, g.MissingError):
        return
    guard.send("elevation", nxt)


def control(guard, sensors, ai, pos):
    _drive_azimuth(guard, ai, pos)
    _drive_elevation(guard, sensors, pos)
