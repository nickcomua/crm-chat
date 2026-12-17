//! What this device keeps of the backup: its own device there and the keys
//! that open old messages. A private file beside the encrypted chats' own
//! (`e2ee/store.rs`), removed with the account's directory on logout.
//!
//! Neither the PIN nor the recovery code is in it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::enrol::DeviceInfo;
use super::epochs::Epoch;
use super::BackupError;
use crate::diag::diag;
use crate::e2ee::media::base64_bytes;
use crate::e2ee::store::StoredKeyPair;

const FILE: &str = "backup.json";

/// This client as a device of the backup. It cannot be printed: every key
/// is in it.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    /// The id the backup gave it; empty until it is added.
    pub id: String,
    pub backup_id: String,
    /// Signs what the device says about itself. Only the request that adds
    /// the device uses it; kept for a later one that removes it.
    pub device_key: StoredKeyPair,
    /// Receives the entropy of new epochs.
    pub storage_key: StoredKeyPair,
    pub auth_key: StoredKeyPair,
    #[serde(with = "base64_bytes")]
    pub mailbox_root_key: Vec<u8>,
    #[serde(with = "base64_bytes")]
    pub ocmf_client_state: Vec<u8>,
    /// Every epoch whose key is known, by id.
    pub epochs: BTreeMap<String, Epoch>,
}

/// The file: the device, and while it is not known to be added, the request
/// that adds it. That is kept before it is sent, so that a lost answer
/// loses no keys: the same request can be sent once more, when the person
/// asks, without the PIN or the code.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    pub device: Device,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<DeviceInfo>,
}

fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

impl Saved {
    /// What `dir` keeps. A file that cannot be read counts as none: the
    /// person can restore again.
    pub fn load(dir: &Path) -> Option<Self> {
        let bytes = std::fs::read(path(dir)).ok()?;
        let saved = serde_json::from_slice(&bytes);
        if saved.is_err() {
            diag!("backup: the saved keys cannot be read");
        }
        saved.ok()
    }

    pub fn save(&self, dir: &Path) -> Result<(), BackupError> {
        // An account removed meanwhile is not brought back.
        if !dir.is_dir() {
            diag!("backup: the account is gone");
            return Err(BackupError::Storage);
        }
        let bytes = serde_json::to_vec_pretty(self).expect("the backup's keys serialize");
        crate::store::write_private(&path(dir), &bytes).map_err(|_| {
            diag!("backup: the keys could not be kept");
            BackupError::Storage
        })
    }

    pub fn forget(dir: &Path) {
        match std::fs::remove_file(path(dir)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                diag!("backup: the keys could not be removed");
            }
            _ => {}
        }
    }
}
