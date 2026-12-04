use crate::models::{CountrySummary, VpnServer};
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::Semaphore;

pub async fn probe_tcp_latency(host: &str, port: u16, timeout_ms: u64) -> Option<u32> {
    let target = format!("{host}:{port}");
    let start = Instant::now();
    let fut = async {
        if let Ok(addr) = target.parse::<SocketAddr>() {
            TcpStream::connect(addr).await
        } else {
            TcpStream::connect(&target).await
        }
    };
    match tokio::time::timeout(Duration::from_millis(timeout_ms), fut).await {
        Ok(Ok(_stream)) => Some(start.elapsed().as_millis().max(1) as u32),
        _ => None,
    }
}

pub async fn probe_udp_latency(host: &str, port: u16, timeout_ms: u64) -> Option<u32> {
    let target = format!("{host}:{port}");
    let sock = UdpSocket::bind("0.0.0.0:0").await.ok()?;
    let start = Instant::now();

    // OpenVPN P_CONTROL_HARD_RESET_CLIENT_V2 (opcode 7 -> 0x38) + 8-byte session id + ack/pid 0
    let mut pkt = [0u8; 14];
    pkt[0] = 0x38;
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    let sid = nanos.wrapping_mul(0xBF58_476D_1CE4_E5B9).to_be_bytes();
    pkt[1..9].copy_from_slice(&sid);

    let fut = async {
        if let Ok(addr) = target.parse::<SocketAddr>() {
            sock.send_to(&pkt, addr).await.ok()?;
        } else {
            sock.send_to(&pkt, &target).await.ok()?;
        }
        let mut buf = [0u8; 64];
        let (n, _) = sock.recv_from(&mut buf).await.ok()?;
        // P_CONTROL_HARD_RESET_SERVER_V2 is opcode 8 (top 5 bits == 8)
        if n >= 1 && (buf[0] >> 3) == 8 {
            Some(start.elapsed().as_millis().max(1) as u32)
        } else {
            None
        }
    };

    tokio::time::timeout(Duration::from_millis(timeout_ms), fut)
        .await
        .ok()
        .flatten()
}

pub async fn probe_server_batch(servers: &mut [VpnServer], max_probe: usize, prefer_tcp_443: bool) {
    probe_server_batch_for_country(servers, None, max_probe, prefer_tcp_443).await;
}

pub fn per_user_bps(s: &VpnServer) -> u64 {
    s.speed_bps / (s.num_sessions as u64 + 1).max(1)
}

pub async fn probe_server_batch_for_country(
    servers: &mut [VpnServer],
    country_code: Option<&str>,
    max_probe: usize,
    prefer_tcp_443: bool,
) {
    let target_country = country_code.filter(|c| !c.is_empty() && !c.eq_ignore_ascii_case("AUTO"));

    // Prioritize selected country, protocol mode (UDP unless firewall TCP-443 bypass is enabled),
    // and highest per-user bandwidth so fast uncongested relays are always probed first.
    let mut indices: Vec<usize> = (0..servers.len()).collect();
    indices.sort_by(|&a, &b| {
        let sa = &servers[a];
        let sb = &servers[b];
        let ca = target_country.map_or(0_u8, |cc| {
            if sa.country_code.eq_ignore_ascii_case(cc) {
                0
            } else {
                1
            }
        });
        let cb = target_country.map_or(0_u8, |cc| {
            if sb.country_code.eq_ignore_ascii_case(cc) {
                0
            } else {
                1
            }
        });
        let pa = if prefer_tcp_443 {
            if sa.proto.starts_with("tcp") && sa.port == 443 {
                0
            } else if sa.proto.starts_with("tcp") {
                1
            } else {
                2
            }
        } else if sa.proto.eq_ignore_ascii_case("udp") {
            0
        } else {
            1
        };
        let pb = if prefer_tcp_443 {
            if sb.proto.starts_with("tcp") && sb.port == 443 {
                0
            } else if sb.proto.starts_with("tcp") {
                1
            } else {
                2
            }
        } else if sb.proto.eq_ignore_ascii_case("udp") {
            0
        } else {
            1
        };
        ca.cmp(&cb)
            .then_with(|| pa.cmp(&pb))
            .then_with(|| per_user_bps(sb).cmp(&per_user_bps(sa)))
            .then_with(|| sb.score.cmp(&sa.score))
    });

    let sem = Arc::new(Semaphore::new(24));
    let mut handles = Vec::new();
    for idx in indices.into_iter().take(max_probe) {
        let srv = &servers[idx];
        let host = srv.ip.clone();
        let port = srv.port;
        let is_udp = srv.proto.eq_ignore_ascii_case("udp");
        let permit_sem = sem.clone();
        handles.push(tokio::spawn(async move {
            let _permit = permit_sem.acquire().await.ok();
            let lat = if is_udp {
                probe_udp_latency(&host, port, 1800).await
            } else {
                probe_tcp_latency(&host, port, 2000).await
            };
            (idx, lat)
        }));
    }

    for h in handles {
        if let Ok((idx, lat)) = h.await {
            servers[idx].probe_attempted = true;
            servers[idx].tcp_latency_ms = lat;
        }
    }
}

