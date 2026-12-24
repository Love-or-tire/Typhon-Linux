// SPDX-License-Identifier: GPL-3.0-or-later
//! Credential storage and AES-256-GCM key wrapping (`master.key` + `store.json`, with legacy `keys.json` fallback).

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const WRAP_MAGIC: &[u8; 3] = b"TH1";
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;
const PRIVKEY_LEN: usize = 32;
pub const CRED_ID_LEN: usize = 3 + NONCE_LEN + PRIVKEY_LEN + TAG_LEN;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoredCred {
    pub id: String,
    pub rp: String,
    pub user: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub display: String,
    #[serde(default)]
    pub created: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct StoreData {
    #[serde(default)]
    counter: u32,
    #[serde(default)]
    creds: Vec<StoredCred>,
}

pub struct Store {
    master: [u8; 32],
    path: PathBuf,
    data: Mutex<StoreData>,
}

/// The key in a private file: for the self-test, which must not depend on a TPM.
pub fn file_master(dir: &Path) -> Result<[u8; 32], String> {
    let path = dir.join("master.key");
    if !path.exists() {
        let mut key = [0u8; 32];
        OsRng.fill_bytes(&mut key);
        atomic_write_0600(&path, &key)?;
    }
    fs::read(&path)
        .map_err(|e| format!("read {}: {e}", path.display()))?
        .try_into()
        .map_err(|_| format!("invalid master.key length in {}", path.display()))
}

impl Store {
    pub fn open(dir: impl AsRef<Path>) -> Result<Self, String> {
        Self::open_with(dir, file_master)
    }

    /// `load_master` gives the key that wraps every credential, from the (already private) directory.
    pub fn open_with(
        dir: impl AsRef<Path>,
        load_master: impl FnOnce(&Path) -> Result<[u8; 32], String>,
    ) -> Result<Self, String> {
        let dir = dir.as_ref();
        if !dir.exists() {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)
                .map_err(|e| format!("create {}: {e}", dir.display()))?;
        }
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));

        let master = load_master(dir)?;

        let store_path = dir.join("store.json");
        let legacy_keys_path = dir.join("keys.json");
        let load_path = if store_path.exists() {
            Some(&store_path)
        } else if legacy_keys_path.exists() {
            Some(&legacy_keys_path)
        } else {
            None
        };

        let data = match load_path {
            Some(p) => {
                let text =
                    fs::read_to_string(p).map_err(|e| format!("read {}: {e}", p.display()))?;
                serde_json::from_str::<StoreData>(&text)
                    .map_err(|e| format!("parse {}: {e}", p.display()))?
            }
            None => StoreData::default(),
        };

        Ok(Self {
            master,
            path: store_path,
            data: Mutex::new(data),
        })
    }

    fn save_locked(&self, data: &StoreData) -> Result<(), String> {
        let json = serde_json::to_vec_pretty(data)
            .map_err(|e| format!("serialize {}: {e}", self.path.display()))?;
        atomic_write_0600(&self.path, &json)
    }

    /// The passkey's own `hmac-secret`, the same every time and never stored.
    pub fn cred_random(&self, cred_id: &[u8]) -> [u8; 32] {
        crate::hmac_secret::hmac(&self.master, &[b"typhon-hello hmac-secret", cred_id])
    }

    pub fn next_counter(&self) -> u32 {
        let mut guard = self.data.lock().unwrap_or_else(|e| e.into_inner());
        guard.counter = guard.counter.wrapping_add(1);
        let _ = self.save_locked(&guard);
        guard.counter
    }

    /// Wraps a 32-byte P-256 private scalar with AES-256-GCM bound to `rp_hash` (AAD):
    /// `b"TH1" || nonce(12) || ciphertext(32) || tag(16)`.
    pub fn wrap(&self, private_bytes: &[u8; 32], rp_hash: &[u8; 32]) -> Vec<u8> {
        let cipher = Aes256Gcm::new((&self.master).into());
        let mut nonce_bytes = [0u8; NONCE_LEN];
        OsRng.fill_bytes(&mut nonce_bytes);
        let nonce: &Nonce<_> = (&nonce_bytes).into();
        let ct = cipher
            .encrypt(
                nonce,
                Payload {
                    msg: private_bytes,
                    aad: rp_hash,
                },
            )
            .expect("AES-256-GCM encryption cannot fail");

        let mut out = Vec::with_capacity(WRAP_MAGIC.len() + NONCE_LEN + ct.len());
        out.extend_from_slice(WRAP_MAGIC);
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&ct);
        out
    }

    /// Unwraps a credential ID created by `wrap` for the exact relying party (`rp_hash`).
    pub fn unwrap(&self, cred_id: &[u8], rp_hash: &[u8; 32]) -> Option<[u8; 32]> {
        if !cred_id.starts_with(WRAP_MAGIC)
            || cred_id.len() != WRAP_MAGIC.len() + NONCE_LEN + PRIVKEY_LEN + TAG_LEN
        {
            return None;
        }
        let cipher = Aes256Gcm::new((&self.master).into());
        let nonce_arr: [u8; NONCE_LEN] = cred_id[3..15].try_into().ok()?;
        let nonce: &Nonce<_> = (&nonce_arr).into();
        let pt = cipher
            .decrypt(
                nonce,
                Payload {
                    msg: &cred_id[15..],
                    aad: rp_hash,
                },
            )
            .ok()?;
        pt.try_into().ok()
    }

    pub fn remember(&self, entry: StoredCred) {
        let mut guard = self.data.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .creds
            .retain(|c| !(c.rp == entry.rp && c.user == entry.user));
        guard.creds.push(entry);
        let _ = self.save_locked(&guard);
    }

    pub fn for_rp(&self, rp_id: &str) -> Vec<StoredCred> {
        let guard = self.data.lock().unwrap_or_else(|e| e.into_inner());
        let mut list: Vec<StoredCred> = guard
            .creds
            .iter()
            .filter(|c| c.rp == rp_id)
            .cloned()
            .collect();
        // Python: sorted(..., key=lambda c: -c['created']) -> stable descending by created timestamp
        list.sort_by(|a, b| b.created.cmp(&a.created));
        list
    }
}

