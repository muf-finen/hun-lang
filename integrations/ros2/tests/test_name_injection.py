"""AI-controlled names cannot inject bridge requests (audit A-09). No ROS needed.

    python3 integrations/ros2/tests/test_name_injection.py

The bridge protocol is one request per line, with names, values and the
source label separated by `=`, `,` and `;`. A JointState name comes from
the AI planner, so the Python client must never write one into a request
line as it is. Checks:

1. A proposal for a name that is not one of the bridge's joints (a sensor
   name, a made-up joint) is dropped and counted, never sent.
2. `HunBridge` refuses a name or source label holding a protocol
   separator, a line ending or whitespace before it writes anything, and
   the bridge stays in step: the next request gets its own reply.
3. The A-09 reproducer: with sensor q2 stale, an AI name carrying
   `\\n` plus forged sensors gives the same published commands, missing
   list and per-joint outcomes as an AI that proposed nothing.
4. `SafetyLoop` refuses a joint_to_sensor map or source label that holds
   a separator.
5. The ROS 2 safety node (against the rclpy stand-in) drops a hostile
   name from /hun/ai_proposal, logs a count and never logs the name.

Exits 0 when every check passes.
"""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(os.path.dirname(HERE), "python"))

from hun_bridge_client import BridgeError, HunBridge, SafetyLoop  # noqa: E402

JOINT_TO_SENSOR = {"j1": "q1", "j2": "q2", "j3": "q3"}
HOSTILE = [
    "j1\n",
    "j1\nclose",
    "j1=0.15;q1=0.0,q2=0.0,q3=0.0\nstep j1",
    "j1\r",
    "j1\rstep",
    "j1;q2",
    "j1=0.3",
    "j1,j2",
    "j 1",
    "j1\t",
    " j1",
    "",
]


def opened_loop(**kw):
    b = HunBridge()
    loop = SafetyLoop(b, JOINT_TO_SENSOR, sensor_timeout=0.1, proposal_timeout=0.5, **kw)
    loop.on_joint_state(["j1", "j2", "j3"], [0.0, 0.0, 0.0], 0.0)
    cmds, rep = loop.tick(0.0)
    assert rep.get("type") == "step", rep
    return b, loop


def summary(cmds, rep):
    return (
        cmds,
        rep.get("type"),
        rep.get("verdict"),
        rep.get("missing_sensors"),
        rep.get("unknown_inputs"),
        [(o["joint"], o["outcome"]) for o in rep.get("outcomes", [])],
    )


def injection_scenario(ai_names, ai_pos):
    """ros_inject.py from the audit: q2 goes stale, then the AI proposes."""
    b, loop = opened_loop()
    try:
        loop.on_joint_state(["j1", "j3"], [0.0, 0.0], 1.0)
        if ai_names:
            loop.on_proposal(ai_names, ai_pos, 1.0)
        out = [summary(*loop.tick(t)) for t in (1.0, 1.02, 1.04)]
        alive = b.proc.poll() is None
    finally:
        b.close()
    return out, alive, loop


def check_unknown_names_dropped(problems):
    b, loop = opened_loop()
    try:
        loop.on_joint_state(["j1", "j2", "j3"], [0.0, 0.0, 0.0], 0.02)
        loop.on_proposal(["q1", "j9", "j1"], [0.1, 0.1, 0.01], 0.02)
        if set(loop.proposals) != {"j1"}:
            problems.append(f"unknown proposal names kept: {sorted(loop.proposals)}")
        if loop.dropped_proposal_names != 2:
            problems.append(f"dropped_proposal_names is {loop.dropped_proposal_names}, expected 2")
        cmds, rep = loop.tick(0.02)
        if rep.get("unknown_inputs"):
            problems.append(f"unknown names reached the bridge: {rep.get('unknown_inputs')}")
        if rep.get("type") != "step" or cmds is None:
            problems.append(f"the j1 proposal did not run: {rep}")
    finally:
        b.close()


