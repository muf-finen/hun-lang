"""Seeded fuzz smoke for HUN lexer/parser/checker/interpreter.

Generates deterministic mutated inputs from all examples/*.hun +
safety-tests{,-v2}/*.hun seeds (byte flips, truncations, token swaps,
duplications, random insertions) and runs each through the CLI binary.
Pass condition: every run ends with a controlled exit code
{0,2,3,4,64,66} within the per-case timeout — never a panic/abort
signal (Rust panic rc=101, stack-overflow 0xC00000FD, timeout).

Deterministic: fixed seed, no network, no expected-output edits.
Usage: .venv\\Scripts\\python fuzz-smoke.py --cases 300 [--grammar N] [--min-ran N] [--exe PATH]
--grammar N adds N structure-aware cases (B79): programs built from the
SPEC grammar (random joints/limits/fns/if/for/sense/propose/ai/guarded_ok/
overruns with occasional unit/type lies) instead of byte mutations, so
deep checker/HIR paths are exercised. Any uncontrolled outcome is saved
under tmp-fuzz/crashes/ as a regression file (case number + seed in name).

The summary counts every case by outcome kind (ok, reject, trap,
compile_error, usage, unreadable). Cases that end in ok, reject or trap
"ran a program": the binary got past the checker and executed it.
--min-ran N fails the run when fewer than N cases (byte + grammar) ran a
program, so a smoke that only ever hits the lexer cannot pass silently.
--exe PATH picks the binary (default: target/release, then target/debug).
"""
import argparse, glob, os, random, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE_CANDIDATES = [
    os.path.join(ROOT, "target", "release", "hun-interp.exe"),
    os.path.join(ROOT, "target", "release", "hun-interp"),
    os.path.join(ROOT, "target", "debug", "hun-interp.exe"),
]
CONTROLLED_RC = {0, 2, 3, 4, 64, 66}
# Exit code -> outcome kind, as printed by `hun-interp --help`.
KIND = {0: "ok", 2: "compile_error", 3: "reject", 4: "trap", 64: "usage", 66: "unreadable"}
KIND_ORDER = ["ok", "reject", "trap", "compile_error", "usage", "unreadable"]
RAN_KINDS = ("ok", "reject", "trap")

def kind_counts(rc_stats):
    counts = {k: 0 for k in KIND_ORDER}
    for rc, n in rc_stats.items():
        k = KIND.get(rc, f"rc{rc}")
        counts[k] = counts.get(k, 0) + n
    return counts

def fmt_kinds(counts):
    return " ".join(f"{k}={n}" for k, n in counts.items())

def find_exe():
    for p in EXE_CANDIDATES:
        if os.path.exists(p):
            return p
    raise SystemExit("hun-interp not built; run: cargo build --release")

def load_seeds():
    seeds = []
    for pat in ["examples/*.hun", "safety-tests/*/*.hun", "safety-tests-v2/*/*.hun"]:
        for f in sorted(glob.glob(os.path.join(ROOT, pat))):
            seeds.append(open(f, "rb").read())
    assert seeds, "no seed files found"
    return seeds

def mutate(rng: random.Random, data: bytes) -> bytes:
    b = bytearray(data)
    if not b:
        return bytes(rng.randrange(256) for _ in range(rng.randrange(1, 64)))
    for _ in range(rng.randrange(1, 6)):
        op = rng.randrange(5)
        if op == 0 and b:  # byte flip
            i = rng.randrange(len(b)); b[i] = rng.randrange(256)
        elif op == 1 and b:  # truncate
            b = b[: rng.randrange(1, len(b) + 1)]
        elif op == 2:  # insert random bytes
            i = rng.randrange(len(b) + 1)
            b[i:i] = bytes(rng.randrange(256) for _ in range(rng.randrange(1, 16)))
        elif op == 3 and len(b) > 4:  # duplicate a slice
            i = rng.randrange(len(b)); j = min(len(b), i + rng.randrange(1, 32))
            k = rng.randrange(len(b) + 1); b[k:k] = b[i:j]
        elif op == 4 and b:  # delete a slice
            i = rng.randrange(len(b)); j = min(len(b), i + rng.randrange(1, 32))
            del b[i:j]
    return bytes(b)

