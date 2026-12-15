@echo off
rem scripts\preflight.cmd -- frozen-file guard (D43.3, owner item-1c).
rem
rem Runs BEFORE any commit. Compares the frozen path list against
rem git diff HEAD: if a frozen file differs from HEAD this exits
rem non-zero and prints the offenders -- the commit must stop.
rem It never edits anything.
rem
rem Frozen set, owner-defined, AGENTS.md quote: Existing tests,
rem expected outputs and gate files are frozen:
rem   scripts\gate.cmd            the gate itself
rem   safety-tests\**  safety-tests-v2\**   frozen suites + expected
rem   tests\**                      existing test sources
rem New files are never frozen by listing them here; unfreezing needs
rem an owner decision in DECISIONS.md and a list edit there.
rem ROADMAP, KNOWN_ISSUES and DECISIONS are living docs, NOT frozen.
rem
rem Usage: scripts\preflight.cmd   paths are anchored, run anywhere
rem Exit 0 = no frozen path differs from HEAD. Exit 1 = frozen drift.

setlocal EnableDelayedExpansion
set "ROOT=%~dp0.."
for %%I in ("!ROOT!") do set "ROOT=%%~fI"
pushd "!ROOT!" || exit /b 1

for /f "delims=" %%F in ('git diff --name-only HEAD -- scripts/gate.cmd safety-tests safety-tests-v2 tests') do echo FROZEN-DRIFT: %%F

git diff --quiet HEAD -- scripts/gate.cmd safety-tests safety-tests-v2 tests
if errorlevel 1 goto drift
echo PREFLIGHT OK: no frozen path differs from HEAD
popd
exit /b 0

:drift
echo PREFLIGHT FAIL: frozen path above differs from HEAD. Restore it exactly before committing.
popd
exit /b 1
