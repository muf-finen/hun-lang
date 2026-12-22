"""Writes tests/fastpolicy_fixtures/d2: the 22 D2 hazard tasks as the policy
programs the prototype writes (measure/policy/policy.py from_d2_task + to_hun),
and each task's start pose as seeds (joint=value per line).

  python tests/fastpolicy_fixtures/make_d2.py . tests/fastpolicy_fixtures/d2
"""
import glob, json, os, sys
root = sys.argv[1]; out = sys.argv[2]
sys.path.insert(0, os.path.join(root, "measure", "policy"))
import policy as P
os.makedirs(out, exist_ok=True)
n = 0
for f in sorted(glob.glob(os.path.join(root, "measure", "hazard", "d2", "tasks", "*.json"))):
    t = json.load(open(f))
    pol = P.from_d2_task(t)
    open(os.path.join(out, t["id"] + ".hun"), "w").write(P.to_hun(pol))
    open(os.path.join(out, t["id"] + ".seeds"), "w").write("".join(f"{j}={float(t['start'][j])!r}\n" for j in pol["joints"]))
    n += 1
print(n)
