use crate::models::{
    AppSettings, ConnectionState, ConnectionStatus, CustomProfile, RecoveryJournal, VpnServer,
};
use crate::networking::ovpn_sanitizer::sanitize_ovpn_config;
use crate::networking::windows_net::{
    apply_kill_switch_rules, ensure_tap_adapter, find_openvpn_binary, find_tap_driver_dir,
    find_wintun_dll, get_openvpn_version, is_elevated, openvpn_supports_wintun,
    remove_kill_switch_rules, restore_dns_snapshots, snapshot_active_dns, terminate_process_by_pid,
};
use crate::providers::custom_ovpn::CustomOvpnProvider;
use crate::providers::vpngate::VpnGateProvider;
use crate::providers::VpnProvider;
use crate::server_discovery::{
    probe_server_batch, probe_server_batch_for_country, rank_candidate_servers,
};
use crate::storage::{
    app_data_dir, load_custom_profiles, load_profile_credentials, load_recovery_journal,
    load_settings, save_recovery_journal, save_settings,
};
use chrono::Utc;
use serde::Deserialize;
use std::collections::VecDeque;
use std::fs;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

#[derive(Debug, Deserialize)]
struct IpifyResp {
    ip: String,
}

#[derive(Debug, Deserialize)]
struct IpWhoResp {
    ip: Option<String>,
    country: Option<String>,
    country_code: Option<String>,
}

struct ActiveTunnel {
    child: Child,
    pid: u32,
    management_port: u16,
    temp_ovpn_path: PathBuf,
    temp_auth_path: Option<PathBuf>,
}

struct ControllerInner {
    state: ConnectionState,
    servers: Vec<VpnServer>,
    active_server: Option<VpnServer>,
    connected_since_epoch_ms: Option<u64>,
    public_ip: Option<String>,
    public_country: Option<String>,
    last_error: Option<String>,
    reconnect_attempts: u32,
    dns_protection_active: bool,
    kill_switch_active: bool,
    openvpn_wintun_supported: bool,
    settings: AppSettings,
    active_tunnel: Option<ActiveTunnel>,
    logs: VecDeque<String>,
    user_requested_disconnect: bool,
}

#[derive(Clone)]
pub struct ConnectionController {
    inner: Arc<Mutex<ControllerInner>>,
}

impl Default for ConnectionController {
    fn default() -> Self {
        Self::new()
    }
}

impl ConnectionController {
    pub fn new() -> Self {
        let settings = load_settings();
        let wintun_supported = find_openvpn_binary()
            .is_some_and(|p| openvpn_supports_wintun(get_openvpn_version(&p).as_deref()));
        Self {
            inner: Arc::new(Mutex::new(ControllerInner {
                state: ConnectionState::Disconnected,
                servers: Vec::new(),
                active_server: None,
                connected_since_epoch_ms: None,
                public_ip: None,
                public_country: None,
                last_error: None,
                reconnect_attempts: 0,
                dns_protection_active: false,
                kill_switch_active: false,
                openvpn_wintun_supported: wintun_supported,
                settings,
                active_tunnel: None,
                logs: VecDeque::with_capacity(200),
                user_requested_disconnect: false,
            })),
        }
    }

    pub async fn append_log(&self, msg: impl Into<String>) {
        let line = format!("[{}] {}", Utc::now().format("%H:%M:%S"), msg.into());
        let mut g = self.inner.lock().await;
        if g.logs.len() >= 200 {
            g.logs.pop_front();
        }
        g.logs.push_back(line);
    }

    pub async fn get_logs(&self) -> Vec<String> {
        let g = self.inner.lock().await;
        g.logs.iter().cloned().collect()
    }

    pub async fn get_settings(&self) -> AppSettings {
        self.inner.lock().await.settings.clone()
    }

    pub async fn update_settings(&self, next: AppSettings) -> Result<AppSettings, String> {
        save_settings(&next).map_err(|e| e.to_string())?;
        let mut g = self.inner.lock().await;
        g.settings = next.clone();
        Ok(next)
    }

