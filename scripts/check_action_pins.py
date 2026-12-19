#!/usr/bin/env python3
"""Fail if any `uses:` in .github/workflows/*.yml is not pinned to a commit SHA.

Allowed: `owner/repo[/path]@<40 lowercase hex>` and local actions (`./...`).
Standard library only. Usage: python scripts/check_action_pins.py [workflows_dir]
"""
import re
import sys
from pathlib import Path

USES = re.compile(r"^\s*(?:-\s+)?uses:\s*(?P<ref>[^\s#]+)")
PINNED = re.compile(r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+(?:/[A-Za-z0-9_./-]+)?@[0-9a-f]{40}$")


def main() -> int:
    root = Path(sys.argv[1] if len(sys.argv) > 1 else ".github/workflows")
    files = sorted(root.glob("*.yml")) + sorted(root.glob("*.yaml"))
    if not files:
        print(f"check_action_pins: no workflow files under {root}", file=sys.stderr)
        return 1
    bad = 0
    total = 0
    for f in files:
        for n, line in enumerate(f.read_text(encoding="utf-8").splitlines(), 1):
            m = USES.match(line)
            if not m:
                continue
            ref = m.group("ref").strip("'\"")
            total += 1
            if ref.startswith("./") or PINNED.match(ref):
                continue
            bad += 1
            print(f"{f.as_posix()}:{n}: not pinned to a 40-hex commit SHA: {ref}")
    if bad:
        print(f"check_action_pins: FAIL ({bad} of {total} uses: unpinned)")
        return 1
    print(f"check_action_pins: OK ({total} uses: pinned)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
