# VPNCraft Security Model

1. **TLS Certificate Validation:** All HTTPS requests (`reqwest` with `rustls` or native Windows TLS) strictly validate TLS certificates and hostnames. Certificate validation is never disabled.
2. **Untrusted Public Config Sanitization:** Every `.ovpn` config from VPN Gate or user import is stripped of script-execution directives (`up`, `down`, `script-security`, `plugin`, etc.) before invocation.
3. **Credential Protection (DPAPI):** Custom `.ovpn` usernames/passwords are encrypted at rest using Windows Data Protection API (`CryptProtectData` with `CRYPTPROTECT_UI_FORBIDDEN`, scoped to the current Windows user). Temporary `auth-user-pass` files created for `openvpn.exe` use restrictive DACLs and are shredded/deleted immediately after handshake or teardown.
4. **DNS Leak & Kill Switch Protection:**
   - Uses OpenVPN's native `--block-outside-dns` WFP rule plus `VPNCraft`'s own WFP sublayer (`VPNCraftDnsGuard` / `VPNCraftKillSwitch`) via `fwpuclnt.dll` / `Win32` APIs.
   - Pre-VPN physical adapter DNS settings are persisted in `recovery-state.json`; startup recovery automatically restores them if the app exited abnormally.
5. **Volunteer Server Disclosure:** VPN Gate relays are operated by third-party academic volunteers (`LogType` typically `2weeks`). `VPNCraft` displays an explicit privacy notice warning users not to treat volunteer relays as zero-log commercial infrastructure.
6. **Clean-Room Boundaries:** Zero WorkingVPN secrets, tokens, API endpoints, or binary assets are included.
