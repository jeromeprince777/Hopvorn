# Hopvorn Setup Script (Reproducible Toolchain & OpenVPN Binary Verification)
param(
    [string]$ProjectRoot = (Split-Path -Parent $PSScriptRoot),
    [switch]$SkipMinGW
)
$ErrorActionPreference = "Stop"

$tp = Join-Path $ProjectRoot "third-party"
$dl = Join-Path $tp "downloads"
New-Item -ItemType Directory -Force -Path $dl | Out-Null

if (-not $SkipMinGW) {
    # 1. Verify or install Rust GNU target
    rustup target add x86_64-pc-windows-gnu

    # 2. Verify WinLibs MinGW-w64 UCRT 16.2.0
    $mingwDir = Join-Path $tp "mingw"
    if (-not (Test-Path (Join-Path $mingwDir "mingw64\bin\gcc.exe"))) {
        $wlUrl = "https://github.com/brechtsanders/winlibs_mingw/releases/download/16.2.0posix-23.1.3-14.0.0-ucrt-r3/winlibs-x86_64-posix-seh-gcc-16.2.0-mingw-w64ucrt-14.0.0-r3.7z"
        $wlFile = Join-Path $dl "winlibs.7z"
        if (-not (Test-Path $wlFile)) {
            & curl.exe -L --fail -o $wlFile $wlUrl
        }
        $actual = (Get-FileHash $wlFile -Algorithm SHA256).Hash.ToUpper()
        if ($actual -ne "DB014A73B71907C6C778FD1C938056CDDCAE9023F89F8DFFF7783D9E45BAF975") {
            throw "WinLibs SHA-256 mismatch: $actual"
        }
        & "C:\Program Files\7-Zip\7z.exe" x -y -o"$mingwDir" $wlFile | Out-Null
    }
}

# 3. Verify & unpack signed OpenVPN 2.6.23 MSI + WinTun 0.14.1 (OpenVPN 2.6 retains native WinTun support)
$ovpnMsi = Join-Path $dl "OpenVPN-2.6.23-I002-amd64.msi"
if (-not (Test-Path $ovpnMsi)) {
    & curl.exe -L --fail -o $ovpnMsi "https://build.openvpn.net/downloads/releases/OpenVPN-2.6.23-I002-amd64.msi"
}
if ((Get-AuthenticodeSignature $ovpnMsi).Status -ne "Valid") {
    throw "OpenVPN MSI Authenticode signature invalid!"
}
$ovpnHash = (Get-FileHash $ovpnMsi -Algorithm SHA256).Hash.ToUpper()
if ($ovpnHash -ne "31809E97DEBE44C12BE06ED892C2A43E55B67B31CB852827B7EC8F2D6C0B8DC6") {
    throw "OpenVPN 2.6.23 MSI SHA-256 mismatch: $ovpnHash"
}
$ovpnExtract = Join-Path $tp "openvpn26_extracted"
if (-not (Test-Path $ovpnExtract)) {
    Start-Process "msiexec.exe" -ArgumentList "/a `"$ovpnMsi`" /qn TARGETDIR=`"$ovpnExtract`"" -Wait -NoNewWindow
}

$wintunZip = Join-Path $dl "wintun-0.14.1.zip"
if (-not (Test-Path $wintunZip)) {
    & curl.exe -L --fail -o $wintunZip "https://www.wintun.net/builds/wintun-0.14.1.zip"
}
$wintunDir = Join-Path $tp "wintun"
if (-not (Test-Path (Join-Path $wintunDir "wintun\bin\amd64\wintun.dll"))) {
    & "C:\Program Files\7-Zip\7z.exe" x -y -o"$wintunDir" $wintunZip | Out-Null
}

$resDir = Join-Path $ProjectRoot "src-tauri\resources\openvpn"
New-Item -ItemType Directory -Force -Path $resDir | Out-Null
$ovpnBin = Join-Path $ovpnExtract "OpenVPN\bin"
foreach ($f in @("openvpn.exe", "tapctl.exe", "libcrypto-3-x64.dll", "libssl-3-x64.dll", "libpkcs11-helper-1.dll", "vcruntime140.dll", "openvpnservmsg.dll")) {
    Copy-Item (Join-Path $ovpnBin $f) -Destination $resDir -Force
}
Copy-Item (Join-Path $wintunDir "wintun\bin\amd64\wintun.dll") -Destination $resDir -Force

# 4. Verify & unpack signed TAP-Windows6 9.24.7 x64 WHQL driver (works under Administrator elevation)
$tapExe = Join-Path $dl "tap-windows-9.24.7-I601-Win10.exe"
if (-not (Test-Path $tapExe)) {
    & curl.exe -L --fail -o $tapExe "https://build.openvpn.net/downloads/releases/tap-windows-9.24.7-I601-Win10.exe"
}
if ((Get-AuthenticodeSignature $tapExe).Status -ne "Valid") {
    throw "TAP-Windows installer Authenticode signature invalid!"
}
$tapHash = (Get-FileHash $tapExe -Algorithm SHA256).Hash.ToUpper()
if ($tapHash -ne "1C44E77AB148DDFB174DE8041100EFC38C4F23500183FAFF88F9BADAC5782E3C") {
    throw "TAP-Windows SHA-256 mismatch: $tapHash"
}
$tapExt = Join-Path $tp "tap_windows_extracted"
if (-not (Test-Path (Join-Path $tapExt "driver\OemVista.inf"))) {
    & "C:\Program Files\7-Zip\7z.exe" x -y -aou -o"$tapExt" $tapExe | Out-Null
}
foreach ($df in @("driver\OemVista.inf", "driver\tap0901.cat", "driver\tap0901.sys", "bin\tapinstall.exe")) {
    Copy-Item (Join-Path $tapExt $df) -Destination $resDir -Force
}

Write-Host "Setup verified successfully."
