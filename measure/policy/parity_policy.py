"""Parity: one policy, two engines.

For every D2 hazard task (measure/hazard/d2/tasks), turn the task into a
policy (policy.from_d2_task), then run random multi-round sequences
through
  - HUN: the generated program (policy.to_hun) on the session C API, and
  - guardlib: policy.GuardlibEngine,
and compare the motor values and the reject count after every round.

Inputs per round: for each joint, maybe a host command drawn from values
around its limits and rate cap (plus NaN and infinities); for each
sensor, maybe a reading (finite, NaN or infinite). Absent means not sent.

Usage:
  python measure/policy/parity_policy.py [--lib target/release/hun_interp.dll]
         [--cases 200] [--seed 1]
Exit 0 only if every case agrees and every policy compiles.
"""
import argparse
import ctypes
import glob
import json
import math
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
import policy as P  # noqa: E402


def fmt(v):
    if math.isnan(v):
        return "nan"
    if math.isinf(v):
        return "inf" if v > 0 else "-inf"
    return repr(v)


def kv(d):
    return ",".join(f"{k}={fmt(v)}" for k, v in d.items())


def load_lib(path):
    lib = ctypes.CDLL(path)
    lib.hun_session_open.restype = ctypes.c_void_p
    lib.hun_session_open.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p]
    lib.hun_session_step.restype = ctypes.c_void_p
    lib.hun_session_step.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_char_p]
    lib.hun_session_close.argtypes = [ctypes.c_void_p]
    lib.hun_free_string.argtypes = [ctypes.c_void_p]
    return lib


def hun_step(lib, h, commands, sensors):
    a, s = kv(commands), kv(sensors)
    p = lib.hun_session_step(h, a.encode() or None, s.encode() or None)
    out = ctypes.string_at(p).decode()
    lib.hun_free_string(p)
    return json.loads(out)


def exact(v):
    # motors_exact values are "<float><unit>" strings
    i = len(v)
    while i and not (v[i - 1].isdigit() or v[i - 1] == "."):
        i -= 1
    return float(v[:i])


def pool_for(spec, pos):
    lo, hi, cap = spec["lo"], spec["hi"], spec["ratelimit"]
    span = hi - lo
    vals = [lo, hi, (lo + hi) / 2, lo - span * 1e-6 - 1e-9, hi + span * 1e-6 + 1e-9,
            lo + span * 0.25, hi - span * 0.25, hi + span, math.nan, math.inf, -math.inf]
    if cap is not None and pos is not None:
        for d in (cap, -cap, cap * 0.5, -cap * 0.5, cap * 1.0000001, -cap * 1.01, cap * 3):
            vals.append(min(max(pos + d, lo - span), hi + span))
    return vals


def sensor_value(rng):
    r = rng.random()
    if r < 0.15:
        return None
    if r < 0.22:
        return rng.choice([math.nan, math.inf, -math.inf])
    return rng.choice([0.0, 1.0, -1.0, 0.5, 5.0, 100.0])


def run_policy(lib, pol, start, cases, rng, coverage):
    src = P.to_hun(pol).encode()
    seeds = {j: float(start[j]) for j in pol["joints"]}
    fails = []
    for n in range(cases):
        h = lib.hun_session_open(src, kv(seeds).encode(), None)
        if not h:
            return [f"{pol['name']}: session_open refused (compile error or bad seeds)"]
        ge = P.GuardlibEngine(pol, seeds)
        prev_rej = 0
        trace = []
        try:
            for r in range(rng.randint(1, 8)):
                pos = ge.motors()
                cmds = {}
                for j, spec in pol["joints"].items():
                    if rng.random() < 0.75:
                        cmds[j] = rng.choice(pool_for(spec, pos.get(j)))
                sens = {}
                for s in pol["sensors"]:
                    v = sensor_value(rng)
                    if v is not None:
                        sens[s] = v
                trace.append((dict(cmds), dict(sens)))
                d = hun_step(lib, h, cmds, sens)
                gl_rej = ge.step(cmds, sens)
                hun_m = {k: exact(v) for k, v in d["motors_exact"].items()}
                gl_m = ge.motors()
                hun_rej = d["rejects"] - prev_rej
                prev_rej = d["rejects"]
                for x in gl_rej:
                    key = x.reason.split(" [")[0]
                    key = "out of range" if "out of range" in key else key
                    coverage[key] = coverage.get(key, 0) + 1
                if d["hold"]:
                    coverage["hold events (HUN)"] = coverage.get("hold events (HUN)", 0) + 1
                if hun_m != gl_m or hun_rej != len(gl_rej) or d["outcome"] == "trap":
                    fails.append(f"{pol['name']} case {n} round {r + 1}: HUN {hun_m} rej={hun_rej} "
                                 f"out={d['outcome']} reasons={d['reject_reasons']} | guardlib {gl_m} "
                                 f"rej={[x.reason for x in gl_rej]} | trace {trace}")
                    break
                coverage["rounds compared"] = coverage.get("rounds compared", 0) + 1
        finally:
            lib.hun_session_close(h)
    return fails


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--lib", default=os.path.join(ROOT, "target", "release",
                                                  "hun_interp.dll" if os.name == "nt" else "libhun_interp.so"))
    ap.add_argument("--cases", type=int, default=200)
    ap.add_argument("--seed", type=int, default=1)
    a = ap.parse_args()
    lib = load_lib(a.lib)
    rng = random.Random(a.seed)
    coverage = {}
    all_fails = []
    tasks = sorted(glob.glob(os.path.join(ROOT, "measure", "hazard", "d2", "tasks", "*.json")))
    for f in tasks:
        with open(f, encoding="utf-8") as fh:
            t = json.load(fh)
        pol = P.from_d2_task(t)
        fails = run_policy(lib, pol, t["start"], a.cases, rng, coverage)
        print(f"{'OK  ' if not fails else 'DIFF'} {t['id']}: {a.cases} cases, {len(fails)} differ")
        all_fails += fails
    print("coverage:")
    for k in sorted(coverage):
        print(f"  {coverage[k]:7d}  {k}")
    for f in all_fails[:15]:
        print("DIFF", f)
    print(f"policies: {len(tasks)}, cases: {len(tasks) * a.cases}, differ: {len(all_fails)}")
    ok = not all_fails
    print("POLICY PARITY PASS" if ok else "POLICY PARITY FAIL")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
