param(
    [string]$ProjectRoot = (Split-Path -Parent $PSScriptRoot)
)
$ErrorActionPreference = "Stop"

$mingwBin = Join-Path $ProjectRoot "third-party\mingw\mingw64\bin"
$env:PATH = "$mingwBin;$env:USERPROFILE\.cargo\bin;" + $env:PATH

Push-Location (Join-Path $ProjectRoot "src-tauri")
try {
    cargo test --target x86_64-pc-windows-gnu
    if ($LASTEXITCODE -ne 0) { throw "Cargo unit tests failed" }

    cargo run --target x86_64-pc-windows-gnu --bin hopvorn-cli -- diagnostics
    if ($LASTEXITCODE -ne 0) { throw "CLI diagnostics failed" }

    cargo run --target x86_64-pc-windows-gnu --bin hopvorn-cli -- list-servers
    if ($LASTEXITCODE -ne 0) { throw "CLI list-servers failed" }
} finally {
    Pop-Location
}
Write-Host "All automated unit & discovery tests passed."