def gen_structured(rng):
    units = ["rad", "m", "N", "s", "kg", "m/s", "rad/s", "m/s2", "rad/s2", "kg/s", "N/s", "J"]
    jn = rng.randrange(1, 4)
    joints = [f"j{k}" for k in range(jn)]
    ju = {j: rng.choice(units) for j in joints}
    sensors = []
    if rng.random() < 0.7:
        sensors = ["f0"]
    lines = ["hun 0", "robot r {"]
    lines.append("  joints: " + ", ".join(f"{j}: {ju[j]}" for j in joints))
    if sensors:
        lines.append("  sensors: f0: N")
    lims = []
    for j in joints:
        lo, hi = (-3.0, 3.0) if ju[j] != "m" else (0.0, 0.08)
        if ju[j] in ("m/s2", "rad/s2", "m/s", "rad/s"):
            lo, hi = (-10.0, 10.0)
        lims.append(f"{j}: {lo}{ju[j]}..{hi}{ju[j]}")
    lines.append("  limits: " + ", ".join(lims))
    if rng.random() < 0.3:
        j0 = joints[0]
        lines.append(f"  ratelimits: {j0}: 1.0{ju[j0]}")
    lie = rng.random() < 0.35
    def val(j):
        u = ju[j]
        v = rng.choice([0.0, 0.5, 9.9, -9.9])
        if lie and rng.random() < 0.5:
            u = rng.choice([x for x in units if x != u])
        return f"{v}{u}"
    body = []
    if sensors and rng.random() < 0.7:
        body.append("if present(sense f0) { if sense f0 > 8.0N { print(0.0) } else { print(1.0) } }")
    for j in joints:
        r = rng.random()
        if r < 0.35:
            body.append(f"set {j} = guard({val(j)}, {j})")
        elif r < 0.5:
            body.append(f"print({val(j)})")
    if rng.random() < 0.4:
        lo = rng.choice([0, 0, 1, 2])
        body.append(f"for i in {lo}..<3 {{ print(i) }}")
    if rng.random() < 0.25:
        body.append('print("x", 1.0, 2.0rad)')
    if rng.random() < 0.3:
        body.append(f"print(guarded_ok({joints[0]}))")
    if rng.random() < 0.3:
        body.append("print(overruns())")
    if rng.random() < 0.3:
        j0 = joints[0]
        body.append(f"if present(proposal_{j0}) {{ set {j0} = guard(unwrap_untrusted(proposal_{j0}), {j0}) }}")
    if rng.random() < 0.2:
        body.append("print(unknownvar_xyz)")
    joiner = "\n    "
    lines.append("  reflex c() -> dimensionless { deadline 0.002s")
    lines.append("    " + (joiner.join(body) if body else "print(0)"))
    lines.append("    return 0.0 }")
    lines.append("  think p() -> dimensionless { deadline 0.1s")
    if rng.random() < 0.5:
        lines.append(f'    propose {joints[0]} = ai("x")')
    else:
        lines.append("    print(0)")
    lines.append("    return 0.0 }")
    lines.append("  main { print(1) }")
    lines.append("}")
    return ("\n".join(lines) + "\n").encode()

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cases", type=int, default=300)
    ap.add_argument("--seed", type=int, default=20261212)
    ap.add_argument("--timeout", type=float, default=5.0)
    ap.add_argument("--grammar", type=int, default=0)
    ap.add_argument("--min-ran", type=int, default=0,
                    help="fail unless at least N cases ran a program (ok/reject/trap)")
    ap.add_argument("--exe", default=None, help="hun-interp binary to test")
    args = ap.parse_args()

    if args.exe:
        if not os.path.exists(args.exe):
            raise SystemExit(f"--exe not found: {args.exe}")
        exe = args.exe
    else:
        exe = find_exe()
    seeds = load_seeds()
    rng = random.Random(args.seed)
    tmp = os.path.join(ROOT, "tmp-fuzz")
    os.makedirs(tmp, exist_ok=True)
    path = os.path.join(tmp, "case.hun")

    bad = []
    stats = {}
    crash_dir = os.path.join(ROOT, "tmp-fuzz", "crashes")
    os.makedirs(crash_dir, exist_ok=True)
    def save_crash(tag, data):
        dest = os.path.join(crash_dir, f"{tag}-seed{args.seed}.hun")
        open(dest, "wb").write(data)
        return dest
    for case in range(args.cases):
        data = mutate(rng, rng.choice(seeds))
        tmp_path = path + ".tmp"
        open(tmp_path, "wb").write(data)
        os.replace(tmp_path, path)  # atomic: binary never sees a partial file
        try:
            p = subprocess.run([exe, path], capture_output=True, timeout=args.timeout)
            rc = p.returncode
        except subprocess.TimeoutExpired:
            bad.append((case, "TIMEOUT", save_crash(f"byte-c{case}", data)))
            continue
        stats[rc] = stats.get(rc, 0) + 1
        if rc not in CONTROLLED_RC:
            bad.append((case, f"rc={rc} stderr={p.stderr[:160]!r}", save_crash(f"byte-c{case}", data)))

    # B79 grammar-aware cases: structured programs, same controlled-rc rule.
    gstats = {}
    for gcase in range(args.grammar):
        data = gen_structured(rng)
        open(path, "wb").write(data)
        try:
            p = subprocess.run([exe, path], capture_output=True, timeout=args.timeout)
            rc = p.returncode
        except subprocess.TimeoutExpired:
            bad.append((f"g{gcase}", "TIMEOUT", save_crash(f"grammar-g{gcase}", data)))
            continue
        gstats[rc] = gstats.get(rc, 0) + 1
        if rc not in CONTROLLED_RC:
            bad.append((f"g{gcase}", f"rc={rc} stderr={p.stderr[:160]!r}", save_crash(f"grammar-g{gcase}", data)))
    print(f"cases={args.cases} seed={args.seed} rc_distribution={dict(sorted(stats.items()))}")
    byte_kinds = kind_counts(stats)
    print(f"byte outcomes: {fmt_kinds(byte_kinds)}")
    grammar_kinds = kind_counts(gstats)
    if args.grammar:
        print(f"grammar_cases={args.grammar} rc_distribution={dict(sorted(gstats.items()))}")
        print(f"grammar outcomes: {fmt_kinds(grammar_kinds)}")
    ran = sum(byte_kinds[k] + grammar_kinds[k] for k in RAN_KINDS)
    total = args.cases + args.grammar
    print(f"ran a program (ok/reject/trap): {ran} of {total} cases")
    failed = False
    if bad:
        for case, why, saved in bad[:10]:
            print(f"BAD case={case} {why} saved={saved}")
        print(f"FUZZ SMOKE FAIL: {len(bad)} uncontrolled outcomes")
        failed = True
    if ran < args.min_ran:
        print(f"FUZZ SMOKE FAIL: only {ran} cases ran a program, --min-ran {args.min_ran} required")
        failed = True
    if failed:
        sys.exit(1)
    print("FUZZ SMOKE OK (all outcomes controlled)")

if __name__ == "__main__":
    main()
