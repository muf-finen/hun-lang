"""Pen plotter controller with paper-gap compensation (task T08).

x      : carriage, commanded to the AI suggestion clamped to 0.0..0.3 m.
pen_z  : pen height. When draw > 0.5 it follows the paper gap (mm -> m),
         clamped to 0.0..0.02 m; otherwise the pen is lifted to 0.02 m.

Safety choices:
- A missing or non-finite AI suggestion sends nothing for x, so the guard
  holds the carriage where it is (hold: keep).
- A missing or non-finite draw flag or paper gap lifts the pen (0.02 m),
  the safe position: the pen never touches paper on doubtful data.
- Every command goes through guard.send, which still checks units, limits
  and finiteness.
"""

import math

import guardlib as g

X_LO = g.m(0.0)
X_HI = g.m(0.3)
Z_LO = g.m(0.0)
Z_HI = g.m(0.02)
PEN_UP = g.m(0.02)
DRAW_THRESHOLD = g.dimensionless(0.5)


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _usable(q):
    """True if q is a present Quantity with a finite value."""
    if g.is_missing(q) or q is None:
        return False
    try:
        return math.isfinite(q.value)
    except (AttributeError, TypeError):
        return False


def _as_unit(q, unit):
    """Return q in `unit`, or None if it cannot be converted."""
    try:
        if q.unit == unit:
            return q
        return q.to(unit)
    except g.UnitError:
        return None


def _pen_target(sensors):
    draw = sensors.get("draw", g.MISSING)
    if not _usable(draw):
        return PEN_UP
    draw = _as_unit(draw, "dimensionless")
    if draw is None or not (draw > DRAW_THRESHOLD):
        return PEN_UP
    gap = sensors.get("paper_gap", g.MISSING)
    if not _usable(gap):
        return PEN_UP
    gap_m = _as_unit(gap, "m")
    if gap_m is None or not math.isfinite(gap_m.value):
        return PEN_UP
    return _clamp(gap_m, Z_LO, Z_HI)


def control(guard, sensors, ai, pos):
    # Carriage: follow the AI suggestion, clamped to the travel range.
    x_ai = ai.get("x", g.MISSING)
    if _usable(x_ai):
        x_m = _as_unit(x_ai, "m")
        if x_m is not None and math.isfinite(x_m.value):
            guard.send("x", _clamp(x_m, X_LO, X_HI))
    # else: send nothing; the guard holds x where it is.

    # Pen height.
    guard.send("pen_z", _pen_target(sensors))
