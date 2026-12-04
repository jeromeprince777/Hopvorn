use crate::models::AdapterDnsSnapshot;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
const CREATE_NO_WINDOW_FLAG: u32 = 0x0800_0000;

fn run_hidden(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW_FLAG);
    }
    cmd
}

pub fn is_elevated() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        use windows::Win32::Security::{
            GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
        };
        use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

        unsafe {
            let mut token = HANDLE::default();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
                return false;
            }
            let mut elevation = TOKEN_ELEVATION::default();
            let mut size = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenElevation,
                Some(&mut elevation as *mut _ as *mut _),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut size,
            )
            .is_ok();
            let _ = CloseHandle(token);
            ok && elevation.TokenIsElevated != 0
        }
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn find_openvpn_binary() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("openvpn.exe"));
            candidates.push(dir.join("resources").join("openvpn").join("openvpn.exe"));
            candidates.push(dir.join("openvpn").join("openvpn.exe"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(
            cwd.join("src-tauri")
                .join("resources")
                .join("openvpn")
                .join("openvpn.exe"),
        );
        candidates.push(cwd.join("resources").join("openvpn").join("openvpn.exe"));
        candidates.push(
            cwd.join("third-party")
                .join("openvpn26_extracted")
                .join("OpenVPN")
                .join("bin")
                .join("openvpn.exe"),
        );
        candidates.push(
            cwd.join("third-party")
                .join("openvpn_extracted")
                .join("OpenVPN")
                .join("bin")
                .join("openvpn.exe"),
        );
    }
    candidates.push(PathBuf::from(r"C:\Program Files\OpenVPN\bin\openvpn.exe"));
    candidates.push(PathBuf::from(
        r"C:\Program Files (x86)\OpenVPN\bin\openvpn.exe",
    ));

    candidates.into_iter().find(|p| p.is_file())
}

pub fn find_wintun_dll() -> Option<PathBuf> {
    if let Some(ovpn) = find_openvpn_binary() {
        if let Some(dir) = ovpn.parent() {
            let p = dir.join("wintun.dll");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let sys = PathBuf::from(r"C:\Windows\System32\wintun.dll");
    if sys.is_file() {
        return Some(sys);
    }
    None
}

pub fn get_openvpn_version(path: &PathBuf) -> Option<String> {
    let out = Command::new(path).arg("--version").output().ok()?;
    let txt = String::from_utf8_lossy(&out.stdout);
    txt.lines().next().map(|s| s.trim().to_string())
}

pub fn openvpn_supports_wintun(version_line: Option<&str>) -> bool {
    match version_line {
        Some(v) => v.starts_with("OpenVPN 2.5") || v.starts_with("OpenVPN 2.6"),
        None => true,
    }
}

pub fn parse_show_adapters_has_tap(text: &str) -> bool {
    text.lines()
        .any(|l| l.to_ascii_lowercase().contains("tap-windows6"))
}

pub fn has_tap_adapter(openvpn_path: &Path) -> bool {
    let mut cmd = Command::new(openvpn_path);
    cmd.arg("--show-adapters");
    run_hidden(&mut cmd);
    let Ok(out) = cmd.output() else {
        return false;
    };
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    parse_show_adapters_has_tap(&combined)
}

pub fn find_tap_driver_dir() -> Option<PathBuf> {
    if let Some(ovpn) = find_openvpn_binary() {
        if let Some(dir) = ovpn.parent() {
            if dir.join("OemVista.inf").is_file()
                && dir.join("tap0901.sys").is_file()
                && dir.join("tapinstall.exe").is_file()
            {
                return Some(dir.to_path_buf());
            }
        }
    }
    None
}

pub fn ensure_tap_adapter(openvpn_path: &Path) -> Result<Vec<String>, String> {
    let mut logs = Vec::new();
    if has_tap_adapter(openvpn_path) {
        return Ok(logs);
    }
    if !is_elevated() {
        return Err(
            "No TAP-Windows6 adapter found; Administrator privileges are required to provision it."
                .into(),
        );
    }

    let driver_dir = find_tap_driver_dir()
        .or_else(|| openvpn_path.parent().map(|p| p.to_path_buf()))
        .ok_or_else(|| "Bundled TAP-Windows6 driver directory not found".to_string())?;
    let inf_path = driver_dir.join("OemVista.inf");
    let tapinstall = driver_dir.join("tapinstall.exe");

    if inf_path.is_file() && tapinstall.is_file() {
        logs.push(
            "No TAP-Windows6 adapter found; installing WHQL-signed TAP-Windows6 driver...".into(),
        );
        let mut cmd = Command::new(&tapinstall);
        cmd.args(["install"])
            .arg(&inf_path)
            .arg("tap0901")
            .current_dir(&driver_dir);
        run_hidden(&mut cmd);
        let out = cmd
            .output()
            .map_err(|e| format!("Failed to run tapinstall.exe: {e}"))?;
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if !stdout.is_empty() {
            logs.push(format!("[tapinstall] {stdout}"));
        }
        if !stderr.is_empty() {
            logs.push(format!("[tapinstall:err] {stderr}"));
        }
        if !out.status.success() {
            return Err(format!(
                "TAP-Windows6 driver install failed (exit {:?}): {stdout} {stderr}",
                out.status.code()
            ));
        }
    }

    if has_tap_adapter(openvpn_path) {
        logs.push("TAP-Windows6 adapter provisioned and ready.".into());
        Ok(logs)
    } else {
        Err("TAP-Windows6 adapter was not detected after driver installation. A reboot or manual TAP-Windows setup may be required.".into())
    }
}

pub fn snapshot_active_dns() -> Vec<AdapterDnsSnapshot> {
    let Ok(out) = Command::new("netsh")
        .args(["interface", "ipv4", "show", "dnsservers"])
        .output()
    else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&out.stdout);
    parse_netsh_dns_output(&text)
}

pub fn parse_netsh_dns_output(text: &str) -> Vec<AdapterDnsSnapshot> {
    let mut snapshots = Vec::new();
    let mut current_name: Option<String> = None;
    let mut is_dhcp = true;
    let mut servers = Vec::new();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if let Some(rest) = line.strip_prefix("Configuration for interface \"") {
            if let Some(name) = current_name.take() {
                if !name.to_ascii_lowercase().contains("loopback") {
                    snapshots.push(AdapterDnsSnapshot {
                        interface_name: name,
                        is_dhcp,
                        dns_servers: std::mem::take(&mut servers),
                    });
                } else {
                    servers.clear();
                }
            }
            current_name = rest.strip_suffix('"').map(|s| s.to_string());
            is_dhcp = true;
            servers.clear();
            continue;
        }
        if current_name.is_none() {
            continue;
        }
        if line.contains("Statically Configured DNS Servers:") {
            is_dhcp = false;
            if let Some((_, ip)) = line.split_once(':') {
                let ip = ip.trim();
                if !ip.is_empty() && !ip.eq_ignore_ascii_case("None") {
                    servers.push(ip.to_string());
                }
            }
        } else if line.contains("DNS servers configured through DHCP:") {
            is_dhcp = true;
            if let Some((_, ip)) = line.split_once(':') {
                let ip = ip.trim();
                if !ip.is_empty() && !ip.eq_ignore_ascii_case("None") {
                    servers.push(ip.to_string());
                }
            }
        } else if line.chars().next().is_some_and(|c| c.is_ascii_digit()) && line.contains('.') {
            servers.push(line.to_string());
        }
    }

    if let Some(name) = current_name {
        if !name.to_ascii_lowercase().contains("loopback") {
            snapshots.push(AdapterDnsSnapshot {
                interface_name: name,
                is_dhcp,
                dns_servers: servers,
            });
        }
    }

    snapshots
}

