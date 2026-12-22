#!/usr/bin/env python3
"""Check the swept-motion travel bound with the reference kinematics.

Claim (D102 draft): along the straight joint-space move a -> b, no point of
the skeleton travels further than
    L = sum_k |b_k - a_k| * reach_k
where reach_k = 1 for a prismatic joint, and for a revolute joint the sum of
the frame offsets |xyz| of every later link plus the largest travel of every
later prismatic joint.

For random moves, and moves pushed toward the worst case by a simple random
search, measure the path length of every frame (fine polyline) and report
max(path) / L. A ratio above 1 would break the bound.
"""
import json, math, os, random, sys
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from ref_eval import load_urdf, fk, read_moves

def reach(chain, lim):
    moving = [j for j in chain if j["kind"] != "fixed"]
    out = []
    for i, j in enumerate(chain):
        if j["kind"] == "fixed":
            continue
        if j["kind"] == "prismatic":
            out.append(1.0); continue
        s = 0.0
        k_later = sum(1 for x in chain[:i + 1] if x["kind"] != "fixed")
        for m, x in enumerate(chain[i + 1:]):
            s += math.sqrt(sum(v * v for v in x["xyz"]))
        for k, x in enumerate(moving):
            if k >= k_later and x["kind"] == "prismatic":
                s += max(abs(lim[k][0]), abs(lim[k][1]))
        out.append(s)
    return out

def path_ratio(chain, rch, a, b, n=400):
    L = sum(abs(y - x) * r for x, y, r in zip(a, b, rch))
    if L == 0:
        return 0.0
    prev = fk(chain, a)
    plen = [0.0] * len(prev)
    for s in range(1, n + 1):
        q = [x + (y - x) * s / n for x, y in zip(a, b)]
        cur = fk(chain, q)
        for i in range(len(cur)):
            plen[i] += math.dist(prev[i], cur[i])
        prev = cur
    return max(plen) / L

def main():
    rng = random.Random(5)
    report = []
    for arm in ["arm6", "tilted", "urlike"]:
        scen = json.load(open(os.path.join(HERE, "scenarios", arm, "scenario.json")))
        scen["moves"] = read_moves(os.path.join(HERE, "scenarios", arm, "moves.txt"))
        chain = load_urdf(os.path.join(HERE, "scenarios", arm, scen["urdf_path"]), scen.get("tip"))
        f = scen["factors"]
        # joint limits in SI from the moves' own range (policy limits)
        lim_si = [(min(m["a"][k] for m in scen["moves"]) * f[k], max(m["a"][k] for m in scen["moves"]) * f[k]) for k in range(len(f))]
        rch = reach(chain, lim_si)
        best = 0.0
        for trial in range(300):
            a = [lo + (hi - lo) * rng.random() for lo, hi in lim_si]
            b = [min(hi, max(lo, x + (rng.random() * 2 - 1) * 0.3)) for x, (lo, hi) in zip(a, lim_si)]
            best = max(best, path_ratio(chain, rch, a, b, 100))
        # push toward the worst case: one joint at a time, random poses
        worst1 = 0.0
        for k in range(len(f)):
            for trial in range(150):
                a = [lo + (hi - lo) * rng.random() for lo, hi in lim_si]
                b = list(a); b[k] = min(lim_si[k][1], a[k] + 0.05)
                worst1 = max(worst1, path_ratio(chain, rch, a, b, 50))
        report.append(f"{arm}: reach {[round(r, 4) for r in rch]}; max path/bound, 300 random moves: {best:.8f}; single-joint moves: {worst1:.8f} (raw {worst1!r}; above 1 by {max(0.0, worst1 - 1.0):.1e}, the check adds 1e-9 m)")
    print("\n".join(report))

main()
