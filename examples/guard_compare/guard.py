"""Hand-written Python guard for the cube robot (issue #53).

The same rules as cube6.hun and rust_guard.rs (Variant::Correct), written
the way a careful Python engineer would: standard library only.

check() returns the six commands to send, or raises GuardStop with the
reason. It passes a waypoint through unchanged or stops; it never edits one.
"""
import math

FACES = ("up", "down", "left", "right", "front", "back")
N = 6
QUARTER = math.pi / 2

LIMIT = 4.8  # cable wrap, rad
RATE = 0.1  # max step per waypoint, rad
ACCEL = 0.04  # max change in step between waypoints, rad
ALIGN_TOL = 0.05  # neighbours must be this close to a quarter turn, rad
TRACK_TOL = 0.15  # encoder must be this close to the last command, rad
MOVING = 1e-6


class GuardStop(Exception):
    pass


def adjacent(a, b):
    # Opposite faces are (0,1), (2,3), (4,5).
    return a != b and a != (b ^ 1)


def round_half_away(x):
    # Rust's f64::round, not Python's round() (which rounds half to even).
    return math.copysign(math.floor(abs(x) + 0.5), x)


def misalign(q):
    return abs(q - round_half_away(q / QUARTER) * QUARTER)


def aligned(q):
    return abs(q) <= 3 * QUARTER + ALIGN_TOL and misalign(q) <= ALIGN_TOL


class CubeGuard:
    def __init__(self):
        self.last = [0.0] * N

    def start(self, pose):
        for f in range(N):
            v = pose[f]
            if not (math.isfinite(v) and -LIMIT <= v <= LIMIT):
                raise GuardStop(f"bad start pose for {FACES[f]}")
        self.last = list(pose)

    def in_range(self, v):
        return math.isfinite(v) and -LIMIT <= v <= LIMIT

    def too_fast(self, step):
        return not (abs(step) <= RATE + 1e-9)

    def neighbour_reading(self, encoders, face, neighbour):
        return encoders[neighbour]

    def commands(self, proposal):
        return list(proposal)

    def check(self, proposal, encoders, last_steps):
        for f in range(N):
            if not (math.isfinite(encoders[f]) and math.isfinite(last_steps[f])):
                raise GuardStop(f"{FACES[f]}: no encoder or controller reading")
        step = [0.0] * N
        for f in range(N):
            v = proposal[f]
            step[f] = v - self.last[f]
            if self.skip(f):
                continue
            if not self.in_range(v):
                raise GuardStop(f"{FACES[f]}: target {v} outside limits")
            if self.too_fast(step[f]):
                raise GuardStop(f"{FACES[f]}: step {step[f]:.3f} over speed")
            track = encoders[f] - self.last[f]
            if abs(track) > TRACK_TOL:
                raise GuardStop(f"{FACES[f]}: tracking error {track:.3f}")
            acc = step[f] - last_steps[f]
            if abs(acc) > ACCEL:
                raise GuardStop(f"{FACES[f]}: acceleration {acc:.3f}")
        moving = [f for f in range(N) if abs(step[f]) > MOVING]
        for f in moving:
            if self.skip(f):
                continue
            for g in range(N):
                if not adjacent(f, g):
                    continue
                if not aligned(self.neighbour_reading(encoders, f, g)):
                    raise GuardStop(f"{FACES[f]} moves while {FACES[g]} is off a quarter turn")
                if g in moving:
                    raise GuardStop(f"{FACES[f]} and {FACES[g]} commanded together")
        cmd = self.commands(proposal)
        self.last = cmd
        return cmd

    def skip(self, face):
        return False
