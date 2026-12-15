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
