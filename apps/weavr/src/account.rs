//! This computer's account (`identity-1`): who is logged in, on which relay, as which device.
//! The device credential lives in the operating system's secure store, never in a plain file
//! (`identity-1` §3.1). Without `account.json` the computer is in local use and nothing here
//! touches the network (WR-PRD-01).

use std::io;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::paths::StatePaths;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub server: String,
    pub account_id: String,
    pub login: String,
    pub device_id: String,
    pub device_name: String,
    /// The team commands act on when none is named (`weavr team use`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<String>,
}

/// Name of the secure store's service for Weavr device credentials.
const STORE_SERVICE: &str = "weavr";

fn file(paths: &StatePaths) -> PathBuf {
    paths.root.join("account.json")
}

pub fn load(paths: &StatePaths) -> Option<Account> {
    let text = std::fs::read(file(paths)).ok()?;
    serde_json::from_slice(&text).ok()
}

pub fn save(paths: &StatePaths, account: &Account) -> io::Result<()> {
    paths.ensure_root()?;
    let text = serde_json::to_vec_pretty(account).map_err(io::Error::other)?;
    std::fs::write(file(paths), text)
}

pub fn forget(paths: &StatePaths) {
    crate::grants::forget_all(paths);
    let _ = std::fs::remove_file(file(paths));
}

/// Tests point this at a file of their own instead of the user's real secure store.
fn test_store() -> Option<PathBuf> {
    std::env::var_os("WEAVR_CREDENTIAL_FILE").map(PathBuf::from)
}

fn entry(account: &Account) -> io::Result<keyring::Entry> {
    keyring::Entry::new(
        STORE_SERVICE,
        &format!("{}|{}", account.server, account.device_id),
    )
    .map_err(io::Error::other)
}

pub fn store_credential(account: &Account, credential: &str) -> io::Result<()> {
    match test_store() {
        Some(path) => std::fs::write(path, credential),
        None => entry(account)?
            .set_password(credential)
            .map_err(io::Error::other),
    }
}

pub fn credential(account: &Account) -> Option<String> {
    match test_store() {
        Some(path) => std::fs::read_to_string(path).ok(),
        None => entry(account).ok()?.get_password().ok(),
    }
}

pub fn delete_credential(account: &Account) {
    match test_store() {
        Some(path) => {
            let _ = std::fs::remove_file(path);
        }
        None => {
            if let Ok(entry) = entry(account) {
                let _ = entry.delete_credential();
            }
        }
    }
}
