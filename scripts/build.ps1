param(
    [string]$ProjectRoot = (Split-Path -Parent $PSScriptRoot)
)
$ErrorActionPreference = "Stop"

$mingwBin = Join-Path $ProjectRoot "third-party\mingw\mingw64\bin"
$env:PATH = "C:\Program Files\nodejs;$mingwBin;$env:USERPROFILE\.cargo\bin;" + $env:PATH

Push-Location $ProjectRoot
try {
    npm run build
    if ($LASTEXITCODE -ne 0) { throw "Frontend build failed" }

    Push-Location (Join-Path $ProjectRoot "src-tauri")
    try {
        cargo build --release --target x86_64-pc-windows-gnu --bin hopvorn --bin hopvorn-cli
        if ($LASTEXITCODE -ne 0) { throw "Cargo release build failed" }
    } finally {
        Pop-Location
    }
} finally {
    Pop-Location
}
Write-Host "Release binaries built cleanly."
