# Third-Party Licenses & Attributions

Hopvorn incorporates or relies on the following third-party open-source components:

1. **OpenVPN** (v2.6.23, `openvpn.exe`, `tapctl.exe`)
   - License: GNU General Public License v2.0 (GPL-2.0) with OpenSSL exception
   - Source: https://github.com/OpenVPN/openvpn
   - Signed installer (`OpenVPN-2.6.23-I002-amd64.msi`, SHA-256 `31809E97DEBE44C12BE06ED892C2A43E55B67B31CB852827B7EC8F2D6C0B8DC6`) obtained from https://build.openvpn.net/downloads/releases/

2. **OpenSSL** (`libcrypto-3-x64.dll`, `libssl-3-x64.dll`, bundled with OpenVPN)
   - License: Apache License 2.0
   - Source: https://www.openssl.org/

3. **TAP-Windows6** (v9.24.7-I601, `tap0901.sys`, `tap0901.cat`, `OemVista.inf`, `tapinstall.exe`)
   - License: GNU General Public License v2.0 (GPL-2.0)
   - Source: https://github.com/OpenVPN/tap-windows6
   - Microsoft WHQL & OpenVPN Inc. signed installer (`tap-windows-9.24.7-I601-Win10.exe`, SHA-256 `1C44E77AB148DDFB174DE8041100EFC38C4F23500183FAFF88F9BADAC5782E3C`) obtained from https://build.openvpn.net/downloads/releases/

4. **WinTun** (v0.14.1, `wintun.dll`)
   - License: GPL-2.0 / MIT-licensed user-space wrapper (`wintun.net`)
   - Source: https://www.wintun.net/ (WireGuard LLC)

5. **Tauri v2** (`tauri`, `wry`, `tao`, `tray-icon`)
   - License: Apache-2.0 / MIT
   - Source: https://github.com/tauri-apps/tauri

6. **Rust Crates** (`tokio`, `reqwest`, `serde`, `serde_json`, `csv`, `sha2`, `base64`, `chrono`, `uuid`, `windows`, `winreg`, `thiserror`)
   - License: MIT / Apache-2.0

7. **React & Vite**
   - License: MIT
