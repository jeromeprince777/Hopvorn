use crate::models::{AppSettings, CustomProfile, RecoveryJournal};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum StorageError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("DPAPI protection failed: {0}")]
    Dpapi(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredCredential {
    pub username: String,
    pub password: String,
}

pub fn app_data_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let dir = PathBuf::from(local).join("Hopvorn");
        let _ = fs::create_dir_all(&dir);
        return dir;
    }
    let dir = std::env::temp_dir().join("Hopvorn");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn load_settings() -> AppSettings {
    let path = app_data_dir().join("settings.json");
    match fs::read_to_string(&path) {
        Ok(raw) => {
            let mut s: AppSettings = serde_json::from_str(&raw).unwrap_or_default();
            // Migrate v1 configs (which had preferTcp443 defaulted true) to speed-first UDP default.
            if !raw.contains("settingsVersion") || s.settings_version < 2 {
                s.prefer_tcp_443 = false;
                s.settings_version = 2;
                let _ = save_settings(&s);
            }
            s
        }
        Err(_) => AppSettings::default(),
    }
}

pub fn save_settings(settings: &AppSettings) -> Result<(), StorageError> {
    let path = app_data_dir().join("settings.json");
    let json = serde_json::to_string_pretty(settings)?;
    fs::write(path, json)?;
    Ok(())
}

pub fn load_custom_profiles() -> Vec<CustomProfile> {
    let path = app_data_dir().join("profiles.json");
    match fs::read_to_string(&path) {
        Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

pub fn save_custom_profiles(profiles: &[CustomProfile]) -> Result<(), StorageError> {
    let path = app_data_dir().join("profiles.json");
    let json = serde_json::to_string_pretty(profiles)?;
    fs::write(path, json)?;
    Ok(())
}

pub fn load_recovery_journal() -> RecoveryJournal {
    let path = app_data_dir().join("recovery-state.json");
    match fs::read_to_string(&path) {
        Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
        Err(_) => RecoveryJournal::default(),
    }
}

pub fn save_recovery_journal(journal: &RecoveryJournal) -> Result<(), StorageError> {
    let path = app_data_dir().join("recovery-state.json");
    let json = serde_json::to_string_pretty(journal)?;
    fs::write(path, json)?;
    Ok(())
}

#[cfg(windows)]
pub fn dpapi_protect(plaintext: &[u8]) -> Result<Vec<u8>, StorageError> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    unsafe {
        let input = CRYPT_INTEGER_BLOB {
            cbData: plaintext.len() as u32,
            pbData: plaintext.as_ptr() as *mut u8,
        };
        let mut output = CRYPT_INTEGER_BLOB::default();
        CryptProtectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|e| StorageError::Dpapi(e.to_string()))?;

        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let result = slice.to_vec();
        let _ = LocalFree(HLOCAL(output.pbData as *mut _));
        Ok(result)
    }
}

#[cfg(windows)]
pub fn dpapi_unprotect(ciphertext: &[u8]) -> Result<Vec<u8>, StorageError> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    unsafe {
        let input = CRYPT_INTEGER_BLOB {
            cbData: ciphertext.len() as u32,
            pbData: ciphertext.as_ptr() as *mut u8,
        };
        let mut output = CRYPT_INTEGER_BLOB::default();
        CryptUnprotectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
        .map_err(|e| StorageError::Dpapi(e.to_string()))?;

        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let result = slice.to_vec();
        let _ = LocalFree(HLOCAL(output.pbData as *mut _));
        Ok(result)
    }
}

#[cfg(not(windows))]
pub fn dpapi_protect(plaintext: &[u8]) -> Result<Vec<u8>, StorageError> {
    Ok(plaintext.to_vec())
}

#[cfg(not(windows))]
pub fn dpapi_unprotect(ciphertext: &[u8]) -> Result<Vec<u8>, StorageError> {
    Ok(ciphertext.to_vec())
}

pub fn save_profile_credentials(
    profile_id: &str,
    creds: &StoredCredential,
) -> Result<(), StorageError> {
    let mut map = load_all_encrypted_credentials();
    let json = serde_json::to_vec(creds)?;
    let protected = dpapi_protect(&json)?;
    map.insert(profile_id.to_string(), B64.encode(protected));
    let path = app_data_dir().join("vault.json");
    fs::write(path, serde_json::to_string_pretty(&map)?)?;
    Ok(())
}

pub fn load_profile_credentials(
    profile_id: &str,
) -> Result<Option<StoredCredential>, StorageError> {
    let map = load_all_encrypted_credentials();
    let Some(b64) = map.get(profile_id) else {
        return Ok(None);
    };
    let cipher = B64
        .decode(b64)
        .map_err(|e| StorageError::Dpapi(e.to_string()))?;
    let plain = dpapi_unprotect(&cipher)?;
    let creds: StoredCredential = serde_json::from_slice(&plain)?;
    Ok(Some(creds))
}

pub fn delete_profile_credentials(profile_id: &str) -> Result<(), StorageError> {
    let mut map = load_all_encrypted_credentials();
    if map.remove(profile_id).is_some() {
        let path = app_data_dir().join("vault.json");
        fs::write(path, serde_json::to_string_pretty(&map)?)?;
    }
    Ok(())
}

fn load_all_encrypted_credentials() -> HashMap<String, String> {
    let path = app_data_dir().join("vault.json");
    match fs::read_to_string(&path) {
        Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
        Err(_) => HashMap::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_round_trip_works() {
        let secret = b"hopvorn-test-credential-payload";
        let encrypted = dpapi_protect(secret).expect("dpapi protect");
        assert_ne!(encrypted, secret);
        let decrypted = dpapi_unprotect(&encrypted).expect("dpapi unprotect");
        assert_eq!(decrypted, secret);
    }

    #[test]
    fn recovery_journal_persists_cleanly() {
        let orig = load_recovery_journal();
        let sample = RecoveryJournal {
            dirty: true,
            dns_snapshots: vec![],
            kill_switch_active: true,
            dns_guard_active: true,
            active_pid: Some(999999),
            temp_auth_path: None,
            temp_ovpn_path: None,
        };
        save_recovery_journal(&sample).expect("save journal");
        let loaded = load_recovery_journal();
        assert!(loaded.dirty);
        assert_eq!(loaded.active_pid, Some(999999));
        save_recovery_journal(&orig).expect("restore journal");
    }
}
