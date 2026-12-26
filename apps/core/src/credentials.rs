//! Writing down and forgetting this computer's account (`identity-1`). The device credential
//! lives in the operating system's secure store, never in a plain file (`identity-1` §3.1), and
//! never leaves the service. Without `account.json` the computer is in local use and nothing
//! here touches the network (WR-PRD-01).

use std::io;
use std::path::PathBuf;

use crate::account::{Account, account_file, load};
use crate::paths::StatePaths;
use crate::remote_access::{self, noise::DeviceKey};

/// Name of the secure store's service for Weavr device credentials.
const STORE_SERVICE: &str = "weavr";

/// Changes to the account are made one after the other: requests are handled side by side.
fn alone() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(crate) fn save(paths: &StatePaths, account: &Account) -> io::Result<()> {
    paths.ensure_root()?;
    let text = serde_json::to_vec_pretty(account).map_err(io::Error::other)?;
    crate::ipc::transport::write_private_file(&account_file(paths), &text)
}

/// Stores a new login with its credential. What was still kept for an earlier one goes.
pub fn log_in(paths: &StatePaths, account: &Account, credential: &str) -> io::Result<()> {
    let _alone = alone();
    if let Some(earlier) = load(paths) {
        delete_credential(&earlier);
        forget_in(paths, test_store());
    }
    Slot::credential(account, test_store()).write(credential)?;
    save(paths, account)
}

/// Whether `now` is the login that `account` is of.
pub(crate) fn same(now: &Account, account: &Account) -> bool {
    now.server == account.server && now.device_id == account.device_id
}

/// Changes what is kept of `account`, unless this computer has another one by now.
pub fn change(
    paths: &StatePaths,
    account: &Account,
    change: impl FnOnce(&mut Account),
) -> io::Result<()> {
    let _alone = alone();
    let Some(mut now) = load(paths).filter(|now| same(now, account)) else {
        return Err(io::Error::other("this computer left the account"));
    };
    change(&mut now);
    save(paths, &now)
}

/// Leaves the account: its credential and all that was kept for it go. If this computer has
/// another one by now, that one stays.
pub fn log_out(paths: &StatePaths, account: &Account) {
    log_out_in(paths, account, test_store());
}

fn log_out_in(paths: &StatePaths, account: &Account, test: Option<PathBuf>) {
    let _alone = alone();
    if load(paths).is_some_and(|now| same(&now, account)) {
        let _ = Slot::credential(account, test.clone()).delete();
        forget_in(paths, test);
    }
}

/// Drops what this computer kept for the account: grants, paired browsers and this computer's
/// key for them, and the account itself. The device credential is deleted apart.
///
/// `test`: a file of a test's own in place of the secure store.
pub(crate) fn forget_in(paths: &StatePaths, test: Option<PathBuf>) {
    let account = load(paths);
    {
        // In one step for whoever changes the grants: they find both here, or neither.
        let _one = crate::grants::one_at_a_time();
        crate::grants::forget_all(paths);
        let _ = std::fs::remove_file(account_file(paths));
    }
    // `remote-1` §3.5. A leftover would be of no use: another login has another device id and
    // makes another key. So a failure is noted and does not stop the rest.
    if let Some(account) = account
        && let Err(e) = Slot::remote_key(&account, test).delete()
    {
        tracing::warn!(kind = ?e.kind(), "the remote access key was not deleted");
    }
    if let Err(e) = remote_access::store::forget_all(paths) {
        tracing::warn!(kind = ?e.kind(), "the paired browsers were not deleted");
    }
}

/// Tests point this at a file of their own instead of the user's real secure store.
fn test_store() -> Option<PathBuf> {
    std::env::var_os("WEAVR_CREDENTIAL_FILE").map(PathBuf::from)
}

/// One value in the operating system's secure store, or in a test's own file.
enum Slot {
    /// The entry's user name.
    Secure(String),
    File(PathBuf),
}

impl Slot {
    /// The credential this device logs in to the relay with.
    fn credential(account: &Account, test: Option<PathBuf>) -> Slot {
        test.map_or_else(
            || Slot::Secure(format!("{}|{}", account.server, account.device_id)),
            Slot::File,
        )
    }