    pub async fn startup_recovery(&self) {
        let journal = load_recovery_journal();
        if !journal.dirty {
            return;
        }
        self.append_log("Detected unclean previous shutdown; restoring Windows network state...")
            .await;
        if let Some(pid) = journal.active_pid {
            terminate_process_by_pid(pid);
        }
        if let Some(ref path) = journal.temp_auth_path {
            let _ = fs::remove_file(path);
        }
        if let Some(ref path) = journal.temp_ovpn_path {
            let _ = fs::remove_file(path);
        }
        if journal.kill_switch_active {
            remove_kill_switch_rules();
        }
        if !journal.dns_snapshots.is_empty() {
            for msg in restore_dns_snapshots(&journal.dns_snapshots) {
                self.append_log(msg).await;
            }
        }
        let _ = save_recovery_journal(&RecoveryJournal::default());
        self.append_log("Crash recovery completed.").await;
    }

    pub async fn refresh_servers(&self, probe_top: bool) -> Result<Vec<VpnServer>, String> {
        self.append_log("Fetching public VPN Gate server directory...")
            .await;
        let vg = VpnGateProvider::new();
        let custom = CustomOvpnProvider;

        let mut list = custom.fetch_servers().await.unwrap_or_default();
        match vg.fetch_servers().await {
            Ok(vg_servers) => {
                self.append_log(format!(
                    "Loaded {} VPN Gate OpenVPN servers.",
                    vg_servers.len()
                ))
                .await;
                list.extend(vg_servers);
            }
            Err(e) => {
                self.append_log(format!("VPN Gate fetch failed: {e}")).await;
                if list.is_empty() {
                    return Err(e.to_string());
                }
            }
        }

        let (prefer_443, selected_country) = {
            let g = self.inner.lock().await;
            (
                g.settings.prefer_tcp_443,
                g.settings.selected_country.clone(),
            )
        };
        if probe_top {
            probe_server_batch_for_country(
                &mut list,
                Some(selected_country.as_str()),
                56,
                prefer_443,
            )
            .await;
        }

        let mut g = self.inner.lock().await;
        g.servers = list.clone();
        Ok(list)
    }

    pub async fn get_servers(&self) -> Vec<VpnServer> {
        self.inner.lock().await.servers.clone()
    }

    pub async fn probe_latencies(&self, max_count: usize) -> Vec<VpnServer> {
        let (mut servers, prefer_443) = {
            let g = self.inner.lock().await;
            (g.servers.clone(), g.settings.prefer_tcp_443)
        };
        if servers.is_empty() {
            return servers;
        }
        self.append_log(format!(
            "Probing UDP/TCP reachability for up to {max_count} servers..."
        ))
        .await;
        probe_server_batch(&mut servers, max_count, prefer_443).await;
        let reachable = servers
            .iter()
            .filter(|s| s.tcp_latency_ms.is_some())
            .count();
        self.append_log(format!(
            "Reachability probe complete: {reachable} reachable endpoints."
        ))
        .await;
        let mut g = self.inner.lock().await;
        g.servers = servers.clone();
        servers
    }

    pub async fn refresh_public_ip(&self) -> (Option<String>, Option<String>) {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(7))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        let mut ip: Option<String> = None;
        let mut country: Option<String> = None;

        // Prefer IPv4 check first so native dual-stack ISP IPv6 does not mask IPv4 OpenVPN exits.
        if let Ok(resp) = client.get("https://api.ipify.org?format=json").send().await {
            if let Ok(data) = resp.json::<IpifyResp>().await {
                let candidate_ip = data.ip.trim().to_string();
                if !candidate_ip.is_empty() {
                    ip = Some(candidate_ip.clone());
                    let lookup_url = format!("https://ipwho.is/{candidate_ip}");
                    if let Ok(geo_resp) = client.get(&lookup_url).send().await {
                        if let Ok(geo) = geo_resp.json::<IpWhoResp>().await {
                            country = geo.country.or(geo.country_code);
                        }
                    }
                }
            }
        }
        if ip.is_none() {
            if let Ok(resp) = client.get("https://ipwho.is/").send().await {
                if let Ok(data) = resp.json::<IpWhoResp>().await {
                    ip = data.ip;
                    country = data.country.or(data.country_code);
                }
            }
        }

