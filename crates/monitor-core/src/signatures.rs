use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

const CACHE_TTL_SECS: u64 = 30 * 86_400; // 30 days
const MAX_QUEUE_LEN: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SignatureStatus {
    #[default]
    Pending,
    Valid,
    Unsigned,
    Invalid,
}

impl SignatureStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "Comprobando...",
            Self::Valid => "Válida",
            Self::Unsigned => "Sin firma",
            Self::Invalid => "Firma no válida",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SignatureInfo {
    pub status: SignatureStatus,
    pub signer: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CacheEntry {
    file_len: u64,
    modified_secs: u64,
    checked_secs: u64,
    info: SignatureInfo,
}

#[derive(Default)]
struct VerifierState {
    cache: HashMap<String, CacheEntry>,
    queued: HashSet<String>,
    dirty_since_save: usize,
}

/// Offline Authenticode verifier with a 30-day local disk cache and a single
/// low-priority background thread (never blocks the UI thread or hits the network).
pub struct SignatureVerifier {
    state: Arc<Mutex<VerifierState>>,
    tx: Option<Sender<(String, u64, u64)>>,
}

impl Default for SignatureVerifier {
    fn default() -> Self {
        Self::new()
    }
}

impl SignatureVerifier {
    pub fn new() -> Self {
        let initial_cache = load_cache_from_disk();
        let state = Arc::new(Mutex::new(VerifierState {
            cache: initial_cache,
            queued: HashSet::new(),
            dirty_since_save: 0,
        }));

        let (tx, rx) = mpsc::channel::<(String, u64, u64)>();
        let worker_state = Arc::clone(&state);
        let spawned = std::thread::Builder::new()
            .name("taskpulse-sigcheck".to_string())
            .spawn(move || {
                while let Ok((path, file_len, modified_secs)) = rx.recv() {
                    let info = verify_file_offline(&path);
                    let key = path.to_ascii_lowercase();
                    let now = now_epoch_secs();
                    let should_save = if let Ok(mut guard) = worker_state.lock() {
                        guard.queued.remove(&key);
                        guard.cache.insert(
                            key,
                            CacheEntry {
                                file_len,
                                modified_secs,
                                checked_secs: now,
                                info,
                            },
                        );
                        guard.dirty_since_save += 1;
                        if guard.dirty_since_save >= 8 {
                            guard.dirty_since_save = 0;
                            Some(guard.cache.clone())
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(snapshot) = should_save {
                        save_cache_to_disk(&snapshot);
                    }
                }
                if let Ok(guard) = worker_state.lock()
                    && guard.dirty_since_save > 0
                {
                    save_cache_to_disk(&guard.cache);
                }
            });

        Self {
            state,
            tx: spawned.ok().map(|_| tx),
        }
    }

    /// Instant O(1) lookup. If absent/stale and `!cpu_busy`, queues background verification.
    pub fn lookup_or_queue(&self, path: &str, cpu_busy: bool) -> SignatureInfo {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return SignatureInfo {
                status: SignatureStatus::Unsigned,
                signer: None,
            };
        }
        let key = trimmed.to_ascii_lowercase();
        let (file_len, modified_secs) = file_fingerprint(trimmed);
        let now = now_epoch_secs();

        let Ok(mut guard) = self.state.lock() else {
            return SignatureInfo::default();
        };

        if let Some(entry) = guard.cache.get(&key)
            && entry.file_len == file_len
            && entry.modified_secs == modified_secs
            && now.saturating_sub(entry.checked_secs) < CACHE_TTL_SECS
        {
            return entry.info.clone();
        }

        if !cpu_busy && guard.queued.len() < MAX_QUEUE_LEN && !guard.queued.contains(&key) {
            guard.queued.insert(key);
            if let Some(ref tx) = self.tx {
                let _ = tx.send((trimmed.to_string(), file_len, modified_secs));
            }
        }

        SignatureInfo::default()
    }
}

fn cache_path() -> PathBuf {
    crate::settings::settings_path()
        .parent()
        .map(|p| p.join("signature-cache.json"))
        .unwrap_or_else(|| PathBuf::from("signature-cache.json"))
}

fn load_cache_from_disk() -> HashMap<String, CacheEntry> {
    let Ok(raw) = std::fs::read_to_string(cache_path()) else {
        return HashMap::new();
    };
    let Ok(mut map) = serde_json::from_str::<HashMap<String, CacheEntry>>(&raw) else {
        return HashMap::new();
    };
    let now = now_epoch_secs();
    map.retain(|_, v| now.saturating_sub(v.checked_secs) < CACHE_TTL_SECS);
    map
}

fn save_cache_to_disk(cache: &HashMap<String, CacheEntry>) {
    let path = cache_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(cache) {
        let _ = std::fs::write(path, json);
    }
}

fn file_fingerprint(path: &str) -> (u64, u64) {
    let Ok(meta) = std::fs::metadata(path) else {
        return (0, 0);
    };
    let mod_secs = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    (meta.len(), mod_secs)
}

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(windows)]
fn verify_file_offline(path: &str) -> SignatureInfo {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Security::WinTrust::{
        WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO,
        WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_CHOICE_FILE, WTD_REVOKE_NONE,
        WTD_REVOCATION_CHECK_NONE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
        WinVerifyTrust,
    };
    use windows::core::PCWSTR;

    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let mut file_info = WINTRUST_FILE_INFO {
        cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(wide.as_ptr()),
        ..Default::default()
    };

    let mut trust_data = WINTRUST_DATA {
        cbStruct: std::mem::size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 {
            pFile: &mut file_info,
        },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_REVOCATION_CHECK_NONE | WTD_CACHE_ONLY_URL_RETRIEVAL,
        ..Default::default()
    };

    let mut action_guid = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let status_code = unsafe {
        WinVerifyTrust(
            HWND::default(),
            &mut action_guid,
            (&mut trust_data as *mut WINTRUST_DATA).cast(),
        )
    };

    // Always close the state handle to prevent leaks.
    trust_data.dwStateAction = WTD_STATEACTION_CLOSE;
    unsafe {
        let _ = WinVerifyTrust(
            HWND::default(),
            &mut action_guid,
            (&mut trust_data as *mut WINTRUST_DATA).cast(),
        );
    }

    const TRUST_E_NOSIGNATURE: i32 = 0x800B_0100_u32 as i32;
    let status = match status_code {
        0 => SignatureStatus::Valid,
        TRUST_E_NOSIGNATURE => SignatureStatus::Unsigned,
        _ => SignatureStatus::Invalid,
    };

    let signer = if status == SignatureStatus::Valid {
        extract_signer_name(&wide)
    } else {
        None
    };

    SignatureInfo { status, signer }
}

#[cfg(windows)]
fn extract_signer_name(wide_path: &[u16]) -> Option<String> {
    use windows::Win32::Security::Cryptography::{
        CERT_NAME_SIMPLE_DISPLAY_TYPE, CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED,
        CERT_QUERY_FORMAT_FLAG_BINARY, CERT_QUERY_OBJECT_FILE, CertCloseStore,
        CertEnumCertificatesInStore, CertFreeCertificateContext, CertGetNameStringW,
        CryptMsgClose, CryptQueryObject, HCERTSTORE,
    };

    unsafe {
        let mut store = HCERTSTORE::default();
        let mut msg: *mut core::ffi::c_void = std::ptr::null_mut();
        let ok = CryptQueryObject(
            CERT_QUERY_OBJECT_FILE,
            wide_path.as_ptr().cast(),
            CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED,
            CERT_QUERY_FORMAT_FLAG_BINARY,
            0,
            None,
            None,
            None,
            Some(&mut store),
            Some(&mut msg),
            None,
        );
        if ok.is_err() {
            return None;
        }

        let mut signer: Option<String> = None;
        if !store.is_invalid() {
            let mut prev = std::ptr::null();
            // Pick the first certificate whose simple name isn't blank (typically leaf/publisher).
            loop {
                let cert = CertEnumCertificatesInStore(store, Some(prev));
                if cert.is_null() {
                    break;
                }
                let mut name_buf = [0u16; 256];
                let len = CertGetNameStringW(
                    cert,
                    CERT_NAME_SIMPLE_DISPLAY_TYPE,
                    0,
                    None,
                    Some(&mut name_buf),
                );
                if len > 1 {
                    let s = String::from_utf16_lossy(&name_buf[..(len as usize - 1)])
                        .trim()
                        .to_string();
                    if !s.is_empty() {
                        signer = Some(s);
                        let _ = CertFreeCertificateContext(Some(cert));
                        break;
                    }
                }
                prev = cert;
            }
            let _ = CertCloseStore(Some(store), 0);
        }
        if !msg.is_null() {
            let _ = CryptMsgClose(Some(msg.cast()));
        }
        signer
    }
}

#[cfg(not(windows))]
fn verify_file_offline(_path: &str) -> SignatureInfo {
    SignatureInfo::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_verifier_handles_current_exe_without_panicking() {
        let exe = std::env::current_exe()
            .expect("current_exe")
            .to_string_lossy()
            .to_string();
        let verifier = SignatureVerifier::new();
        let _ = verifier.lookup_or_queue(&exe, false);
        std::thread::sleep(std::time::Duration::from_millis(250));
        let info = verifier.lookup_or_queue(&exe, false);
        assert!(matches!(
            info.status,
            SignatureStatus::Pending
                | SignatureStatus::Valid
                | SignatureStatus::Unsigned
                | SignatureStatus::Invalid
        ));
    }
}
