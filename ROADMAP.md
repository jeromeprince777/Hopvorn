# Roadmap

## v1.0.0 — Foundation & Core Windows Client
- One-click Windows x64 OpenVPN client with TAP-Windows6 adapter provisioning
- Dual-protocol public relay discovery with live UDP/TCP probing and automatic failover
- Custom `.ovpn` import with directive sanitization and Windows DPAPI credential storage
- DNS/IPv6 leak protection, optional Windows Firewall kill switch, and system tray controls

## v1.1.0 — Automated Releases & Companion CLI
- Automated Windows x64 NSIS installer, portable binary, `SHA256SUMS.txt`, and CycloneDX SBOM releases
- Python companion CLI (`hopvorn`) for relay inspection, probing, and sanitized `.ovpn` export

## v1.2.0+ — Documentation & Polish
- Interactive GitHub Pages site and release documentation
- Extended relay diagnostics and localization support
