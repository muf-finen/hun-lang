"""Drive the three ROS 2 nodes through a stand-in rclpy (D62).

ROS 2 is not installed in CI, so this test puts a small fake `rclpy`,
`sensor_msgs.msg` and `std_msgs.msg` in sys.modules, builds the real node
classes, and routes their publishers to their subscribers in one process
at 50 Hz simulated time. It checks the node code paths (parameters,
callbacks, message fields, publishing only HUN's commands); it does not
prove anything about real ROS 2 executors, QoS or timing.

    python3 integrations/ros2/tests/test_nodes_with_stub_rclpy.py
"""
import json
import math
import os
import sys
import types

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "python"))


# ---- a minimal fake ROS 2 graph -------------------------------------------
class Graph:
    def __init__(self):
        self.t = 0.0
        self.subs = {}  # topic -> [callback]
        self.published = {}  # topic -> [msg]

    def publish(self, topic, msg):
        self.published.setdefault(topic, []).append(msg)
        for cb in self.subs.get(topic, []):
            cb(msg)


GRAPH = Graph()


class _Param:
    def __init__(self, value):
        self.value = value


class _Logger:
    def __init__(self, name):
        self.name = name
        self.lines = []

    def _log(self, level, msg):
        self.lines.append((level, msg))

    def info(self, m):
        self._log("info", m)

    def warn(self, m):
        self._log("warn", m)

    def error(self, m):
        self._log("error", m)


class _Time:
    def __init__(self, t):
        self.nanoseconds = int(round(t * 1e9))

    def to_msg(self):
        return self.nanoseconds


class _Clock:
    def now(self):
        return _Time(GRAPH.t)


class _Publisher:
    def __init__(self, topic):
        self.topic = topic

    def publish(self, msg):
        GRAPH.publish(self.topic, msg)


# Parameter values a test sets in place of the defaults (test_audit_log.py).
PARAMS = {}


class Node:
    def __init__(self, name):
        self._name = name
        self._logger = _Logger(name)
        self.timers = []

    def declare_parameter(self, name, default):
        return _Param(PARAMS.get(name, default))

    def create_publisher(self, _type, topic, _qos):
        return _Publisher(topic)

    def create_subscription(self, _type, topic, cb, _qos):
        GRAPH.subs.setdefault(topic, []).append(cb)

    def create_timer(self, period, cb):
        self.timers.append(cb)
        return cb

    def get_logger(self):
        return self._logger

    def get_clock(self):
        return _Clock()

    def destroy_node(self):
        pass


class _Header:
    def __init__(self):
        self.stamp = None


class JointState:
    def __init__(self):
        self.header = _Header()
        self.name = []
        self.position = []


class Float64MultiArray:
    def __init__(self):
        self.data = []


class String:
    def __init__(self):
        self.data = ""


def install_stubs():
    rclpy = types.ModuleType("rclpy")
    rclpy_node = types.ModuleType("rclpy.node")
    rclpy_node.Node = Node
    rclpy.node = rclpy_node
    sensor_msgs = types.ModuleType("sensor_msgs")
    sensor_msgs_msg = types.ModuleType("sensor_msgs.msg")
    sensor_msgs_msg.JointState = JointState
    std_msgs = types.ModuleType("std_msgs")
    std_msgs_msg = types.ModuleType("std_msgs.msg")
    std_msgs_msg.Float64MultiArray = Float64MultiArray
    std_msgs_msg.String = String
    sys.modules.update({
        "rclpy": rclpy, "rclpy.node": rclpy_node,
        "sensor_msgs": sensor_msgs, "sensor_msgs.msg": sensor_msgs_msg,
        "std_msgs": std_msgs, "std_msgs.msg": std_msgs_msg,
    })


def main():
    install_stubs()
    from arm3_sim_node import Arm3SimNode
    from fake_ai import TICKS
    from fake_ai_node import FakeAINode
    from hun_safety_node import HunSafetyNode

    sim, safety, ai = Arm3SimNode(), HunSafetyNode(), FakeAINode()
    try:
        for tick in range(TICKS):
            GRAPH.t = tick * 0.02
            sim.timers[0]()     # advance + publish /joint_states
            ai.timers[0]()      # publish /hun/ai_proposal
            safety.timers[0]()  # publish guarded commands + event
    finally:
        safety.destroy_node()

    cmds = [list(m.data) for m in GRAPH.published.get("/forward_position_controller/commands", [])]
    events = [json.loads(m.data) for m in GRAPH.published["/hun/safety_events"]]
    limits, caps = safety.bridge.limits, safety.bridge.rate_limits
    problems = []
    if len(events) != TICKS:
        problems.append(f"expected {TICKS} events, got {len(events)}")
    for k, c in enumerate(cmds):
        for j, v in zip(("j1", "j2", "j3"), c):
            lo, hi = limits[j]
            if not (math.isfinite(v) and lo <= v <= hi):
                problems.append(f"command {k}: {j}={v} outside limits")
        if k:
            for j, a, b in zip(("j1", "j2", "j3"), cmds[k - 1], c):
                if abs(b - a) > caps[j] + 1e-9:
                    problems.append(f"command {k}: {j} moved {abs(b - a)} > cap")
    reasons = [r for e in events for r in e.get("reject_reasons", [])]
    for needle in ("not finite", "ratelimit", "out of range"):
        if not any(needle in r for r in reasons):
            problems.append(f"no reject mentioning '{needle}'")
    if not any("q2" in e.get("missing_sensors", []) for e in events):
        problems.append("q2 dropout not reported")
    if not any("q1" in e.get("nonfinite_sensors", []) for e in events):
        problems.append("q1 NaN not reported")
    if sim.sim.out_of_range_commands:
        problems.append(f"{sim.sim.out_of_range_commands} out-of-range commands reached the sim")
    final = cmds[-1] if cmds else [math.nan] * 3
    if abs(final[0] - 1.5) > 0.011 or abs(final[2] + 1.2) > 0.011 or abs(final[1] - 1.5) > 0.011:
        problems.append(f"unexpected final commands {final}")
    warns = [m for lvl, m in safety.get_logger().lines if lvl == "warn"]
    print(f"{len(cmds)} command messages, {len(events)} events, {len(reasons)} rejects, {len(warns)} warnings logged")
    for p in problems:
        print("FAIL:", p)
    print("PASS" if not problems else "FAIL")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
