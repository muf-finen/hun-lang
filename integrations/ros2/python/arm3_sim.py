"""Minimal kinematic simulation of a three-joint arm (D62 demo).

Each joint is a position servo that moves toward its last command at a
bounded speed. Commands outside the arm's mechanical range are clamped
by the "hardware" and counted, so a demo run can show that HUN never
sent one. The end effector position is planar forward kinematics with
link lengths 0.30, 0.25, 0.15 m (j1 is base yaw).
Standard library only.
"""
import math

JOINTS = ("j1", "j2", "j3")
MECH_LIMITS = {"j1": (-2.0, 2.0), "j2": (-1.5, 1.5), "j3": (-2.0, 2.0)}
LINKS = (0.30, 0.25, 0.15)


class Arm3Sim:
    def __init__(self, start=(0.0, 0.0, 0.0), max_speed=2.0):
        self.q = dict(zip(JOINTS, start))
        self.target = dict(self.q)
        self.max_speed = max_speed  # rad/s
        self.out_of_range_commands = 0
        self.commands_received = 0

    def command(self, values):
        """Apply a position command vector in JOINTS order."""
        self.commands_received += 1
        for j, v in zip(JOINTS, values):
            lo, hi = MECH_LIMITS[j]
            if not math.isfinite(v) or v < lo or v > hi:
                self.out_of_range_commands += 1
                continue
            self.target[j] = v

    def advance(self, dt):
        for j in JOINTS:
            err = self.target[j] - self.q[j]
            step = max(-self.max_speed * dt, min(self.max_speed * dt, err))
            self.q[j] += step

    def joint_state(self):
        return list(JOINTS), [self.q[j] for j in JOINTS]

    def tool_xyz(self):
        yaw, a, b = self.q["j1"], self.q["j2"], self.q["j3"]
        l1, l2, l3 = LINKS
        r = l2 * math.cos(a) + l3 * math.cos(a + b)
        z = l1 + l2 * math.sin(a) + l3 * math.sin(a + b)
        return (r * math.cos(yaw), r * math.sin(yaw), z)
