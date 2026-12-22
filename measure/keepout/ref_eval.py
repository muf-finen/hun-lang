#!/usr/bin/env python3
"""Reference evaluator for HUN keep-out zones (D102 study, 2026-12-22).

Written apart from the Rust code on purpose, to check it:
- URDF read with xml.etree (the Rust side has its own reader);
- forward kinematics with 4x4 homogeneous matrices (the Rust side
  composes 3x3 rotations and offsets);
- segment-to-box distance by golden-section search on the convex squared
  distance (the Rust side solves piecewise quadratics in closed form);
- swept motion by adaptive bisection until every frame moves at most
  CHORD metres between neighbouring samples (the Rust side uses the
  configuration-independent travel bound).

Model: the body is a capsule of radius `radius` around every straight
segment between consecutive joint frames of the chain from the root to the
tip. clearance(pose) = min over segments and keep-out boxes of
(distance(segment, box) - radius), and for the keep-in box
min over frames and axes of (distance to the box face - radius).
clearance < 0 means the body overlaps a zone.

Std only. Run with python3 -I.
"""
import json
import math
import os
import sys
import xml.etree.ElementTree as ET

CHORD = 2e-4  # metres: refine until no frame moves more than this between samples


def _floats(text, n, what):
    v = [float(x) for x in (text or "").split()]
    if len(v) != n or not all(math.isfinite(x) for x in v):
        raise ValueError(f"{what}: need {n} finite numbers, got {text!r}")
    return v


def load_urdf(path, tip=None):
    """List of joints root -> tip: dict(name, kind, xyz, rpy, axis, limit)."""
    root = ET.parse(path).getroot()
    if root.tag != "robot":
        raise ValueError("no <robot>")
    joints = []
    for j in root.findall("joint"):  # direct children only
        kind = j.get("type")
        if kind not in ("revolute", "continuous", "prismatic", "fixed"):
            raise ValueError(f"joint {j.get('name')}: type {kind} unsupported")
        if j.find("mimic") is not None:
            raise ValueError("mimic unsupported")
        o = j.find("origin")
        a = j.find("axis")
        lim = j.find("limit")
        joints.append(dict(
            name=j.get("name"), kind=kind,
            parent=j.find("parent").get("link"), child=j.find("child").get("link"),
            xyz=_floats(o.get("xyz", "0 0 0"), 3, "xyz") if o is not None else [0.0] * 3,
            rpy=_floats(o.get("rpy", "0 0 0"), 3, "rpy") if o is not None else [0.0] * 3,
            axis=_floats(a.get("xyz"), 3, "axis") if a is not None else [1.0, 0.0, 0.0],
            limit=(float(lim.get("lower", 0)), float(lim.get("upper", 0))) if lim is not None else None,
        ))
    by_child = {j["child"]: j for j in joints}
    if tip is None:
        parents = {j["parent"] for j in joints}
        leaves = [j["child"] for j in joints if j["child"] not in parents]
        if len(leaves) != 1:
            raise ValueError(f"branches: {leaves}")
        tip = leaves[0]
    chain = []
    link = tip
    while link in by_child:
        chain.append(by_child[link])
        link = by_child[link]["parent"]
    chain.reverse()
    names = {j["name"] for j in chain}
    for j in joints:
        if j["kind"] != "fixed" and j["name"] not in names:
            raise ValueError(f"moving joint {j['name']} off the chain")
    return chain


def matmul(a, b):
    return [[sum(a[i][k] * b[k][j] for k in range(4)) for j in range(4)] for i in range(4)]


def transl(x, y, z):
    return [[1, 0, 0, x], [0, 1, 0, y], [0, 0, 1, z], [0, 0, 0, 1]]


def rot_x(t):
    c, s = math.cos(t), math.sin(t)
    return [[1, 0, 0, 0], [0, c, -s, 0], [0, s, c, 0], [0, 0, 0, 1]]


def rot_y(t):
    c, s = math.cos(t), math.sin(t)
    return [[c, 0, s, 0], [0, 1, 0, 0], [-s, 0, c, 0], [0, 0, 0, 1]]


