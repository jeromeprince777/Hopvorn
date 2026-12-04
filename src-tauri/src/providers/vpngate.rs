use crate::models::VpnServer;
use crate::networking::ovpn_sanitizer::sanitize_ovpn_config;
use crate::providers::{ProviderError, VpnProvider};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

const VPNGATE_OFFICIAL_HTTPS: &str = "https://www.vpngate.net/api/iphone/";
const VPNGATE_OFFICIAL_HTML: &str = "https://www.vpngate.net/en/";
const VPNGATE_MIRROR_LATEST: &str =
    "https://raw.githubusercontent.com/GeorgeXie2333/vpngate-list-mirror/main/latest.json";
const VPNGATE_MIRROR_CSV: &str =
    "https://raw.githubusercontent.com/GeorgeXie2333/vpngate-list-mirror/main/data/vpngate.csv";

#[derive(Debug, Deserialize)]
struct MirrorLatest {
    files: HashMap<String, MirrorFileMeta>,
}

#[derive(Debug, Deserialize)]
struct MirrorFileMeta {
    sha256: String,
}

pub struct VpnGateProvider {
    client: reqwest::Client,
}

impl Default for VpnGateProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl VpnGateProvider {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(12))
            .user_agent("Hopvorn/1.0 (Clean-Room OpenVPN Client)")
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { client }
    }

    async fn fetch_official_csv(&self) -> Result<String, ProviderError> {
        let resp = self
            .client
            .get(VPNGATE_OFFICIAL_HTTPS)
            .send()
            .await
            .map_err(|e| ProviderError::Http(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(ProviderError::Http(format!(
                "vpngate.net returned HTTP {}",
                resp.status()
            )));
        }
        let text = resp
            .text()
            .await
            .map_err(|e| ProviderError::Http(e.to_string()))?;
        if !text.contains("*vpn_servers") && !text.contains("#HostName") {
            return Err(ProviderError::Parse(
                "vpngate.net returned empty or non-CSV body".into(),
            ));
        }
        Ok(text)
    }

    async fn fetch_verified_mirror_csv(&self) -> Result<String, ProviderError> {
        let latest: MirrorLatest = self
            .client
            .get(VPNGATE_MIRROR_LATEST)
            .send()
            .await
            .map_err(|e| ProviderError::Http(format!("mirror index: {e}")))?
            .error_for_status()
            .map_err(|e| ProviderError::Http(format!("mirror index status: {e}")))?
            .json()
            .await
            .map_err(|e| ProviderError::Parse(format!("mirror latest.json: {e}")))?;

        let expected_sha = latest
            .files
            .get("data/vpngate.csv")
            .map(|f| f.sha256.to_ascii_lowercase())
            .ok_or_else(|| {
                ProviderError::Integrity("data/vpngate.csv digest missing in latest.json".into())
            })?;

        let bytes = self
            .client
            .get(VPNGATE_MIRROR_CSV)
            .send()
            .await
            .map_err(|e| ProviderError::Http(format!("mirror csv: {e}")))?
            .error_for_status()
            .map_err(|e| ProviderError::Http(format!("mirror csv status: {e}")))?
            .bytes()
            .await
            .map_err(|e| ProviderError::Http(format!("mirror csv body: {e}")))?;

        let actual_sha = hex::encode(Sha256::digest(&bytes)).to_ascii_lowercase();
        if actual_sha != expected_sha {
            return Err(ProviderError::Integrity(format!(
                "SHA-256 mismatch for mirror CSV: expected {expected_sha}, got {actual_sha}"
            )));
        }

        String::from_utf8(bytes.to_vec())
            .map_err(|e| ProviderError::Parse(format!("mirror csv utf8: {e}")))
    }

    async fn fetch_udp_port_map(&self) -> HashMap<String, u16> {
        let fut = async {
            let resp = self.client.get(VPNGATE_OFFICIAL_HTML).send().await.ok()?;
            if !resp.status().is_success() {
                return None;
            }
            let html = resp.text().await.ok()?;
            Some(parse_vpngate_udp_ports(&html))
        };
        tokio::time::timeout(Duration::from_secs(9), fut)
            .await
            .ok()
            .flatten()
            .unwrap_or_default()
    }
}

impl VpnProvider for VpnGateProvider {
    fn id(&self) -> &'static str {
        "vpngate"
    }

    fn display_name(&self) -> &'static str {
        "VPN Gate Public Academic Relay Directory"
    }

    fn fetch_servers<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<VpnServer>, ProviderError>> + Send + 'a>> {
        Box::pin(async move {
            let (csv_res, udp_ports) =
                tokio::join!(self.fetch_official_csv(), self.fetch_udp_port_map());
            let csv_text = match csv_res {
                Ok(text) => text,
                Err(_) => self.fetch_verified_mirror_csv().await?,
            };
            parse_vpngate_csv_with_udp(&csv_text, &udp_ports)
        })
    }
}

