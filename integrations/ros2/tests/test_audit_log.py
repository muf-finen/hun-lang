"""Audit log from the Python side (issue #58, D74). No ROS needed.

    python3 integrations/ros2/tests/test_audit_log.py

1. The offline demo with --audit-log writes one `step` record per tick
   that reached HUN, with the AI source label, and the bridge's own
   replay of that log against arm3.hun finds no difference.
2. Replaying the same log against a copy of arm3.hun with a narrower
   j2 limit reports differing steps and exits 1.
3. The ROS 2 safety node passes its `audit_log` and `ai_source`
   parameters to the bridge (run against the rclpy stand-in from
   test_nodes_with_stub_rclpy.py).

Exits 0 when every check passes.
"""
import json
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROS2 = os.path.dirname(HERE)
sys.path.insert(0, os.path.join(ROS2, "python"))
sys.path.insert(0, HERE)

import run_demo  # noqa: E402
from hun_bridge_client import DEFAULT_PROGRAM, default_bridge_path  # noqa: E402


def records(path):
    with open(path, encoding="utf-8") as f:
        return [json.loads(line) for line in f]


def replay(program, log):
    p = subprocess.run(
        [default_bridge_path(), "--replay", program, log], capture_output=True, text=True, timeout=120
    )
    return p.returncode, p.stdout + p.stderr


def main():
    problems = []
    with tempfile.TemporaryDirectory() as d:
        log = os.path.join(d, "demo.jsonl")
        rows, _ = run_demo.run(quiet=True, audit_log=log)
        recs = records(log)
        steps = [r for r in recs if r["type"] == "step"]
        reached = sum(1 for r in rows if r["verdict"] in ("accepted", "rejected", "held"))
        if recs[0]["type"] != "audit_start":
            problems.append(f"first record is {recs[0]['type']}, not audit_start")
        if len(steps) != reached:
            problems.append(f"{len(steps)} step records for {reached} ticks that reached HUN")
        if not steps or any(r["source"] != "fake_ai" for r in steps if r["proposals"]):
            problems.append("a step with proposals has no 'fake_ai' source")
        if any(r["source"] is not None for r in steps if not r["proposals"]):
            problems.append("a step without proposals carries a source")
        if recs[-1]["type"] != "close":
            problems.append(f"last record is {recs[-1]['type']}, not close")

        code, out = replay(DEFAULT_PROGRAM, log)
        if code != 0 or "0 differ, chain ok" not in out:
            problems.append(f"replay against arm3.hun: exit {code}\n{out}")

        tighter = os.path.join(d, "arm3_narrower.hun")
        with open(DEFAULT_PROGRAM, encoding="utf-8") as f:
            src = f.read()
        with open(tighter, "w", encoding="utf-8") as f:
            f.write(src.replace("j2: -1.5rad..1.5rad", "j2: -1.2rad..1.2rad"))
        code, out = replay(tighter, log)
        if code != 1 or "program differs from the log" not in out or "j2: logged commanded" not in out:
            problems.append(f"replay against a narrower j2 limit: exit {code}\n{out[-2000:]}")

        node_log = os.path.join(d, "node.jsonl")
        import test_nodes_with_stub_rclpy as stub

        stub.PARAMS.update({"audit_log": node_log, "ai_source": "planner-v2"})
        try:
            if stub.main() != 0:
                problems.append("the stub node run failed with an audit log")
        finally:
            stub.PARAMS.clear()
        node_steps = [r for r in records(node_log) if r["type"] == "step"]
        if not node_steps or not any(r["source"] == "planner-v2" for r in node_steps):
            problems.append("the node did not label its steps with ai_source")
        code, out = replay(DEFAULT_PROGRAM, node_log)
        if code != 0:
            problems.append(f"replay of the node's log: exit {code}\n{out[-2000:]}")

    for p in problems:
        print("FAIL:", p)
    print("PASS" if not problems else "FAIL")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
