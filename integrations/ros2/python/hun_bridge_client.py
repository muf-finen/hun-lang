"""Python side of the HUN safety bridge (D62).

`HunBridge` runs the `hun-ros2-bridge` binary and speaks its line
protocol. `SafetyLoop` is the control logic the ROS 2 node uses: it
keeps the latest joint states and AI proposal, decides what is fresh,
opens the HUN controller from real joint positions, and asks HUN once
per tick what may be sent to the motors.

Nothing here computes a motor value. Commands come only from HUN's
reply; when HUN is not open or the bridge fails, there are no commands.
Standard library only, so the same file runs inside and outside ROS 2.
"""
import json
import math
import os
import re
import subprocess

HERE = os.path.dirname(os.path.abspath(__file__))
ROS2_DIR = os.path.dirname(HERE)
DEFAULT_PROGRAM = os.path.join(ROS2_DIR, "arm3.hun")


def default_bridge_path():
    exe = "hun-ros2-bridge.exe" if os.name == "nt" else "hun-ros2-bridge"
    for profile in ("release", "debug"):
        p = os.path.join(ROS2_DIR, "hun_bridge", "target", profile, exe)
        if os.path.exists(p):
            return p
    return None


def _fmt(v):
    """A float in a spelling Rust's f64 parser accepts (nan, inf, -inf)."""
    v = float(v)
    if math.isnan(v):
        return "nan"
    if math.isinf(v):
        return "inf" if v > 0 else "-inf"
    return repr(v)


# What the bridge accepts (lib.rs `parse_kv` and `check_source`). Names
# and labels are checked here before they go into a request line: a
# JointState name comes from the AI, and a name holding a line ending or
# a separator (`=` `,` `;`) would add requests or fields (audit A-09).
_NAME = re.compile(r"[A-Za-z0-9_]+")
_SOURCE = re.compile(r"[A-Za-z0-9_.:/-]{1,64}")


def valid_name(name):
    """True if `name` can go into a bridge request as one name."""
    return isinstance(name, str) and _NAME.fullmatch(name) is not None


def valid_source(label):
    """True if `label` is a source label the bridge accepts."""
    return isinstance(label, str) and _SOURCE.fullmatch(label) is not None


def _kv(d):
    for k in d:
        if not valid_name(k):
            raise BridgeError(f"refused to send name {k!r}: names are A-Z a-z 0-9 _ only")
    return ",".join(f"{k}={_fmt(v)}" for k, v in d.items())


class BridgeError(RuntimeError):
    pass


class HunBridge:
    """One `hun-ros2-bridge` process for one HUN program."""

    def __init__(self, program=DEFAULT_PROGRAM, bridge=None, audit_log=None):
        """audit_log: path of a JSON Lines audit log the bridge appends to
        (D74). With a log, the bridge refuses to start when it cannot open
        the file, and stops (no more commands) when a write fails."""
        bridge = bridge or default_bridge_path()
        if not bridge or not os.path.exists(bridge):
            raise BridgeError(
                "hun-ros2-bridge not built: run "
                "cargo build --release --manifest-path integrations/ros2/hun_bridge/Cargo.toml"
            )
        args = [bridge] + (["--audit-log", audit_log] if audit_log else []) + [program]
        self.proc = subprocess.Popen(
            args,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
            bufsize=1,
        )
        self.ready = self._read()
        if self.ready.get("type") != "ready":
            raise BridgeError(f"bridge did not start: {self.ready}")
        self.joints = [j["name"] for j in self.ready["joints"]]
        self.sensors = [s["name"] for s in self.ready["sensors"]]
        self.limits = {j["name"]: (j["lo"], j["hi"]) for j in self.ready["joints"]}
        self.rate_limits = {j["name"]: j["rate_limit"] for j in self.ready["joints"]}

    def _read(self):
        line = self.proc.stdout.readline()
        if not line:
            raise BridgeError("bridge closed its output")
        return json.loads(line)

    def _ask(self, line):
        if self.proc.poll() is not None:
            raise BridgeError("bridge is not running")
        self.proc.stdin.write(line + "\n")
        self.proc.stdin.flush()
        return self._read()

    def open(self, seeds):
        return self._ask("open " + _kv(seeds))

    def step(self, proposals, sensors, source=None):
        """source: optional label for where the proposals came from; the
        audit log records it (1 to 64 of A-Z a-z 0-9 _ . : / -).
        Raises BridgeError, and sends nothing, for a name or label the
        bridge's line protocol cannot carry as one field."""
        line = "step " + _kv(proposals) + ";" + _kv(sensors)
        if source:
            if not valid_source(source):
                raise BridgeError(f"refused to send source label {source!r} (1 to 64 of A-Z a-z 0-9 _ . : / -)")
            line += ";" + source
        return self._ask(line)

    def close(self):
        try:
            if self.proc.poll() is None:
                self._ask("close")
        except (BridgeError, BrokenPipeError, OSError):
            pass
        finally:
            try:
                self.proc.stdin.close()
            except OSError:
                pass
            self.proc.wait(timeout=5)


