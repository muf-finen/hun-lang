# Install HUN (interpreter only) into a user-local folder.
# - No admin rights, no PATH changes, no registry writes.
# - Copies hun-interp.exe (+ examples) into %LOCALAPPDATA%\Programs\HUN
#   (override with -Dest). Idempotent: safe to re-run.
param(
    [string]$Dest = "$env:LOCALAPPDATA\Programs\HUN",
    [switch]$Force
)
$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

$root = Split-Path -Parent $PSScriptRoot
$exeSrc = Join-Path $root "target\release\hun-interp.exe"
if (-not (Test-Path $exeSrc)) {
    Write-Error "hun-interp.exe not found under target\release\. Build first: cargo build --release"
}

New-Item -ItemType Directory -Force -Path $Dest | Out-Null
Copy-Item $exeSrc (Join-Path $Dest "hun-interp.exe") -Force
$exDir = Join-Path $Dest "examples"
New-Item -ItemType Directory -Force -Path $exDir | Out-Null
Get-ChildItem (Join-Path $root "examples\*.hun") | ForEach-Object {
    Copy-Item $_.FullName (Join-Path $exDir $_.Name) -Force
}

$installed = Join-Path $Dest "hun-interp.exe"
& $installed (Join-Path $exDir "hello.hun") | Out-Host
if ($LASTEXITCODE -ne 0) { Write-Error "installed binary failed its hello.hun smoke test (rc=$LASTEXITCODE)" }

Write-Host "Installed: $installed"
Write-Host "Run:  & `"$installed`" examples\pick.hun --rounds 1 --ai shoulder=0.5"
Write-Host "NOTE: PATH was NOT modified. Add $Dest to PATH yourself if you want bare 'hun-interp'."
exit 0
