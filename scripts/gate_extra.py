#!/usr/bin/env python3
"""Extra version-consistency check shared by local gate, CI and release.

This is the single implementation of the D42/D43 Cargo.lock check:
the version of the ``hun-interp`` package in ``Cargo.lock`` must equal
the version in ``Cargo.toml``. Local ``scripts/gate_extra.cmd`` is a
thin wrapper around this file, and both GitHub workflows call it
directly -- one check, three entry points, no divergent copies.

Exit 0: versions match. Exit 1: mismatch or unparseable inputs
(fail-closed: a lock that cannot be parsed is a stale lock).
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TOML = ROOT / "Cargo.toml"
LOCK = ROOT / "Cargo.lock"


def main() -> int:
    try:
        toml = TOML.read_text(encoding="utf-8")
        lock = LOCK.read_text(encoding="utf-8")
    except OSError as exc:
        print(f"gate_extra: cannot read inputs: {exc}")
        return 1

    m_toml = re.search(r'(?m)^version\s*=\s*"([^"]+)"', toml)
    m_lock = re.search(r'name\s*=\s*"hun-interp"\s+version\s*=\s*"([^"]+)"', lock)
    if not m_toml or not m_lock:
        print("gate_extra: cannot parse hun-interp version from Cargo.toml/Cargo.lock")
        return 1

    tv, lv = m_toml.group(1), m_lock.group(1)
    print(f"Cargo.toml={tv} Cargo.lock hun-interp={lv}")
    if tv != lv:
        print("gate_extra FAIL: Cargo.lock stale -- run `cargo update -w` and commit Cargo.lock")
        return 1
    print("gate_extra PASS: Cargo.lock matches Cargo.toml")
    return 0


if __name__ == "__main__":
    sys.exit(main())