pub fn summarize_countries(servers: &[VpnServer]) -> Vec<CountrySummary> {
    let mut map: BTreeMap<String, CountrySummary> = BTreeMap::new();
    for srv in servers {
        let entry = map
            .entry(srv.country_code.clone())
            .or_insert_with(|| CountrySummary {
                country_code: srv.country_code.clone(),
                country_name: srv.country_name.clone(),
                server_count: 0,
                best_latency_ms: None,
            });
        entry.server_count += 1;
        if let Some(lat) = srv.tcp_latency_ms.or(srv.ping_ms) {
            entry.best_latency_ms = Some(match entry.best_latency_ms {
                Some(prev) => prev.min(lat),
                None => lat,
            });
        }
    }
    let mut list: Vec<CountrySummary> = map.into_values().collect();
    list.sort_by(|a, b| a.country_name.cmp(&b.country_name));
    list
}

fn effective_throughput_score(s: &VpnServer) -> u64 {
    let per_user_kbps = (per_user_bps(s) / 1_000).max(50);
    let proto_boost = if s.proto.eq_ignore_ascii_case("udp") {
        3
    } else {
        1
    };
    let lat = s.tcp_latency_ms.or(s.ping_ms).unwrap_or(250).max(20) as u64;
    (per_user_kbps * proto_boost * 200) / (lat + 80)
}

pub fn rank_candidate_servers(
    servers: &[VpnServer],
    country_code: Option<&str>,
    prefer_tcp_443: bool,
) -> Vec<VpnServer> {
    let target_country = country_code.filter(|c| !c.is_empty() && !c.eq_ignore_ascii_case("AUTO"));

    let mut filtered: Vec<VpnServer> = servers
        .iter()
        .filter(|s| match target_country {
            Some(c) => s.country_code.eq_ignore_ascii_case(c),
            None => s.provider != "custom",
        })
        .cloned()
        .collect();

    if filtered.is_empty() && target_country.is_none() {
        filtered = servers.to_vec();
    }

    filtered.sort_by_key(|s| {
        // Tier 0: verified reachable; Tier 1: unprobed; Tier 2: probed & unreachable
        let reach_tier = if s.tcp_latency_ms.is_some() {
            0_u64
        } else if !s.probe_attempted {
            1_u64
        } else {
            2_u64
        };
        if prefer_tcp_443 {
            let port_rank = if s.proto.starts_with("tcp") && s.port == 443 {
                0_u64
            } else if s.proto.starts_with("tcp") {
                1_u64
            } else {
                2_u64
            };
            let lat = s.tcp_latency_ms.or(s.ping_ms).unwrap_or(9999) as u64;
            let inv_eff = u64::MAX - effective_throughput_score(s);
            (reach_tier, port_rank, lat, inv_eff)
        } else {
            let proto_tier = if s.proto.eq_ignore_ascii_case("udp") {
                0_u64
            } else {
                1_u64
            };
            let inv_eff = u64::MAX - effective_throughput_score(s);
            let lat = s.tcp_latency_ms.or(s.ping_ms).unwrap_or(9999) as u64;
            (reach_tier, proto_tier, inv_eff, lat)
        }
    });

    filtered
}

pub fn select_best_server(
    servers: &[VpnServer],
    country_code: Option<&str>,
    prefer_tcp_443: bool,
) -> Option<VpnServer> {
    rank_candidate_servers(servers, country_code, prefer_tcp_443)
        .into_iter()
        .next()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mock_server(
        id: &str,
        cc: &str,
        port: u16,
        proto: &str,
        lat: Option<u32>,
        score: u64,
    ) -> VpnServer {
        VpnServer {
            id: id.to_string(),
            provider: "vpngate".to_string(),
            hostname: id.to_string(),
            ip: "1.2.3.4".to_string(),
            port,
            proto: proto.to_string(),
            country_code: cc.to_string(),
            country_name: cc.to_string(),
            score,
            ping_ms: Some(50),
            tcp_latency_ms: lat,
            probe_attempted: lat.is_some(),
            speed_bps: 100_000_000,
            num_sessions: 1,
            operator: "op".to_string(),
            log_type: "2weeks".to_string(),
            ovpn_config: "client\ndev tun\nremote 1.2.3.4 443\n".to_string(),
            requires_credentials: true,
            is_volunteer_relay: true,
        }
    }

    #[test]
    fn selects_reachable_port_443_server_first() {
        let servers = vec![
            mock_server("s1", "JP", 1387, "tcp", None, 900_000),
            mock_server("s2", "JP", 443, "tcp", Some(180), 500_000),
            mock_server("s3", "KR", 443, "tcp", Some(90), 400_000),
        ];
        let best_all = select_best_server(&servers, Some("AUTO"), true).unwrap();
        assert_eq!(best_all.id, "s3");
        let best_jp = select_best_server(&servers, Some("JP"), true).unwrap();
        assert_eq!(best_jp.id, "s2");
        let summary = summarize_countries(&servers);
        assert_eq!(summary.len(), 2);

        let ranked_jp = rank_candidate_servers(&servers, Some("JP"), true);
        assert_eq!(ranked_jp.len(), 2);
        assert_eq!(ranked_jp[0].id, "s2");
        assert_eq!(ranked_jp[1].id, "s1");
    }

    #[test]
    fn prefers_fast_uncongested_udp_over_congested_tcp_443() {
        let mut congested_tcp = mock_server("tcp_slow", "JP", 443, "tcp", Some(140), 900_000);
        congested_tcp.speed_bps = 200_000_000;
        congested_tcp.num_sessions = 200;

        let mut fast_udp = mock_server("udp_fast", "JP", 1893, "udp", Some(160), 800_000);
        fast_udp.speed_bps = 950_000_000;
        fast_udp.num_sessions = 20;

        let ranked = rank_candidate_servers(&[congested_tcp, fast_udp], Some("JP"), false);
        assert_eq!(ranked[0].id, "udp_fast");
    }
}