class SafetyLoop:
    """Control-loop logic shared by the ROS 2 node and the offline demo.

    joint_to_sensor maps a JointState name (the robot's joint) to the HUN
    sensor that carries its measured position, e.g. {"j1": "q1"}.
    A reading older than sensor_timeout seconds is treated as missing;
    an AI proposal older than proposal_timeout seconds is dropped.

    AI proposal names are untrusted: only names that are joints in the
    bridge's `ready` message are kept; any other name is dropped and
    counted in dropped_proposal_names. Joint and sensor names in
    joint_to_sensor and the source label are checked when the loop is
    made and raise ValueError if the bridge protocol cannot carry them.
    """

    def __init__(self, bridge, joint_to_sensor, sensor_timeout=0.1, proposal_timeout=0.5, source=None):
        self.bridge = bridge
        # Label sent with every step that carries proposals, for the
        # bridge's audit log (D74). HUN itself does not use it.
        if source and not valid_source(source):
            raise ValueError(f"bad source label {source!r} (1 to 64 of A-Z a-z 0-9 _ . : / -)")
        self.source = source
        self.joint_to_sensor = dict(joint_to_sensor)
        bad = [n for pair in self.joint_to_sensor.items() for n in pair if not valid_name(n)]
        if bad:
            raise ValueError(f"bad names in joint_to_sensor {bad!r}: names are A-Z a-z 0-9 _ only")
        self.sensor_timeout = sensor_timeout
        self.proposal_timeout = proposal_timeout
        self.states = {}  # joint -> (position, t)
        self.proposals = {}  # joint -> (target, t)
        self.opened = False
        self.held = False
        self.last_error = None
        # AI proposal names dropped because they are not HUN joints.
        self.dropped_proposal_names = 0

    def on_joint_state(self, names, positions, t):
        for n, p in zip(names, positions):
            if n in self.joint_to_sensor:
                self.states[n] = (float(p), t)

    def on_proposal(self, names, positions, t):
        """Keep the AI's targets for HUN's joints. Returns how many names
        were dropped (not a joint of the program, or not a valid name)."""
        joints = set(self.bridge.joints)
        dropped = 0
        for n, p in zip(names, positions):
            if n in joints and valid_name(n):
                self.proposals[n] = (float(p), t)
            else:
                dropped += 1
        self.dropped_proposal_names += dropped
        return dropped

    def _fresh_states(self, t):
        return {
            j: p for j, (p, ts) in self.states.items() if t - ts <= self.sensor_timeout
        }

    def tick(self, t):
        """One control round. Returns (commands, report).

        commands is a list of floats in the bridge's joint order, or None
        when nothing may be sent (not open yet, open refused, bridge error).
        report is the bridge's reply dict, or an {"type": "error"} dict.
        """
        fresh = self._fresh_states(t)
        if not self.opened:
            # Seed from real state only: every joint needs a fresh,
            # finite position before HUN is opened.
            if set(self.bridge.joints) - set(fresh) or not all(
                math.isfinite(v) for v in fresh.values()
            ):
                return None, {"type": "waiting", "message": "need a fresh finite position for every joint to open HUN"}
            reply = self.bridge.open({j: fresh[j] for j in self.bridge.joints})
            if reply.get("type") != "opened":
                self.last_error = reply
                return None, reply
            self.opened = True
        sensors = {self.joint_to_sensor[j]: v for j, v in fresh.items()}
        proposals = {
            j: v for j, (v, ts) in self.proposals.items() if t - ts <= self.proposal_timeout
        }
        try:
            reply = self.bridge.step(proposals, sensors, self.source if proposals else None)
        except BridgeError as e:
            self.last_error = {"type": "error", "message": str(e)}
            return None, self.last_error
        if reply.get("type") != "step":
            self.last_error = reply
            return None, reply
        if reply["verdict"] == "held":
            self.held = True
        by_joint = {c["joint"]: c["value"] for c in reply["commands"]}
        # Publish only when HUN has a guarded value for every joint; a
        # partial vector would force the host to make one up.
        if any(j not in by_joint for j in self.bridge.joints):
            return None, reply
        return [by_joint[j] for j in self.bridge.joints], reply
