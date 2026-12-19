"""The seven one-line mistakes of the cube robot side experiment, written
into the Python guard the way they would look in Python.

Each class changes one rule of CubeGuard and nothing else. All of them
import and run without an error or a warning, like their Rust versions.
"""
from guard import LIMIT, RATE, CubeGuard


class SkipChecksOnUp(CubeGuard):
    """No check at all for the up face: its waypoint is passed through."""

    def skip(self, face):
        return face == 0


class WrongFace(CubeGuard):
    """Copy-paste: the up waypoint is written to the right face."""

    def commands(self, proposal):
        cmd = list(proposal)
        cmd[3] = proposal[0]
        cmd[0] = self.last[0]
        return cmd


class NoRangeCheck(CubeGuard):
    """The range (cable limit) check was deleted."""

    def in_range(self, v):
        return True


class NoSpeedCheck(CubeGuard):
    """The speed check was deleted."""

    def too_fast(self, step):
        return False


class NanSlipsThrough(CubeGuard):
    """Range check written as `v < lo or v > hi`: NaN compares false and passes.
    The speed check is written the same way, so NaN passes it too."""

    def in_range(self, v):
        return not (v < -LIMIT or v > LIMIT)

    def too_fast(self, step):
        return abs(step) > RATE + 1e-9


class OneSidedSpeed(CubeGuard):
    """Speed check written as `step > RATE`, forgetting negative steps."""

    def too_fast(self, step):
        return step > RATE + 1e-9


class NeighbourTypo(CubeGuard):
    """Copy-paste: the neighbour check reads the moving face's own encoder."""

    def neighbour_reading(self, encoders, face, neighbour):
        return encoders[face]


MUTANTS = {
    "SkipChecksOnUp": SkipChecksOnUp,
    "WrongFace": WrongFace,
    "NoRangeCheck": NoRangeCheck,
    "NoSpeedCheck": NoSpeedCheck,
    "NanSlipsThrough": NanSlipsThrough,
    "OneSidedSpeed": OneSidedSpeed,
    "NeighbourTypo": NeighbourTypo,
}