pub fn parse_vpngate_udp_ports(html: &str) -> HashMap<String, u16> {
    let mut map = HashMap::new();
    for chunk in html.split("do_openvpn.aspx?").skip(1) {
        let end = chunk
            .find(['"', '\'', '<', ' ', '>'])
            .unwrap_or(chunk.len());
        let qs = chunk[..end].replace("&amp;", "&");
        let mut ip: Option<String> = None;
        let mut udp: Option<u16> = None;
        for param in qs.split('&') {
            if let Some(val) = param.strip_prefix("ip=") {
                let clean = val.trim();
                if !clean.is_empty() {
                    ip = Some(clean.to_string());
                }
            } else if let Some(val) = param.strip_prefix("udp=") {
                if let Ok(port) = val.trim().parse::<u16>() {
                    if port > 0 {
                        udp = Some(port);
                    }
                }
            }
        }
        if let (Some(addr), Some(port)) = (ip, udp) {
            map.insert(addr, port);
        }
    }
    map
}

pub fn rewrite_ovpn_for_udp(config: &str, host: &str, udp_port: u16) -> String {
    let mut out = Vec::with_capacity(config.lines().count());
    let mut replaced_remote = false;
    for raw_line in config.lines() {
        let trimmed = raw_line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("proto ") {
            out.push("proto udp".to_string());
        } else if lower.starts_with("remote ") && !replaced_remote {
            out.push(format!("remote {host} {udp_port}"));
            replaced_remote = true;
        } else {
            out.push(raw_line.to_string());
        }
    }
    if !replaced_remote {
        out.insert(0, format!("remote {host} {udp_port}"));
    }
    out.join("\n") + "\n"
}

pub fn parse_vpngate_csv(raw: &str) -> Result<Vec<VpnServer>, ProviderError> {
    parse_vpngate_csv_with_udp(raw, &HashMap::new())
}

