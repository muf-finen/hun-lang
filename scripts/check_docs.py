#!/usr/bin/env python3
"""Check that the published docs state the current version and test count.

Run by scripts/gate_extra.py (version checks) and by CI after the gate
(with --count-tests). It reads files only; with --count-tests it also runs
`cargo test -- --list`, which builds the tests but does not run them.

Checks:
  1. The newest released CHANGELOG heading equals Cargo.toml's version.
  2. README, the website (docs/index.html), ROADMAP, KNOWN_ISSUES and
     SAFETY_CONTRACT name that version in their status lines.
  3. README and the website state the same test count.
  4. With --count-tests: cargo lists at least that many tests, so the docs
     never claim tests that do not exist. Tests added between releases
     only print a note; the release PR updates the count.
  5. With --count-tests --exact (release step, docs/RELEASING.md): the
     count equals the number of tests cargo runs. Ignored tests are not
     counted, and the count is the one on Linux, where CI runs it.

Exit 0: all checks pass. Exit 1: a check failed or an input is missing
(fail-closed). Each failure names the file and what to change.
"""
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# (file, regex with one group capturing the version, what to change)
VERSION_SITES = [
    ("README.md", r"\| Test suite \| \d+ tests pass at v(\d+\.\d+\.\d+)",
     "README Evidence table, 'Test suite' row"),
    ("docs/index.html", r'class="release"[^>]*><b>v(\d+\.\d+\.\d+)</b>',
     "website release badge"),
    ("docs/index.html", r"<td>Test suite</td><td>\d+ tests pass at v(\d+\.\d+\.\d+)",
     "website evidence table, 'Test suite' row"),
    ("ROADMAP.md", r"(?m)^Updated \d{4}-\d{2}-\d{2} \(v(\d+\.\d+\.\d+)\)",
     "ROADMAP 'Updated' line"),
    ("KNOWN_ISSUES.md", r"(?m)^Updated \d{4}-\d{2}-\d{2} \(v(\d+\.\d+\.\d+)\)",
     "KNOWN_ISSUES 'Updated' line"),
    ("SAFETY_CONTRACT.md", r"(?m)^Checked against v(\d+\.\d+\.\d+)\.",
     "SAFETY_CONTRACT 'Checked against' line"),
]

COUNT_SITES = [
    ("README.md", r"\| Test suite \| (\d+) tests pass at v"),
    ("docs/index.html", r"<td>Test suite</td><td>(\d+) tests pass at v"),
]


def read(rel):
    try:
        return (ROOT / rel).read_text(encoding="utf-8")
    except OSError as exc:
        print(f"check_docs FAIL: cannot read {rel}: {exc}")
        return None


def _listed(extra):
    """Count `name: test` lines from `cargo test -- --list` plus `extra`."""
    try:
        out = subprocess.run(
            ["cargo", "test", "--quiet", "--", "--list", *extra],
            cwd=ROOT, capture_output=True, text=True, check=True,
        ).stdout
    except OSError as exc:
        print(f"check_docs FAIL: cannot run cargo: {exc}")
        return None
    except subprocess.CalledProcessError as exc:
        print(f"check_docs FAIL: `cargo test -- --list` failed (exit {exc.returncode})")
        for stream in (exc.stdout, exc.stderr):
            if stream:
                print(stream.rstrip()[-4000:])
        return None
    return sum(1 for line in out.splitlines() if line.endswith(": test"))


def cargo_test_count():
    """Number of tests (unit, integration, doctest) that `cargo test` runs:
    the listed tests minus the `#[ignore]` ones, which do not run. Tests
    behind `#[cfg(...)]` make the count depend on the OS; the documented
    count is the Linux one, as CI runs this check on Linux."""
    total = _listed([])
    ignored = _listed(["--ignored"])
    if total is None or ignored is None:
        return None
    return total - ignored


def main(argv):
    count_tests = "--count-tests" in argv
    exact = "--exact" in argv
    ok = True

    toml = read("Cargo.toml")
    changelog = read("CHANGELOG.md")
    if toml is None or changelog is None:
        return 1
    m = re.search(r'(?m)^version\s*=\s*"([^"]+)"', toml)
    c = re.search(r"(?m)^## \[(\d+\.\d+\.\d+)\]", changelog)
    if not m or not c:
        print("check_docs FAIL: cannot parse the version from Cargo.toml or CHANGELOG.md")
        return 1
    version = m.group(1)
    print(f"check_docs: Cargo.toml version {version}")
    if c.group(1) != version:
        print(f"check_docs FAIL: newest released CHANGELOG heading is {c.group(1)}, "
              f"Cargo.toml says {version}")
        ok = False

    for rel, pattern, where in VERSION_SITES:
        text = read(rel)
        if text is None:
            return 1
        found = re.search(pattern, text)
        if not found:
            print(f"check_docs FAIL: {rel}: {where} not found (expected v{version})")
            ok = False
        elif found.group(1) != version:
            print(f"check_docs FAIL: {rel}: {where} says v{found.group(1)}, expected v{version}")
            ok = False

    counts = {}
    for rel, pattern in COUNT_SITES:
        text = read(rel)
        if text is None:
            return 1
        found = re.search(pattern, text)
        if not found:
            print(f"check_docs FAIL: {rel}: test count not found")
            ok = False
        else:
            counts[rel] = int(found.group(1))
    if len(set(counts.values())) > 1:
        print(f"check_docs FAIL: test counts differ: {counts}")
        ok = False

    if count_tests and counts:
        listed = cargo_test_count()
        if listed is None:
            return 1
        stated = next(iter(counts.values()))
        print(f"check_docs: cargo lists {listed} tests, docs state {stated}")
        if listed < stated:
            print("check_docs FAIL: the docs claim more tests than exist; "
                  "fix the test count in README.md and docs/index.html")
            ok = False
        elif listed != stated and exact:
            print("check_docs FAIL: update the test count in README.md and docs/index.html")
            ok = False
        elif listed != stated:
            print(f"check_docs note: {listed - stated} test(s) added since the docs were "
                  "updated; the release PR updates the count (docs/RELEASING.md)")

    print("check_docs PASS" if ok else "check_docs FAIL")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
