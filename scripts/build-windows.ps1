$ErrorActionPreference = "Stop"
Set-Location (Split-Path $PSScriptRoot -Parent)

$npm = Get-Command npm.cmd -ErrorAction SilentlyContinue
if (-not $npm) {
    throw "npm.cmd not found. Install Node.js and add it to PATH."
}

& npm.cmd install
npx tauri build --bundles nsis

New-Item -ItemType Directory -Force -Path release | Out-Null
$exe = Join-Path $PWD "src-tauri\target\release\port-killer.exe"
if (Test-Path $exe) {
    Copy-Item $exe release\ -Force
}
Get-ChildItem "src-tauri\target\release\bundle\nsis\*.exe" -ErrorAction SilentlyContinue |
    Copy-Item -Destination release\ -Force

Write-Host ""
Write-Host "Artifacts:"
Get-ChildItem release | Format-Table Name, Length, LastWriteTime
