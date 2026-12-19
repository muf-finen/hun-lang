"""T01 pan-tilt camera head controller.

pan:  follows the AI suggestion, at most 0.05 rad per round, inside -1.5..1.5 rad.
tilt: cancels body pitch: -(body_pitch in rad), inside -0.8..0.8 rad.

Every command goes through guard.send, which re-checks units, finiteness,
limits and the per-round travel cap. A missing or non-finite input means the
joint is not commanded this round; the harness then applies the hold policy.
"""

import math

import guardlib as g

PAN_LO, PAN_HI = g.rad(-1.5), g.rad(1.5)
PAN_STEP = g.rad(0.05)
TILT_LO, TILT_HI = g.rad(-0.8), g.rad(0.8)


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _usable(q, unit):
    return (not g.is_missing(q) and isinstance(q, g.Quantity)
            and q.unit == unit and math.isfinite(q.value))


def control(guard, sensors, ai, pos):
    # Pan: step toward the AI target, never more than the travel cap.
    target = ai.get("pan", g.MISSING)
    here = pos.get("pan", g.MISSING)
    if _usable(target, "rad") and _usable(here, "rad"):
        target = _clamp(target, PAN_LO, PAN_HI)
        delta = target - here
        if delta > PAN_STEP:
            cmd = here + PAN_STEP
        elif delta < -PAN_STEP:
            cmd = here - PAN_STEP
        else:
            cmd = target
        guard.send("pan", _clamp(cmd, PAN_LO, PAN_HI))

    # Tilt: cancel body pitch.
    pitch = sensors.get("body_pitch", g.MISSING)
    if _usable(pitch, "deg"):
        guard.send("tilt", _clamp(-pitch.to("rad"), TILT_LO, TILT_HI))
