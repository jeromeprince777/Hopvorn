param(
    [string]$ProjectRoot = (Split-Path -Parent $PSScriptRoot)
)
$ErrorActionPreference = "Stop"

$mingwBin = Join-Path $ProjectRoot "third-party\mingw\mingw64\bin"
$env:PATH = "C:\Program Files\nodejs;$mingwBin;$env:USERPROFILE\.cargo\bin;" + $env:PATH

$releasesDir = Join-Path $ProjectRoot "releases"
New-Item -ItemType Directory -Force -Path $releasesDir | Out-Null

Push-Location $ProjectRoot
try {
    npm run build
    if ($LASTEXITCODE -ne 0) { throw "Frontend build failed" }

    # Build Tauri desktop bundle (executable + NSIS setup installer)
    & (Join-Path $ProjectRoot "node_modules\.bin\tauri.cmd") build --target x86_64-pc-windows-gnu
    if ($LASTEXITCODE -ne 0) { throw "Tauri build failed" }

    Push-Location (Join-Path $ProjectRoot "src-tauri")
    try {
        cargo build --release --target x86_64-pc-windows-gnu --bin hopvorn-cli
        if ($LASTEXITCODE -ne 0) { throw "CLI release build failed" }
    } finally {
        Pop-Location
    }

    $targetRelease = Join-Path $ProjectRoot "src-tauri\target\x86_64-pc-windows-gnu\release"
    Copy-Item (Join-Path $targetRelease "hopvorn.exe") (Join-Path $releasesDir "Hopvorn-win-x64.exe") -Force
    Copy-Item (Join-Path $targetRelease "hopvorn-cli.exe") (Join-Path $releasesDir "hopvorn-cli-win-x64.exe") -Force
    if (Test-Path (Join-Path $targetRelease "WebView2Loader.dll")) {
        Copy-Item (Join-Path $targetRelease "WebView2Loader.dll") (Join-Path $releasesDir "WebView2Loader.dll") -Force
    }

    # Stage OpenVPN + TAP-Windows6 runtime beside standalone Hopvorn-win-x64.exe
    $relRes = Join-Path $releasesDir "resources\openvpn"
    if (Test-Path $relRes) { Remove-Item $relRes -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $relRes | Out-Null
    Copy-Item (Join-Path $ProjectRoot "src-tauri\resources\openvpn\*") $relRes -Force

    # Locate NSIS setup executable produced by Tauri bundler
    $nsisExe = Get-ChildItem (Join-Path $targetRelease "bundle\nsis") -Filter "*-setup.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($nsisExe) {
        Copy-Item $nsisExe.FullName (Join-Path $releasesDir "Hopvorn-Setup-win-x64.exe") -Force
    } else {
        throw "NSIS installer was not produced under bundle/nsis"
    }

    # Package clean source snapshot in Hopvorn-source/
    $srcOut = Join-Path $releasesDir "Hopvorn-source"
    if (Test-Path $srcOut) { Remove-Item $srcOut -Recurse -Force }
    New-Item -ItemType Directory -Force -Path $srcOut | Out-Null
    foreach ($item in @("src", "scripts", "docs", "tests", "index.html", "package.json", "package-lock.json", "tsconfig.json", "vite.config.ts", "README.md", "BUILD_INSTRUCTIONS.md", "THIRD_PARTY_LICENSES.md", "DESIGN.md", "AGENTS.md", "PROGRESS.md")) {
        $p = Join-Path $ProjectRoot $item
        if (Test-Path $p) {
            Copy-Item $p -Destination (Join-Path $srcOut $item) -Recurse -Force
        }
    }
    $tauriSrcOut = Join-Path $srcOut "src-tauri"
    New-Item -ItemType Directory -Force -Path $tauriSrcOut | Out-Null
    foreach ($sub in @("src", "icons", "capabilities", "Cargo.toml", "Cargo.lock", "build.rs", "tauri.conf.json")) {
        $p = Join-Path $ProjectRoot "src-tauri\$sub"
        if (Test-Path $p) {
            Copy-Item $p -Destination (Join-Path $tauriSrcOut $sub) -Recurse -Force
        }
    }

    foreach ($doc in @("README.md", "BUILD_INSTRUCTIONS.md", "THIRD_PARTY_LICENSES.md", "IMPLEMENTATION_REPORT.md", "TEST_REPORT.md")) {
        $p = Join-Path $ProjectRoot $doc
        if (Test-Path $p) {
            Copy-Item $p (Join-Path $releasesDir $doc) -Force
        }
    }
} finally {
    Pop-Location
}

Write-Host "Packaged all deliverables into $releasesDir"
