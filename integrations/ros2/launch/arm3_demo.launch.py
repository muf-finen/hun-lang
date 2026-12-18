"""Launch the HUN arm3 safety demo: simulated arm, scripted AI, HUN node.

    ros2 launch integrations/ros2/launch/arm3_demo.launch.py

Build the bridge first:
    cargo build --release --manifest-path integrations/ros2/hun_bridge/Cargo.toml
"""
import os

from launch import LaunchDescription
from launch.actions import ExecuteProcess

PY = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "python")


def node(script):
    return ExecuteProcess(cmd=["python3", os.path.join(PY, script)], output="screen")


def generate_launch_description():
    return LaunchDescription([
        node("arm3_sim_node.py"),
        node("hun_safety_node.py"),
        node("fake_ai_node.py"),
    ])
