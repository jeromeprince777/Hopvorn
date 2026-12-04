param(
    [string]$ProjectRoot = (Split-Path -Parent (Split-Path -Parent $PSScriptRoot))
)
$ErrorActionPreference = "Stop"

$mingwBin = Join-Path $ProjectRoot "third-party\mingw\mingw64\bin"
$env:PATH = "$mingwBin;$env:USERPROFILE\.cargo\bin;" + $env:PATH

Write-Host "=== 1. Cargo Unit Tests ==="
Push-Location (Join-Path $ProjectRoot "src-tauri")
try {
    cargo test --target x86_64-pc-windows-gnu
    if ($LASTEXITCODE -ne 0) { throw "Cargo unit tests failed" }

    Write-Host "=== 2. CLI Diagnostics ==="
    cargo run --target x86_64-pc-windows-gnu --bin hopvorn-cli -- diagnostics
    if ($LASTEXITCODE -ne 0) { throw "CLI diagnostics failed" }

    Write-Host "=== 3. CLI Live VPN Gate Server Discovery + UDP/TCP Reachability Probe ==="
    cargo run --target x86_64-pc-windows-gnu --bin hopvorn-cli -- list-servers
    if ($LASTEXITCODE -ne 0) { throw "CLI list-servers failed" }
} finally {
    Pop-Location
}
