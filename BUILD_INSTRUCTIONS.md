# Hopvorn Build Instructions

## Prerequisites

1. **Rust Toolchain:** `rustup` with `x86_64-pc-windows-gnu` target (`rustc >= 1.80`).
2. **Node.js & npm:** Node.js 20+ and npm.
3. **MinGW-w64 UCRT Toolchain:** Automatically downloaded and SHA-256 verified by `scripts/setup.ps1` (`WinLibs GCC 16.2.0 + MinGW-w64 UCRT 14.0.0`) into `third-party/mingw/`.
4. **OpenVPN & TAP-Windows6 Runtime:** Automatically downloaded, Authenticode/SHA-256 verified, and extracted by `scripts/setup.ps1` from official `build.openvpn.net` (`OpenVPN-2.6.23-I002-amd64.msi`, `tap-windows-9.24.7-I601-Win10.exe`) and `wintun.net` (`wintun-0.14.1.zip`) into `src-tauri/resources/openvpn/`.

## Build Steps

```powershell
# 1. Verify toolchain & OpenVPN/WinTun runtime
.\scripts\setup.ps1

# 2. Install frontend dependencies
npm install

# 3. Run unit & CLI diagnostics tests
.\scripts\test.ps1

# 4. Build release binaries & package deliverables into releases/
.\scripts\build.ps1
.\scripts\package.ps1
```
