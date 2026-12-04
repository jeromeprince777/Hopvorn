# VPNCraft Architecture

## 1. Overview

`VPNCraft` is a clean-room Windows x64 VPN desktop client written in **Rust + Tauri v2 + TypeScript/React**. Following the clean-room methodology of `storytold/photocraft`, it is engineered from public protocol specifications and open-source networking engines (**OpenVPN 2.7.x** + **WireGuard WinTun**), with zero copied proprietary code, assets, tokens, or endpoints.

## 2. Tunnel Classification

`VPNCraft` implements a **genuine full-device Layer-3 VPN tunnel** on Windows x64:
- All IPv4 system traffic (browsers, CLI tools, system apps, TCP and UDP) is routed through a WinTun / TAP virtual network interface managed by `openvpn.exe`.
- IPv6 leak prevention and DNS leak protection (`SetInterfaceDnsSettings` / `netsh` + Windows Filtering Platform sublayer) are applied on physical adapters while connected, and automatically restored on disconnect or crash recovery.

## 3. Workspace & Module Structure

```text
VPNCraft/
  src-tauri/                  # Rust + Tauri v2 desktop backend & CLI core
    src/
      lib.rs                  # Tauri command registry & app lifecycle
      main.rs                 # Desktop binary entrypoint
      bin/vpncraft_cli.rs     # Headless CLI for automated testing & diagnostics
      providers/              # Trait-based VpnProvider abstractions (VPN Gate, Custom .ovpn)
      server_discovery/       # Public directory fetchers, SHA-256 verification, caching
      connection_manager/     # State machine, auto-reconnect, latency probe, health check
      networking/             # OpenVPN runner, Windows DNS guard, WFP kill switch, IPv6 guard
      diagnostics/            # Public IP check, DNS leak test, privilege & driver checks
      storage/                # DPAPI credential vault, settings, crash recovery journal
  src/                        # TypeScript + React frontend (Vite)
  tests/                      # Unit, integration, and live connectivity tests
  scripts/                    # Reproducible setup, build, test, and package scripts
  third-party/                # Verified OpenVPN + WinTun binaries & MinGW toolchain
  releases/                   # Packaged VPNCraft-win-x64.exe, installer, source, reports
```

## 4. Command-Driven Engine Design

All UI controls, system tray actions, and CLI commands route through a unified Rust `AppController` command surface:
- `list_servers` / `refresh_servers`
- `probe_latencies`
- `connect` / `disconnect` / `auto_select_and_connect`
- `import_ovpn` / `remove_custom_profile`
- `get_status` / `get_public_ip` / `run_diagnostics`
- `update_settings` / `set_autostart`
- `cleanup_network_state`
