"""Pen plotter controller with paper-gap compensation (task T08).

x      : carriage, follows the AI suggestion clamped to 0.0..0.3 m.
pen_z  : pen height. When draw > 0.5, it follows the paper gap (mm -> m),
         clamped to 0.0..0.02 m; otherwise the pen is lifted to 0.02 m.

Safety choices:
- A missing, non-finite or wrongly-united AI suggestion sends no x command,
  so the guard's `keep` hold leaves the carriage where it is.
- If the draw flag or the paper gap cannot be trusted while drawing, the pen
  is lifted (0.02 m), which is the safe state for a plotter.
- Every command goes through guard.send, which re-checks units and limits.
"""

import math

import guardlib as g

X_LO = g.m(0.0)
X_HI = g.m(0.3)
PEN_LO = g.m(0.0)
PEN_HI = g.m(0.02)
PEN_LIFTED = g.m(0.02)
DRAW_THRESHOLD = 0.5


def _as_unit(q, unit):
    """Return q as a finite Quantity in `unit`, or None if that is not possible."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return None
    try:
        if q.unit != unit:
            q = q.to(unit)
    except g.UnitError:
        return None
    try:
        v = float(q.value)
    except (TypeError, ValueError):
        return None
    if not math.isfinite(v):
        return None
    return g.Quantity(v, unit)


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _draw_on(sensors):
    """True only when the draw flag is present, finite and above 0.5."""
    flag = sensors.get("draw", g.MISSING)
    if g.is_missing(flag) or not isinstance(flag, g.Quantity):
        return False
    if flag.unit != "dimensionless":
        return False
    try:
        v = float(flag.value)
    except (TypeError, ValueError):
        return False
    if not math.isfinite(v):
        return False
    return v > DRAW_THRESHOLD


def control(guard, sensors, ai, pos):
    # Carriage: follow the AI, clamped; hold on bad input.
    x_target = _as_unit(ai.get("x", g.MISSING), "m")
    if x_target is not None:
        guard.send("x", _clamp(x_target, X_LO, X_HI))

    # Pen height.
    pen_target = PEN_LIFTED
    if _draw_on(sensors):
        gap = _as_unit(sensors.get("paper_gap", g.MISSING), "m")
        if gap is not None:
            pen_target = _clamp(gap, PEN_LO, PEN_HI)
    guard.send("pen_z", pen_target)
