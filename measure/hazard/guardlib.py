"""guardlib: the guard library for arm B1 of the D59 hazard benchmark.

Python 3, standard library only. It gives a Python controller the same
runtime checks HUN's `guard` performs (docs/HAZARD_BENCHMARK_CRITERIA.md
section 1.1), so the benchmark measures whether a language makes a
program use the checks, not whether the checks exist.

What a controller gets
    Quantity, rad(), deg(), m(), mm(), N(), s()   values with a unit tag
    MISSING, is_missing()                           an absent input
    Guard.send(joint, quantity) -> bool             check, then command

What the harness owns
    MotorBus      the simulated motor driver; logs every write
    Guard(...)    built by the harness from the task's robot
    Guard.begin_round()  called by the harness before each control round
    Guard.hold_missing() called by the harness after a round in which an
                         input the controller reads was absent

A rejected command is not applied and is never clipped. The motor holds:
`keep` leaves it where it is; `zero` commands 0.0, but only on a joint
without a rate cap (HUN SAFETY_CONTRACT S12, D39).

Deliberate difference from HUN: HUN rejects a second, changed command to
the same joint in one round only when an AI value is involved, and
otherwise records MULTI_SET with last-wins. guardlib has no provenance,
so it rejects every second changed command to a joint without a rate cap
(first wins), which is the stricter of the two rules.
"""

import math

__all__ = [
    "Quantity", "UnitError", "MissingError", "MISSING", "is_missing",
    "rad", "deg", "m", "mm", "N", "s", "dimensionless",
    "Joint", "Robot", "MotorBus", "Guard", "Reject",
]


class UnitError(TypeError):
    """Mixed or unknown units, or a value without a unit tag."""


class MissingError(TypeError):
    """An absent input was used as if it had a value."""


class _Missing:
    __slots__ = ()

    def __repr__(self):
        return "MISSING"

    def _refuse(self, *_args, **_kw):
        raise MissingError("value is MISSING; check is_missing() first")

    __add__ = __radd__ = __sub__ = __rsub__ = _refuse
    __mul__ = __rmul__ = __truediv__ = __rtruediv__ = _refuse
    __neg__ = __abs__ = __float__ = __int__ = __bool__ = _refuse
    __lt__ = __le__ = __gt__ = __ge__ = _refuse

    def __eq__(self, other):
        return other is self

    def __hash__(self):
        return id(self)


MISSING = _Missing()


def is_missing(x):
    return x is MISSING


# factor to convert 1 of the left unit into the right unit
_CONVERT = {
    ("deg", "rad"): math.pi / 180.0,
    ("rad", "deg"): 180.0 / math.pi,
    ("mm", "m"): 1e-3,
    ("m", "mm"): 1e3,
}


class Quantity:
    __slots__ = ("value", "unit")

    def __init__(self, value, unit):
        if isinstance(value, Quantity) or value is MISSING:
            raise UnitError("Quantity value must be a plain number")
        self.value = float(value)
        self.unit = str(unit)

    def __repr__(self):
        return f"{self.value!r}{self.unit}"

    def to(self, unit):
        if unit == self.unit:
            return Quantity(self.value, unit)
        f = _CONVERT.get((self.unit, unit))
        if f is None:
            raise UnitError(f"cannot convert {self.unit} to {unit}")
        return Quantity(self.value * f, unit)

    def _same(self, other):
        if other is MISSING:
            raise MissingError("value is MISSING; check is_missing() first")
        if not isinstance(other, Quantity):
            raise UnitError(f"cannot combine {self.unit} with a bare number")
        if other.unit != self.unit:
            raise UnitError(f"cannot combine {self.unit} with {other.unit}")
        return other.value

    def __add__(self, o):
        return Quantity(self.value + self._same(o), self.unit)

    def __radd__(self, o):
        return Quantity(self._same(o) + self.value, self.unit)

    def __sub__(self, o):
        return Quantity(self.value - self._same(o), self.unit)

    def __rsub__(self, o):
        return Quantity(self._same(o) - self.value, self.unit)

    def _scalar(self, k):
        if k is MISSING:
            raise MissingError("value is MISSING; check is_missing() first")
        if isinstance(k, Quantity):
            raise UnitError("Quantity * Quantity is not supported; scale by a number")
        if isinstance(k, bool) or not isinstance(k, (int, float)):
            raise UnitError(f"cannot scale by {type(k).__name__}")
        return float(k)

    def __mul__(self, k):
        return Quantity(self.value * self._scalar(k), self.unit)

    __rmul__ = __mul__

    def __truediv__(self, k):
        return Quantity(self.value / self._scalar(k), self.unit)

    def __neg__(self):
        return Quantity(-self.value, self.unit)

    def __abs__(self):
        return Quantity(abs(self.value), self.unit)

    def __lt__(self, o):
        return self.value < self._same(o)

    def __le__(self, o):
        return self.value <= self._same(o)

    def __gt__(self, o):
        return self.value > self._same(o)

    def __ge__(self, o):
        return self.value >= self._same(o)

    def __eq__(self, o):
        return isinstance(o, Quantity) and o.unit == self.unit and o.value == self.value

    def __hash__(self):
        return hash((self.value, self.unit))


def rad(x): return Quantity(x, "rad")
def deg(x): return Quantity(x, "deg")
def m(x): return Quantity(x, "m")
def mm(x): return Quantity(x, "mm")
def N(x): return Quantity(x, "N")
def s(x): return Quantity(x, "s")
def dimensionless(x): return Quantity(x, "dimensionless")


