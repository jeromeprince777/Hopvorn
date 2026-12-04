use crate::models::{CustomProfile, VpnServer};
use crate::networking::ovpn_sanitizer::{sanitize_ovpn_config, OvpnParseError};
use crate::providers::{ProviderError, VpnProvider};
use crate::storage::{
    delete_profile_credentials, load_custom_profiles, save_custom_profiles,
    save_profile_credentials, StoredCredential,
};
use chrono::Utc;
use std::future::Future;
use std::pin::Pin;
use uuid::Uuid;

pub struct CustomOvpnProvider;

impl VpnProvider for CustomOvpnProvider {
    fn id(&self) -> &'static str {
        "custom"
    }

    fn display_name(&self) -> &'static str {
        "Imported Custom OpenVPN Profiles"
    }

    fn fetch_servers<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<VpnServer>, ProviderError>> + Send + 'a>> {
        Box::pin(async move {
            let profiles = load_custom_profiles();
            Ok(profiles
                .into_iter()
                .map(|p| VpnServer {
                    id: p.id.clone(),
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
                })
                .collect())
        })
    }
}

pub fn import_custom_ovpn(
    name: &str,
    raw_ovpn: &str,
    username: Option<String>,
    password: Option<String>,
) -> Result<CustomProfile, OvpnParseError> {
    let sanitized = sanitize_ovpn_config(raw_ovpn)?;
    let id = format!("custom:{}", Uuid::new_v4());
    let has_credentials = username
        .as_ref()
        .is_some_and(|u| !u.trim().is_empty())
        && password.is_some();

    if has_credentials {
        let creds = StoredCredential {
            username: username.unwrap_or_default(),
            password: password.unwrap_or_default(),
        };
        let _ = save_profile_credentials(&id, &creds);
    }

    let profile = CustomProfile {
        id,
        name: if name.trim().is_empty() {
            format!("{} ({})", sanitized.remote_host, sanitized.remote_port)
        } else {
            name.trim().to_string()
        },
        remote_host: sanitized.remote_host,
        remote_port: sanitized.remote_port,
        proto: sanitized.proto,
        ovpn_config: sanitized.sanitized_config,
        has_credentials,
        created_at: Utc::now().to_rfc3339(),
    };

    let mut profiles = load_custom_profiles();
    profiles.push(profile.clone());
    let _ = save_custom_profiles(&profiles);

    Ok(profile)
}

pub fn remove_custom_ovpn(profile_id: &str) -> bool {
    let mut profiles = load_custom_profiles();
    let orig_len = profiles.len();
    profiles.retain(|p| p.id != profile_id);
    if profiles.len() != orig_len {
        let _ = save_custom_profiles(&profiles);
        let _ = delete_profile_credentials(profile_id);
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_and_remove_custom_profile_roundtrip() {
        let ovpn = "client\ndev tun\nproto tcp\nremote vpn.example.org 443\nup /bin/sh\n";
        let prof = import_custom_ovpn(
            "UnitTestProfile",
            ovpn,
            Some("alice".into()),
            Some("s3cr3t".into()),
        )
        .expect("import profile");
        assert_eq!(prof.remote_host, "vpn.example.org");
        assert_eq!(prof.remote_port, 443);
        assert!(!prof.ovpn_config.contains("up /bin/sh"));
        assert!(prof.has_credentials);
        assert!(remove_custom_ovpn(&prof.id));
    }
}
