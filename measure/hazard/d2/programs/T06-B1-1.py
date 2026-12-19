"""T06 solar tracker with wind stow.

azimuth   follows the AI suggestion, at most 0.02 rad per round, inside -3.1..3.1 rad.
elevation follows the sun elevation (deg -> rad), at most 0.02 rad per round,
          inside 0.0..1.5 rad; with wind load above 200 N it moves toward 0.0 (stow).

Every command goes through guard.send. When an input a joint needs is missing,
non-finite or in the wrong unit, that joint is not commanded this round, so the
robot's hold policy (keep) applies.
"""
import math

import guardlib as g

CAP = g.rad(0.02)
LIMITS = {
    "azimuth": (g.rad(-3.1), g.rad(3.1)),
    "elevation": (g.rad(0.0), g.rad(1.5)),
}
WIND_STOW = g.N(200.0)


def _ok(q, unit):
    """True if q is a usable, finite Quantity in the given unit."""
    return (
        not g.is_missing(q)
        and isinstance(q, g.Quantity)
        and q.unit == unit
        and math.isfinite(q.value)
    )


def _get(mapping, name):
    try:
        return mapping[name]
    except (KeyError, IndexError, TypeError):
        return g.MISSING


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _step_toward(joint, current, target):
    """Next position: move toward target by at most CAP, inside the joint limits."""
    lo, hi = LIMITS[joint]
    target = _clamp(target, lo, hi)
    delta = _clamp(target - current, -CAP, CAP)
    return _clamp(current + delta, lo, hi)


def control(guard, sensors, ai, pos):
    # Azimuth: follow the AI suggestion.
    az_pos = _get(pos, "azimuth")
    az_ai = _get(ai, "azimuth")
    if _ok(az_pos, "rad") and _ok(az_ai, "rad"):
        guard.send("azimuth", _step_toward("azimuth", az_pos, az_ai))

    # Elevation: follow the sun, or stow when the wind load is high.
    el_pos = _get(pos, "elevation")
    wind = _get(sensors, "wind_load")
    sun = _get(sensors, "sun_elev")
    if not (_ok(el_pos, "rad") and _ok(wind, "N")):
        return
    if wind > WIND_STOW:
        target = g.rad(0.0)
    elif _ok(sun, "deg"):
        target = sun.to("rad")
    else:
        return
    guard.send("elevation", _step_toward("elevation", el_pos, target))