        let mut g = self.inner.lock().await;
        g.public_ip = ip.clone();
        g.public_country = country.clone();
        (ip, country)
    }

    pub async fn get_status(&self) -> ConnectionStatus {
        let g = self.inner.lock().await;
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let duration_secs = match g.connected_since_epoch_ms {
            Some(since) if g.state == ConnectionState::Connected && now_ms >= since => {
                (now_ms - since) / 1000
            }
            _ => 0,
        };
        let openvpn_available = find_openvpn_binary().is_some();
        let wintun_available = find_wintun_dll().is_some() || find_tap_driver_dir().is_some();
        ConnectionStatus {
            state: g.state.clone(),
            active_server: g.active_server.clone(),
            connected_since_epoch_ms: g.connected_since_epoch_ms,
            duration_secs,
            public_ip: g.public_ip.clone(),
            public_country: g.public_country.clone(),
            last_error: g.last_error.clone(),
            reconnect_attempts: g.reconnect_attempts,
            dns_protection_active: g.dns_protection_active,
            kill_switch_active: g.kill_switch_active,
            tunnel_mode: if find_tap_driver_dir().is_some() {
                "Full-Device Layer-3 VPN (OpenVPN 2.6 + TAP-Windows6)".to_string()
            } else if wintun_available && g.openvpn_wintun_supported {
                "Full-Device Layer-3 VPN (OpenVPN 2.6 + WinTun)".to_string()
            } else {
                "Full-Device Layer-3 VPN (OpenVPN + TAP-Windows)".to_string()
            },
            is_elevated: is_elevated(),
            openvpn_available,
            wintun_available,
        }
    }

    pub async fn connect_auto(
        &self,
        country_code: Option<String>,
    ) -> Result<ConnectionStatus, String> {
        {
            let mut g = self.inner.lock().await;
            g.user_requested_disconnect = false;
            g.state = ConnectionState::Probing;
            g.last_error = None;
        }
        let prefer_443 = self.inner.lock().await.settings.prefer_tcp_443;
        let mut servers = self.get_servers().await;
        if servers.is_empty() {
            servers = self.refresh_servers(true).await?;
        }

        let target_cc = country_code
            .as_deref()
            .filter(|c| !c.is_empty() && !c.eq_ignore_ascii_case("AUTO"));
        let needs_country_probe = match target_cc {
            Some(cc) => {
                let in_cc: Vec<&VpnServer> = servers
                    .iter()
                    .filter(|s| s.country_code.eq_ignore_ascii_case(cc))
                    .collect();
                let has_reachable = in_cc.iter().any(|s| s.tcp_latency_ms.is_some());
                let has_unprobed_udp = !prefer_443
                    && in_cc
                        .iter()
                        .any(|s| s.proto.eq_ignore_ascii_case("udp") && !s.probe_attempted);
                !has_reachable || has_unprobed_udp
            }
            None => servers.iter().all(|s| s.tcp_latency_ms.is_none()),
        };
        if needs_country_probe {
            self.append_log("Probing fastest UDP/TCP relays before connecting...")
                .await;
            probe_server_batch_for_country(&mut servers, target_cc, 56, prefer_443).await;
            let mut g = self.inner.lock().await;
            g.servers = servers.clone();
        }

        let candidates = rank_candidate_servers(&servers, country_code.as_deref(), prefer_443);
        if candidates.is_empty() {
            let msg = "No matching servers found for selected country".to_string();
            let mut g = self.inner.lock().await;
            g.state = ConnectionState::Error;
            g.last_error = Some(msg.clone());
            return Err(msg);
        }

        const MAX_FAILOVER_RELAYS: usize = 5;
        let max_tries = candidates.len().min(MAX_FAILOVER_RELAYS);
        let mut last_err = String::new();

        for (idx, candidate) in candidates.into_iter().take(max_tries).enumerate() {
            if self.inner.lock().await.user_requested_disconnect {
                let msg = "Connection cancelled by user".to_string();
                let mut g = self.inner.lock().await;
                g.state = ConnectionState::Disconnected;
                return Err(msg);
            }
            if max_tries > 1 {
                self.append_log(format!(
                    "Relay attempt {}/{}: {} ({}:{} / {}, {:.1} Mbps, {} users)",
                    idx + 1,
                    max_tries,
                    candidate.hostname,
                    candidate.ip,
                    candidate.port,
                    candidate.proto.to_uppercase(),
                    candidate.speed_bps as f64 / 1_000_000.0,
                    candidate.num_sessions
                ))
                .await;
            }
            match self
                .connect_server_inner(candidate, Duration::from_secs(16), false)
                .await
            {
                Ok(status) => return Ok(status),
                Err(err) => {
                    let is_local_fatal = err.contains("Administrator privileges")
                        || err.contains("OpenVPN binary")
                        || err.contains("TAP-Windows6 driver install failed")
                        || err.contains("cancelled");
                    last_err = err;
                    if is_local_fatal {
                        break;
                    }
                }
            }
        }

        let final_err = if max_tries > 1
            && !last_err.contains("Administrator privileges")
            && !last_err.contains("OpenVPN binary")
            && !last_err.contains("cancelled")
        {
            format!("Tried {max_tries} relays — {last_err}")
        } else {
            last_err
        };
        let mut g = self.inner.lock().await;
        g.state = ConnectionState::Error;
        g.active_server = None;
        g.last_error = Some(final_err.clone());
        Err(final_err)
    }

    pub async fn connect_server_by_id(&self, server_id: &str) -> Result<ConnectionStatus, String> {
        let servers = self.get_servers().await;
        let found = servers
            .into_iter()
            .find(|s| s.id == server_id)
            .or_else(|| {
                load_custom_profiles()
                    .into_iter()
                    .find(|p| p.id == server_id)
                    .map(custom_to_vpn_server)
            })
            .ok_or_else(|| format!("Server '{server_id}' not found"))?;
        self.connect_server(found).await
    }

    pub async fn connect_server(&self, server: VpnServer) -> Result<ConnectionStatus, String> {
        self.connect_server_inner(server, Duration::from_secs(24), true)
            .await
    }

    async fn connect_server_inner(
        &self,
        server: VpnServer,
        handshake_timeout: Duration,
        reset_cancel_flag: bool,
    ) -> Result<ConnectionStatus, String> {
        let openvpn_path = find_openvpn_binary().ok_or_else(|| {
            "OpenVPN binary (openvpn.exe) was not found in resources or Program Files".to_string()
        })?;
        if !is_elevated() {
            let msg = "Administrator privileges are required on Windows to create a TAP/TUN adapter and update system routes. Relaunch Hopvorn as Administrator.".to_string();
            let mut g = self.inner.lock().await;
            g.state = ConnectionState::Error;
            g.last_error = Some(msg.clone());
            return Err(msg);
        }

        // Clean any previous tunnel/rules before starting this attempt.
        let _ = self.cleanup_failed_attempt().await;

        let (settings, _wintun_supported) = {
            let mut g = self.inner.lock().await;
            if reset_cancel_flag {
                g.user_requested_disconnect = false;
            }
            if g.user_requested_disconnect {
                return Err("Connection cancelled by user".to_string());
            }
            g.state = ConnectionState::Connecting;
            g.active_server = Some(server.clone());
            g.last_error = None;
            (g.settings.clone(), g.openvpn_wintun_supported)
        };

        self.append_log(format!(
            "Connecting to {} ({}:{} / {})...",
            server.hostname, server.ip, server.port, server.proto
        ))
        .await;

        let sanitized = sanitize_ovpn_config(&server.ovpn_config).map_err(|e| e.to_string())?;
        if sanitized.has_dev_tun {
            let ovpn_for_tap = openvpn_path.clone();
            let tap_res = tokio::task::spawn_blocking(move || ensure_tap_adapter(&ovpn_for_tap))
                .await
                .map_err(|e| format!("TAP adapter check failed: {e}"))?;
            match tap_res {
                Ok(tap_logs) => {
                    for line in tap_logs {
                        self.append_log(line).await;
                    }
                }
                Err(err) => {
                    self.append_log(format!("TAP-Windows6 setup error: {err}"))
                        .await;
                    let mut g = self.inner.lock().await;
                    g.state = ConnectionState::Error;
                    g.active_server = None;
                    g.last_error = Some(err.clone());
                    return Err(err);
                }
            }
        }
        let run_dir = app_data_dir().join("runtime");
        let _ = fs::create_dir_all(&run_dir);
        let ovpn_path = run_dir.join("active.ovpn");
        fs::write(&ovpn_path, &sanitized.sanitized_config).map_err(|e| e.to_string())?;

        // Prepare credentials file
        let temp_auth_path = if server.provider == "vpngate" {
            let p = run_dir.join("active.auth");
            fs::write(&p, "vpn\nvpn\n").map_err(|e| e.to_string())?;
            Some(p)
        } else if server.requires_credentials {
            if let Ok(Some(creds)) = load_profile_credentials(&server.id) {
                let p = run_dir.join("active.auth");
                fs::write(&p, format!("{}\n{}\n", creds.username, creds.password))
                    .map_err(|e| e.to_string())?;
                Some(p)
            } else {
                None
            }
        } else {
            None
        };

        // Snapshot DNS state before connecting and write crash recovery journal
        let dns_snapshots = snapshot_active_dns();
        let mut journal = RecoveryJournal {
            dirty: true,
            dns_snapshots,
            kill_switch_active: settings.kill_switch,
            dns_guard_active: settings.dns_leak_protection,
            active_pid: None,
            temp_auth_path: temp_auth_path.as_ref().map(|p| p.display().to_string()),
            temp_ovpn_path: Some(ovpn_path.display().to_string()),
        };
        let _ = save_recovery_journal(&journal);

        if settings.kill_switch {
            if let Err(e) = apply_kill_switch_rules(&server.ip, server.port, &server.proto) {
                self.append_log(format!("Kill switch setup failed: {e}"))
                    .await;
                let _ = save_recovery_journal(&RecoveryJournal::default());
                let mut g = self.inner.lock().await;
                g.state = ConnectionState::Error;
                g.last_error = Some(e.clone());
                return Err(e);
            }
            self.inner.lock().await.kill_switch_active = true;
            self.append_log("Kill switch firewall rules enabled.").await;
        }

        let mgmt_port = find_ephemeral_port().unwrap_or(27550);
        let mut cmd = Command::new(&openvpn_path);
        cmd.arg("--config").arg(&ovpn_path);
        cmd.arg("--management")
            .arg("127.0.0.1")
            .arg(mgmt_port.to_string());
        cmd.arg("--management-hold");
        cmd.arg("--verb").arg("3");

        if let Some(ref auth_file) = temp_auth_path {
            cmd.arg("--auth-user-pass").arg(auth_file);
        }
        if settings.dns_leak_protection {
            cmd.arg("--block-outside-dns");
            if !sanitized.has_ipv6_config {
                cmd.arg("--block-ipv6");
            }
        }
        if sanitized.has_dev_tun {
            // OpenVPN 2.6 Wintun requires NT AUTHORITY\SYSTEM; TAP-Windows6 operates cleanly under Administrator elevation.
            cmd.arg("--windows-driver").arg("tap-windows6");
        }

        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

        let mut child = cmd.spawn().map_err(|e| {
            if settings.kill_switch {
                remove_kill_switch_rules();
            }
            let _ = save_recovery_journal(&RecoveryJournal::default());
            format!("Failed to launch openvpn.exe: {e}")
        })?;

        let pid = child.id().unwrap_or(0);
        journal.active_pid = Some(pid);
        let _ = save_recovery_journal(&journal);

        if let Some(stdout) = child.stdout.take() {
            let ctrl = self.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stdout).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    ctrl.append_log(format!("[openvpn] {line}")).await;
                }
            });
        }
        if let Some(stderr) = child.stderr.take() {
            let ctrl = self.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    ctrl.append_log(format!("[openvpn:err] {line}")).await;
                }
            });
        }

        {
            let mut g = self.inner.lock().await;
            g.dns_protection_active = settings.dns_leak_protection;
            g.active_tunnel = Some(ActiveTunnel {
                child,
                pid,
                management_port: mgmt_port,
                temp_ovpn_path: ovpn_path.clone(),
                temp_auth_path: temp_auth_path.clone(),
            });
        }

        // Connect to OpenVPN management interface, release hold, and wait for CONNECTED or timeout
        let connect_result = wait_for_openvpn_connected(mgmt_port, handshake_timeout, self).await;

        // Clean temporary auth file after handshake attempt
        if let Some(ref auth_file) = temp_auth_path {
            let _ = fs::remove_file(auth_file);
        }

        match connect_result {
            Ok(()) => {
                let now_ms = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                {
                    let mut g = self.inner.lock().await;
                    g.state = ConnectionState::Connected;
                    g.connected_since_epoch_ms = Some(now_ms);
                    g.reconnect_attempts = 0;
                    g.last_error = None;
                }
                self.append_log("Tunnel CONNECTED. Verifying public IP...")
                    .await;
                let _ = self.refresh_public_ip().await;
                self.spawn_watchdog(pid);
                Ok(self.get_status().await)
            }
            Err(err) => {
                // Allow piped OpenVPN stdout/stderr readers a moment to flush diagnostics.
                tokio::time::sleep(Duration::from_millis(150)).await;
                let enriched_err = self.enrich_error_with_logs(err).await;
                self.append_log(format!("Connection failed: {enriched_err}"))
                    .await;
                let _ = self.cleanup_failed_attempt().await;
                let mut g = self.inner.lock().await;
                if g.user_requested_disconnect {
                    g.state = ConnectionState::Disconnected;
                } else {
                    g.state = ConnectionState::Error;
                    g.last_error = Some(enriched_err.clone());
                }
                g.active_server = None;
                Err(enriched_err)
            }
        }
    }

    async fn enrich_error_with_logs(&self, base_err: String) -> String {
        let logs = self.get_logs().await;
        let detail = logs.iter().rev().find(|l| {
            (l.contains("[openvpn]") || l.contains("[openvpn:err]"))
                && (l.contains("FATAL")
                    || l.contains("ERROR")
                    || l.contains("Server poll timeout")
                    || l.contains("TLS Error")
                    || l.contains("Wintun")
                    || l.contains("tap-windows6")
                    || l.contains("AUTH_FAILED"))
        });
        match detail {
            Some(line) if !base_err.contains("FATAL") && !base_err.contains("authentication") => {
                let trimmed = line.split("] ").skip(2).collect::<Vec<_>>().join("] ");
                let snippet = if trimmed.is_empty() {
                    line.as_str()
                } else {
                    trimmed.as_str()
                };
                format!("{base_err} ({snippet})")
            }
            _ => base_err,
        }
    }

    async fn cleanup_failed_attempt(&self) {
        let _ = self.cleanup_tunnel_only().await;
        let journal = load_recovery_journal();
        if journal.kill_switch_active || self.inner.lock().await.kill_switch_active {
            remove_kill_switch_rules();
        }
        if !journal.dns_snapshots.is_empty() {
            for msg in restore_dns_snapshots(&journal.dns_snapshots) {
                self.append_log(msg).await;
            }
        }
        let _ = save_recovery_journal(&RecoveryJournal::default());
        let mut g = self.inner.lock().await;
        g.kill_switch_active = false;
        g.dns_protection_active = false;
        g.connected_since_epoch_ms = None;
    }

    fn spawn_watchdog(&self, expected_pid: u32) {
        let ctrl = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(2)).await;
                let exited = {
                    let mut g = ctrl.inner.lock().await;
                    let Some(ref mut tun) = g.active_tunnel else {
                        break;
                    };
                    if tun.pid != expected_pid {
                        break;
                    }
                    matches!(tun.child.try_wait(), Ok(Some(_)))
                };
                if exited {
                    let (should_reconnect, prev_server, attempts, user_stop) = {
                        let g = ctrl.inner.lock().await;
                        (
                            g.settings.auto_reconnect,
                            g.active_server.clone(),
                            g.reconnect_attempts,
                            g.user_requested_disconnect,
                        )
                    };
                    if user_stop {
                        break;
                    }
                    ctrl.append_log("OpenVPN process exited unexpectedly.")
                        .await;
                    let _ = ctrl.cleanup_tunnel_only().await;

                    if should_reconnect && attempts < 3 {
                        if let Some(srv) = prev_server {
                            {
                                let mut g = ctrl.inner.lock().await;
                                g.state = ConnectionState::Reconnecting;
                                g.reconnect_attempts += 1;
                            }
                            ctrl.append_log(format!(
                                "Auto-reconnecting (attempt {}/3)...",
                                attempts + 1
                            ))
                            .await;
                            tokio::time::sleep(Duration::from_secs(2)).await;
                            let _ = ctrl.connect_server(srv).await;
                            break;
                        }
                    }

                    let mut g = ctrl.inner.lock().await;
                    g.state = ConnectionState::Error;
                    g.last_error = Some("VPN tunnel disconnected unexpectedly".into());
                    break;
                }
            }
        });
    }

    async fn cleanup_tunnel_only(&self) -> Result<(), String> {
        let tunnel = {
            let mut g = self.inner.lock().await;
            g.connected_since_epoch_ms = None;
            g.dns_protection_active = false;
            g.active_tunnel.take()
        };

        if let Some(mut tun) = tunnel {
            let _ = send_management_sigterm(tun.management_port).await;
            for _ in 0..10 {
                if matches!(tun.child.try_wait(), Ok(Some(_))) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            if !matches!(tun.child.try_wait(), Ok(Some(_))) {
                let _ = tun.child.kill().await;
                terminate_process_by_pid(tun.pid);
            }
            if let Some(ref auth) = tun.temp_auth_path {
                let _ = fs::remove_file(auth);
            }
            let _ = fs::remove_file(&tun.temp_ovpn_path);
        }
        Ok(())
    }

    pub async fn disconnect(&self) -> Result<ConnectionStatus, String> {
        {
            let mut g = self.inner.lock().await;
            g.user_requested_disconnect = true;
            if g.state != ConnectionState::Disconnected {
                g.state = ConnectionState::Disconnecting;
            }
        }
        self.append_log("Disconnecting VPN and restoring Windows networking...")
            .await;

        let _ = self.cleanup_tunnel_only().await;

        let journal = load_recovery_journal();
        if journal.kill_switch_active || self.inner.lock().await.kill_switch_active {
            remove_kill_switch_rules();
        }
        if !journal.dns_snapshots.is_empty() {
            for msg in restore_dns_snapshots(&journal.dns_snapshots) {
                self.append_log(msg).await;
            }
        }
        let _ = save_recovery_journal(&RecoveryJournal::default());

        {
            let mut g = self.inner.lock().await;
            g.state = ConnectionState::Disconnected;
            g.active_server = None;
            g.connected_since_epoch_ms = None;
            g.dns_protection_active = false;
            g.kill_switch_active = false;
            g.reconnect_attempts = 0;
        }
        let _ = self.refresh_public_ip().await;
        self.append_log("Disconnected cleanly.").await;
        Ok(self.get_status().await)
    }
}

