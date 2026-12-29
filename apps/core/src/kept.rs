//! The accounts of this computer that are not in use (`identity-3`). `account.json` and the files
//! beside it are always the active account's; each other one has a folder of its own with a record
//! and with what was set aside for it. What is in place counts more than what was set aside.
//!
//! Whoever calls this holds [`crate::grants::one_at_a_time`]. The credentials are not here but in
//! the secure store ([`crate::credentials`]).

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use weavr_client::Owner;

use crate::account::{self, Account};
use crate::credentials::{same, save};
use crate::files;
use crate::paths::StatePaths;
use crate::remote_access::store;

/// Accounts on one computer, the active one included (A-10).
pub(crate) const MOST: usize = 5;

const RECORD: &str = "account.json";
pub(crate) const GRANTS: &str = "grants.json";
const REMOTE: &str = "remote.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Kept {
    pub account: Account,
    /// The relay refused it, or its credential is gone.
    pub needs_login: bool,
}

/// Names an account on this computer. Nothing that a relay chose becomes part of a path.
pub(crate) fn id(account: &Account) -> String {
    let server = account.server.trim_end_matches('/');
    let digest = Sha256::digest(format!("{server}\n{}", account.account_id));
    digest[..12].iter().map(|b| format!("{b:02x}")).collect()
}

fn all(paths: &StatePaths) -> PathBuf {
    paths.root.join("accounts")
}

fn folder(paths: &StatePaths, account: &Account) -> PathBuf {
    all(paths).join(id(account))
}

fn record(folder: &Path) -> Option<Kept> {
    let text = std::fs::read(folder.join(RECORD)).ok()?;
    serde_json::from_slice(&text).ok()
}

fn write_record(folder: &Path, kept: &Kept) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let text = serde_json::to_vec_pretty(kept).map_err(io::Error::other)?;
    files::write(&folder.join(RECORD), &text)
}

/// The accounts that are kept. The active one is none of them, also while something of it still
/// waits to be moved into place.
pub(crate) fn list(paths: &StatePaths) -> Vec<Kept> {
    let active = account::load(paths).map(|a| id(&a));
    let folders = std::fs::read_dir(all(paths)).into_iter().flatten();
    let folders = folders.filter_map(|entry| Some(entry.ok()?.path()));
    let mut kept: Vec<Kept> = folders
        .filter_map(|folder| {
            let kept = record(&folder)?;
            let its = id(&kept.account);
            let named = folder.file_name()? == std::ffi::OsStr::new(&its);
            (named && active.as_ref() != Some(&its)).then_some(kept)
        })
        .collect();
    let by = |k: &Kept| (k.account.login.to_lowercase(), k.account.server.clone());
    kept.sort_by_key(by);
    kept
}

pub(crate) fn find(paths: &StatePaths, wanted: &str) -> Option<Kept> {
    list(paths).into_iter().find(|k| id(&k.account) == wanted)
}

/// Where the files of `account` are; `None` if that login is not on this computer any more.
pub(crate) fn place(paths: &StatePaths, account: &Account) -> Option<PathBuf> {
    if account::load(paths).is_some_and(|now| same(&now, account)) {
        return Some(paths.root.clone());
    }
    let folder = folder(paths, account);
    let its = record(&folder).is_some_and(|k| same(&k.account, account));
    its.then_some(folder)
}

/// Every folder with files of an account, the active one's first.
pub(crate) fn places(paths: &StatePaths) -> Vec<PathBuf> {
    let folders = std::fs::read_dir(all(paths)).into_iter().flatten();
    let folders = folders.filter_map(|entry| Some(entry.ok()?.path()));
    std::iter::once(paths.root.clone()).chain(folders).collect()
}

/// What was set aside for the login that is active now.
fn set_aside_for_active(paths: &StatePaths) -> Option<PathBuf> {
    let active = account::load(paths)?;
    let folder = folder(paths, &active);
    let its = record(&folder).is_some_and(|k| same(&k.account, &active));
    its.then_some(folder)
}

/// Whether a file of the active account could not be moved into place yet. Until then it is not in
/// force and nothing is written in its place, which would count more.
fn waits(paths: &StatePaths, file: &str) -> bool {
    set_aside_for_active(paths).is_some_and(|folder| folder.join(file).exists())
}

pub(crate) fn grants_wait(paths: &StatePaths) -> bool {
    waits(paths, GRANTS)
}

pub(crate) fn pairings_wait(paths: &StatePaths) -> bool {
    waits(paths, REMOTE)
}

/// Writes down `account` as a kept one that has nothing here yet, also in the place of an earlier
/// login of it.
pub(crate) fn add(paths: &StatePaths, account: &Account) -> io::Result<()> {
    paths.ensure_root()?;
    let folder = folder(paths, account);
    files::remove(&folder.join(GRANTS))?;
    files::remove(&folder.join(REMOTE))?;
    let kept = Kept {
        account: account.clone(),
        needs_login: false,
    };
    write_record(&folder, &kept)
}

/// Changes the record of `account`, if that login is kept here; `false` if not.
pub(crate) fn change(
    paths: &StatePaths,
    account: &Account,
    change: impl FnOnce(&mut Kept),
) -> io::Result<bool> {
    let folder = folder(paths, account);
    let Some(mut kept) = record(&folder).filter(|k| same(&k.account, account)) else {
        return Ok(false);
    };
    change(&mut kept);
    write_record(&folder, &kept).map(|()| true)
}