pub fn restore_dns_snapshots(snapshots: &[AdapterDnsSnapshot]) -> Vec<String> {
    let mut logs = Vec::new();
    for snap in snapshots {
        let name_arg = format!("name={}", snap.interface_name);
        if snap.is_dhcp {
            match Command::new("netsh")
                .args([
                    "interface",
                    "ipv4",
                    "set",
                    "dnsservers",
                    &name_arg,
                    "source=dhcp",
                ])
                .output()
            {
                Ok(o) if o.status.success() => {
                    logs.push(format!("Restored DHCP DNS on {}", snap.interface_name));
                }
                Ok(o) => {
                    logs.push(format!(
                        "Failed to restore DHCP DNS on {}: {}",
                        snap.interface_name,
                        String::from_utf8_lossy(&o.stderr).trim()
                    ));
                }
                Err(e) => logs.push(format!("netsh error on {}: {e}", snap.interface_name)),
            }
        } else if let Some(first) = snap.dns_servers.first() {
            let addr_arg = format!("address={first}");
            let _ = Command::new("netsh")
                .args([
                    "interface",
                    "ipv4",
                    "set",
                    "dnsservers",
                    &name_arg,
                    "source=static",
                    &addr_arg,
                    "register=primary",
                ])
                .output();
            for (idx, extra) in snap.dns_servers.iter().skip(1).enumerate() {
                let add_addr = format!("address={extra}");
                let idx_arg = format!("index={}", idx + 2);
                let _ = Command::new("netsh")
                    .args([
                        "interface",
                        "ipv4",
                        "add",
                        "dnsservers",
                        &name_arg,
                        &add_addr,
                        &idx_arg,
                    ])
                    .output();
            }
            logs.push(format!("Restored static DNS on {}", snap.interface_name));
        }
    }
    let _ = Command::new("ipconfig").arg("/flushdns").output();
    logs
}

