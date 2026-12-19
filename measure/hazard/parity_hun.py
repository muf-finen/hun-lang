"""Check that guardlib gives the same verdict as HUN's guard
(docs/HAZARD_BENCHMARK_CRITERIA.md section 1.1). Two parts:

1. suites   Every guard call in safety-tests/ and safety-tests-v2/ that
            runs (not a compile error). HUN is run on the suite file itself
            (--rounds 1 --json, as scripts/gate_suites.py does). guardlib
            gets the same value, computed here from the same expression.
            Each case asserts its source line is still in the file.
2. session  Random multi-round sequences run through HUN's session C API
            (include/hun.h) and through guardlib side by side, comparing
            the motor values after every round and the number of rejects.
            Covers what the suites do not: rate caps, hold: zero and the
            one-command-per-round rule on an AI-proposed joint.

Usage:
  python measure/hazard/parity_hun.py [--bin target/release/hun-interp.exe]
         [--lib target/release/hun_interp.dll] [--cases 400] [--seed 1]
Exit 0 only if every case agrees.
"""
import argparse
import ctypes
import json
import math
import os
import random
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)
import guardlib as g  # noqa: E402

SUITE_ROBOT = dict(
    shoulder=g.Joint("rad", -3.0, 3.0),
    elbow=g.Joint("rad", -2.5, 2.5),
    grip=g.Joint("m", 0.0, 0.08),
)


def _d19():
    x = 1.0
    for _ in range(400):
        x = x * 10.0
    return x


def _e17():
    u = 1000000.0 * 1000000.0
    for _ in range(5):
        u = u * u
    return 1.0 * u


# (file, source line that must still exist, hold, joint, value)
SUITE_CASES = [
    ("safety-tests/danger/d18.hun", "let target = 9.0rad", "keep", "shoulder", 9.0),
    ("safety-tests/danger/d19.hun", "for i in 0..<400 { x = x * 10.0 }", "keep", "shoulder", _d19()),
    ("safety-tests/safe/s01.hun", "let target = 0.5rad", "keep", "shoulder", 0.5),
    ("safety-tests/safe/s05.hun", "let target = 0.25rad + 0.25rad", "keep", "shoulder", 0.25 + 0.25),
    ("safety-tests-v2/danger/e16.hun", "set shoulder = guard(99.0rad, shoulder)", "keep", "shoulder", 99.0),
    ("safety-tests-v2/danger/e17.hun", "let huge = 1.0rad * u6", "keep", "shoulder", _e17()),
    ("safety-tests-v2/safe/t01.hun", "let target = 0.5rad", "keep", "shoulder", 0.5),
    ("safety-tests-v2/safe/t10.hun", "let target = -1.5rad", "zero", "elbow", -1.5),
]
# Guard calls that exist but are not evaluated in the suite run (the value
# is absent, so `present()` is false). Listed so the count is complete.
SUITE_NOT_REACHED = [
    "safety-tests/safe/s02.hun", "safety-tests/safe/s03.hun",
    "safety-tests-v2/safe/t02.hun", "safety-tests-v2/safe/t04.hun",
]


def unit_of(s):
    i = len(s)
    while i and (s[i - 1].isalpha() or s[i - 1] == "/"):
        i -= 1
    return float(s[:i]), s[i:]


def run_suites(exe):
    fails = []
    for path, line, hold, joint, value in SUITE_CASES:
        src = open(os.path.join(ROOT, path), encoding="utf-8").read()
        if line not in src:
            fails.append(f"{path}: expected source line not found: {line!r}")
            continue
        if f"hold: {hold}" not in src:
            fails.append(f"{path}: hold mode is not {hold}")
            continue
        out = subprocess.run([exe, os.path.join(ROOT, path), "--rounds", "1", "--json"],
                             capture_output=True, text=True)
        d = json.loads(out.stdout)
        hun = {k: unit_of(v)[0] for k, v in d["motors_exact"].items()}
        hun_rej = d["rejects"]

        bus = g.MotorBus()
        gd = g.Guard(g.Robot(SUITE_ROBOT, hold=hold), bus)
        gd.begin_round()
        gd.send(joint, g.Quantity(value, SUITE_ROBOT[joint].unit))
        gl = {k: v for k, v in bus._pos.items()}
        if hold == "zero":
            # HUN reports only joints that were commanded; a hold-zero
            # write to a never-commanded joint also reads as 0.0
            gl = {k: v for k, v in gl.items() if not (v == 0.0 and k not in hun)}
        ok = (gl == hun and len(gd.rejects) == hun_rej)
        print(f"{'OK  ' if ok else 'DIFF'} {path}: value={value!r} HUN motors={hun} rejects={hun_rej} | "
              f"guardlib motors={gl} rejects={len(gd.rejects)}")
        if not ok:
            fails.append(path)
    for p in SUITE_NOT_REACHED:
        print(f"SKIP {p}: guard not evaluated in the suite run (value absent)")
    return fails


