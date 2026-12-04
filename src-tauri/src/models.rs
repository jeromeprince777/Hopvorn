use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionState {
    Disconnected,
    Probing,
    Connecting,
    Connected,
    Reconnecting,
    Disconnecting,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VpnServer {
    pub id: String,
    pub provider: String,
    pub hostname: String,
    pub ip: String,
    pub port: u16,
    pub proto: String,
    pub country_code: String,
    pub country_name: String,
    pub score: u64,
    pub ping_ms: Option<u32>,
    pub tcp_latency_ms: Option<u32>,
    #[serde(default)]
    pub probe_attempted: bool,
    pub speed_bps: u64,
    pub num_sessions: u32,
    pub operator: String,
    pub log_type: String,
    pub ovpn_config: String,
    pub requires_credentials: bool,
    pub is_volunteer_relay: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CountrySummary {
    pub country_code: String,
    pub country_name: String,
    pub server_count: usize,
    pub best_latency_ms: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionStatus {
    pub state: ConnectionState,
    pub active_server: Option<VpnServer>,
    pub connected_since_epoch_ms: Option<u64>,
    pub duration_secs: u64,
    pub public_ip: Option<String>,
    pub public_country: Option<String>,
    pub last_error: Option<String>,
    pub reconnect_attempts: u32,
    pub dns_protection_active: bool,
    pub kill_switch_active: bool,
    pub tunnel_mode: String,
    pub is_elevated: bool,
    pub openvpn_available: bool,
    pub wintun_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub theme: String,
    pub auto_reconnect: bool,
    pub dns_leak_protection: bool,
    pub kill_switch: bool,
    pub start_with_windows: bool,
    pub prefer_tcp_443: bool,
    pub selected_country: String,
    #[serde(default = "default_settings_version")]
    pub settings_version: u32,
}

fn default_settings_version() -> u32 {
    2
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "dark".to_string(),
            auto_reconnect: true,
            dns_leak_protection: true,
            kill_switch: false,
            start_with_windows: false,
            prefer_tcp_443: false,
            selected_country: "AUTO".to_string(),
            settings_version: 2,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomProfile {
    pub id: String,
    pub name: String,
    pub remote_host: String,
    pub remote_port: u16,
    pub proto: String,
    pub ovpn_config: String,
    pub has_credentials: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdapterDnsSnapshot {
    pub interface_name: String,
    pub is_dhcp: bool,
    pub dns_servers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryJournal {
    pub dirty: bool,
    pub dns_snapshots: Vec<AdapterDnsSnapshot>,
    pub kill_switch_active: bool,
    pub dns_guard_active: bool,
    pub active_pid: Option<u32>,
    pub temp_auth_path: Option<String>,
    pub temp_ovpn_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticCheck {
    pub name: String,
    pub passed: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsReport {
    pub timestamp: String,
    pub is_elevated: bool,
    pub openvpn_path: Option<String>,
    pub openvpn_version: Option<String>,
    pub wintun_path: Option<String>,
    pub public_ip: Option<String>,
    pub public_country: Option<String>,
    pub active_dns_servers: Vec<String>,
    pub checks: Vec<DiagnosticCheck>,
    pub logs: Vec<String>,
}
