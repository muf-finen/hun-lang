#!/usr/bin/env python3
"""Candidate (Rust, D102 draft) against the reference (ref_eval.py).

Contract checked: a move the candidate calls clear keeps at least `track`
metres between the body (capsules of `radius`) and every zone along the
whole straight joint-space move. A reference sample below `track` on a
move the candidate called clear is a definite counterexample (the sample
is a real pose on the move), so no tolerance is applied to soundness.
"""
import json, os, sys
os.chdir(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.getcwd())

from ref_eval import read_moves


def load(arm, edge=False):
    scen = json.load(open(f"scenarios/{arm}/scenario.json"))
    scen["moves"] = read_moves(f"scenarios/{arm}/{'edge-moves' if edge else 'moves'}.txt")
    ref = [json.loads(l) for l in open(f"results/{arm}{'-edge' if edge else ''}-reference.jsonl")]
    if edge:
        cand = ["clear"] * len(ref)
    else:
        cand = ["clear" if l.startswith("clear") else "budget" if "too long to check" in l else "blocked" for l in open(f"results/{arm}-candidate.txt")]
    assert len(ref) == len(cand) == len(scen["moves"]), (arm, len(ref), len(cand))
    return scen, ref, cand

out = []
for arm in ["arm6", "tilted", "urlike"]:
    scen, ref, cand = load(arm)
    track, step = scen["track"], scen["step"]
    margin = step / 2 + track
    rows = list(zip(ref, cand))
    unsound = [r for r, c in rows if c == "clear" and r["min_clearance"] < track]
    collide = [r for r, c in rows if r["min_clearance"] < 0]
    collide_mid = [r for r in collide if 0 < r["t"] < 1]
    blocked = [r for r, c in rows if c == "blocked"]
    false_rej = [r for r, c in rows if c == "blocked" and r["min_clearance"] >= margin + 1e-9]
    near = [r for r, c in rows if c == "blocked" and track <= r["min_clearance"] < margin + 1e-9]
    clear = [r for r, c in rows if c == "clear"]
    by_tag = {}
    for r, c in rows:
        t = r["tag"] if not r["tag"].startswith("scenario_A") else "scenario_A"
        d = by_tag.setdefault(t, [0, 0, 0])
        d[0] += 1; d[1] += c != "clear"; d[2] += r["min_clearance"] < 0
    out.append(f"{arm}: {len(rows)} moves; reference: {len(collide)} touch a zone ({len(collide_mid)} only between the end poses)")
    budget = [r for r, c in rows if c == "budget"]
    out.append(f"  candidate clear {len(clear)}, blocked for a zone {len(blocked)}, over the sample budget {len(budget)}")
    out.append(f"  UNSOUND (clear but reference clearance < track {track} m): {len(unsound)}")
    out.append(f"  blocked with reference clearance in [track, step/2+track) (inside the stated margin): {len(near)}")
    out.append(f"  blocked although reference clearance >= step/2+track ({margin:.4f} m) (false rejections): {len(false_rej)}")
    if false_rej:
        worst = max(r["min_clearance"] for r in false_rej)
        out.append(f"    largest reference clearance among them: {worst:.4f} m")
    if clear:
        out.append(f"  smallest reference clearance on a clear move: {min(r['min_clearance'] for r in clear):.5f} m")
    for t, (n, b, c) in sorted(by_tag.items()):
        out.append(f"    {t}: {n} moves, candidate blocked {b}, reference touches {c}")
    escen, eref, _ = load(arm, edge=True)
    eu = [r for r in eref if r["min_clearance"] < track]
    mins = sorted(r["min_clearance"] for r in eref)
    out.append(f"  edge moves (largest moves the candidate still calls clear): {len(eref)}; UNSOUND {len(eu)}; "
               f"reference clearance min {mins[0]:.5f} m, median {mins[len(mins)//2]:.5f} m (track {track} m, margin {margin:.4f} m)")

# Positive control: the naive end-poses-only checker (`keepout-harness
# endpoints`, margin `track`) on the same moves. Written to
# results/endpoints-only-control.txt when run with --control.
control = []
for arm in ["arm6", "tilted", "urlike"]:
    scen, ref, _ = load(arm)
    track = scen["track"]
    naive = [l.startswith("clear") for l in open(f"results/{arm}-endpoints-only.txt")]
    assert len(naive) == len(ref), arm
    acc = [r for r, ok in zip(ref, naive) if ok]
    breaks = [r for r in acc if r["min_clearance"] < track]
    touch = [r for r in acc if r["min_clearance"] < 0]
    worst = min((r["min_clearance"] for r in acc), default=0.0) * 1000
    control.append(f"{arm}: end-poses-only checker (margin track) accepts {len(acc)}; {len(breaks)} break the track contract, {len(touch)} touch a zone (worst {worst:.1f} mm)")
if "--control" in sys.argv:
    print("\n".join(control))
else:
    print("\n".join(out))