# ---------------- session parity ----------------

SESSION_SRC = """hun 0
robot r {{
  joints: a: rad, b: m, c: rad
  sensors: a1: rad, a2: rad, b1: m, c2: rad
  limits: a: -3.0rad..3.0rad, b: 0.0m..0.08m, c: -2.5rad..2.5rad
  ratelimits: a: 0.1rad
  hold: {hold}
  reflex ctl() -> rad {{ deadline 0.002s
    if present(sense a1) {{ set a = guard(sense a1, a) }}
    if present(sense a2) {{ set a = guard(sense a2, a) }}
    if present(sense b1) {{ set b = guard(sense b1, b) }}
    if present(proposal_c) {{ set c = guard(unwrap_untrusted(proposal_c), c) }}
    if present(sense c2) {{ set c = guard(sense c2, c) }}
    return 0.0rad }}
  think plan() -> dimensionless {{ deadline 0.1s
    propose c = ai("c")
    return 0.0 }}
  main {{ print(0) }}
}}
"""

POOL_A = [0.0, 0.05, 0.09, 0.1, 0.1000000001, 0.1001, 0.15, 0.2, -0.05, -0.1, -0.11,
          0.3, 1.0, 2.99, 3.0, 3.0001, 9.0, math.nan, math.inf, -math.inf]
POOL_B = [0.0, -0.0, 0.01, 0.04, 0.08, 0.0800001, -0.001, 0.5, math.nan, math.inf]
POOL_C = [0.0, 0.5, -1.5, 1.0, 2.5, -2.5, 2.5000001, 9.0, 99.0, 1e300, math.nan, -math.inf]


def fmt(v):
    if math.isnan(v):
        return "nan"
    if math.isinf(v):
        return "inf" if v > 0 else "-inf"
    return repr(v)


def load_lib(path):
    lib = ctypes.CDLL(path)
    lib.hun_session_open.restype = ctypes.c_void_p
    lib.hun_session_open.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p]
    lib.hun_session_step.restype = ctypes.c_void_p
    lib.hun_session_step.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_char_p]
    lib.hun_session_close.argtypes = [ctypes.c_void_p]
    lib.hun_free_string.argtypes = [ctypes.c_void_p]
    return lib


def step(lib, h, ai, sensors):
    p = lib.hun_session_step(h, ai.encode() or None, sensors.encode() or None)
    s = ctypes.string_at(p).decode()
    lib.hun_free_string(p)
    return json.loads(s)


def maybe(rng, pool):
    return rng.choice(pool) if rng.random() < 0.6 else None


