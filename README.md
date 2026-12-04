<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/banner-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="assets/banner-light.svg">
  <img alt="Hopvorn — Windows VPN client" src="assets/banner-dark.svg" width="100%">
</picture>

<br/>

A lightweight Windows VPN application with free server access, one-click connectivity, and a clean, simple interface. No subscriptions required.

<p>
  <a href="https://github.com/jeromeprince777/Hopvorn/actions/workflows/ci.yml"><img src="https://github.com/jeromeprince777/Hopvorn/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/jeromeprince777/Hopvorn/actions/workflows/security.yml"><img src="https://github.com/jeromeprince777/Hopvorn/actions/workflows/security.yml/badge.svg" alt="Security"></a>
  <a href="https://github.com/jeromeprince777/Hopvorn/releases"><img src="https://img.shields.io/github/v/release/jeromeprince777/Hopvorn?include_prereleases&sort=semver" alt="Release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--2.0-blue.svg" alt="License: GPL-2.0"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20x64-0ea5e9.svg" alt="Platform: Windows x64">
  <a href="https://jeromeprince777.github.io/Hopvorn/"><img src="https://img.shields.io/badge/website-GitHub%20Pages-10b981.svg" alt="Website"></a>
</p>

[Download](https://github.com/jeromeprince777/Hopvorn/releases) · [Website](https://jeromeprince777.github.io/Hopvorn/) · [Documentation](docs/architecture.md) · [Report Bug](https://github.com/jeromeprince777/Hopvorn/issues/new?template=bug_report.yml)

</div>

---

## Overview

Hopvorn is a native Windows x64 desktop VPN application built with **Rust**, **Tauri v2**, and **React**, powered by **OpenVPN 2.6.23** and **WHQL-signed TAP-Windows6 9.24.7**. It discovers public OpenVPN relays, probes live UDP and TCP reachability, ranks relays by available throughput, and establishes a full-device Layer-3 tunnel with one click.

<div align="center">
  <img src="assets/screenshots/hopvorn-main.png" alt="Hopvorn Desktop Application" width="760">
</div>

## Features

- **One-Click Free Server Access:** Discovers live public OpenVPN relays with automatic mirror fallback and multi-relay failover.
- **Live UDP & TCP Probing:** Probes OpenVPN handshakes concurrently and prioritizes fast, low-congestion UDP relays by default, with optional Port 443 TCP fallback for restrictive networks.
- **Custom `.ovpn` Import & DPAPI Vault:** Imports private `.ovpn` profiles, strips unsafe script-execution directives, applies socket buffer tuning, and encrypts saved credentials with Windows DPAPI.
- **DNS & IPv6 Leak Guard + Kill Switch:** Enables OpenVPN `--block-outside-dns` WFP filters, blocks IPv6 leaks on IPv4-only tunnels, snapshots physical adapter DNS settings, and recovers cleanly after unexpected exits.
- **Desktop & CLI Workflows:** Includes system tray quick actions, Light/Dark themes, `hopvorn-cli` for Windows automation, and a cross-platform Python companion CLI (`hopvorn`).

## Installation

### Windows Desktop App

1. Download the latest **NSIS Installer** (`Hopvorn-Setup-win-x64.exe`) or portable binary (`Hopvorn-win-x64.exe`) from [GitHub Releases](https://github.com/jeromeprince777/Hopvorn/releases).
2. Verify checksums against `SHA256SUMS.txt` if desired:
   ```powershell
   Get-FileHash .\Hopvorn-Setup-win-x64.exe -Algorithm SHA256
   ```
3. Launch Hopvorn as **Administrator** when connecting so Windows can provision the TAP-Windows6 virtual adapter and update system routes.

### Windows CLI (`hopvorn-cli`)

```powershell
.\hopvorn-cli-win-x64.exe diagnostics
.\hopvorn-cli-win-x64.exe list-servers
.\hopvorn-cli-win-x64.exe connect AUTO 15
```

### Python Companion CLI

Inspect live relays, measure TCP reachability, and export sanitized `.ovpn` profiles from any platform:

```bash
pip install hopvorn
hopvorn list --country JP --limit 10
hopvorn probe --country US --limit 10
hopvorn export --country AUTO --out hopvorn.ovpn
```

## Architecture

<div align="center">
  <img src="assets/architecture.svg" alt="Hopvorn Architecture Diagram" width="840">
</div>

- [Architecture Overview](docs/architecture.md)
- [Protocol Specification](docs/protocol-specification.md)
- [Security Design](docs/security.md)

## Tunnel Scope & Privacy Notice

- **Full-Device Layer-3 Tunnel:** Hopvorn routes system-wide Windows IPv4 traffic through OpenVPN and TAP-Windows6, not a browser-only proxy.
- **Public Relay Logging:** Public volunteer relays from VPN Gate commonly retain connection logs (typically 2 weeks). Use a trusted private `.ovpn` profile for sensitive workloads.

## Building from Source

See [BUILD_INSTRUCTIONS.md](BUILD_INSTRUCTIONS.md) and [CONTRIBUTING.md](CONTRIBUTING.md) for prerequisites and local verification commands.

```powershell
.\scripts\setup.ps1
npm ci
npm run build
cd src-tauri
cargo test
```

## License & Third-Party Notices

Hopvorn is licensed under the **GNU General Public License v2.0 (GPL-2.0)** — see [LICENSE](LICENSE).
Third-party component licenses and signed binary hashes are documented in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
