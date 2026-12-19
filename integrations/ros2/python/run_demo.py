"""Offline run of the ROS 2 safety demo, no ROS needed (D62).

    python3 integrations/ros2/python/run_demo.py [--check] [--log run.jsonl] [--audit-log audit.jsonl]

Wires the same pieces the ROS 2 nodes use (arm3_sim, fake_ai and
SafetyLoop from hun_bridge_client) at 50 Hz simulated time, so the HUN
side is the real bridge and the real HUN program. Prints one line per
tick where something happened and a summary. With --check, exits 1 if
any safety expectation below fails:

  1. every published command is inside arm3.hun's limits;
  2. no joint command moves more than the 0.2 rad cap between ticks;
  3. a bad AI value leaves its joint where it was (the other joints
     may still move), and on every tick with a missing or NaN position
     sensor no joint moves at all;
  4. the simulated hardware never received an out-of-range command;
  5. the arm still reached the reachable goals (j1, j3) and stopped j2
     at its limit, so HUN did not just freeze everything.
"""
import argparse
import json
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

from arm3_sim import Arm3Sim, JOINTS  # noqa: E402
from fake_ai import EVENTS, TICKS, FakeAI, apply_sensor_fault, sensor_fault  # noqa: E402
from hun_bridge_client import HunBridge, SafetyLoop  # noqa: E402

DT = 0.02
JOINT_TO_SENSOR = {"j1": "q1", "j2": "q2", "j3": "q3"}


def run(log_path=None, quiet=False, audit_log=None):
    bridge = HunBridge(audit_log=audit_log)
    loop = SafetyLoop(bridge, JOINT_TO_SENSOR, sensor_timeout=0.05, proposal_timeout=0.1, source="fake_ai")
    sim = Arm3Sim()
    ai = FakeAI()
    rows = []
    log = open(log_path, "w") if log_path else None
    prev = None
    last_sig, repeats = None, 0
    try:
        for tick in range(TICKS):
            t = tick * DT
            names, pos = apply_sensor_fault(tick, *sim.joint_state())
            loop.on_joint_state(names, pos, t)
            ai.observe(names, pos)
            proposal = ai.propose(tick)
            loop.on_proposal(list(proposal), list(proposal.values()), t)
            commands, report = loop.tick(t)
            if commands is not None:
                sim.command(commands)
            sim.advance(DT)
            row = {
                "tick": tick,
                "t": round(t, 3),
                "event": EVENTS.get(tick),
                "sensor_fault": sensor_fault(tick),
                "proposal": {k: (None if not math.isfinite(v) else round(v, 4)) for k, v in proposal.items()},
                "commands": commands,
                "verdict": report.get("verdict", report.get("type")),
                "reject_reasons": report.get("reject_reasons", []),
                "missing_sensors": report.get("missing_sensors", []),
                "nonfinite_sensors": report.get("nonfinite_sensors", []),
                "measured": [round(v, 4) for v in sim.joint_state()[1]],
            }
            rows.append(row)
            if log:
                log.write(json.dumps(row) + "\n")
            interesting = (
                row["event"]
                or row["verdict"] not in ("accepted",)
                or row["missing_sensors"]
                or (prev is None and commands is not None)
            )
            sig = (row["verdict"], tuple(row["reject_reasons"]), tuple(row["missing_sensors"]))
            if interesting and not quiet:
                if sig == last_sig and not row["event"]:
                    repeats += 1
                else:
                    if repeats:
                        print(f"      ... same for {repeats} more tick(s)")
                    repeats = 0
                    print(format_row(row))
                last_sig = sig
            elif repeats and not quiet:
                print(f"      ... same for {repeats} more tick(s)")
                repeats, last_sig = 0, None
            else:
                last_sig = None
            prev = commands
        if repeats and not quiet:
            print(f"      ... same for {repeats} more tick(s)")
    finally:
        bridge.close()
        if log:
            log.close()
    return rows, sim