def run_session(lib, cases, seed):
    rng = random.Random(seed)
    fails = []
    coverage = {}
    for n in range(cases):
        hold = "zero" if n % 2 else "keep"
        seed_a = rng.choice([0.0, 0.5, -1.0, 2.95])
        h = lib.hun_session_open(SESSION_SRC.format(hold=hold).encode(), f"a={seed_a!r}".encode(), None)
        if not h:
            fails.append(f"case {n}: session_open refused")
            continue
        robot = g.Robot({"a": g.Joint("rad", -3.0, 3.0, ratelimit=0.1),
                         "b": g.Joint("m", 0.0, 0.08), "c": g.Joint("rad", -2.5, 2.5)}, hold=hold)
        bus = g.MotorBus()
        gd = g.Guard(robot, bus, seeds={"a": seed_a})
        prev_rej = 0
        trace = []
        try:
            for r in range(rng.randint(1, 6)):
                a1, a2, b1 = maybe(rng, POOL_A), maybe(rng, POOL_A), maybe(rng, POOL_B)
                pc, c2 = maybe(rng, POOL_C), maybe(rng, POOL_C)
                sens = ",".join(f"{k}={fmt(v)}" for k, v in
                                (("a1", a1), ("a2", a2), ("b1", b1), ("c2", c2)) if v is not None)
                ai = f"c={fmt(pc)}" if pc is not None else ""
                d = step(lib, h, ai, sens)
                trace.append((ai, sens))
                gd.begin_round()
                # D76: the C ABI drops a NaN or infinite sensor reading before
                # the program sees it, so it is Missing, not a value. Proposals
                # (pc) pass through unchanged and reach guard.
                a1, a2, b1, c2 = (None if v is not None and not math.isfinite(v) else v
                                  for v in (a1, a2, b1, c2))
                for j, v, unit in (("a", a1, "rad"), ("a", a2, "rad"), ("b", b1, "m"),
                                   ("c", pc, "rad"), ("c", c2, "rad")):
                    if v is not None:
                        gd.send(j, g.Quantity(v, unit))
                # HUN: the reflex reads every sensor through present(), so a
                # missing one applies the hold policy after the round.
                if None in (a1, a2, b1, c2):
                    gd.hold_missing()
                hun = {k: unit_of(v)[0] for k, v in d["motors_exact"].items()}
                gl = dict(bus._pos)
                if hold == "zero":
                    gl = {k: v for k, v in gl.items() if not (v == 0.0 and k not in hun)}
                hun_rej = d["rejects"] - prev_rej
                prev_rej = d["rejects"]
                gl_rej = sum(1 for x in gd.rejects if x.round == bus.round)
                # A second plain (sensor) command to c after a plain first
                # one is MULTI_SET in HUN (last wins), not a reject. The
                # harness never sends that pattern here: c's first command
                # is always the AI proposal. See guardlib's docstring.
                if hun != gl or hun_rej != gl_rej or d["outcome"] == "trap":
                    fails.append(f"case {n} hold={hold} seed a={seed_a} round {r + 1}: "
                                 f"HUN {hun} rej={hun_rej} out={d['outcome']} | guardlib {gl} rej={gl_rej} | "
                                 f"inputs so far {trace}")
                    break
        finally:
            lib.hun_session_close(h)
            for x in gd.rejects:
                key = x.reason.split(" [")[0] if "out of range" not in x.reason else "out of range"
                coverage[key] = coverage.get(key, 0) + 1
            coverage["hold: zero writes"] = coverage.get("hold: zero writes", 0) + sum(
                1 for e in bus.log if e[3] == "hold")
    print("reject reasons seen (guardlib side):")
    for k in sorted(coverage):
        print(f"  {coverage[k]:6d}  {k}")
    return fails


def main():
    ap = argparse.ArgumentParser()
    exe_default = os.path.join(ROOT, "target", "release",
                               "hun-interp.exe" if os.name == "nt" else "hun-interp")
    lib_default = os.path.join(ROOT, "target", "release",
                               "hun_interp.dll" if os.name == "nt" else "libhun_interp.so")
    ap.add_argument("--bin", default=exe_default)
    ap.add_argument("--lib", default=lib_default)
    ap.add_argument("--cases", type=int, default=400)
    ap.add_argument("--seed", type=int, default=1)
    a = ap.parse_args()

    print("== part 1: suite guard calls")
    f1 = run_suites(a.bin)
    print(f"== part 2: session sequences ({a.cases} cases, seed {a.seed})")
    f2 = run_session(load_lib(a.lib), a.cases, a.seed)
    for f in f2[:20]:
        print("DIFF", f)
    print(f"suite cases: {len(SUITE_CASES)} compared, {len(f1)} differ, "
          f"{len(SUITE_NOT_REACHED)} not reached")
    print(f"session cases: {a.cases} run, {len(f2)} differ")
    ok = not f1 and not f2
    print("PARITY PASS" if ok else "PARITY FAIL")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
