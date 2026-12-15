@echo off
rem scripts\gate.cmd -- project gate (B59, owner-specified criteria).
rem
rem Sets CARGO_HOME/RUSTUP_HOME to the project-local toolchain dirs
rem (.cargo / .rustup in the repo root — never the user profile), then:
rem   1. cargo test            (library + binary unit tests)
rem   2. safety-tests/ + safety-tests-v2/ checked against expected/*.json
rem      outcome kind AND exit code per file:
rem        compile_error -> outcome compile_error, rc 2
rem        reject        -> outcome reject,        rc 3
rem        trap          -> outcome trap,          rc 4
rem        value         -> outcome ok,            rc 0
rem Exit 0 ONLY if every check passes; any failure exits non-zero and
rem prints the offending file. No fallback values anywhere: a missing
rem binary or a JSON parse failure is a gate failure, not a pass.
rem
rem Usage: scripts\gate.cmd            (from anywhere; paths are anchored)
rem D42: Cargo.lock must state the same hun-interp version as Cargo.toml
rem (tag v0.6.1 shipped a stale 0.4.4 lock). Checked by both this gate
rem and CI (package-version gate) so a bump cannot forget the lock.
setlocal EnableDelayedExpansion
set "ROOT=%~dp0.."
for %%I in ("%ROOT%") do set "ROOT=%%~fI"
pushd "%ROOT%" || exit /b 1

set "CARGO_HOME=%ROOT%\.cargo"
set "RUSTUP_HOME=%ROOT%\.rustup"
set "PATH=%CARGO_HOME%\bin;%PATH%"

where cargo >nul 2>&1
if errorlevel 1 (
  echo GATE FAIL: cargo not found under project CARGO_HOME %CARGO_HOME%\bin
  echo            run rustup with RUSTUP_HOME/CARGO_HOME pointing at .rustup/.cargo first.
  popd & exit /b 1
)
echo GATE: cargo =
cargo --version || (popd & exit /b 1)

echo === Cargo.lock version must match Cargo.toml (D42) ===
set "PY=.venv\Scripts\python.exe"
if not exist "%PY%" set "PY=python"
"%PY%" -c "import re,sys; t=open('Cargo.toml').read(); l=open('Cargo.lock').read(); tv=re.search(r'(?m)^version\s*=\s*.([0-9.]+).',t).group(1); e=re.search(r'hun-interp.\s*version\s*=\s*.([0-9.]+).',l,re.S); lv=e.group(1) if e else ''; print('Cargo.toml='+tv+' Cargo.lock hun-interp='+lv); sys.exit(0 if tv==lv else 1)"
if errorlevel 1 (
  echo GATE FAIL: Cargo.lock hun-interp version differs from Cargo.toml -- run cargo update -w and commit Cargo.lock
  popd & exit /b 1
)

echo === cargo test ===
cargo test
if errorlevel 1 (
  echo GATE FAIL: cargo test failed
  popd & exit /b 1
)

echo === build release binary for suite runs ===
cargo build --release
if errorlevel 1 (
  echo GATE FAIL: cargo build --release failed
  popd & exit /b 1
)
set "BIN=%ROOT%\target\release\hun-interp.exe"
if not exist "%BIN%" set "BIN=%ROOT%\target\release\hun-interp"
if not exist "%BIN%" (
  echo GATE FAIL: built binary not found at %BIN%
  popd & exit /b 1
)

echo === safety suites vs expected ===
set "PY=.venv\Scripts\python.exe"
if not exist "%PY%" set "PY=python"
"%PY%" scripts\gate_suites.py "%BIN%"
if errorlevel 1 (
  echo GATE FAIL: safety suite outcome/exit-code mismatch vs expected
  popd & exit /b 1
)

echo GATE PASS: cargo test + both safety suites match expected
popd
exit /b 0
