"""ROS 2 node: the simulated three-joint arm (D62 demo).

Subscribes <command_topic> (std_msgs/Float64MultiArray, j1..j3) and
publishes /joint_states at rate_hz. With inject_faults (default true)
it replays the sensor faults from fake_ai.py: q2 stops reporting for
10 ticks and q1 reads NaN for 3 ticks.

    python3 integrations/ros2/python/arm3_sim_node.py
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import rclpy  # noqa: E402
from rclpy.node import Node  # noqa: E402
from sensor_msgs.msg import JointState  # noqa: E402
from std_msgs.msg import Float64MultiArray  # noqa: E402

from arm3_sim import Arm3Sim  # noqa: E402
from fake_ai import apply_sensor_fault  # noqa: E402


class Arm3SimNode(Node):
    def __init__(self):
        super().__init__("arm3_sim")
        self.rate_hz = float(self.declare_parameter("rate_hz", 50.0).value)
        self.inject = bool(self.declare_parameter("inject_faults", True).value)
        topic = self.declare_parameter("command_topic", "/forward_position_controller/commands").value
        self.sim = Arm3Sim()
        self.tick = 0
        self.pub = self.create_publisher(JointState, "/joint_states", 10)
        self.create_subscription(Float64MultiArray, topic, self.on_command, 10)
        self.timer = self.create_timer(1.0 / self.rate_hz, self.on_timer)

    def on_command(self, msg):
        self.sim.command(list(msg.data))

    def on_timer(self):
        self.sim.advance(1.0 / self.rate_hz)
        names, pos = self.sim.joint_state()
        if self.inject:
            names, pos = apply_sensor_fault(self.tick, names, pos)
        msg = JointState()
        msg.header.stamp = self.get_clock().now().to_msg()
        msg.name = names
        msg.position = [float(p) for p in pos]
        self.pub.publish(msg)
        self.tick += 1


def main(args=None):
    rclpy.init(args=args)
    node = Arm3SimNode()
    try:
        rclpy.spin(node)
    except KeyboardInterrupt:
        pass
    finally:
        node.get_logger().info(f"out-of-range commands received: {node.sim.out_of_range_commands}")
        node.destroy_node()
        rclpy.try_shutdown()


if __name__ == "__main__":
    main()
