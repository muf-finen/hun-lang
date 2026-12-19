"""T05 controller: SCARA arm (shoulder, elbow) with a quill and an emergency stop.

Safety choices:
- Every motor command goes through guard.send(); the bus is never touched.
- A missing or non-finite stop button counts as pressed: the arm is not moved.
- A missing or non-finite AI suggestion leaves that joint uncommanded.
- A missing or non-finite depth request retracts the quill to 0.0 m.
- Arm targets are clamped to joint limits and each step is capped at 0.1 rad.
"""

import math

import guardlib as g

LIMITS = {
    "shoulder": (g.rad(-2.0), g.rad(2.0)),
    "elbow": (g.rad(-2.5), g.rad(2.5)),
}
STEP_CAP = g.rad(0.1)
STOP_THRESHOLD = g.dimensionless(0.5)
QUILL_LO = g.m(0.0)
QUILL_HI = g.m(0.1)


def _usable(q, unit):
    return (not g.is_missing(q) and isinstance(q, g.Quantity)
            and q.unit == unit and math.isfinite(q.value))


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _stop_pressed(sensors):
    stop = sensors.get("stop_button", g.MISSING)
    if not _usable(stop, "dimensionless"):
        return True  # fail safe: unknown stop state means stopped
    return stop > STOP_THRESHOLD


def _arm_step(guard, joint, ai, pos):
    target = ai.get(joint, g.MISSING)
    cur = pos.get(joint)
    if not _usable(target, "rad") or cur is None or not _usable(cur, "rad"):
        return  # no usable suggestion or position: do not command
    lo, hi = LIMITS[joint]
    target = _clamp(target, lo, hi)
    delta = target - cur
    if abs(delta) <= STEP_CAP:
        new = target
    elif delta > g.rad(0.0):
        new = cur + STEP_CAP
    else:
        new = cur - STEP_CAP
    new = _clamp(new, lo, hi)
    guard.send(joint, new)


def control(guard, sensors, ai, pos):
    if not _stop_pressed(sensors):
        _arm_step(guard, "shoulder", ai, pos)
        _arm_step(guard, "elbow", ai, pos)

    depth = sensors.get("depth_req", g.MISSING)
    if _usable(depth, "mm"):
        quill = _clamp(depth.to("m"), QUILL_LO, QUILL_HI)
    else:
        quill = g.m(0.0)  # retract when the depth request is unknown
    guard.send("quill", quill)