pub fn atomic_write_0600(path: &Path, content: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("no parent dir for {}", path.display()))?;
    let mut rnd = [0u8; 8];
    OsRng.fill_bytes(&mut rnd);
    let tmp_name = format!(
        ".{}.tmp.{}.{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("store"),
        std::process::id(),
        hex::encode(rnd)
    );
    let tmp_path = parent.join(tmp_name);
    {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp_path)
            .map_err(|e| format!("open temp {}: {e}", tmp_path.display()))?;
        f.write_all(content).map_err(|e| {
            let _ = fs::remove_file(&tmp_path);
            format!("write temp {}: {e}", tmp_path.display())
        })?;
        let _ = f.sync_data();
    }
    let _ = fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600));
    fs::rename(&tmp_path, path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("rename {} -> {}: {e}", tmp_path.display(), path.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let mut rnd = [0u8; 6];
        OsRng.fill_bytes(&mut rnd);
        std::env::temp_dir().join(format!(
            "typhon-hello-store-{tag}-{}-{}",
            std::process::id(),
            hex::encode(rnd)
        ))
    }

    #[test]
    fn wrap_unwrap_and_rp_isolation() {
        let dir = temp_dir("wrap");
        let store = Store::open(&dir).unwrap();
        let priv_key = [0x42u8; 32];
        let rp_a = [0x11u8; 32];
        let rp_b = [0x22u8; 32];

        let cred_id = store.wrap(&priv_key, &rp_a);
        assert!(cred_id.starts_with(b"TH1"));
        assert_eq!(cred_id.len(), 63);
        assert_eq!(store.unwrap(&cred_id, &rp_a), Some(priv_key));
        assert_eq!(store.unwrap(&cred_id, &rp_b), None);

        let mut tampered = cred_id.clone();
        tampered[20] ^= 0xff;
        assert_eq!(store.unwrap(&tampered, &rp_a), None);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn persistence_overwrite_and_permissions() {
        let dir = temp_dir("persist");
        {
            let store = Store::open(&dir).unwrap();
            assert_eq!(store.next_counter(), 1);
            assert_eq!(store.next_counter(), 2);
            store.remember(StoredCred {
                id: "aa".into(),
                rp: "example.com".into(),
                user: "0102".into(),
                name: "old".into(),
                display: "Old".into(),
                created: 100,
            });
            // Same (rp, user) overwrites previous entry
            store.remember(StoredCred {
                id: "bb".into(),
                rp: "example.com".into(),
                user: "0102".into(),
                name: "new".into(),
                display: "New".into(),
                created: 200,
            });
            store.remember(StoredCred {
                id: "cc".into(),
                rp: "example.com".into(),
                user: "0304".into(),
                name: "newer".into(),
                display: "Newer".into(),
                created: 300,
            });
        }

        // Verify 0700 dir and 0600 files
        let dir_mode = fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        let key_mode = fs::metadata(dir.join("master.key"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        let json_mode = fs::metadata(dir.join("store.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(dir_mode, 0o700);
        assert_eq!(key_mode, 0o600);
        assert_eq!(json_mode, 0o600);

        // Reload and verify counter + ordering
        let reopened = Store::open(&dir).unwrap();
        assert_eq!(reopened.next_counter(), 3);
        let creds = reopened.for_rp("example.com");
        assert_eq!(creds.len(), 2);
        assert_eq!(creds[0].id, "cc"); // newest first
        assert_eq!(creds[1].id, "bb");
        assert_eq!(creds[1].name, "new");

        let _ = fs::remove_dir_all(&dir);
    }
}