/// Drops the folder of `account`, the record last: what is left of it is found by that.
pub(crate) fn remove(paths: &StatePaths, account: &Account) -> io::Result<()> {
    let folder = folder(paths, account);
    for file in [GRANTS, REMOTE, RECORD] {
        files::remove(&folder.join(file))?;
    }
    // Something else in it would be nobody's.
    let _ = std::fs::remove_dir(folder);
    Ok(())
}

/// The record of an earlier login of the active account: a version from before `identity-3` logged
/// it in anew meanwhile.
pub(crate) fn earlier_login(paths: &StatePaths) -> Option<Account> {
    let active = account::load(paths)?;
    let earlier = record(&folder(paths, &active))?.account;
    (!same(&earlier, &active)).then_some(earlier)
}

/// Makes the kept account `wanted` the active one: `account.json` is replaced in one step, before
/// which the first account has everything and after which the other one is active. An error says
/// that it came to nothing. `needs_login`: what is known of the account that leaves.
pub(crate) fn switch(paths: &StatePaths, wanted: &str, needs_login: bool) -> io::Result<Account> {
    settle(paths)?;
    let to = find(paths, wanted).ok_or(io::ErrorKind::NotFound)?.account;
    let left = match account::load(paths) {
        Some(from) => set_aside(paths, from, needs_login),
        None => Ok(()),
    };
    let turned = left.and_then(|()| save(paths, &to));
    // What was kept for the other one, or, where it came to nothing, what was set aside.
    if let Err(e) = settle(paths) {
        tracing::warn!(kind = ?e.kind(), "not everything of the active account is in place yet");
    }
    turned.map(|()| to)
}

fn set_aside(paths: &StatePaths, account: Account, needs_login: bool) -> io::Result<()> {
    let folder = folder(paths, &account);
    let kept = Kept {
        account,
        needs_login,
    };
    write_record(&folder, &kept)?;
    for file in [GRANTS, REMOTE] {
        files::rename(&paths.root.join(file), &folder.join(file))?;
    }
    Ok(())
}

/// Puts the files where they belong. It may be called at any time, and again after an error: a
/// switch that stopped on the way is finished by it, or taken back if it had not come to the
/// record of the active account.
pub(crate) fn settle(paths: &StatePaths) -> io::Result<()> {
    let active = account::load(paths);
    settle_grants(paths, active.as_ref())?;
    settle_pairings(paths, active.as_ref())?;
    let Some(folder) = set_aside_for_active(paths) else {
        return Ok(());
    };
    for file in [GRANTS, REMOTE] {
        let (from, to) = (folder.join(file), paths.root.join(file));
        if !from.exists() {
            continue;
        }
        if to.exists() {
            files::remove(&from)?;
            continue;
        }
        if file == REMOTE {
            // It does not come back on by itself (D-3).
            store::turn_off_in(&from)?;
        }
        files::rename(&from, &to)?;
    }
    files::remove(&folder.join(RECORD))?;
    let _ = std::fs::remove_dir(folder);
    Ok(())
}

/// Leaves only the active account's grants in place, each with its name on it. Those that name
/// another login go to it if it is kept here.
fn settle_grants(paths: &StatePaths, active: Option<&Account>) -> io::Result<()> {
    let file = paths.root.join(GRANTS);
    let text = match std::fs::read(&file) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        read => read?,
    };
    let Some(active) = active.map(|a| serde_json::json!(Owner::of(a))) else {
        return settle_foreign(paths, entries(&text)).and_then(|()| files::remove(&file));
    };
    let all = entries(&text);
    if all.iter().all(|entry| entry["owner"] == active) {
        return Ok(());
    }
    let its = |entry: &Value| entry["owner"].is_null() || entry["owner"] == active;
    let (mut own, foreign): (Vec<_>, Vec<_>) = all.into_iter().partition(its);
    settle_foreign(paths, foreign)?;
    if own.is_empty() {
        // An empty copy in place would count more than what waits for the active account.
        return files::remove(&file);
    }
    for entry in &mut own {
        entry["owner"] = active.clone();
    }
    files::write(&file, &serde_json::to_vec_pretty(&own)?)
}

/// The entries of a copy that can be read as such.
fn entries(text: &[u8]) -> Vec<Value> {
    let all: Vec<Value> = serde_json::from_slice(text).unwrap_or_default();
    all.into_iter().filter(Value::is_object).collect()
}

fn settle_foreign(paths: &StatePaths, foreign: Vec<Value>) -> io::Result<()> {
    if foreign.is_empty() {
        return Ok(());
    }
    for kept in list(paths) {
        let owner = serde_json::json!(Owner::of(&kept.account));
        let its = foreign.iter().filter(|entry| entry["owner"] == owner);
        let its: Vec<_> = its.collect();
        if !its.is_empty() {
            let file = folder(paths, &kept.account).join(GRANTS);
            files::write(&file, &serde_json::to_vec_pretty(&its)?)?;
        }
    }
    Ok(())
}

fn settle_pairings(paths: &StatePaths, active: Option<&Account>) -> io::Result<()> {
    let file = paths.root.join(REMOTE);
    if !file.exists() {
        return Ok(());
    }
    let owner = store::owner_in(&file)?;
    if owner.is_some() && owner == active.map(Owner::of) {
        return Ok(());
    }
    let mut kept = list(paths).into_iter().map(|k| k.account);
    match kept.find(|account| owner == Some(Owner::of(account))) {
        Some(kept) => files::rename(&file, &folder(paths, &kept).join(REMOTE)),
        None => files::remove(&file),
    }
}

#[cfg(test)]
mod tests;
