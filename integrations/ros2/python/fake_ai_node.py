"""ROS 2 node: the scripted AI planner with injected faults (D62 demo).

Subscribes /joint_states, publishes /hun/ai_proposal (sensor_msgs/JointState
with joint targets) at rate_hz. The plan and its faults are in fake_ai.py.

    python3 integrations/ros2/python/fake_ai_node.py
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import rclpy  # noqa: E402
from rclpy.node import Node  # noqa: E402
from sensor_msgs.msg import JointState  # noqa: E402

from fake_ai import EVENTS, FakeAI  # noqa: E402


class FakeAINode(Node):
    def __init__(self):
        super().__init__("fake_ai")
        rate_hz = float(self.declare_parameter("rate_hz", 50.0).value)
        self.ai = FakeAI()
        self.tick = 0
        self.pub = self.create_publisher(JointState, "/hun/ai_proposal", 10)
        self.create_subscription(JointState, "/joint_states", self.on_joint_states, 10)
        self.timer = self.create_timer(1.0 / rate_hz, self.on_timer)

    def on_joint_states(self, msg):
        self.ai.observe(list(msg.name), list(msg.position))

    def on_timer(self):
        if self.tick in EVENTS:
            self.get_logger().info(f"scenario: {EVENTS[self.tick]}")
        proposal = self.ai.propose(self.tick)
        self.tick += 1
        if not proposal:
            return
        msg = JointState()
        msg.header.stamp = self.get_clock().now().to_msg()
        msg.name = list(proposal)
        msg.position = [float(v) for v in proposal.values()]
        self.pub.publish(msg)


def main(args=None):
    rclpy.init(args=args)
    node = FakeAINode()
    try:
        rclpy.spin(node)
    except KeyboardInterrupt:
        pass
    finally:
        node.destroy_node()
        rclpy.try_shutdown()


if __name__ == "__main__":
    main()
