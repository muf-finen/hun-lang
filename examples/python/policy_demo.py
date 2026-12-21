"""Check AI joint targets against a safety policy, from Python.

The policy is a TOML file (examples/policy/pick_arm.toml). `hun-interp policy
compile` turns it into a HUN program, and HUN's engine enforces that program
through the C ABI (include/hun.h), called here with ctypes.

    AI targets + sensor readings -> HUN engine -> positions for the motors

Run it from the repository root after `cargo build --release`:

    target/release/hun-interp policy compile examples/policy/pick_arm.toml -o target/pick_arm.hun
    python3 examples/python/policy_demo.py --policy target/pick_arm.hun

Without --policy, or with a .toml file, the demo compiles the policy itself
with the Python prototype in measure/policy/. --emit-hun FILE writes that
program and runs no round. Both compilers write the same program
(tests/policy_cli.rs); hun-interp also finds mistakes that the prototype does
not, such as a misspelt setting, and names the line.

Results, one per joint and round:
    PASS    the target passed every check and is the new motor position
    REJECT  the target failed a check; the reason says which
    HOLD    the joint may not move, for example because a sensor is missing
    NONE    no target was sent for this joint
HUN never clamps: a bad target is rejected, not cut down to the limit.

The targets below are a script that plays the part of an AI model. No robot
is involved. Needs Python 3.11 or later; standard library only.
"""
import argparse
import ctypes
import json
import math
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# The engine's word for what happened to a joint -> what this demo prints.
RESULT = {"commanded": "PASS", "rejected": "REJECT", "held": "HOLD", "unchanged": "NONE"}

START = {"shoulder": 0.0, "elbow": 0.0, "gripper": 0.08}
SENSORS_OK = {"shoulder_angle": 0.0, "elbow_angle": 0.0, "grip_force": 1.5}
NAN = math.nan

# (title, AI targets, sensor readings)
ROUNDS = [
    ("safe targets",
     {"shoulder": 0.05, "elbow": -0.05, "gripper": 0.06}, SENSORS_OK),
    ("the AI sends an unsafe shoulder target",
     {"shoulder": 9.9, "elbow": -0.1, "gripper": 0.05}, SENSORS_OK),
    ("the AI sends a NaN and a target outside the limits",
     {"shoulder": 0.1, "elbow": NAN, "gripper": 0.5}, SENSORS_OK),
    ("the grip force sensor fails (NaN)",
     {"shoulder": 0.15, "elbow": -0.15, "gripper": 0.04}, {**SENSORS_OK, "grip_force": NAN}),
    ("the sensor is back, the AI answers for one joint only",
     {"gripper": 0.04}, SENSORS_OK),
]


def load_library():
    """Load the engine that `cargo build --release` made, or $HUN_LIB."""
    name = {"win32": "hun_interp.dll", "darwin": "libhun_interp.dylib"}.get(sys.platform, "libhun_interp.so")
    path = os.environ.get("HUN_LIB") or str(ROOT / "target" / "release" / name)
    if not os.path.exists(path):
        raise SystemExit(f"engine not found at {path}; run: cargo build --release")
    lib = ctypes.CDLL(path)
    text, handle = ctypes.c_char_p, ctypes.c_void_p
    # Returned strings are c_void_p: with c_char_p, ctypes would copy the
    # text and lose the pointer that hun_free_string needs.
    lib.hun_run_json.restype = ctypes.c_void_p
    lib.hun_run_json.argtypes = [text, ctypes.c_int, text, text]
    lib.hun_session_open.restype = handle
    lib.hun_session_open.argtypes = [text, text, text]
    lib.hun_session_step.restype = ctypes.c_void_p
    lib.hun_session_step.argtypes = [handle, text, text]
    lib.hun_session_close.argtypes = [handle]
    lib.hun_free_string.argtypes = [ctypes.c_void_p]
    return lib


def pairs(values):
    """{"a": 1.0, "b": nan} -> b"a=1.0,b=nan", the input format of the C ABI."""
    return ",".join(f"{name}={float(v)!r}" for name, v in values.items()).encode()


def load_program(path):
    """The HUN program that enforces the policy: a compiled .hun file as it
    is, or a .toml file compiled by the Python prototype."""
    path = Path(path)
    if path.suffix == ".hun":
        return path.read_text(encoding="utf-8")
    sys.path.insert(0, str(ROOT / "measure" / "policy"))
    import policy  # the prototype (DECISIONS.md, D95)
    return policy.to_hun(policy.load_toml(path))


class Engine:
    """One HUN session that enforces one policy."""

    def __init__(self, lib, source, start):
        self.lib = lib
        self.handle = lib.hun_session_open(source.encode(), pairs(start), None)
        if not self.handle:
            # NULL has no message, so ask the checker for one (0 rounds run).
            reply = self._take(lib.hun_run_json(source.encode(), 0, None, None))
            raise ValueError(reply["error"] or "the start positions do not match the policy")

    def _take(self, pointer):
        try:
            return json.loads(ctypes.string_at(pointer))
        finally:
            self.lib.hun_free_string(pointer)

    def step(self, targets, sensors):
        """Run one control round. Returns ({joint: outcome}, {joint: position}).

        The positions are what a host sends to its motors. Never send the
        AI targets themselves."""
        reply = self._take(self.lib.hun_session_step(self.handle, pairs(targets), pairs(sensors)))
        # Stop on anything that is not a normal round. After a trap the
        # session stays locked, and a misspelt name was not checked at all.
        if reply["outcome"] not in ("ok", "reject"):
            raise RuntimeError(f"{reply['outcome']}: {reply['trap'] or reply['error']}")
        if reply["unknown_inputs"]:
            raise RuntimeError(f"names that are not in the policy: {reply['unknown_inputs']}")
        return {o["joint"]: o for o in reply["outcomes"]}, reply["motors_exact"]

    def close(self):
        self.lib.hun_session_close(self.handle)


def main():
    args = argparse.ArgumentParser(description="Check AI joint targets against a safety policy.")
    args.add_argument("--policy", default=ROOT / "examples" / "policy" / "pick_arm.toml",
                      help="compiled policy (.hun) or policy file (.toml)")
    args.add_argument("--emit-hun", metavar="FILE", help="write the HUN program and exit")
    args = args.parse_args()

    lib = load_library()
    try:
        source = load_program(args.policy)
        engine = Engine(lib, source, START)
    except (OSError, ValueError) as e:
        print(f"policy refused: {e}", file=sys.stderr)
        return 2

    try:
        if args.emit_hun:
            Path(args.emit_hun).write_text(source, encoding="utf-8")
            return 0
        for number, (title, targets, sensors) in enumerate(ROUNDS, 1):
            outcomes, motors = engine.step(targets, sensors)
            print(f"Round {number}: {title}")
            print(f"  {'joint':<10}{'AI target':<11}{'result':<8}{'motor':<10}reason")
            for joint, o in outcomes.items():
                target = f"{targets[joint]:g}" if joint in targets else "-"
                line = f"  {joint:<10}{target:<11}{RESULT[o['outcome']]:<8}{motors[joint]:<10}{o.get('reason', '')}"
                print(line.rstrip())
            print()
    finally:
        engine.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