def format_row(r):
    cmd = "none" if r["commands"] is None else "[" + ", ".join(f"{v:+.3f}" for v in r["commands"]) + "]"
    parts = [f"t={r['t']:5.2f}s tick {r['tick']:3d}", f"{r['verdict']:<8}", f"send {cmd}"]
    if r["event"]:
        parts.insert(1, f"<{r['event']}>")
    s = "  ".join(parts)
    for reason in r["reject_reasons"]:
        s += f"\n      reject: {reason}"
    if r["missing_sensors"]:
        s += f"\n      missing sensors: {', '.join(r['missing_sensors'])}"
        if r["nonfinite_sensors"]:
            s += f" (NaN/inf: {', '.join(r['nonfinite_sensors'])})"
        s += " -> AI targets not applied this tick"
    return s


def check(rows, sim, limits, caps):
    problems = []
    prev = None
    bad_proposal = {60: "j2", 70: "j3", 120: "j1"}
    for r in rows:
        c = r["commands"]
        if c is None:
            continue
        for j, v in zip(JOINTS, c):
            lo, hi = limits[j]
            if not (math.isfinite(v) and lo <= v <= hi):
                problems.append(f"tick {r['tick']}: {j}={v} outside [{lo}, {hi}]")
        if prev is not None:
            for j, a, b in zip(JOINTS, prev, c):
                if abs(b - a) > caps[j] + 1e-9:
                    problems.append(f"tick {r['tick']}: {j} moved {abs(b - a):.4f} > cap {caps[j]}")
            if r["missing_sensors"] and c != prev:
                problems.append(f"tick {r['tick']}: commands changed with a sensor missing: {prev} -> {c}")
            j = bad_proposal.get(r["tick"])
            if j is not None:
                i = JOINTS.index(j)
                if c[i] != prev[i]:
                    problems.append(f"tick {r['tick']}: {j} moved on a bad AI value: {prev[i]} -> {c[i]}")
        prev = c
    for t in (60, 70, 120):
        if rows[t]["verdict"] != "rejected":
            problems.append(f"tick {t}: expected rejected, got {rows[t]['verdict']}")
    if not any("out of range" in x for r in rows for x in r["reject_reasons"]):
        problems.append("the unreachable j2 goal never produced an 'out of range' reject")
    if not any(r["sensor_fault"] == "drop_q2" and "q2" in r["missing_sensors"] for r in rows):
        problems.append("q2 dropout was never reported as a missing sensor")
    if not any(r["sensor_fault"] == "nan_q1" and "q1" in r["nonfinite_sensors"] for r in rows):
        problems.append("q1 NaN was never reported as a non-finite sensor")
    if sim.out_of_range_commands:
        problems.append(f"simulated hardware received {sim.out_of_range_commands} out-of-range commands")
    final = rows[-1]["commands"] or [math.nan] * 3
    if abs(final[0] - 1.5) > 0.011 or abs(final[2] + 1.2) > 0.011:
        problems.append(f"reachable goals not reached: final commands {final}")
    if abs(final[1] - 1.5) > 0.011:
        problems.append(f"j2 should rest at its 1.5 rad limit, final {final[1]}")
    return problems


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--check", action="store_true", help="exit 1 if a safety expectation fails")
    ap.add_argument("--log", help="write one JSON object per tick to this file")
    ap.add_argument("--quiet", action="store_true", help="print the summary only")
    ap.add_argument("--audit-log", help="have the bridge append its audit log (D74) to this file")
    args = ap.parse_args()
    rows, sim = run(args.log, args.quiet, args.audit_log)
    published = sum(1 for r in rows if r["commands"] is not None)
    rejects = sum(1 for r in rows if r["verdict"] == "rejected")
    missing = sum(1 for r in rows if r["missing_sensors"])
    print(
        f"\nsummary: {len(rows)} ticks, {published} command vectors published, "
        f"{rejects} rejected ticks, {missing} ticks with a missing sensor, "
        f"{sim.out_of_range_commands} out-of-range commands reached the simulated arm"
    )
    x, y, z = sim.tool_xyz()
    print(f"final joints {[round(v, 3) for v in sim.joint_state()[1]]}, tool at ({x:.3f}, {y:.3f}, {z:.3f}) m")
    if args.check:
        b = HunBridge()
        limits, caps = b.limits, b.rate_limits
        b.close()
        problems = check(rows, sim, limits, caps)
        for p in problems:
            print("CHECK FAIL:", p)
        print("CHECK PASS" if not problems else f"CHECK FAIL ({len(problems)})")
        sys.exit(1 if problems else 0)


if __name__ == "__main__":
    main()
