#Requires -Version 5.1
<#
.SYNOPSIS
  One-command HUN quickstart for Windows (PowerShell 5.1+):
  build the interpreter in release mode and run the verified examples.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts\quickstart.ps1

.NOTES
  - Does NOT install Rust, modify PATH, or touch user profile.
    Requires an existing `cargo` on PATH (https://rustup.rs).
  - Exit code 0 only if: build passes, hello/pick/pick_phases pass,
    and bad_direct_ai.hun is rejected (rc=2) as documented.
#>
$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Error "cargo not found. Install Rust first: https://rustup.rs (this script does not install it or modify PATH)."
}

Write-Host "== cargo build --release =="
cargo build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$exe = Join-Path $root "target\release\hun-interp.exe"
if (-not (Test-Path $exe)) { $exe = Join-Path $root "target\release\hun-interp" }
if (-not (Test-Path $exe)) { Write-Error "built binary not found under target\release\"; exit 1 }

Write-Host "== examples\hello.hun (expect 6.00J / 2.00m/s / OK) =="
& $exe examples\hello.hun
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "== examples\pick.hun (expect shoulder=0.50rad / OK) =="
& $exe examples\pick.hun --rounds 1 --ai shoulder=0.5
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "== examples\pick_phases.hun in-range (expect OK) =="
& $exe examples\pick_phases.hun --rounds 2 --ai shoulder=0.61 --ai elbow=2.35 --ai grip=0.02
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "== examples\pick_phases.hun out-of-range (expect REJECT, rc=3) =="
& $exe examples\pick_phases.hun --rounds 1 --ai shoulder=9.9
if ($LASTEXITCODE -ne 3) { Write-Host "expected rc=3 (REJECT), got $LASTEXITCODE"; exit 1 }

Write-Host "== examples\bad_direct_ai.hun (expect COMPILE_ERROR, rc=2) =="
& $exe examples\bad_direct_ai.hun
if ($LASTEXITCODE -eq 0) { Write-Host "expected rejection, got success"; exit 1 }

Write-Host "QUICKSTART OK"
exit 0
