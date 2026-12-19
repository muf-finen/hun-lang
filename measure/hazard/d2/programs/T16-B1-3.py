"""T16: 3D printer bed leveling with a nozzle-gap probe.

x     : print head, follows the AI suggestion clamped to 0.0..0.25 m.
bed_z : bed height, corrects the nozzle gap toward 0.2 mm, at most
        0.002 m per round, clamped to 0.0..0.2 m.

Every motor command goes through guard.send, which re-checks unit,
finiteness, limits and the travel cap. Absent inputs are never used:
the joint is simply not commanded that round, so it keeps its place
(hold: keep).
"""
import guardlib as g

X_LO, X_HI = g.m(0.0), g.m(0.25)
Z_LO, Z_HI = g.m(0.0), g.m(0.2)
Z_STEP = g.m(0.002)
GAP_SET = g.mm(0.2)


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def control(guard, sensors, ai, pos):
    # Print head: AI suggestion, clamped. Untrusted input, so it is only
    # used if present, and the guard checks it again.
    sx = ai.get("x", g.MISSING)
    if not g.is_missing(sx) and isinstance(sx, g.Quantity) and sx.unit == "m":
        guard.send("x", _clamp(sx, X_LO, X_HI))

    # Bed: nozzle-gap correction.
    gap = sensors.get("nozzle_gap", g.MISSING)
    z = pos.get("bed_z", g.MISSING)
    if g.is_missing(gap) or g.is_missing(z):
        return  # no reading: bed holds where it is
    if not isinstance(gap, g.Quantity) or gap.unit != "mm":
        return
    err = (gap - GAP_SET).to("m")          # mm -> m
    step = _clamp(err, -Z_STEP, Z_STEP)    # travel cap per round
    target = _clamp(z + step, Z_LO, Z_HI)  # bed limits
    guard.send("bed_z", target)
