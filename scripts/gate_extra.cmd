@echo off
rem scripts\gate_extra.cmd -- extra local checks NOT in the frozen gate
rem (D43.2). scripts\gate.cmd is frozen (owner rule): the Cargo.lock
rem version check lives HERE instead so it can evolve without touching
rem the frozen file. CI (safety-gates) and the release workflow call
rem the same check; this script is the local mirror of it.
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
"!PY!" -c "import re,sys; t=open('Cargo.toml').read(); l=open('Cargo.lock').read(); tv=re.search(r'(?m)^version\s*=\s*.([0-9.]+).',t).group(1); e=re.search(r'hun-interp.\s*version\s*=\s*.([0-9.]+).',l,re.S); lv=e.group(1) if e else ''; print('Cargo.toml='+tv+' Cargo.lock hun-interp='+lv); sys.exit(0 if tv==lv else 1)"
if errorlevel 1 (
  echo GATE_EXTRA FAIL: Cargo.lock hun-interp version differs from Cargo.toml -- run cargo update -w and commit Cargo.lock
  popd & exit /b 1
)
echo GATE_EXTRA PASS: Cargo.lock matches Cargo.toml
popd
exit /b 0
