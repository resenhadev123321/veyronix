use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use veyronix_proto::{SessionPermissions, DEFAULT_PORT};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecentConnection {
    pub label: String,
    pub target: String,
    pub veyronix_id: Option<String>,
    pub platform: String,
    pub last_seen_unix: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Contact {
    pub id: u64,
    pub name: String,
    pub target: String,
    pub veyronix_id: Option<String>,
    pub tag: String,
    pub notes: String,
    /// When true, this device can connect anytime without popup approval,
    /// always as Normal access (no Admin rights), showing only a toast notice.
    pub trusted_auto_accept: bool,
    /// Pinned Ed25519 public key (TOFU pinning to detect MITM key changes).
    pub pinned_pubkey: Option<[u8; 32]>,
}

impl Default for Contact {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            target: String::new(),
            veyronix_id: None,
            tag: String::new(),
            notes: String::new(),
            trusted_auto_accept: false,
            pinned_pubkey: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub device_name: String,
    pub listen_port: u16,
    pub relay_server: String,
    pub lan_discovery: bool,
    pub permissions: SessionPermissions,
    pub unattended_hash: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        let host = std::env::var("HOSTNAME")
            .or_else(|_| std::env::var("COMPUTERNAME"))
            .unwrap_or_else(|_| "VEYRONIX-NODE".into());
        Self {
            device_name: host,
            listen_port: DEFAULT_PORT,
            relay_server: String::new(),
            lan_discovery: true,
            permissions: SessionPermissions::default(),
            unattended_hash: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PersistedData {
    pub recents: Vec<RecentConnection>,
    pub contacts: Vec<Contact>,
    pub settings: AppSettings,
    pub next_contact_id: u64,
}

impl PersistedData {
    fn storage_path() -> Option<PathBuf> {
        if let Ok(dir) = std::env::var("VEYRONIX_CONFIG_DIR") {
            return Some(PathBuf::from(dir).join("veyronix_state.json"));
        }
        let proj = directories::ProjectDirs::from("com", "veyronix", "Veyronix")?;
        Some(proj.config_dir().join("veyronix_state.json"))
    }

    pub fn load() -> Self {
        if let Some(path) = Self::storage_path() {
            if let Ok(raw) = std::fs::read_to_string(&path) {
                if let Ok(parsed) = serde_json::from_str::<PersistedData>(&raw) {
                    return parsed;
                }
            }
        }
        Self {
            recents: Vec::new(),
            contacts: Vec::new(),
            settings: AppSettings::default(),
            next_contact_id: 1,
        }
    }

    pub fn save(&self) {
        if let Some(path) = Self::storage_path() {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string_pretty(self) {
                let _ = std::fs::write(path, json);
            }
        }
    }

    pub fn record_recent(
        &mut self,
        label: String,
        target: String,
        veyronix_id: Option<String>,
        platform: String,
    ) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        self.recents.retain(|r| r.target != target && (veyronix_id.is_none() || r.veyronix_id != veyronix_id));
        self.recents.insert(
            0,
            RecentConnection {
                label,
                target,
                veyronix_id,
                platform,
                last_seen_unix: now,
            },
        );
        self.recents.truncate(50);
        self.save();
    }

    pub fn remove_recent(&mut self, target: &str) {
        self.recents.retain(|r| r.target != target);
        self.save();
    }

    /// Extracts a 9-digit Veyronix ID only if `raw` is not an IP/host:port address.
    pub fn extract_pure_veyronix_id(raw: &str) -> Option<String> {
        let trimmed = raw.trim();
        if trimmed.contains('.') || trimmed.contains(':') {
            return None;
        }
        let digits: String = trimmed.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.len() == 9 {
            Some(digits)
        } else {
            None
        }
    }

    pub fn add_contact(
        &mut self,
        name: String,
        target: String,
        tag: String,
        notes: String,
        trusted_auto_accept: bool,
    ) {
        let id = self.next_contact_id.max(1);
        self.next_contact_id = id + 1;
        let veyronix_id = Self::extract_pure_veyronix_id(&target);
        self.contacts.push(Contact {
            id,
            name,
            target,
            veyronix_id,
            tag,
            notes,
            trusted_auto_accept,
            pinned_pubkey: None,
        });
        self.save();
    }

    /// Pins or verifies an Ed25519 public key for a matching saved contact (by ID or target address).
    /// Returns `Err` if a previously pinned key does NOT match (possible MITM).
    pub fn verify_or_pin_contact_key(&mut self, peer_id: &str, pubkey: [u8; 32]) -> Result<(), String> {
        self.verify_or_pin_contact_key_with_target(peer_id, None, pubkey)
    }

    pub fn verify_or_pin_contact_key_with_target(
        &mut self,
        peer_id: &str,
        connected_target: Option<&str>,
        pubkey: [u8; 32],
    ) -> Result<(), String> {
        let clean: String = peer_id.chars().filter(|c| c.is_ascii_digit()).collect();
        if let Some(c) = self.contacts.iter_mut().find(|c| {
            let id_match = !clean.is_empty()
                && (c.veyronix_id.as_deref() == Some(clean.as_str())
                    || Self::extract_pure_veyronix_id(&c.target).as_deref() == Some(clean.as_str()));
            let target_match = connected_target.is_some_and(|ct| {
                let c_trim = c.target.trim();
                c_trim.eq_ignore_ascii_case(ct)
                    || format!("{c_trim}:{DEFAULT_PORT}").eq_ignore_ascii_case(ct)
            });
            id_match || target_match
        }) {
            if let Some(pinned) = c.pinned_pubkey {
                if pinned != pubkey {
                    return Err(format!(
                        "ALERTA DE SEGURANÇA: a chave Ed25519 do contato '{}' mudou! Possível ataque MITM.",
                        c.name
                    ));
                }
            } else {
                c.pinned_pubkey = Some(pubkey);
                if c.veyronix_id.is_none() && clean.len() == 9 {
                    c.veyronix_id = Some(clean);
                }
                self.save();
            }
        }
        Ok(())
    }

    pub fn set_contact_auto_accept(&mut self, id: u64, enabled: bool) {
        if let Some(c) = self.contacts.iter_mut().find(|c| c.id == id) {
            c.trusted_auto_accept = enabled;
            self.save();
        }
    }

    pub fn remove_contact(&mut self, id: u64) {
        self.contacts.retain(|c| c.id != id);
        self.save();
    }
}