def check_bridge_refuses(problems):
    b, loop = opened_loop()
    try:
        for name in HOSTILE:
            for args in (({name: 0.1}, {"q1": 0.0}), ({}, {name: 0.0})):
                try:
                    reply = b.step(*args)
                except BridgeError:
                    continue
                problems.append(f"step wrote name {name!r}: {reply}")
        for label in ("a;b", "x\nclose", "x\r", "a b", "", "x" * 65):
            try:
                reply = b.step({"j1": 0.0}, {"q1": 0.0, "q2": 0.0, "q3": 0.0}, label)
            except BridgeError:
                continue
            if label == "":
                continue  # an empty label means no label
            problems.append(f"step wrote source label {label!r}: {reply}")
        # The bridge is still running and in step with the client.
        reply = b.step({}, {"q1": 0.0, "q2": 0.0, "q3": 0.0}, "planner-v2")
        if b.proc.poll() is not None or reply.get("type") != "step" or reply.get("missing_sensors"):
            problems.append(f"bridge out of step after refused requests: {reply}")
    finally:
        b.close()


def check_injection_repro(problems):
    quiet, _, _ = injection_scenario([], [])
    benign, _, _ = injection_scenario(["j1"], [0.15])
    for name in HOSTILE[:5]:
        hostile, alive, loop = injection_scenario([name], [0.15])
        if not alive:
            problems.append(f"name {name!r} stopped the bridge")
        if hostile != quiet:
            problems.append(f"name {name!r} changed the outcome:\n  got  {hostile}\n  want {quiet}")
        if getattr(loop, "dropped_proposal_names", None) != 1:
            problems.append(f"name {name!r}: dropped_proposal_names is {getattr(loop, 'dropped_proposal_names', None)}")
    # The benign proposal is held like no proposal: q2 is missing.
    if [s[0] for s in benign] != [s[0] for s in quiet] or any("q2" not in s[3] for s in benign):
        problems.append(f"benign run differs from no proposal: {benign} vs {quiet}")


def check_config_refused(problems):
    b = HunBridge()
    try:
        for bad in ({"j1": "q1\nclose"}, {"j1": "q1;x"}, {"j1\n": "q1"}, {"j1": "q 1"}):
            try:
                SafetyLoop(b, bad)
            except ValueError:
                continue
            problems.append(f"SafetyLoop accepted joint_to_sensor {bad!r}")
        for label in ("a;b", "x\nclose", "a b"):
            try:
                SafetyLoop(b, JOINT_TO_SENSOR, source=label)
            except ValueError:
                continue
            problems.append(f"SafetyLoop accepted source label {label!r}")
    finally:
        b.close()


def check_node_logs_count(problems):
    sys.path.insert(0, HERE)
    import test_nodes_with_stub_rclpy as stub

    stub.install_stubs()
    from hun_safety_node import HunSafetyNode

    node = HunSafetyNode()
    try:
        msg = stub.JointState()
        msg.name = ["j1\nclose", "q1", "j2"]
        msg.position = [0.1, 0.1, 0.1]
        node.on_proposal(msg)
        if set(node.loop.proposals) != {"j2"}:
            problems.append(f"node kept proposals {sorted(node.loop.proposals)}")
        warns = [m for lvl, m in node.get_logger().lines if lvl == "warn"]
        if not any("dropped 2 AI proposal name(s)" in m for m in warns):
            problems.append(f"node did not warn about dropped names: {warns}")
        if any("close" in m or "q1" in m for m in warns):
            problems.append(f"node logged the AI's names: {warns}")
    finally:
        node.destroy_node()


def main():
    problems = []
    checks = (
        check_unknown_names_dropped,
        check_bridge_refuses,
        check_injection_repro,
        check_config_refused,
        check_node_logs_count,
    )
    for check in checks:
        try:
            check(problems)
        except Exception as e:  # a crash in one check must not hide the others
            problems.append(f"{check.__name__} raised {type(e).__name__}: {e}")
    for p in problems:
        print("FAIL:", p)
    print("PASS" if not problems else "FAIL")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