fn custom_to_vpn_server(p: CustomProfile) -> VpnServer {
    VpnServer {
        id: p.id,
        provider: "custom".to_string(),
        hostname: p.name,
        ip: p.remote_host,
        port: p.remote_port,
        proto: p.proto,
        country_code: "CUSTOM".to_string(),
        country_name: "Custom Profile".to_string(),
        score: 0,
        ping_ms: None,
        tcp_latency_ms: None,
        probe_attempted: false,
        speed_bps: 0,
        num_sessions: 0,
        operator: "User Imported".to_string(),
        log_type: "User Controlled".to_string(),
        ovpn_config: p.ovpn_config,
        requires_credentials: p.has_credentials,
        is_volunteer_relay: false,
    }
}

fn find_ephemeral_port() -> Option<u16> {
    TcpListener::bind("127.0.0.1:0")
        .ok()
        .and_then(|l| l.local_addr().ok())
        .map(|a| a.port())
}

async fn send_management_sigterm(port: u16) -> Result<(), String> {
    let addr = format!("127.0.0.1:{port}");
    let Ok(Ok(mut stream)) =
        tokio::time::timeout(Duration::from_millis(800), TcpStream::connect(addr)).await
    else {
        return Ok(());
    };
    let _ = stream.write_all(b"signal SIGTERM\n").await;
    let _ = stream.flush().await;
    Ok(())
}

