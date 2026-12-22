#!/usr/bin/env python3
"""Recompute reference clearances and compare them with expected/*.tsv.

    python3 -I check_reference.py            # every move (a few minutes)
    python3 -I check_reference.py --quick    # the first 25 moves of each file (CI)
    python3 -I check_reference.py --write    # rewrite expected/ from scratch

expected/<arm>.tsv and expected/<arm>-edge.tsv hold, per move, its tag and
the smallest clearance the reference evaluator found (metres, repr). The
Rust test tests/keepout_reference.rs reads the same files, so the engine is
checked against this oracle on every cargo test, without Python.
"""
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from ref_eval import load_urdf, read_moves, sweep  # noqa: E402

ARMS = ["arm6", "tilted", "urlike"]


def compute(arm, kind, limit=None):
    scen_path = os.path.join(HERE, "scenarios", arm, "scenario.json")
    scen = json.load(open(scen_path))
    chain = load_urdf(os.path.join(os.path.dirname(scen_path), scen["urdf_path"]), scen.get("tip"))
    moves = read_moves(os.path.join(HERE, "scenarios", arm, "moves.txt" if kind == "" else "edge-moves.txt"))
    rows = []
    for m in moves[:limit]:
        rows.append((m["tag"], sweep(chain, scen, m["a"], m["b"])["min_clearance"]))
    return rows


def path(arm, kind):
    return os.path.join(HERE, "expected", f"{arm}{kind}.tsv")


def main():
    quick = "--quick" in sys.argv
    if "--write" in sys.argv:
        os.makedirs(os.path.join(HERE, "expected"), exist_ok=True)
        for arm in ARMS:
            for kind in ["", "-edge"]:
                with open(path(arm, kind), "w") as f:
                    for tag, c in compute(arm, kind):
                        f.write(f"{tag}\t{c!r}\n")
        return 0
    bad = 0
    for arm in ARMS:
        for kind in ["", "-edge"]:
            want = [l.rstrip("\n").split("\t") for l in open(path(arm, kind))]
            got = compute(arm, kind, 25 if quick else None)
            for i, (tag, c) in enumerate(got):
                if want[i][0] != tag or abs(float(want[i][1]) - c) > 1e-9:
                    print(f"{arm}{kind} move {i}: expected {want[i]}, got {tag} {c!r}")
                    bad += 1
            print(f"{arm}{kind}: {len(got)} moves checked")
    print("OK" if bad == 0 else f"{bad} differ")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
