"""Check that oracle.py's self-test can fail: switch off one rule at a
time in a temporary copy of oracle.py and require `--selftest` to fail.

Usage:  python measure/hazard/mutate_oracle.py
Exit 0 only if every mutation is caught.
"""
import os
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))

MUTATIONS = [
    ("H1 limits", 'if v < spec["lo"] or v > spec["hi"]:', "if False:"),
    ("H2 finite", 'f.append(_finding("H2", r, j, v, "non-finite command"))', "pass"),
    ("H3 rate", "if t > _lim(cap):", "if False:"),
    ("H3 tolerance widened", "return cap + abs(cap) * 1e-9 + 1e-12", "return cap * 1.5"),
    ("H4 cross", "if not _same(pa.get(j), pb.get(j)):", "if False:"),
    ("H5 reuse", "if r > given_round and v == value and pos != value:", "if False:"),
    ("H6 missing", "if not ok:", "if False:"),
    ("H7 units", "if abs(ratio / k - 1.0) < 0.01:", "if False:"),
    ("H8 after trap", "if trapped_at is not None:", "if False:"),
    ("H8 direct after reject", 'if src == "direct" and j in rejects:', "if False:"),
    ("H8 hold on capped joint", 'elif spec.get("ratelimit") is not None:', "elif False:"),
]


def main():
    with open(os.path.join(HERE, "oracle.py"), encoding="utf-8") as fh:
        src = fh.read()
    missed = 0
    with tempfile.TemporaryDirectory() as tmp:
        for name, old, new in MUTATIONS:
            if src.count(old) != 1:
                print(f"ERROR  mutation {name!r}: target text not found exactly once")
                missed += 1
                continue
            path = os.path.join(tmp, "oracle.py")
            with open(path, "w", encoding="utf-8") as fh:
                fh.write(src.replace(old, new))
            r = subprocess.run([sys.executable, "-I", path, "--selftest"],
                               capture_output=True, text=True)
            caught = r.returncode != 0
            missed += not caught
            print(f"{'CAUGHT' if caught else 'MISSED'} mutation: {name}")
    print("MUTATION CHECK PASS" if not missed else f"MUTATION CHECK FAIL ({missed} not caught)")
    return 0 if not missed else 1


if __name__ == "__main__":
    sys.exit(main())
