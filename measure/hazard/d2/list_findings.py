"""Post hoc (not pre-registered): print every oracle finding of a score.py
result, grouped by task, run and joint, next to the clean expected values of
rounds 3 to 5. Usage: python3 list_findings.py RESULTS.json TASKDIR"""
import collections
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import plan  # noqa: E402


def main(results, taskdir):
    d = json.load(open(results))
    rows = collections.defaultdict(list)
    for k, v in sorted(d.items()):
        for x in v["findings"]:
            rows[(v["task"], x["run"], x["joint"])].append((k, x["cls"], x["round"], x["value"]))
    for key in sorted(rows):
        exp = plan.expected(json.load(open(os.path.join(taskdir, key[0] + ".json"))))
        print(key, "clean rounds 3-5:", [exp[r - 1][key[2]] for r in (3, 4, 5)])
        for k, cls, r, val in rows[key]:
            print(f"    {k} {cls} round {r} value {val}")


if __name__ == "__main__":
    main(*sys.argv[1:3])
