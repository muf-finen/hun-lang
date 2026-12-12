"""Seeded fuzz smoke for HUN lexer/parser/checker/interpreter.

Generates deterministic mutated inputs from all examples/*.hun +
safety-tests{,-v2}/*.hun seeds (byte flips, truncations, token swaps,
duplications, random insertions) and runs each through the CLI binary.
Pass condition: every run ends with a controlled exit code
{0,2,3,4,64,66} within the per-case timeout — never a panic/abort
signal (Rust panic rc=101, stack-overflow 0xC00000FD, timeout).

Deterministic: fixed seed, no network, no expected-output edits.
Usage: .venv\\Scripts\\python fuzz-smoke.py --cases 300
"""
import argparse, glob, os, random, subprocess, sys

ROOT = os.path.dirname(os.path.abspath(__file__))
EXE_CANDIDATES = [
    os.path.join(ROOT, "target", "release", "hun-interp.exe"),
    os.path.join(ROOT, "target", "release", "hun-interp"),
    os.path.join(ROOT, "target", "debug", "hun-interp.exe"),
]
CONTROLLED_RC = {0, 2, 3, 4, 64, 66}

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

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cases", type=int, default=300)
    ap.add_argument("--seed", type=int, default=20261212)
    ap.add_argument("--timeout", type=float, default=5.0)
    args = ap.parse_args()

    exe = find_exe()
    seeds = load_seeds()
    rng = random.Random(args.seed)
    tmp = os.path.join(ROOT, "tmp-fuzz")
    os.makedirs(tmp, exist_ok=True)
    path = os.path.join(tmp, "case.hun")

    bad = []
    stats = {}
    for case in range(args.cases):
        data = mutate(rng, rng.choice(seeds))
        tmp_path = path + ".tmp"
        open(tmp_path, "wb").write(data)
        os.replace(tmp_path, path)  # atomic: binary never sees a partial file
        try:
            p = subprocess.run([exe, path], capture_output=True, timeout=args.timeout)
            rc = p.returncode
        except subprocess.TimeoutExpired:
            bad.append((case, "TIMEOUT", data[:80]))
            continue
        stats[rc] = stats.get(rc, 0) + 1
        if rc not in CONTROLLED_RC:
            bad.append((case, f"rc={rc} stderr={p.stderr[:160]!r}", data[:80]))

    print(f"cases={args.cases} seed={args.seed} rc_distribution={dict(sorted(stats.items()))}")
    if bad:
        for case, why, head in bad[:10]:
            print(f"BAD case={case} {why} head={head!r}")
        print(f"FUZZ SMOKE FAIL: {len(bad)} uncontrolled outcomes")
        sys.exit(1)
    print("FUZZ SMOKE OK (all outcomes controlled)")

if __name__ == "__main__":
    main()