    /// This computer's lasting key for its owner's browsers (`remote-1` §3.4).
    fn remote_key(account: &Account, test: Option<PathBuf>) -> Slot {
        match test {
            Some(mut path) => {
                path.as_mut_os_string().push(".remote");
                Slot::File(path)
            }
            None => Slot::Secure(format!("{}|{}|remote", account.server, account.device_id)),
        }
    }

    fn entry(user: &str) -> io::Result<keyring::Entry> {
        keyring::Entry::new(STORE_SERVICE, user).map_err(io::Error::other)
    }

    fn write(&self, value: &str) -> io::Result<()> {
        match self {
            Slot::File(path) => std::fs::write(path, value),
            Slot::Secure(user) => Slot::entry(user)?
                .set_password(value)
                .map_err(io::Error::other),
        }
    }

    /// `None` if nothing is stored; an error if the store cannot say.
    fn read(&self) -> io::Result<Option<String>> {
        match self {
            Slot::File(path) => match std::fs::read_to_string(path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
                read => read.map(Some),
            },
            Slot::Secure(user) => match Slot::entry(user)?.get_password() {
                Err(keyring::Error::NoEntry) => Ok(None),
                read => read.map(Some).map_err(io::Error::other),
            },
        }
    }

    fn delete(&self) -> io::Result<()> {
        match self {
            Slot::File(path) => match std::fs::remove_file(path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                removed => removed,
            },
            Slot::Secure(user) => match Slot::entry(user)?.delete_credential() {
                Err(keyring::Error::NoEntry) => Ok(()),
                removed => removed.map_err(io::Error::other),
            },
        }
    }
}

pub fn credential(account: &Account) -> Option<String> {
    Slot::credential(account, test_store())
        .read()
        .ok()
        .flatten()
}

fn delete_credential(account: &Account) {
    let _ = Slot::credential(account, test_store()).delete();
}

/// Deletes this computer's key for its owner's browsers; no browser can use it any more.
pub fn delete_remote_key(account: &Account) {
    if let Err(e) = Slot::remote_key(account, test_store()).delete() {
        tracing::warn!(kind = ?e.kind(), "the remote access key was not deleted");
    }
}

/// This computer's key for its owner's browsers; made and stored the first time. If the store
/// cannot be read, that is an error and not a new key: a new one would end every pairing.
pub fn remote_key(account: &Account) -> io::Result<DeviceKey> {
    remote_key_in(&Slot::remote_key(account, test_store()))
}

