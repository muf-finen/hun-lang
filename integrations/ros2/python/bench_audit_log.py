"""What the bridge's audit log (D74) costs per step.

    python3 integrations/ros2/python/bench_audit_log.py [--steps N] [--dir DIR]

Runs the release bridge on arm3.hun twice, without and with
--audit-log, and times N closed-loop steps from this process (send one
`step`, wait for its reply), so the numbers include the pipe and Python.
The step inputs are the same in both runs: all three sensors, and an AI
target for every joint that moves 0.01 rad per step and back. Prints
latency percentiles for each run and the log's size per step. The log
file goes to --dir (default: a temporary directory), so the result
depends on that disk. These are measurements on one machine, not
real-time guarantees (SAFETY_CONTRACT N4).
"""
import argparse
import os
import statistics
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

from hun_bridge_client import DEFAULT_PROGRAM, HunBridge  # noqa: E402


def release_bridge():
    exe = "hun-ros2-bridge.exe" if os.name == "nt" else "hun-ros2-bridge"
    p = os.path.join(os.path.dirname(HERE), "hun_bridge", "target", "release", exe)
    if not os.path.exists(p):
        sys.exit("build it first: cargo build --release --manifest-path integrations/ros2/hun_bridge/Cargo.toml")
    return p


def run(steps, audit_log):
    b = HunBridge(DEFAULT_PROGRAM, release_bridge(), audit_log)
    try:
        b.open({"j1": 0.0, "j2": 0.0, "j3": 0.0})
        sensors = {"q1": 0.0, "q2": 0.0, "q3": 0.0}
        times = []
        for i in range(steps):
            x = 0.01 * (i % 20) if (i // 20) % 2 == 0 else 0.01 * (20 - i % 20)
            prop = {"j1": x, "j2": x, "j3": -x}
            t0 = time.perf_counter_ns()
            r = b.step(prop, sensors, "bench")
            times.append(time.perf_counter_ns() - t0)
            if r.get("type") != "step":
                sys.exit(f"step {i}: {r}")
        return times
    finally:
        b.close()


def pct(xs, p):
    xs = sorted(xs)
    return xs[min(len(xs) - 1, int(p / 100 * len(xs)))]


def show(name, ns):
    us = [x / 1000 for x in ns]
    print(
        f"{name:<12} p50 {pct(us, 50):7.1f} us  p99 {pct(us, 99):7.1f} us  "
        f"p99.9 {pct(us, 99.9):7.1f} us  mean {statistics.mean(us):7.1f} us"
    )


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--steps", type=int, default=20000)
    ap.add_argument("--dir", help="where the audit log is written (default: a temporary directory)")
    args = ap.parse_args()
    with tempfile.TemporaryDirectory(dir=args.dir) as d:
        log = os.path.join(d, "bench.jsonl")
        run(500, None)  # warm-up
        plain = run(args.steps, None)
        logged = run(args.steps, log)
        size = os.path.getsize(log)
    print(f"{args.steps} steps each, arm3.hun, release bridge, closed loop from Python")
    show("no log", plain)
    show("audit log", logged)
    d50 = (pct(logged, 50) - pct(plain, 50)) / 1000
    print(f"p50 difference {d50:+.1f} us; log size {size / args.steps:.0f} bytes per step")


if __name__ == "__main__":
    main()
