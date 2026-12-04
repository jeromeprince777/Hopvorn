use thiserror::Error;

#[derive(Error, Debug)]
pub enum OvpnParseError {
    #[error("Empty OpenVPN configuration")]
    Empty,
    #[error("Missing valid remote <host> <port> directive")]
    MissingRemote,
    #[error("Unbalanced XML block in OpenVPN config: {0}")]
    UnbalancedBlock(String),
}

#[derive(Debug, Clone)]
pub struct SanitizedOvpn {
    pub remote_host: String,
    pub remote_port: u16,
    pub proto: String,
    pub has_dev_tun: bool,
    pub has_ipv6_config: bool,
    pub needs_auth_user_pass: bool,
    pub sanitized_config: String,
    pub stripped_directives: Vec<String>,
}

const BLOCKED_DIRECTIVES: &[&str] = &[
    "up",
    "down",
    "route-up",
    "route-pre-down",
    "ipchange",
    "client-connect",
    "client-disconnect",
    "learn-address",
    "tls-verify",
    "script-security",
    "plugin",
    "setenv",
    "management",
    "auth-user-pass",
    "log",
    "log-append",
    "status",
    "writepid",
    "daemon",
    "chroot",
    "cd",
];

pub fn sanitize_ovpn_config(raw: &str) -> Result<SanitizedOvpn, OvpnParseError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(OvpnParseError::Empty);
    }

    let mut out_lines = Vec::new();
    let mut stripped = Vec::new();
    let mut remote_host: Option<String> = None;
    let mut remote_port: Option<u16> = None;
    let mut proto = "udp".to_string();
    let mut has_dev_tun = false;
    let mut has_ipv6_config = false;
    let mut needs_auth_user_pass = false;
    let mut has_client = false;
    let mut in_inline_block: Option<String> = None;

    for raw_line in trimmed.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }

        if let Some(ref tag) = in_inline_block {
            out_lines.push(line.to_string());
            if line.eq_ignore_ascii_case(&format!("</{tag}>")) {
                in_inline_block = None;
            }
            continue;
        }

        if line.starts_with('<') && line.ends_with('>') && !line.starts_with("</") {
            let tag = line.trim_matches(|c| c == '<' || c == '>').to_lowercase();
            if matches!(
                tag.as_str(),
                "ca" | "cert"
                    | "key"
                    | "tls-auth"
                    | "tls-crypt"
                    | "tls-crypt-v2"
                    | "extra-certs"
                    | "crl-verify"
            ) {
                in_inline_block = Some(tag);
                out_lines.push(line.to_string());
                continue;
            } else {
                stripped.push(line.to_string());
                continue;
            }
        }

        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.is_empty() {
            continue;
        }
        let directive = parts[0].to_ascii_lowercase();

        if directive == "auth-user-pass" {
            needs_auth_user_pass = true;
            stripped.push(directive);
            continue;
        }

        if BLOCKED_DIRECTIVES.contains(&directive.as_str()) {
            stripped.push(directive);
            continue;
        }

        if directive == "client" {
            has_client = true;
        } else if directive == "dev" && parts.get(1).is_some_and(|v| v.eq_ignore_ascii_case("tun"))
        {
            has_dev_tun = true;
        } else if matches!(directive.as_str(), "ifconfig-ipv6" | "route-ipv6") {
            has_ipv6_config = true;
        } else if directive == "proto" {
            if let Some(p) = parts.get(1) {
                proto = p.to_ascii_lowercase();
            }
        } else if directive == "remote" && parts.len() >= 3 && remote_host.is_none() {
            if let Ok(port) = parts[2].parse::<u16>() {
                remote_host = Some(parts[1].to_string());
                remote_port = Some(port);
            }
        }

        out_lines.push(line.to_string());
    }

    if let Some(unclosed) = in_inline_block {
        return Err(OvpnParseError::UnbalancedBlock(unclosed));
    }

    let (Some(host), Some(port)) = (remote_host, remote_port) else {
        return Err(OvpnParseError::MissingRemote);
    };

    if !has_client {
        out_lines.insert(0, "client".to_string());
    }

    // Ensure safe defaults & throughput tuning for OpenVPN 2.6 + VPN Gate relays
    let defaults = [
        (
            "data-ciphers",
            "data-ciphers AES-128-GCM:AES-256-GCM:CHACHA20-POLY1305:AES-128-CBC",
        ),
        ("data-ciphers-fallback", "data-ciphers-fallback AES-128-CBC"),
        ("sndbuf", "sndbuf 524288"),
        ("rcvbuf", "rcvbuf 524288"),
        ("mssfix", "mssfix 1400"),
        ("nobind", "nobind"),
        ("auth-nocache", "auth-nocache"),
        ("connect-retry-max", "connect-retry-max 1"),
        ("connect-timeout", "connect-timeout 6"),
        ("hand-window", "hand-window 12"),
    ];
    for (directive, line) in defaults {
        let present = out_lines.iter().any(|l| {
            l.split_whitespace()
                .next()
                .is_some_and(|d| d.eq_ignore_ascii_case(directive))
        });
        if !present {
            out_lines.push(line.to_string());
        }
    }

    Ok(SanitizedOvpn {
        remote_host: host,
        remote_port: port,
        proto,
        has_dev_tun,
        has_ipv6_config,
        needs_auth_user_pass,
        sanitized_config: out_lines.join("\n") + "\n",
        stripped_directives: stripped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_script_hooks_and_keeps_certs() {
        let raw = r#"
# comment
client
dev tun
proto tcp
remote 219.100.37.212 443
script-security 2
up /tmp/evil.sh
down cmd.exe
auth-user-pass
<ca>
-----BEGIN CERTIFICATE-----
TEST
-----END CERTIFICATE-----
</ca>
"#;
        let res = sanitize_ovpn_config(raw).expect("valid config");
        assert_eq!(res.remote_host, "219.100.37.212");
        assert_eq!(res.remote_port, 443);
        assert_eq!(res.proto, "tcp");
        assert!(res.has_dev_tun);
        assert!(res.needs_auth_user_pass);
        assert!(!res.sanitized_config.contains("script-security"));
        assert!(!res.sanitized_config.contains("/tmp/evil.sh"));
        assert!(res.sanitized_config.contains("<ca>"));
        assert!(res.sanitized_config.contains("data-ciphers"));
    }

    #[test]
    fn rejects_missing_remote() {
        let err = sanitize_ovpn_config("client\ndev tun\n").unwrap_err();
        assert!(matches!(err, OvpnParseError::MissingRemote));
    }

    #[test]
    fn adds_fallback_cipher_fast_handshake_and_detects_ipv6() {
        let ipv4_cfg = "client\ndev tun\nproto tcp\nremote 1.2.3.4 443\ndata-ciphers AES-128-CBC\n";
        let res = sanitize_ovpn_config(ipv4_cfg).unwrap();
        assert!(!res.has_ipv6_config);
        assert!(res
            .sanitized_config
            .contains("data-ciphers-fallback AES-128-CBC"));
        assert!(res.sanitized_config.contains("sndbuf 524288"));
        assert!(res.sanitized_config.contains("rcvbuf 524288"));
        assert!(res.sanitized_config.contains("mssfix 1400"));
        assert!(res.sanitized_config.contains("auth-nocache"));
        assert!(res.sanitized_config.contains("connect-timeout 6"));
        assert!(res.sanitized_config.contains("hand-window 12"));

        let ipv6_cfg = "client\ndev tun\nremote 1.2.3.4 443\nroute-ipv6 ::/0\n";
        assert!(sanitize_ovpn_config(ipv6_cfg).unwrap().has_ipv6_config);
    }
}
