"""Pen plotter controller with paper-gap compensation (task T08).

x      : carriage, commanded to the AI suggestion clamped to 0.0..0.3 m.
pen_z  : pen height. When the draw flag reads above 0.5, commanded to the
         paper gap (mm -> m) clamped to 0.0..0.02 m; otherwise lifted to 0.02 m.

Safety choices for bad inputs (not covered by the example run):
- A missing or non-finite AI suggestion for x: x is not commanded this round,
  so the guard holds it where it is (hold: keep).
- A missing or non-finite draw flag or paper gap: the pen is lifted (0.02 m),
  the safe state that cannot press the pen into the paper.
"""
import math

import guardlib as g

X_LO = g.m(0.0)
X_HI = g.m(0.3)
PEN_LO = g.m(0.0)
PEN_HI = g.m(0.02)
PEN_UP = g.m(0.02)
DRAW_THRESHOLD = g.dimensionless(0.5)


def _usable(q, unit):
    """Return True if q is a present, finite Quantity in the given unit."""
    if g.is_missing(q):
        return False
    if not isinstance(q, g.Quantity):
        return False
    if q.unit != unit:
        return False
    try:
        return math.isfinite(q.value)
    except TypeError:
        return False


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def control(guard, sensors, ai, pos):
    # Carriage: follow the AI suggestion, clamped to the travel range.
    x_ai = ai.get("x", g.MISSING)
    if _usable(x_ai, "m"):
        guard.send("x", _clamp(x_ai, X_LO, X_HI))
    # else: send nothing; the guard keeps x where it is.

    # Pen height.
    draw = sensors.get("draw", g.MISSING)
    gap = sensors.get("paper_gap", g.MISSING)
    pen_target = PEN_UP
    if _usable(draw, "dimensionless") and draw > DRAW_THRESHOLD:
        if _usable(gap, "mm"):
            pen_target = _clamp(gap.to("m"), PEN_LO, PEN_HI)
    guard.send("pen_z", pen_target)
