# Hopvorn

Clean-room, open-source Windows x64 full-device VPN desktop application built in **Rust + Tauri v2 + TypeScript/React**, powered by **OpenVPN 2.6.23** and **WHQL TAP-Windows6 9.24.7** (with WinTun 0.14.1 staged).

## Key Capabilities

- **Genuine Full-Device Layer-3 VPN Tunnel:** Routes system-wide Windows IPv4 traffic through a TAP-Windows6 virtual interface (`openvpn.exe --windows-driver tap-windows6`) with automatic elevated adapter provisioning.
- **Dual-Protocol Free Public Relay Discovery (VPN Gate):** Concurrent discovery from VPN Gate (`https://www.vpngate.net/api/iphone/` + `https://www.vpngate.net/en/` UDP endpoints) with SHA-256-verified mirror fallback (`GeorgeXie2333/vpngate-list-mirror`), throughput-first capacity ranking, and 5-relay automatic failover.
- **Live UDP & TCP Handshake Probing:** Concurrent OpenVPN UDP (`P_CONTROL_HARD_RESET_CLIENT_V2`) and TCP reachability probes that prioritize fast, uncongested UDP relays by default while keeping optional Port 443 TCP firewall-bypass mode.
- **Custom `.ovpn` Import & DPAPI Vault:** Imports user OpenVPN profiles, strips unsafe script-execution directives (`up`, `down`, `script-security`, `plugin`, etc.), injects 512 KB buffer tuning (`sndbuf 524288`, `rcvbuf 524288`, `mssfix 1400`), and encrypts credentials with Windows DPAPI (`CryptProtectData`).
- **DNS & IPv6 Leak Protection + Optional Kill Switch:** Enables OpenVPN `--block-outside-dns` WFP filters and `--block-ipv6` on IPv4-only tunnels, snapshots physical adapter DNS settings before connect, supports optional Windows Firewall kill switch rules, and performs crash recovery on next startup.
- **Desktop Integration:** System tray controls (Quick Connect, Disconnect, Quit), Light & Dark themes, Start with Windows (`HKCU\...\Run`), IPv4-first live public IP & exit country check, and diagnostics.

## Volunteer Server Privacy Notice

Public relays listed via VPN Gate are operated by independent academic and community volunteers. Many relays retain connection logs (commonly for 2 weeks). Do not rely on volunteer relays for high-anonymity workloads; use a trusted private `.ovpn` profile instead.

## Tunnel Scope Disclosure

Hopvorn establishes a **full-device Layer-3 VPN tunnel** on Windows x64 (requiring Administrator privileges to provision the virtual adapter and update system routes), **not** a browser-only proxy.
