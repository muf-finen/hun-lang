#!/usr/bin/env bash
# scripts/preflight.sh -- frozen-file guard for Linux/macOS (D56).
# Same frozen set and rule as scripts/preflight.cmd (D43.3): exit 1 and
# list the offenders if any frozen path differs from HEAD; never edits.
#   scripts/gate.cmd, safety-tests/**, safety-tests-v2/**, tests/**
# Usage: scripts/preflight.sh   (run before every commit)
set -u
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT" || exit 1
FROZEN="scripts/gate.cmd safety-tests safety-tests-v2 tests"
drift="$(git diff --name-only HEAD -- $FROZEN)"
if [ -n "$drift" ]; then
  echo "$drift" | sed 's/^/FROZEN-DRIFT: /'
  echo "PREFLIGHT FAIL: a frozen path differs from HEAD (owner decision needed)"
  exit 1
fi
echo "PREFLIGHT OK: no frozen path differs from HEAD"
