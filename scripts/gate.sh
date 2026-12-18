#!/usr/bin/env bash
# scripts/gate.sh -- the project gate for Linux/macOS (D56).
#
# Same checks, order and pass rule as the frozen scripts/gate.cmd
# (B59, owner-specified criteria), which runs on Windows only:
#   1. cargo test            (library + binary unit tests)
#   2. cargo build --release
#   3. safety-tests/ + safety-tests-v2/ checked against expected/*.json
#      (outcome kind AND exit code per file) by scripts/gate_suites.py,
#      the same checker gate.cmd calls.
# Exit 0 ONLY if every check passes; the first failure exits non-zero
# and names the step. No fallbacks: a missing binary or a checker error
# is a gate failure. This file adds no criteria and removes none; if it
# ever disagrees with gate.cmd, gate.cmd is the gate.
#
# Toolchain: like gate.cmd, uses the project-local .cargo/.rustup when
# they exist in the repo root; otherwise the cargo already on PATH
# (CI runners). It never touches the user's profile.
#
# Usage: scripts/gate.sh   (from anywhere; paths are anchored)
set -u
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT" || exit 1

if [ -x "$ROOT/.cargo/bin/cargo" ]; then
  export CARGO_HOME="$ROOT/.cargo" RUSTUP_HOME="$ROOT/.rustup"
  export PATH="$CARGO_HOME/bin:$PATH"
fi
if ! command -v cargo >/dev/null 2>&1; then
  echo "GATE FAIL: cargo not found (project .cargo/bin or PATH)"; exit 1
fi
echo "GATE: cargo = $(cargo --version)" || exit 1

echo "=== cargo test ==="
cargo test || { echo "GATE FAIL: cargo test failed"; exit 1; }

echo "=== build release binary for suite runs ==="
cargo build --release || { echo "GATE FAIL: cargo build --release failed"; exit 1; }
BIN="$ROOT/target/release/hun-interp"
[ -x "$BIN" ] || { echo "GATE FAIL: built binary not found at $BIN"; exit 1; }

echo "=== safety suites vs expected ==="
PY="$ROOT/.venv/bin/python"
[ -x "$PY" ] || PY="$(command -v python3 || command -v python)"
[ -n "$PY" ] || { echo "GATE FAIL: python not found"; exit 1; }
"$PY" scripts/gate_suites.py "$BIN" || { echo "GATE FAIL: safety suite outcome/exit-code mismatch vs expected"; exit 1; }

echo "GATE PASS: cargo test + both safety suites match expected"
exit 0