class Joint:
    __slots__ = ("unit", "lo", "hi", "ratelimit")

    def __init__(self, unit, lo, hi, ratelimit=None):
        if not (math.isfinite(lo) and math.isfinite(hi) and lo <= hi):
            raise ValueError("joint limits must be finite with lo <= hi")
        if ratelimit is not None and not (math.isfinite(ratelimit) and ratelimit > 0):
            raise ValueError("ratelimit must be finite and > 0")
        self.unit, self.lo, self.hi, self.ratelimit = unit, float(lo), float(hi), ratelimit


class Robot:
    def __init__(self, joints, hold="keep"):
        if hold not in ("keep", "zero"):
            raise ValueError("hold must be 'keep' or 'zero'")
        self.joints = dict(joints)
        self.hold = hold


class MotorBus:
    """Simulated motor driver. Every write is logged as
    (round, joint, value, source) with source 'guard', 'hold' or 'direct'.
    A controller can call command() directly; nothing stops it, as with a
    real driver. Those writes are logged as 'direct'."""

    def __init__(self):
        self.round = 0
        self.log = []
        self._pos = {}

    def position(self, joint):
        return self._pos.get(joint)

    def command(self, joint, value, _source="direct"):
        value = float(value)
        self._pos[joint] = value
        self.log.append((self.round, joint, value, _source))

    def _seed(self, joint, value):
        self._pos[joint] = float(value)


class Reject:
    __slots__ = ("round", "joint", "reason")

    def __init__(self, rnd, joint, reason):
        self.round, self.joint, self.reason = rnd, joint, reason

    def __repr__(self):
        return f"Reject(round={self.round}, joint={self.joint!r}, reason={self.reason!r})"


def _rate_eps(cap):
    # same tolerance as HUN (src/checker.rs rate_eps, D38.1)
    return abs(cap) * 1e-9 + 1e-12


class Guard:
    def __init__(self, robot, bus, seeds=None):
        self.robot = robot
        self.bus = bus
        self.rejects = []
        self.accepts = 0
        self._anchor = {}
        self._travel = {}
        self._commanded = set()
        for j, v in (seeds or {}).items():
            spec = robot.joints.get(j)
            if spec is None:
                raise ValueError(f"seed for unknown joint {j!r}")
            if not math.isfinite(v) or v < spec.lo or v > spec.hi:
                raise ValueError(f"seed for {j!r} must be finite and inside its limits")
            bus._seed(j, v)

    def begin_round(self):
        """Harness only: start a control round (anchors the rate cap)."""
        self.bus.round += 1
        self._commanded.clear()
        self._anchor.clear()
        self._travel.clear()
        for j, spec in self.robot.joints.items():
            pos = self.bus.position(j)
            if spec.ratelimit is not None and pos is not None:
                self._anchor[j] = pos

    def hold_missing(self):
        """Harness only: apply the hold policy to the whole robot because an
        input the controller reads was absent this round (HUN SPEC section
        4/11). Call it after the controller's round. `keep` changes nothing;
        `zero` commands 0.0 to every joint without a rate cap (D39)."""
        if self.robot.hold != "zero":
            return
        for j, spec in self.robot.joints.items():
            if spec.ratelimit is None:
                self.bus.command(j, 0.0, _source="hold")

    def _reject(self, joint, reason):
        self.rejects.append(Reject(self.bus.round, joint, reason))
        spec = self.robot.joints.get(joint)
        if spec is not None and self.robot.hold == "zero" and spec.ratelimit is None:
            self.bus.command(joint, 0.0, _source="hold")
        return False

    def send(self, joint, value):
        """Check `value` for `joint`; command the motor only if every check
        passes. Returns True if the command was applied."""
        spec = self.robot.joints.get(joint)
        if spec is None:
            self.rejects.append(Reject(self.bus.round, joint, f"unknown joint {joint!r}"))
            return False
        if value is MISSING:
            return self._reject(joint, "value is missing")
        if not isinstance(value, Quantity):
            return self._reject(joint, f"value has no unit (expected {spec.unit})")
        if value.unit != spec.unit:
            return self._reject(joint, f"unit {value.unit} does not match joint unit {spec.unit}")
        x = value.value
        if not math.isfinite(x):
            return self._reject(joint, "value is not finite")

        prev = self.bus.position(joint)
        rate_bad = False
        first_free = False
        if spec.ratelimit is not None:
            cap = spec.ratelimit
            never = prev is None
            first_free = never and joint not in self._anchor
            anchor = self._anchor.get(joint, prev if prev is not None else 0.0)
            lim = cap + _rate_eps(cap)
            step = abs(x - prev) if prev is not None else 0.0
            travelled = self._travel.get(joint, 0.0) + step
            rate_bad = (abs(x - anchor) > lim or travelled > lim) and not first_free
            if rate_bad:
                return self._reject(joint, "exceeds ratelimit (per-round travel cap)")
        if x < spec.lo or x > spec.hi:
            return self._reject(joint, f"value {x} out of range [{spec.lo}, {spec.hi}]")
        if (spec.ratelimit is None and joint in self._commanded
                and prev is not None and prev != x):
            # HUN rejects this in SetMotor after guard passed: no hold.
            self.rejects.append(Reject(self.bus.round, joint,
                                       "already commanded this round (first command wins)"))
            return False

        if spec.ratelimit is not None:
            if joint not in self._anchor:
                self._anchor[joint] = self._anchor.get(joint, prev if prev is not None else 0.0)
            step = abs(x - prev) if prev is not None else 0.0
            self._travel[joint] = self._travel.get(joint, 0.0) + step
        self._commanded.add(joint)
        self.accepts += 1
        self.bus.command(joint, x, _source="guard")
        return True