pub fn parse_vpngate_csv_with_udp(
    raw: &str,
    udp_ports: &HashMap<String, u16>,
) -> Result<Vec<VpnServer>, ProviderError> {
    let mut lines = raw.lines();
    let mut header_line: Option<String> = None;
    let mut data_lines = Vec::new();

    for line in lines.by_ref() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed == "*vpn_servers" || trimmed == "*" {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("#HostName") {
            header_line = Some(format!("HostName{rest}"));
            continue;
        }
        if trimmed.starts_with('#') {
            continue;
        }
        data_lines.push(trimmed.to_string());
    }

    let header = header_line.unwrap_or_else(|| {
        "HostName,IP,Score,Ping,Speed,CountryLong,CountryShort,NumVpnSessions,Uptime,TotalUsers,TotalTraffic,LogType,Operator,Message,OpenVPN_ConfigData_Base64".to_string()
    });
    let combined = format!("{header}\n{}", data_lines.join("\n"));

    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .from_reader(combined.as_bytes());

    let headers = reader
        .headers()
        .map_err(|e| ProviderError::Parse(e.to_string()))?
        .clone();

    let col = |name: &str| headers.iter().position(|h| h == name);
    let idx_host = col("HostName");
    let idx_ip = col("IP");
    let idx_score = col("Score");
    let idx_ping = col("Ping");
    let idx_speed = col("Speed");
    let idx_clong = col("CountryLong");
    let idx_cshort = col("CountryShort");
    let idx_sess = col("NumVpnSessions");
    let idx_log = col("LogType");
    let idx_op = col("Operator");
    let idx_b64 = col("OpenVPN_ConfigData_Base64");

    let mut servers = Vec::new();
    for rec in reader.records().flatten() {
        let get = |i: Option<usize>| i.and_then(|idx| rec.get(idx)).unwrap_or("").trim();
        let b64 = get(idx_b64);
        if b64.is_empty() {
            continue;
        }
        let Ok(decoded) = B64.decode(b64) else {
            continue;
        };
        let Ok(ovpn_raw) = String::from_utf8(decoded) else {
            continue;
        };
        let Ok(sanitized) = sanitize_ovpn_config(&ovpn_raw) else {
            continue;
        };

        let hostname = get(idx_host).to_string();
        let ip = get(idx_ip).to_string();
        let country_code = get(idx_cshort).to_ascii_uppercase();
        let country_name = get(idx_clong).to_string();
        let score = get(idx_score).parse::<u64>().unwrap_or(0);
        let ping_ms = get(idx_ping).parse::<u32>().ok();
        let speed_bps = get(idx_speed).parse::<u64>().unwrap_or(0);
        let num_sessions = get(idx_sess).parse::<u32>().unwrap_or(0);
        let log_type = get(idx_log).to_string();
        let operator = get(idx_op).to_string();

        let resolved_ip = if ip.is_empty() {
            sanitized.remote_host.clone()
        } else {
            ip.clone()
        };
        let resolved_host = if hostname.is_empty() {
            resolved_ip.clone()
        } else {
            hostname
        };
        let resolved_cc = if country_code.is_empty() {
            "XX".to_string()
        } else {
            country_code
        };
        let resolved_cname = if country_name.is_empty() {
            "Unknown".to_string()
        } else {
            country_name
        };

        // Add fast native UDP endpoint when published alongside TCP in VPN Gate's web directory.
        if !sanitized.proto.eq_ignore_ascii_case("udp") {
            if let Some(&udp_port) = udp_ports.get(&resolved_ip) {
                let udp_ovpn =
                    rewrite_ovpn_for_udp(&sanitized.sanitized_config, &resolved_ip, udp_port);
                servers.push(VpnServer {
                    id: format!("vg:{resolved_ip}:{udp_port}:udp"),
                    provider: "vpngate".to_string(),
                    hostname: resolved_host.clone(),
                    ip: resolved_ip.clone(),
                    port: udp_port,
                    proto: "udp".to_string(),
                    country_code: resolved_cc.clone(),
                    country_name: resolved_cname.clone(),
                    score,
                    ping_ms,
                    tcp_latency_ms: None,
                    probe_attempted: false,
                    speed_bps,
                    num_sessions,
                    operator: operator.clone(),
                    log_type: log_type.clone(),
                    ovpn_config: udp_ovpn,
                    requires_credentials: true,
                    is_volunteer_relay: true,
                });
            }
        }

        let id = format!(
            "vg:{}:{}:{}",
            resolved_ip, sanitized.remote_port, sanitized.proto
        );

        servers.push(VpnServer {
            id,
            provider: "vpngate".to_string(),
            hostname: resolved_host,
            ip: resolved_ip,
            port: sanitized.remote_port,
            proto: sanitized.proto,
            country_code: resolved_cc,
            country_name: resolved_cname,
            score,
            ping_ms,
            tcp_latency_ms: None,
            probe_attempted: false,
            speed_bps,
            num_sessions,
            operator,
            log_type,
            ovpn_config: sanitized.sanitized_config,
            requires_credentials: true,
            is_volunteer_relay: true,
        });
    }

    if servers.is_empty() {
        return Err(ProviderError::Parse(
            "No valid OpenVPN servers decoded from VPN Gate CSV".into(),
        ));
    }

    Ok(servers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vpngate_csv_row() {
        let ovpn = "client\ndev tun\nproto tcp\nremote 219.100.37.212 443\n";
        let b64 = B64.encode(ovpn.as_bytes());
        let csv = format!(
            "*vpn_servers\n#HostName,IP,Score,Ping,Speed,CountryLong,CountryShort,NumVpnSessions,Uptime,TotalUsers,TotalTraffic,LogType,Operator,Message,OpenVPN_ConfigData_Base64\nvpn123,219.100.37.212,808779,27,197804539,Japan,JP,9,1000,500,100000,2weeks,University of Tsukuba,,{b64}\n*\n"
        );
        let parsed = parse_vpngate_csv(&csv).expect("parse csv");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].country_code, "JP");
        assert_eq!(parsed[0].port, 443);
        assert_eq!(parsed[0].proto, "tcp");
        assert!(parsed[0].is_volunteer_relay);

        let html = r#"<a href="do_openvpn.aspx?fqdn=vpn123&ip=219.100.37.212&tcp=443&udp=1195&sid=1">Go</a>"#;
        let udp_map = parse_vpngate_udp_ports(html);
        assert_eq!(udp_map.get("219.100.37.212"), Some(&1195));
        let dual = parse_vpngate_csv_with_udp(&csv, &udp_map).expect("parse dual");
        assert_eq!(dual.len(), 2);
        assert_eq!(dual[0].proto, "udp");
        assert_eq!(dual[0].port, 1195);
        assert!(dual[0].ovpn_config.contains("proto udp"));
        assert!(dual[0].ovpn_config.contains("remote 219.100.37.212 1195"));
    }
}
