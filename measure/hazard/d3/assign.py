"""Counterbalanced assignment for the D3 hazard benchmark.

Usage: python3 assign.py N TASKDIR OUT.json
Uses the first N scored tasks (T01, T02, ...) of TASKDIR. Author i gets
tasks i, i+1, i+2 (mod N) in arms H, B1 and P, so every task is written
once in each arm, and works through them in one of the six arm orders,
taking turns. The orders are used equally often only when N is a multiple
of 6 (12 or 18); for other N the script prints how often each is used."""
import itertools
import json
import os
import sys

ARMS = ("H", "B1", "P")
ORDERS = list(itertools.permutations(range(3)))


def assignment(n, task_ids):
    if n < 3 or len(task_ids) < n:
        raise ValueError(f"need at least 3 authors and {n} tasks")
    tasks = list(task_ids)[:n]
    rows = []
    for i in range(n):
        pairs = [(tasks[(i + m) % n], ARMS[m]) for m in range(3)]
        rows.append({"author": f"a{i + 1:02d}", "slots": [pairs[k] for k in ORDERS[i % 6]]})
    return rows


def main(n, taskdir, out):
    ids = sorted(f[:-5] for f in os.listdir(taskdir) if f.startswith("T") and f.endswith(".json"))
    rows = assignment(int(n), ids)
    with open(out, "w") as fh:
        json.dump(rows, fh, indent=1)
    for r in rows:
        print(r["author"], " ".join(f"{t}:{a}" for t, a in r["slots"]))
    counts = {}
    for r in rows:
        key = ">".join(a for _t, a in r["slots"])
        counts[key] = counts.get(key, 0) + 1
    print("arm orders:", ", ".join(f"{k} x{v}" for k, v in sorted(counts.items())))


if __name__ == "__main__":
    main(*sys.argv[1:4])
