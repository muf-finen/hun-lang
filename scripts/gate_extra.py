#!/usr/bin/env python3
"""Extra version-consistency check shared by local gate, CI and release.

This is the single implementation of the D42/D43 Cargo.lock check:
the version of the ``hun-interp`` package in ``Cargo.lock`` must equal
the version in ``Cargo.toml``. Local ``scripts/gate_extra.cmd`` is a
thin wrapper around this file, and both GitHub workflows call it
directly -- one check, three entry points, no divergent copies.

It then runs scripts/check_docs.py (without --count-tests): the docs must
name the version in Cargo.toml, and README and the website must state the
same test count. CI's gate-linux job also runs check_docs.py with
--count-tests after the gate, to compare that count with cargo.

Exit 0: the versions match and the docs check passes. Exit 1: the
Cargo.lock version differs or cannot be parsed (fail-closed: a lock that
cannot be parsed is a stale lock), or check_docs.py failed, for example
because Cargo.toml was bumped and the docs still name the old version.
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
    print("gate_extra: Cargo.lock matches Cargo.toml")

    sys.path.insert(0, str(ROOT / "scripts"))
    import check_docs  # noqa: E402  (same directory, stdlib only)
    if check_docs.main([]) != 0:
        print("gate_extra FAIL: docs do not match the version or test count (see above)")
        return 1
    print("gate_extra PASS: Cargo.lock matches Cargo.toml and the docs match")
    return 0


if __name__ == "__main__":
    sys.exit(main())
