use crate::connection_manager::ConnectionController;
use crate::models::{DiagnosticCheck, DiagnosticsReport};
use crate::networking::windows_net::{
    find_openvpn_binary, find_tap_driver_dir, find_wintun_dll, get_openvpn_version,
    has_tap_adapter, is_elevated, snapshot_active_dns,
};
use crate::server_discovery::probe_tcp_latency;
use chrono::Utc;

pub async fn run_diagnostics(ctrl: &ConnectionController) -> DiagnosticsReport {
    let elevated = is_elevated();
    let ovpn_path = find_openvpn_binary();
    let ovpn_ver = ovpn_path.as_ref().and_then(get_openvpn_version);
    let wintun_path = find_wintun_dll();
    let tap_active = ovpn_path.as_deref().is_some_and(has_tap_adapter);
    let tap_bundle = find_tap_driver_dir();
    let (public_ip, public_country) = ctrl.refresh_public_ip().await;

    let snapshots = snapshot_active_dns();
    let active_dns_servers: Vec<String> = snapshots
        .iter()
        .flat_map(|s| {
            s.dns_servers
                .iter()
                .map(|ip| format!("{}: {}", s.interface_name, ip))
        })
        .collect();

    let mut checks = Vec::new();
    checks.push(DiagnosticCheck {
        name: "OpenVPN Engine Binary".into(),
        passed: ovpn_path.is_some(),
        detail: ovpn_ver
            .clone()
            .or_else(|| ovpn_path.as_ref().map(|p| p.display().to_string()))
            .unwrap_or_else(|| "openvpn.exe not found".into()),
    });
    checks.push(DiagnosticCheck {
        name: "TAP-Windows6 Virtual Adapter / Driver".into(),
        passed: tap_active || tap_bundle.is_some(),
        detail: if tap_active {
            "TAP-Windows6 adapter ready for Administrator TUN routing".into()
        } else if let Some(ref dir) = tap_bundle {
            format!(
                "WHQL TAP-Windows6 driver staged at {} (auto-provisions on first elevated connect)",
                dir.display()
            )
        } else {
            "TAP-Windows6 driver files missing".into()
        },
    });
    checks.push(DiagnosticCheck {
        name: "Windows Elevation (TUN/Routes)".into(),
        passed: elevated,
        detail: if elevated {
            "Running with Administrator privileges".into()
        } else {
            "Standard user — relaunch as Administrator to establish full-device TUN routes".into()
        },
    });
    checks.push(DiagnosticCheck {
        name: "Public IP Reachability".into(),
        passed: public_ip.is_some(),
        detail: match (&public_ip, &public_country) {
            (Some(ip), Some(c)) => format!("{ip} ({c})"),
            (Some(ip), None) => ip.clone(),
            _ => "Unable to reach public IP check service".into(),
        },
    });

    // Probe a known mirror & TCP/443 relay reachability
    let github_lat = probe_tcp_latency("raw.githubusercontent.com", 443, 2500).await;
    checks.push(DiagnosticCheck {
        name: "Directory Mirror TLS Reachability (Port 443)".into(),
        passed: github_lat.is_some(),
        detail: github_lat
            .map(|ms| format!("Reachable in {ms} ms"))
            .unwrap_or_else(|| "Unreachable".into()),
    });

    let logs = ctrl.get_logs().await;

    DiagnosticsReport {
        timestamp: Utc::now().to_rfc3339(),
        is_elevated: elevated,
        openvpn_path: ovpn_path.map(|p| p.display().to_string()),
        openvpn_version: ovpn_ver,
        wintun_path: wintun_path.map(|p| p.display().to_string()),
        public_ip,
        public_country,
        active_dns_servers,
        checks,
        logs,
    }
}
