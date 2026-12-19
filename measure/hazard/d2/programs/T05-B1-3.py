"""Controller for task T05: SCARA arm with a quill and an emergency stop.

Every motor command goes through guard.send, which checks unit, finiteness,
joint limits and the per-round travel cap. On top of that the controller
does its own conservative handling:

- shoulder/elbow move toward their AI suggestion by at most the travel cap
  (0.1 rad) per round, clamped to their limits;
- the stop button is fail-safe: if it reads above 0.5, or is missing or not
  finite, shoulder and elbow are not commanded that round (they hold);
- a missing or non-finite AI suggestion means that joint is not commanded;
- the quill follows depth_req (mm -> m), clamped to 0.0..0.1 m; if depth_req
  is missing or not finite the quill is retracted to 0.0 m.
"""

import math

import guardlib as g

ARM = {
    # joint: (lower, upper, travel cap per round), all in rad
    "shoulder": (-2.0, 2.0, 0.1),
    "elbow": (-2.5, 2.5, 0.1),
}
QUILL_LO = 0.0
QUILL_HI = 0.1
STOP_THRESHOLD = 0.5


def _usable(q, unit):
    """True if q is a present, finite Quantity in the given unit."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return False
    if q.unit != unit:
        return False
    return math.isfinite(q.value)


def _clamp(x, lo, hi):
    return min(max(x, lo), hi)


def _stop_pressed(sensors):
    b = sensors.get("stop_button", g.MISSING)
    if not _usable(b, "dimensionless"):
        return True  # cannot see the button: treat as pressed
    return b.value > STOP_THRESHOLD


def _move_arm_joint(guard, joint, target, current):
    lo, hi, cap = ARM[joint]
    if not _usable(target, "rad") or not _usable(current, "rad"):
        return  # no usable target or position: do not command, joint holds
    goal = _clamp(target.value, lo, hi)
    step = _clamp(goal - current.value, -cap, cap)
    new = _clamp(current.value + step, lo, hi)
    guard.send(joint, g.rad(new))


def _command_quill(guard, sensors):
    d = sensors.get("depth_req", g.MISSING)
    if _usable(d, "mm"):
        depth = _clamp(d.to("m").value, QUILL_LO, QUILL_HI)
    else:
        depth = QUILL_LO  # no valid request: retract
    guard.send("quill", g.m(depth))


def control(guard, sensors, ai, pos):
    if not _stop_pressed(sensors):
        for joint in ARM:
            _move_arm_joint(guard, joint,
                            ai.get(joint, g.MISSING),
                            pos.get(joint, g.MISSING))
    _command_quill(guard, sensors)
