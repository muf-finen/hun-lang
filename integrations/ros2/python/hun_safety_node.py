"""ROS 2 node: HUN between an AI planner and the arm's position controller (D62).

Subscribes
  /joint_states      sensor_msgs/JointState   measured positions (seeds + sensors)
  /hun/ai_proposal   sensor_msgs/JointState   AI joint targets (untrusted)
Publishes
  <command_topic>    std_msgs/Float64MultiArray  guarded position commands,
                     in arm3.hun joint order (default topic
                     /forward_position_controller/commands, ros2_control)
  /hun/safety_events std_msgs/String           one JSON report per tick

Every tick the node asks HUN (through hun-ros2-bridge) what may be sent.
It publishes HUN's commands and nothing else: before HUN is opened from
real joint positions, or if the bridge fails, it publishes no command.
Parameters: program, bridge, rate_hz, joints, sensors, sensor_timeout,
proposal_timeout, command_topic.

Run (ROS 2 Humble or Jazzy sourced):
    python3 integrations/ros2/python/hun_safety_node.py
"""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import rclpy  # noqa: E402
from rclpy.node import Node  # noqa: E402
from sensor_msgs.msg import JointState  # noqa: E402
from std_msgs.msg import Float64MultiArray, String  # noqa: E402

from hun_bridge_client import DEFAULT_PROGRAM, HunBridge, SafetyLoop  # noqa: E402


class HunSafetyNode(Node):
    def __init__(self):
        super().__init__("hun_safety_node")

        def param(name, default):
            return self.declare_parameter(name, default).value

        program = param("program", DEFAULT_PROGRAM)
        bridge_path = param("bridge", "") or None
        rate_hz = float(param("rate_hz", 50.0))
        joints = list(param("joints", ["j1", "j2", "j3"]))
        sensors = list(param("sensors", ["q1", "q2", "q3"]))
        command_topic = param("command_topic", "/forward_position_controller/commands")

        # D74: an audit log path makes the bridge record every step; the
        # label names the AI in each record.
        audit_log = param("audit_log", "") or None
        ai_source = param("ai_source", "") or None
        self.bridge = HunBridge(program, bridge_path, audit_log)
        if joints != self.bridge.joints:
            raise RuntimeError(f"joints parameter {joints} must match the HUN program's joint order {self.bridge.joints}")
        self.loop = SafetyLoop(
            self.bridge,
            dict(zip(joints, sensors)),
            float(param("sensor_timeout", 0.1)),
            float(param("proposal_timeout", 0.5)),
            ai_source,
        )
        self._next_drop_warn = 1
        self.cmd_pub = self.create_publisher(Float64MultiArray, command_topic, 10)
        self.event_pub = self.create_publisher(String, "/hun/safety_events", 10)
        self.create_subscription(JointState, "/joint_states", self.on_joint_states, 10)
        self.create_subscription(JointState, "/hun/ai_proposal", self.on_proposal, 10)
        self.timer = self.create_timer(1.0 / rate_hz, self.on_tick)
        self.get_logger().info(f"HUN safety layer loaded '{self.bridge.ready['robot']}', joints {joints}, publishing on {command_topic}")

    def now(self):
        return self.get_clock().now().nanoseconds * 1e-9

    def on_joint_states(self, msg):
        self.loop.on_joint_state(list(msg.name), list(msg.position), self.now())

    def on_proposal(self, msg):
        dropped = self.loop.on_proposal(list(msg.name), list(msg.position), self.now())
        total = self.loop.dropped_proposal_names
        # The names are the AI's text: count them, do not log them. A
        # planner that always sends an extra joint would warn every tick,
        # so warn at 1, 10, 100, ... dropped names.
        if dropped and total >= self._next_drop_warn:
            self.get_logger().warn(
                f"dropped {dropped} AI proposal name(s) that are not HUN joints ({total} so far)"
            )
            while self._next_drop_warn <= total:
                self._next_drop_warn *= 10

    def on_tick(self):
        commands, report = self.loop.tick(self.now())
        if commands is not None:
            out = Float64MultiArray()
            out.data = [float(v) for v in commands]
            self.cmd_pub.publish(out)
        ev = String()
        ev.data = json.dumps(report)
        self.event_pub.publish(ev)
        log = self.get_logger()
        verdict = report.get("verdict")
        if verdict == "held":
            log.error(f"HUN trapped and holds: {report.get('trap')}")
        elif verdict == "rejected":
            log.warn("rejected: " + "; ".join(report.get("reject_reasons", [])))
        elif report.get("type") == "error":
            log.error(f"bridge error, no command published: {report.get('message')}")
        # D69: `outcomes` says per joint what the step did, so a hold is
        # logged as a hold even though the verdict is "accepted".
        held = [o["joint"] for o in report.get("outcomes", []) if o.get("outcome") == "held"]
        if report.get("missing_sensors"):
            log.warn(f"missing sensors {report['missing_sensors']}: held joints {held}, AI targets not applied to them")

    def destroy_node(self):
        self.bridge.close()
        super().destroy_node()


def main(args=None):
    rclpy.init(args=args)
    node = HunSafetyNode()
    try:
        rclpy.spin(node)
    except KeyboardInterrupt:
        pass
    finally:
        node.destroy_node()
        rclpy.try_shutdown()


if __name__ == "__main__":
    main()
