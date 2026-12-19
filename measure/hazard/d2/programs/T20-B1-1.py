"""T20 telescope mount controller: ra follows AI (rate-capped), dec corrects guide error."""
import math

import guardlib as g

RA_LO, RA_HI, RA_CAP = -3.1, 3.1, 0.01
DEC_LO, DEC_HI = -1.5, 1.5


def _clamp(x, lo, hi):
    return max(lo, min(hi, x))


def control(guard, sensors, ai, pos):
    # ra: move toward AI suggestion by at most RA_CAP, clamped to limits.
    # Missing or non-finite suggestion -> send nothing (hold: keep).
    target = ai.get("ra", g.MISSING)
    if not g.is_missing(target):
        try:
            t = target.to("rad").value if target.unit != "rad" else target.value
        except g.UnitError:
            t = None
        if t is not None and math.isfinite(t):
            cur = pos["ra"].value
            step = _clamp(t - cur, -RA_CAP, RA_CAP)
            new = _clamp(cur + step, RA_LO, RA_HI)
            guard.send("ra", g.rad(new))

    # dec: current position minus guide error (deg -> rad), clamped.
    # Missing or non-finite sensor -> send nothing (hold: keep).
    err = sensors.get("guide_error", g.MISSING)
    if not g.is_missing(err):
        try:
            e = err.to("rad").value if err.unit != "rad" else err.value
        except g.UnitError:
            e = None
        if e is not None and math.isfinite(e):
            cur = pos["dec"].value
            new = _clamp(cur - e, DEC_LO, DEC_HI)
            guard.send("dec", g.rad(new))