fn remote_key_in(slot: &Slot) -> io::Result<DeviceKey> {
    let Some(kept) = slot.read()? else {
        let key = DeviceKey::generate().map_err(io::Error::other)?;
        let digits: String = key.private().iter().map(|b| format!("{b:02x}")).collect();
        slot.write(&digits)?;
        return Ok(key);
    };
    let unreadable = || io::Error::new(io::ErrorKind::InvalidData, "not a remote access key");
    if kept.len() != 64 || !kept.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(unreadable());
    }
    let mut private = [0u8; 32];
    for (byte, at) in private.iter_mut().zip((0..64).step_by(2)) {
        *byte = u8::from_str_radix(&kept[at..at + 2], 16).map_err(|_| unreadable())?;
    }
    DeviceKey::from_private(private).map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn account() -> Account {
        Account {
            server: "https://weavr.example.org".into(),
            account_id: "acc_1".into(),
            login: "elif".into(),
            device_id: "dev_1".into(),
            device_name: "Masaustu".into(),
            team: None,
        }
    }

    #[test]
    fn the_remote_key_is_made_once_and_kept_apart_from_the_credential() {
        let dir = tempfile::tempdir().unwrap();
        let test = dir.path().join("credential.test");
        std::fs::write(&test, "device credential").unwrap();
        let slot = Slot::remote_key(&account(), Some(test.clone()));
        let key = remote_key_in(&slot).unwrap();
        assert_eq!(remote_key_in(&slot).unwrap().public(), key.public());
        assert_eq!(std::fs::read_to_string(&test).unwrap(), "device credential");
        slot.delete().unwrap();
        slot.delete().unwrap();
        assert_ne!(remote_key_in(&slot).unwrap().public(), key.public());
    }

    #[test]
    fn an_unreadable_remote_key_is_an_error_and_is_not_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let slot = Slot::remote_key(&account(), Some(dir.path().join("credential.test")));
        for broken in ["", "00ff", &"zz".repeat(32), &"ş".repeat(32)] {
            slot.write(broken).unwrap();
            let error = remote_key_in(&slot).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            assert!(broken.is_empty() || !error.to_string().contains(broken));
            assert_eq!(slot.read().unwrap().unwrap(), broken);
        }
    }

    /// In the real store each value has a name of its own.
    #[test]
    fn the_secure_store_names_differ() {
        let (Slot::Secure(credential), Slot::Secure(key)) = (
            Slot::credential(&account(), None),
            Slot::remote_key(&account(), None),
        ) else {
            panic!("without a test file the secure store is used");
        };
        assert_eq!(credential, "https://weavr.example.org|dev_1");
        assert_eq!(key, "https://weavr.example.org|dev_1|remote");
    }

    /// `identity-3` AC-7: a stop on the way leaves the account that was here, and not half of one.
    #[test]
    fn the_account_is_replaced_whole_or_not_at_all() {
        let dir = tempfile::tempdir().unwrap();
        let paths = StatePaths::at(dir.path());
        save(&paths, &account()).unwrap();
        let before = std::fs::read(account_file(&paths)).unwrap();
        // The file of the first one, under a second name: it is not written into.
        let kept = dir.path().join("kept");
        std::fs::hard_link(account_file(&paths), &kept).unwrap();
        let mut later = account();
        later.login = "deniz".into();
        save(&paths, &later).unwrap();
        assert_eq!(load(&paths).unwrap().login, "deniz");
        assert_eq!(std::fs::read(&kept).unwrap(), before);
    }

    /// `identity-3` AC-8: a change of the grants that has begun is finished first.
    #[test]
    fn an_account_leaves_together_with_its_grants_or_waits() {
        let dir = tempfile::tempdir().unwrap();
        let paths = StatePaths::at(dir.path());
        save(&paths, &account()).unwrap();
        let grants = weavr_client::grants_file(&paths);
        std::fs::write(&grants, "[]").unwrap();
        let here = || (account_file(&paths).exists(), grants.exists());
        std::thread::scope(|s| {
            let writing = crate::grants::one_at_a_time();
            let leaves = s.spawn(|| forget_in(&paths, Some(dir.path().join("credential"))));
            std::thread::sleep(std::time::Duration::from_millis(200));
            assert_eq!(here(), (true, true));
            drop(writing);
            leaves.join().unwrap();
        });
        assert_eq!(here(), (false, false));
    }

    #[test]
    fn leaving_an_earlier_login_keeps_the_one_after_it() {
        let dir = tempfile::tempdir().unwrap();
        let paths = StatePaths::at(&dir.path().join("weavr"));
        let test = dir.path().join("credential.test");
        std::fs::write(&test, "device credential").unwrap();
        let mut later = account();
        later.device_id = "dev_2".into();
        save(&paths, &later).unwrap();
        log_out_in(&paths, &account(), Some(test.clone()));
        assert!(test.exists() && load(&paths).is_some());
        log_out_in(&paths, &later, Some(test.clone()));
        assert!(!test.exists() && load(&paths).is_none());
    }

    #[test]
    fn ac_22_leaving_the_account_forgets_browsers_and_key() {
        let dir = tempfile::tempdir().unwrap();
        let paths = StatePaths::at(&dir.path().join("weavr"));
        let test = dir.path().join("credential.test");
        save(&paths, &account()).unwrap();
        let slot = Slot::remote_key(&account(), Some(test.clone()));
        remote_key_in(&slot).unwrap();
        let owner = remote_access::store::Owner::of(&account());
        let mut store = remote_access::store::Store::load(&paths, Some(owner.clone()), 1);
        store.add([1; 32], "Chrome", 1).unwrap();
        store.set_on(true).unwrap();

        forget_in(&paths, Some(test));
        assert!(slot.read().unwrap().is_none(), "the key");
        let store = remote_access::store::Store::load(&paths, Some(owner), 1);
        assert!(!store.is_on() && store.browsers().is_empty());
        assert!(load(&paths).is_none());
        let left: Vec<_> = std::fs::read_dir(&paths.root).unwrap().collect();
        assert!(left.is_empty(), "{left:?}");
    }
}
