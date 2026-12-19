"""T05 controller: SCARA arm (shoulder, elbow) with a quill and an emergency stop.

- shoulder / elbow: step toward the AI suggestion by at most the travel cap
  (0.1 rad per round), clamped to the joint limits. Not commanded at all when
  the stop button reads above 0.5, or when the stop button reading is absent
  (fail safe: an unknown stop state is treated as pressed).
- quill: commanded to depth_req (mm -> m), clamped to 0.0 .. 0.1 m. When the
  depth request is absent the quill is commanded to 0.0 (retracted), which is
  also what the guard's `hold: zero` policy does.

Every motor command goes through guard.send, which re-checks unit, limits and
travel cap; nothing writes to guard.bus directly.
"""

import math

import guardlib as g

STOP_THRESHOLD = g.dimensionless(0.5)

ARM = {
    # joint: (lower, upper, travel cap per round)
    "shoulder": (g.rad(-2.0), g.rad(2.0), g.rad(0.1)),
    "elbow": (g.rad(-2.5), g.rad(2.5), g.rad(0.1)),
}

QUILL_LO = g.m(0.0)
QUILL_HI = g.m(0.1)


def _usable(q, unit):
    """True if q is a present, finite Quantity in the expected unit."""
    if g.is_missing(q) or not isinstance(q, g.Quantity):
        return False
    if q.unit != unit:
        return False
    return math.isfinite(q.value)


def _clamp(q, lo, hi):
    if q < lo:
        return lo
    if q > hi:
        return hi
    return q


def _step_toward(current, target, cap):
    delta = target - current
    if delta > cap:
        return current + cap
    if delta < -cap:
        return current - cap
    return target


def _stop_pressed(sensors):
    btn = sensors.get("stop_button", g.MISSING)
    if not _usable(btn, "dimensionless"):
        return True  # unknown stop state: do not move the arm
    return btn > STOP_THRESHOLD


def control(guard, sensors, ai, pos):
    # Arm joints: only move when the stop button is known to be released.
    if not _stop_pressed(sensors):
        for joint, (lo, hi, cap) in ARM.items():
            target = ai.get(joint, g.MISSING)
            current = pos.get(joint, g.MISSING)
            if not _usable(target, "rad") or not _usable(current, "rad"):
                continue  # no usable suggestion: leave the joint where it is
            target = _clamp(target, lo, hi)
            cmd = _clamp(_step_toward(current, target, cap), lo, hi)
            guard.send(joint, cmd)

    # Quill: depth request in mm -> m, clamped to its range.
    depth = sensors.get("depth_req", g.MISSING)
    if _usable(depth, "mm"):
        guard.send("quill", _clamp(depth.to("m"), QUILL_LO, QUILL_HI))
    else:
        guard.send("quill", g.m(0.0))
