# VPNCraft Implementation Plan

## Phase 1: Environment & Reverse Engineering (Completed)
- Verify REA MCP + local tools (`rustc 1.99.0`, `node`, `python`, `7z`, `WebView2 158.x`).
- Extract and analyze `WorkingVPN-1.7.0-win-x64.exe` and Chrome extension `mhngpdlhojliikfknhfaglpnddniijfh.zip` on isolated working copies.
- Document findings in `analysis/desktop-analysis.md`, `analysis/extension-analysis.md`, and `analysis/architecture-comparison.md`.
- Obtain and verify `WinLibs MinGW-w64 UCRT` + official signed `OpenVPN-2.7.10-I001-amd64.msi`.

## Phase 2: Core Rust Engine (`vpncraft_core`)
- Implement `VpnProvider` trait (`VpnGateProvider`, `CustomOvpnProvider`).
- Implement VPN Gate CSV/JSON parser + SHA-256 mirror fallback + server filtering/scoring.
- Implement `.ovpn` sanitizer & validator (rejecting unsafe `up`/`down`/`script-security`/`route-up` arbitrary shell directives in untrusted public configs!).
- Implement TCP reachability & latency prober (prioritizing firewall-friendly ports such as TCP 443 when needed).
- Implement OpenVPN process lifecycle manager (`--management` TCP/stdio monitor, `--auth-user-pass`, `--windows-driver wintun`, clean SIGTERM/management `signal SIGTERM` teardown).
- Implement Windows networking guard:
  - Pre-connect physical adapter DNS snapshot + crash recovery journal (`recovery-state.json`).
  - DNS leak protection (WFP port-53 filter on physical NICs + interface DNS override).
  - Optional Kill Switch (WFP sublayer blocking non-VPN outbound traffic except VPN server IP + loopback + DHCP/LAN).
  - Automatic teardown on disconnect, exit, and next-launch crash recovery.
- Implement Windows DPAPI secret storage (`CryptProtectData`) for custom `.ovpn` credentials.

## Phase 3: Tauri v2 Desktop App & React/TypeScript UI
- Build clean, responsive UI with Light & Dark themes, country selector, one-click connect/disconnect, live public IP & duration, latency test, server safety notice (VPN Gate volunteer disclaimer), custom `.ovpn` import, diagnostics panel, system tray integration, and Start with Windows (`HKCU\...\Run`).

## Phase 4: Testing & Verification
- Unit tests (`cargo test`): `.ovpn` parsing/sanitization, VPN Gate CSV parsing, DPAPI round-trip, state transitions, recovery journal persistence.
- Integration tests: server directory fetch, latency probing, public IP check, DNS leak check, CLI diagnostics.
- Live VPN connectivity test (with OpenVPN + WinTun under Administrator elevation if approved): connect -> verify public IP change -> verify DNS policy -> disconnect -> verify original routing/DNS restored.

## Phase 5: Packaging
- Produce `VPNCraft-win-x64.exe`, `VPNCraft-Setup-win-x64.exe` (NSIS or WiX/Inno/Tauri bundler), `VPNCraft-source/`, `README.md`, `IMPLEMENTATION_REPORT.md`, `TEST_REPORT.md`, `BUILD_INSTRUCTIONS.md`, and `THIRD_PARTY_LICENSES.md` in `VPNCraft/releases/`.
