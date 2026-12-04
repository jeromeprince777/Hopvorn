# VPNCraft Protocol & Data Specifications

## 1. VPN Gate Server Directory Interface
- **Primary Source:** `https://www.vpngate.net/api/iphone/` (and `http://www.vpngate.net/api/iphone/` fallback if TLS inspection blocks `vpngate.net` only on HTTPS, or vice versa).
- **Verified Mirror Fallback:** `https://raw.githubusercontent.com/GeorgeXie2333/vpngate-list-mirror/main/latest.json` + `data/servers.json` / `data/vpngate.csv`, verified against the SHA-256 digest declared in `latest.json`.
- **CSV Format:**
  - Line 1: `*vpn_servers`
  - Line 2: `#HostName,IP,Score,Ping,Speed,CountryLong,CountryShort,NumVpnSessions,Uptime,TotalUsers,TotalTraffic,LogType,Operator,Message,OpenVPN_ConfigData_Base64`
  - Public OpenVPN Credentials: `vpn` / `vpn`.

## 2. OpenVPN Configuration Sanitization Rules
Public `.ovpn` payloads (from VPN Gate or user imports) are parsed and sanitized before passing to `openvpn.exe`:
- **Blocked Directives (Security Policy):** `up`, `down`, `route-up`, `route-pre-down`, `ipchange`, `client-connect`, `client-disconnect`, `learn-address`, `tls-verify`, `script-security`, `plugin`, `setenv` (arbitrary script execution hooks are stripped/rejected).
- **Allowed Directives:** `client`, `dev`, `proto`, `remote`, `resolv-retry`, `nobind`, `persist-key`, `persist-tun`, `ca`, `cert`, `key`, `tls-auth`, `tls-crypt`, `cipher`, `data-ciphers`, `auth`, `verb`, `auth-user-pass`, `redirect-gateway`, `dhcp-option`, `keepalive`, `mssfix`, `tun-mtu`, `remote-cert-tls`, `verify-x509-name`.
- **Injected Runtime Flags:**
  - `--management 127.0.0.1 <ephemeral_port>` for state telemetry (`CONNECTED`, `RECONNECTING`, `EXITING`) and clean shutdown (`signal SIGTERM`).
  - `--auth-user-pass <ephemeral_temp_file>` (deleted immediately after OpenVPN reads it or on teardown).
  - `--windows-driver wintun` (when WinTun DLL is present and server uses `dev tun`) + `--block-outside-dns` (OpenVPN's built-in Windows WFP DNS leak blocker!).

## 3. State Machine
`Disconnected` -> `Probing` -> `Connecting` -> `Connected` -> (`Reconnecting` on drop if `auto_reconnect` enabled) -> `Disconnecting` -> `Disconnected` (or `Error` with automatic network cleanup).