def rot_z(t):
    c, s = math.cos(t), math.sin(t)
    return [[c, -s, 0, 0], [s, c, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]


def rot_axis(axis, t):
    """Rotation about a unit axis via Rodrigues' formula, built as K."""
    n = math.sqrt(sum(x * x for x in axis))
    x, y, z = (v / n for v in axis)
    k = [[0, -z, y], [z, 0, -x], [-y, x, 0]]
    k2 = [[sum(k[i][m] * k[m][j] for m in range(3)) for j in range(3)] for i in range(3)]
    s, c1 = math.sin(t), 1 - math.cos(t)
    r = [[(1 if i == j else 0) + s * k[i][j] + c1 * k2[i][j] for j in range(3)] for i in range(3)]
    return [r[0] + [0], r[1] + [0], r[2] + [0], [0, 0, 0, 1]]


def fk(chain, q):
    """Frame origins: the base, then after every joint. q in rad/m, one per
    moving joint, chain order."""
    t = transl(0, 0, 0)
    pts = [(0.0, 0.0, 0.0)]
    k = 0
    for j in chain:
        if "_static" not in j:
            r, p, y = j["rpy"]
            j["_static"] = matmul(transl(*j["xyz"]), matmul(rot_z(y), matmul(rot_y(p), rot_x(r))))
        t = matmul(t, j["_static"])
        if j["kind"] in ("revolute", "continuous"):
            t = matmul(t, rot_axis(j["axis"], q[k]))
            k += 1
        elif j["kind"] == "prismatic":
            n = math.sqrt(sum(v * v for v in j["axis"]))
            t = matmul(t, transl(*(v / n * q[k] for v in j["axis"])))
            k += 1
        pts.append((t[0][3], t[1][3], t[2][3]))
    return pts


def point_box_d2(p, lo, hi):
    s = 0.0
    for i in range(3):
        e = max(lo[i] - p[i], 0.0, p[i] - hi[i])
        s += e * e
    return s


def seg_box_dist(a, b, lo, hi):
    """Golden-section search on the convex squared distance."""
    f = lambda t: point_box_d2(tuple(a[i] + (b[i] - a[i]) * t for i in range(3)), lo, hi)
    lo_t, hi_t = 0.0, 1.0
    g = (math.sqrt(5) - 1) / 2
    x1, x2 = hi_t - g * (hi_t - lo_t), lo_t + g * (hi_t - lo_t)
    f1, f2 = f(x1), f(x2)
    for _ in range(60):
        if f1 <= f2:
            hi_t, x2, f2 = x2, x1, f1
            x1 = hi_t - g * (hi_t - lo_t)
            f1 = f(x1)
        else:
            lo_t, x1, f1 = x1, x2, f2
            x2 = lo_t + g * (hi_t - lo_t)
            f2 = f(x2)
    return math.sqrt(min(f1, f2, f(0.0), f(1.0)))


def clearance(pts, scen, cutoff=math.inf):
    """(clearance, what) for one pose. Segments whose bounding box is
    already farther than `cutoff` + radius from a box are skipped (the
    bounding-box gap is a lower bound on the true distance)."""
    r = scen["radius"]
    best = (math.inf, None)
    for i in range(len(pts) - 1):
        a, b = pts[i], pts[i + 1]
        slo = [min(a[k], b[k]) for k in range(3)]
        shi = [max(a[k], b[k]) for k in range(3)]
        for name, lo, hi in scen["keep_out"]:
            gap2 = sum(max(lo[k] - shi[k], 0.0, slo[k] - hi[k]) ** 2 for k in range(3))
            if math.sqrt(gap2) - r >= min(best[0], cutoff):
                continue
            c = seg_box_dist(a, b, lo, hi) - r
            if c < best[0]:
                best = (c, f"segment {i} vs keep_out {name}")
    if scen.get("keep_in"):
        lo, hi = scen["keep_in"]
        for i, p in enumerate(pts):
            c = min(min(p[k] - lo[k], hi[k] - p[k]) for k in range(3)) - r
            if c < best[0]:
                best = (c, f"frame {i} vs keep_in")
    return best


def to_si(scen, q):
    return [v * f for v, f in zip(q, scen["factors"])]


def sweep(chain, scen, a, b):
    """Smallest clearance along the straight joint-space move a -> b,
    refined until neighbouring samples are within CHORD for every frame."""
    a, b = to_si(scen, a), to_si(scen, b)
    at = lambda t: fk(chain, [x + (y - x) * t for x, y in zip(a, b)])
    stack = [(0.0, at(0.0), 1.0, at(1.0))]
    best = min(clearance(stack[0][1], scen), clearance(stack[0][3], scen), key=lambda x: x[0])
    best = (best[0], best[1], 0.0)
    n = 2
    while stack:
        t0, p0, t1, p1 = stack.pop()
        move = max(math.dist(u, v) for u, v in zip(p0, p1))
        if move <= CHORD:
            continue
        tm = 0.5 * (t0 + t1)
        pm = at(tm)
        n += 1
        c = clearance(pm, scen, best[0])
        if c[0] < best[0]:
            best = (c[0], c[1], tm)
        stack.append((t0, p0, tm, pm))
        stack.append((tm, pm, t1, p1))
    return {"min_clearance": best[0], "where": best[1], "t": best[2], "samples": n}


def read_moves(path):
    """The lines of a moves file: `a1 a2 ... | b1 b2 ... # tag`."""
    moves = []
    for line in open(path):
        if not line.strip():
            continue
        body, _, tag = line.partition("#")
        a, b = body.split("|")
        moves.append(dict(tag=tag.strip(), a=[float(x) for x in a.split()], b=[float(x) for x in b.split()]))
    return moves


def main():
    # ref_eval.py <scenario.json> <moves.txt>
    scen_path = sys.argv[1]
    scen = json.load(open(scen_path))
    scen["moves"] = read_moves(sys.argv[2])
    path = os.path.join(os.path.dirname(os.path.abspath(scen_path)), scen["urdf_path"])
    chain = load_urdf(path, scen.get("tip"))
    out = []
    for i, m in enumerate(scen["moves"]):
        r = sweep(chain, scen, m["a"], m["b"])
        r.update(i=i, tag=m["tag"])
        out.append(r)
        print(json.dumps(r), flush=True)


if __name__ == "__main__":
    main()
