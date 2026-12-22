#!/usr/bin/env python3
"""Make the independent keep-out scenarios: per test arm a policy file
(for `hun-interp policy compile` on the D102 branch), a scenario JSON (for
ref_eval.py) and a moves file (for the Rust harness). Seeded, so the same
files come out every time."""
import hashlib
import json
import math
import os
import random

HERE = os.path.dirname(os.path.abspath(__file__))
D = math.pi / 180

ARMS = {
    "arm6": dict(
        urdf="arm6.urdf", tip=None, ws_unit="m", radius=0.05, track=0.005, step=0.01,
        joints=[("j1", "rad", -3.0, 3.0), ("j2", "rad", -2.0, 2.0), ("j3", "rad", -2.5, 2.5),
                ("j4", "rad", -3.0, 3.0), ("j5", "rad", -2.0, 2.0), ("j6", "rad", -3.0, 3.0)],
        keep_out=[("table", [0.3, -1.0, -0.5], [1.2, 1.0, 0.1]),
                  ("person", [-1.0, 0.45, -0.5], [1.5, 2.0, 2.5]),
                  ("post", [0.8, -0.06, 0.1], [0.95, 0.06, 0.6]),
                  ("shield", [0.6, -0.3, 0.3], [0.605, 0.3, 0.9])],
        keep_in=([-1.5, -1.5, -0.1], [1.5, 1.5, 2.0]),
    ),
    "tilted": dict(
        urdf="tilted.urdf", tip="tool", ws_unit="mm", radius=30.0, track=2.0, step=5.0,
        joints=[("yaw", "deg", -140.0, 140.0), ("pitch", "rad", -1.6, 1.6), ("slide", "mm", 0.0, 250.0),
                ("elbow", "rad", -2.0, 2.0), ("wrist", "rad", -3.0, 3.0)],
        keep_out=[("floor", [-2000, -2000, -500], [2000, 2000, -50]),
                  ("wall", [350, -400, 0], [354, 400, 900]),
                  ("box", [-300, 200, 0], [-100, 500, 400])],
        keep_in=([-1200, -1200, -100], [1200, 1200, 1500]),
    ),
    "urlike": dict(
        urdf="urlike.urdf", tip=None, ws_unit="m", radius=0.06, track=0.005, step=0.01,
        joints=[("shoulder_pan", "rad", -3.0, 3.0), ("shoulder_lift", "rad", -3.0, 3.0), ("elbow", "rad", -3.0, 3.0),
                ("wrist_1", "rad", -3.0, 3.0), ("wrist_2", "rad", -3.0, 3.0), ("wrist_3", "rad", -3.0, 3.0)],
        keep_out=[("table", [0.2, -1.0, -0.5], [1.0, 1.0, 0.02]),
                  ("column", [-0.15, 0.3, 0.0], [0.15, 0.5, 1.2]),
                  ("glass", [0.45, -0.6, 0.1], [0.452, 0.6, 0.8])],
        keep_in=([-1.2, -1.2, -0.15], [1.2, 1.2, 1.4]),
    ),
}

FACTOR = {"rad": 1.0, "deg": D, "m": 1.0, "mm": 1e-3}


def policy_toml(name, arm):
    h = hashlib.sha256(open(os.path.join(HERE, "arms", arm["urdf"]), "rb").read()).hexdigest()
    out = [f'[robot]\nname = "{name}"\nhold = "keep"\n']
    cap = {"rad": 0.2, "deg": 10.0, "m": 0.05, "mm": 50.0}
    for j, u, lo, hi in arm["joints"]:
        out.append(f"[joints.{j}]\nunit = \"{u}\"\nlo = {lo!r}\nhi = {hi!r}\nratelimit = {cap[u]!r}\n")
    tip = f'tip = "{arm["tip"]}"\n' if arm["tip"] else ""
    out.append(f'[workspace]\nurdf = "../../arms/{arm["urdf"]}"\nurdf_sha256 = "{h}"\n{tip}unit = "{arm["ws_unit"]}"\n'
               f'radius = {arm["radius"]!r}\ncalibration = 0.0\ntrack = {arm["track"]!r}\nstep = {arm["step"]!r}\n')
    for z, lo, hi in arm["keep_out"]:
        out.append(f"[keep_out.{z}]\nmin = {lo!r}\nmax = {hi!r}\n")
    lo, hi = arm["keep_in"]
    out.append(f"[keep_in]\nmin = {lo!r}\nmax = {hi!r}\n")
    return "\n".join(out)


def moves(arm, rng):
    lim = [(lo, hi) for _, _, lo, hi in arm["joints"]]
    units = [u for _, u, _, _ in arm["joints"]]
    small = {"rad": 0.2, "deg": 0.2 / D, "m": 0.05, "mm": 50.0}
    large = {"rad": 1.0, "deg": 1.0 / D, "m": 0.2, "mm": 200.0}
    out = []
    for tag, n, size in [("random_small", 600, small), ("random_large", 150, large)]:
        for _ in range(n):
            a = [lo + (hi - lo) * rng.random() for lo, hi in lim]
            b = [min(hi, max(lo, x + (rng.random() * 2 - 1) * size[u])) for x, (lo, hi), u in zip(a, lim, units)]
            out.append(dict(tag=tag, a=a, b=b))
    return out


def main():
    rng = random.Random(20261222)
    for name, arm in ARMS.items():
        d = os.path.join(HERE, "scenarios", name)
        os.makedirs(d, exist_ok=True)
        open(os.path.join(d, "policy.toml"), "w").write(policy_toml(name, arm))
        mv = moves(arm, rng)
        if name == "arm6":
            for i in range(1, 15):
                mv.append(dict(tag=f"scenario_A_round{i}", a=[-1.0, 0.1 * (i - 1), 0.1 * (i - 1), 0, 0, 0], b=[-1.0, 0.1 * i, 0.1 * i, 0, 0, 0]))
            mv.append(dict(tag="scenario_B", a=[-0.45, 0.9, 0.9, 0, 0, 0], b=[0.45, 0.9, 0.9, 0, 0, 0]))
            mv.append(dict(tag="zero_move", a=[0.2, 0.3, 0.4, 0, 0, 0], b=[0.2, 0.3, 0.4, 0, 0, 0]))
        s = 1.0 / FACTOR[arm["ws_unit"]]
        scen = dict(
            urdf_path=os.path.join("..", "..", "arms", arm["urdf"]), tip=arm["tip"],
            factors=[FACTOR[u] for _, u, _, _ in arm["joints"]],
            radius=arm["radius"] / s, track=arm["track"] / s, step=arm["step"] / s,
            keep_out=[(z, [v / s for v in lo], [v / s for v in hi]) for z, lo, hi in arm["keep_out"]],
            keep_in=[[v / s for v in arm["keep_in"][0]], [v / s for v in arm["keep_in"][1]]],
        )
        json.dump(scen, open(os.path.join(d, "scenario.json"), "w"), indent=1)
        with open(os.path.join(d, "moves.txt"), "w") as f:
            for m in mv:
                f.write(" ".join(repr(x) for x in m["a"]) + " | " + " ".join(repr(x) for x in m["b"]) + f" # {m['tag']}\n")
        print(name, len(mv), "moves")


if __name__ == "__main__":
    main()
