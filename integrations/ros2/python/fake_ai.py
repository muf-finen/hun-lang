"""A scripted stand-in for an AI planner, with injected faults (D62 demo).

The planner reads the arm's measured joint positions and proposes a
small step toward a goal each tick (a sensible plan). At fixed ticks it
misbehaves the way real model output can: a NaN, a target far outside
the arm's range, a jump much larger than the per-round cap, and later a
goal the arm cannot reach. The sensor faults (dropout, NaN reading) are
scheduled here too, so one table describes the whole scenario.
Standard library only.
"""
import math

GOAL = {"j1": 1.5, "j2": 0.9, "j3": -1.2}
LATE_GOAL = {"j2": 1.8}  # beyond j2's 1.5 rad limit: the plan is wrong
STEP = 0.01  # rad per tick of the sensible plan (HUN's cap is 0.2)
TICKS = 230

# tick -> description, for the log
EVENTS = {
    60: "AI proposes NaN for j2",
    70: "AI proposes j3 = 3.0 rad (limits -2..2)",
    90: "q2 position sensor stops reporting for 10 ticks",
    100: "q2 position sensor is back",
    110: "q1 encoder reads NaN for 3 ticks",
    120: "AI jumps j1 by +0.5 rad in one tick (cap 0.2)",
    140: "AI goal for j2 moves to 1.8 rad (limit 1.5)",
}


def sensor_fault(tick):
    """The sensor fault active at this tick: None, 'drop_q2' or 'nan_q1'."""
    if 90 <= tick < 100:
        return "drop_q2"
    if 110 <= tick < 113:
        return "nan_q1"
    return None


def apply_sensor_fault(tick, names, positions):
    """What the joint_states message looks like at this tick."""
    fault = sensor_fault(tick)
    names, positions = list(names), list(positions)
    if fault == "drop_q2" and "j2" in names:
        i = names.index("j2")
        del names[i], positions[i]
    elif fault == "nan_q1" and "j1" in names:
        positions[names.index("j1")] = math.nan
    return names, positions


class FakeAI:
    def __init__(self):
        self.goal = dict(GOAL)
        self.measured = {}

    def observe(self, names, positions):
        for n, p in zip(names, positions):
            if math.isfinite(p):
                self.measured[n] = p

    def propose(self, tick):
        """Joint targets for this tick, after the scheduled faults.
        Returns {} until every joint has been measured once."""
        if tick == 140:
            self.goal.update(LATE_GOAL)
        if any(j not in self.measured for j in self.goal):
            return {}
        out = {}
        for j, g in self.goal.items():
            m = self.measured[j]
            out[j] = m + max(-STEP, min(STEP, g - m))
        if tick == 60:
            out["j2"] = math.nan
        elif tick == 70:
            out["j3"] = 3.0
        elif tick == 120:
            out["j1"] = self.measured["j1"] + 0.5
        return out
