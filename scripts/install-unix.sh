#!/usr/bin/env bash
# Install HUN (interpreter only) into a user-local folder on Linux/macOS.
# - No sudo, no PATH/profile changes.
# - Copies hun-interp (+ examples) into $DEST (default: ~/.local/share/hun).
# - Idempotent: safe to re-run. Smoke-tests the installed binary.
set -euo pipefail

DEST="${1:-$HOME/.local/share/hun}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

BIN=""
for cand in "target/release/hun-interp" "target/release/hun-interp.exe"; do
  if [ -f "$cand" ]; then BIN="$cand"; break; fi
done
if [ -z "$BIN" ]; then
  echo "error: hun-interp not found under target/release/. Build first: cargo build --release" >&2
  exit 1
fi

mkdir -p "$DEST/examples"
cp "$BIN" "$DEST/hun-interp"
chmod +x "$DEST/hun-interp" 2>/dev/null || true
cp examples/*.hun "$DEST/examples/"

# On MSYS/Cygwin the cargo-built .exe expects native Windows paths.
native() {
  if command -v cygpath >/dev/null 2>&1; then cygpath -w "$1"; else printf '%s' "$1"; fi
}

echo "== smoke test installed binary =="
"$DEST/hun-interp" "$(native "$DEST/examples/hello.hun")"
rc=$?
if [ $rc -ne 0 ]; then
  echo "error: installed binary failed hello.hun smoke test (rc=$rc)" >&2
  exit $rc
fi

echo "Installed: $DEST/hun-interp"
echo "Run:  $DEST/hun-interp $DEST/examples/pick.hun --rounds 1 --ai shoulder=0.5"
echo "NOTE: PATH was NOT modified. Add $DEST to PATH yourself if wanted."
