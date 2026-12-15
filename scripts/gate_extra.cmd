@echo off
rem scripts\gate_extra.cmd -- extra local checks NOT in the frozen gate
rem (D43.2). scripts\gate.cmd is frozen (owner rule): the Cargo.lock
rem version check lives in scripts\gate_extra.py instead, and this
rem .cmd is only a launcher for it. CI (safety-gates) and the release
rem workflow call gate_extra.py directly -- one implementation,
rem three entry points, no divergent copies.
rem
rem Checks:
rem   1. Cargo.lock "hun-interp" version == Cargo.toml version (D42.3)
rem
rem Usage: scripts\gate_extra.cmd   (from anywhere; paths are anchored)
rem Exit 0 = all checks pass. Exit 1 = a check failed (stale lock etc).

setlocal EnableDelayedExpansion
set "ROOT=%~dp0.."
for %%I in ("!ROOT!") do set "ROOT=%%~fI"
pushd "!ROOT!" || exit /b 1

set "PY=.venv\Scripts\python.exe"
if not exist "!PY!" set "PY=python"

echo === Cargo.lock version must match Cargo.toml (D43.2) ===
"!PY!" scripts\gate_extra.py
if errorlevel 1 (
  echo GATE_EXTRA FAIL: see above
  popd & exit /b 1
)
echo GATE_EXTRA PASS: Cargo.lock matches Cargo.toml
popd
exit /b 0