async fn wait_for_openvpn_connected(
    port: u16,
    timeout: Duration,
    ctrl: &ConnectionController,
) -> Result<(), String> {
    let addr = format!("127.0.0.1:{port}");
    let deadline = tokio::time::Instant::now() + timeout;

    let mut stream = loop {
        if tokio::time::Instant::now() >= deadline {
            return Err("Timed out connecting to OpenVPN management socket".into());
        }
        match TcpStream::connect(&addr).await {
            Ok(s) => break s,
            Err(_) => tokio::time::sleep(Duration::from_millis(150)).await,
        }
    };

    let (reader_half, mut writer_half) = stream.split();
    let mut reader = BufReader::new(reader_half);
    // Enable state notifications first; send `hold release` only after OpenVPN emits `>HOLD:`
    // so the release command cannot race ahead of OpenVPN's initial hold setup.
    let _ = writer_half.write_all(b"state on\r\n").await;
    let _ = writer_half.flush().await;

    let mut line = String::new();
    let mut last_state = String::from("INIT");
    let mut released_hold = false;
    loop {
        line.clear();
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Err(format!(
                "Timed out during OpenVPN handshake (last state: {last_state}). Relay may be busy or firewall/ISP is filtering OpenVPN"
            ));
        }
        match tokio::time::timeout(remaining, reader.read_line(&mut line)).await {
            Ok(Ok(0)) => {
                return Err(format!(
                    "OpenVPN management socket closed before CONNECTED (last state: {last_state})"
                ))
            }
            Ok(Ok(_)) => {
                let trimmed = line.trim();
                if trimmed.starts_with(">HOLD:") {
                    ctrl.append_log(format!("[mgmt] {trimmed}")).await;
                    if !released_hold {
                        released_hold = true;
                        let _ = writer_half.write_all(b"state on\r\nhold release\r\n").await;
                        let _ = writer_half.flush().await;
                    } else {
                        return Err(
                            "Relay rejected or reset OpenVPN session (re-entered HOLD)".into(),
                        );
                    }
                    continue;
                }
                if trimmed.contains("CONNECTED,SUCCESS") {
                    return Ok(());
                }
                if trimmed.contains("AUTH_FAILED") || trimmed.contains("Verification Failed") {
                    return Err("OpenVPN relay rejected authentication or session capacity".into());
                }
                if let Some(fatal) = trimmed.strip_prefix(">FATAL:") {
                    return Err(format!("OpenVPN fatal error: {}", fatal.trim()));
                }
                if trimmed.contains("EXITING") {
                    return Err(format!("OpenVPN exited during connect ({trimmed})"));
                }
                if trimmed.starts_with(">STATE:") {
                    let parts: Vec<&str> = trimmed.split(',').collect();
                    if let Some(st) = parts.get(1) {
                        last_state = (*st).to_string();
                    }
                    ctrl.append_log(format!("[state] {trimmed}")).await;
                }
            }
            Ok(Err(e)) => return Err(format!("Management read error: {e}")),
            Err(_) => {
                return Err(format!(
                    "Timed out during OpenVPN handshake (last state: {last_state}). Relay may be busy or firewall/ISP is filtering OpenVPN"
                ))
            }
        }
    }
}