pub fn apply_kill_switch_rules(
    vpn_server_ip: &str,
    vpn_port: u16,
    proto: &str,
) -> Result<(), String> {
    if !is_elevated() {
        return Err("Kill switch firewall rules require Administrator privileges".into());
    }
    // Remove any stale rules first
    remove_kill_switch_rules();

    let proto_name = if proto.to_ascii_lowercase().starts_with("tcp") {
        "TCP"
    } else {
        "UDP"
    };

    // Allow traffic to the VPN endpoint itself, plus loopback, DHCP, and private LAN subnets.
    let commands: Vec<Vec<String>> = vec![
        vec![
            "advfirewall".into(),
            "firewall".into(),
            "add".into(),
            "rule".into(),
            "name=Hopvorn_KillSwitch_AllowServer".into(),
            "dir=out".into(),
            "action=allow".into(),
            format!("remoteip={vpn_server_ip}"),
            format!("protocol={proto_name}"),
            format!("remoteport={vpn_port}"),
        ],
        vec![
            "advfirewall".into(),
            "firewall".into(),
            "add".into(),
            "rule".into(),
            "name=Hopvorn_KillSwitch_AllowLAN".into(),
            "dir=out".into(),
            "action=allow".into(),
            "remoteip=10.0.0.0/8,172.16.0.0/12,192.168.0.0/16,127.0.0.0/8".into(),
        ],
        vec![
            "advfirewall".into(),
            "firewall".into(),
            "add".into(),
            "rule".into(),
            "name=Hopvorn_KillSwitch_AllowTUN".into(),
            "dir=out".into(),
            "action=allow".into(),
            "localip=10.0.0.0/8".into(),
        ],
        vec![
            "advfirewall".into(),
            "firewall".into(),
            "add".into(),
            "rule".into(),
            "name=Hopvorn_KillSwitch_BlockPublic".into(),
            "dir=out".into(),
            "action=block".into(),
            "remoteip=0.0.0.0-9.255.255.255,11.0.0.0-126.255.255.255,128.0.0.0-172.15.255.255,172.32.0.0-192.167.255.255,192.169.0.0-255.255.255.255".into(),
        ],
    ];

    for args in commands {
        let out = Command::new("netsh")
            .args(&args)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            remove_kill_switch_rules();
            return Err(format!(
                "Failed to configure firewall kill switch: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
    }
    Ok(())
}

pub fn remove_kill_switch_rules() {
    for name in [
        "Hopvorn_KillSwitch_AllowServer",
        "Hopvorn_KillSwitch_AllowLAN",
        "Hopvorn_KillSwitch_AllowTUN",
        "Hopvorn_KillSwitch_BlockPublic",
    ] {
        let rule = format!("name={name}");
        let _ = Command::new("netsh")
            .args(["advfirewall", "firewall", "delete", "rule", &rule])
            .output();
    }
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        use winreg::enums::*;
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = hkcu
            .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
            .map_err(|e| e.to_string())?;
        if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let val = format!("\"{}\" --minimized", exe.display());
            key.set_value("Hopvorn", &val).map_err(|e| e.to_string())?;
        } else {
            let _ = key.delete_value("Hopvorn");
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Ok(())
    }
}

pub fn terminate_process_by_pid(pid: u32) {
    let pid_str = pid.to_string();
    let _ = Command::new("taskkill")
        .args(["/PID", &pid_str, "/T", "/F"])
        .output();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_netsh_dns_output_correctly() {
        let sample = r#"
Configuration for interface "Wi-Fi"
    DNS servers configured through DHCP:  192.168.1.1
                                          8.8.8.8
    Register with which suffix:           Primary only

Configuration for interface "Ethernet"
    Statically Configured DNS Servers:    1.1.1.1
                                          9.9.9.9
    Register with which suffix:           Primary only

Configuration for interface "Loopback Pseudo-Interface 1"
    Statically Configured DNS Servers:    None
"#;
        let parsed = parse_netsh_dns_output(sample);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].interface_name, "Wi-Fi");
        assert!(parsed[0].is_dhcp);
        assert_eq!(parsed[0].dns_servers, vec!["192.168.1.1", "8.8.8.8"]);
        assert_eq!(parsed[1].interface_name, "Ethernet");
        assert!(!parsed[1].is_dhcp);
        assert_eq!(parsed[1].dns_servers, vec!["1.1.1.1", "9.9.9.9"]);
    }

    #[test]
    fn detects_tap_windows_in_show_adapters_output() {
        let empty = "Available adapters [name, GUID, driver]:\n";
        assert!(!parse_show_adapters_has_tap(empty));
        let populated = "Available adapters [name, GUID, driver]:\n'Ethernet 2' {11111111-2222-3333-4444-555555555555} tap-windows6\n";
        assert!(parse_show_adapters_has_tap(populated));
    }
}
