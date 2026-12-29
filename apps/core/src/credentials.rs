//! Writing down and forgetting this computer's accounts (`identity-1`, `identity-3`). A device
//! credential lives in the operating system's secure store, never in a plain file (`identity-1` §3.1), and
//! never leaves the service. Without `account.json` the computer is in local use and nothing
//! here touches the network (WR-PRD-01).

use std::io;
use std::path::PathBuf;

use crate::account::{Account, account_file, load};
use crate::kept::{self, Kept};
use crate::paths::StatePaths;
use crate::remote_access::{self, noise::DeviceKey};

#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "only Linux has two stores")
)]
mod calls;
#[cfg(target_os = "linux")]
mod desktop;
#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "only Linux has two stores")
)]
mod stores;

#[cfg(target_os = "linux")]
use desktop as secure;
use stores::Wait;
#[cfg(not(target_os = "linux"))]
use system as secure;

/// Name of the secure store's service for Weavr device credentials.
const STORE_SERVICE: &str = "weavr";

/// Changes to the account are made one after the other: requests are handled side by side.
fn alone() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Does `work` while nobody else reads or changes which account is active and what is whose. Not
/// for the secure store, which can take long.
fn among_the_files<T>(work: impl FnOnce() -> T) -> T {
    let _one = crate::grants::one_at_a_time();
    work()
}

pub(crate) fn save(paths: &StatePaths, account: &Account) -> io::Result<()> {
    paths.ensure_root()?;
    let text = serde_json::to_vec_pretty(account).map_err(io::Error::other)?;
    crate::files::write(&account_file(paths), &text)
}

/// The active account and the kept ones, as they are in one moment.
pub(crate) fn accounts(paths: &StatePaths) -> (Option<Account>, Vec<Kept>) {
    among_the_files(|| (load(paths), kept::list(paths)))
}

/// Writes down a new login as a kept account, with its credential. An earlier login of the same
/// account goes, with what was bound to it.
pub(crate) fn keep(paths: &StatePaths, account: &Account, credential: &str) -> io::Result<()> {
    let _alone = alone();
    let earlier = among_the_files(|| kept::find(paths, &kept::id(account)));
    if let Some(earlier) = earlier {
        erase(&earlier.account);
    }
    // First the record: should the service stop now, a credential that nobody knows of would stay.
    among_the_files(|| kept::add(paths, account))?;
    let stored = Slot::credential(account, test_store()).write(credential);
    if stored.is_err() {
        drop_files(paths, account);
    }
    stored
}

/// Notes whether a kept account needs a login.
pub(crate) fn mark(paths: &StatePaths, account: &Account, needs_login: bool) {
    let _alone = alone();
    let note = |kept: &mut Kept| kept.needs_login = needs_login;
    if let Err(e) = among_the_files(|| kept::change(paths, account, note)) {
        tracing::warn!(kind = ?e.kind(), "whether an account needs a login was not noted");
    }
}

/// Makes the kept account with this id the active one ([`kept::switch`]).
pub(crate) fn switch(paths: &StatePaths, wanted: &str, needs_login: bool) -> io::Result<Account> {
    let _alone = alone();
    among_the_files(|| kept::switch(paths, wanted, needs_login))
}

/// Puts the files of the accounts where they belong ([`kept::settle`]).
pub(crate) fn settle(paths: &StatePaths) {
    let _alone = alone();
    if let Err(e) = among_the_files(|| kept::settle(paths)) {
        tracing::warn!(kind = ?e.kind(), "not everything of the active account is in place yet");
    }
}

/// Drops what was kept for an earlier login of the active account, which nobody can use any more.
/// Gives that login and its credential, for the relay to be told.
pub(crate) fn drop_earlier(paths: &StatePaths) -> Option<(Account, String)> {
    let _alone = alone();
    let earlier = among_the_files(|| kept::earlier_login(paths))?;
    let credential = credential(&earlier);
    // Before the record, which alone says that they are there.
    erase(&earlier);
    drop_files(paths, &earlier);
    Some((earlier, credential?))
}

/// Takes a kept account off this computer, with all that it has here.
pub(crate) fn remove(paths: &StatePaths, account: &Account) {
    let _alone = alone();
    // As above.
    erase(account);
    drop_files(paths, account);
}

fn drop_files(paths: &StatePaths, account: &Account) {
    if let Err(e) = among_the_files(|| kept::remove(paths, account)) {
        tracing::warn!(kind = ?e.kind(), "something of an account that left was not deleted");
    }
}

/// Deletes the credential and the key for browsers of `account`.
fn erase(account: &Account) {
    if let Err(e) = Slot::credential(account, test_store()).delete() {
        tracing::warn!(kind = ?e.kind(), "the credential was not deleted");
    }
    delete_remote_key(account);
}

/// Whether `now` is the login that `account` is of.
pub(crate) fn same(now: &Account, account: &Account) -> bool {
    now.server == account.server && now.device_id == account.device_id
}

/// Changes what is written down about `account`, active or kept, unless it left this computer.
pub fn change(
    paths: &StatePaths,
    account: &Account,
    change: impl FnOnce(&mut Account),
) -> io::Result<()> {
    let _alone = alone();
    let changed = among_the_files(|| match load(paths).filter(|now| same(now, account)) {
        Some(mut now) => {
            change(&mut now);
            save(paths, &now).map(|()| true)
        }
        None => kept::change(paths, account, |kept| change(&mut kept.account)),
    });
    match changed? {
        true => Ok(()),
        false => Err(io::Error::other("this computer left the account")),
    }
}

/// Leaves the active account: its credential and all that was kept for it go. If this computer
/// has another one by now, that one stays.
pub fn log_out(paths: &StatePaths, account: &Account) {
    log_out_in(paths, account, test_store());
}

fn log_out_in(paths: &StatePaths, account: &Account, test: Option<PathBuf>) {
    let _alone = alone();
    if load(paths).is_some_and(|now| same(&now, account)) {
        if let Err(e) = Slot::credential(account, test.clone()).delete() {
            tracing::warn!(kind = ?e.kind(), "the credential was not deleted");
        }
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
        // What a switch could not move into place yet is not to be offered as an account.
        if let Some(account) = &account
            && let Err(e) = kept::remove(paths, account)
        {
            tracing::warn!(kind = ?e.kind(), "something of the account was not deleted");
        }
        let _ = crate::files::remove(&account_file(paths));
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

/// Tests point this at a file of their own instead of the user's real secure store, or at a
/// folder, which has an entry for each login as that store has.
pub(crate) fn test_store() -> Option<PathBuf> {
    std::env::var_os("WEAVR_CREDENTIAL_FILE").map(PathBuf::from)
}

/// One value in the operating system's secure store, or in a test's own file.
pub(crate) enum Slot {
    /// The entry's user name.
    Secure(String),
    File(PathBuf),
}

impl Slot {
    /// The credential this device logs in to the relay with.
    fn credential(account: &Account, test: Option<PathBuf>) -> Slot {
        Slot::named(login_name(account), test, "")
    }

    /// This computer's lasting key for its owner's browsers (`remote-1` §3.4).
    fn remote_key(account: &Account, test: Option<PathBuf>) -> Slot {
        let user = format!("{}|{}|remote", account.server, account.device_id);
        Slot::named(user, test, ".remote")
    }

    /// The key of the computer `device` for what its teams write to each other
    /// (`conversation-10` K-1). A test's own are in a folder beside its credentials, one for each
    /// registration.
    #[cfg(feature = "lock-messages")]
    pub(crate) fn team_key(server: &str, device: &str, test: Option<PathBuf>) -> Slot {
        let user = format!("{server}|{device}|team");
        let Some(mut folder) = test else {
            return Slot::Secure(user);
        };
        folder.as_mut_os_string().push(".team");
        Slot::File(folder.join(user.replace(|c: char| !c.is_ascii_alphanumeric(), "_")))
    }

    /// Whether what is stored here is still there after a restart of the system `os`. On Linux that
    /// depends on the computer, and is known since the login.
    #[cfg(feature = "lock-messages")]
    pub(crate) fn outlasts_a_restart(&self, os: &str) -> bool {
        match self {
            #[cfg(test)]
            Slot::File(path) if path.with_extension("forgets").exists() => false,
            Slot::File(_) => true,
            #[cfg(target_os = "linux")]
            Slot::Secure(user) if os == "linux" => {
                desktop::with(|stores| Ok(stores.lasts(user))).unwrap_or(true)
            }
            Slot::Secure(_) => matches!(os, "windows" | "macos"),
        }
    }

    fn named(user: String, test: Option<PathBuf>, ending: &str) -> Slot {
        match test {
            None => Slot::Secure(user),
            Some(folder) if folder.is_dir() => {
                Slot::File(folder.join(user.replace(|c: char| !c.is_ascii_alphanumeric(), "_")))
            }
            Some(mut file) => {
                file.as_mut_os_string().push(ending);
                Slot::File(file)
            }
        }
    }

    pub(crate) fn write(&self, value: &str) -> io::Result<()> {
        crate::files::may()?;
        match self {
            Slot::File(path) => {
                std::fs::create_dir_all(path.parent().unwrap_or(path))?;
                std::fs::write(path, value)
            }
            Slot::Secure(user) => secure::write(user, value),
        }
    }

    /// `None` if nothing is stored; an error if the store cannot say.
    pub(crate) fn read(&self) -> io::Result<Option<String>> {
        self.read_waiting(Wait::Briefly)
    }

    /// `wait`: for the keyring of a desktop on Linux; no other store is ever waited for.
    fn read_waiting(&self, wait: Wait) -> io::Result<Option<String>> {
        match self {
            #[cfg(test)]
            Slot::File(path) if path.with_extension("locked").exists() => Err(stores::not_now()),
            Slot::File(path) => match std::fs::read_to_string(path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
                read => read.map(Some),
            },
            Slot::Secure(user) => secure::read(user, wait),
        }
    }

    pub(crate) fn delete(&self) -> io::Result<()> {
        match self {
            Slot::File(path) => match std::fs::remove_file(path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                removed => removed,
            },
            Slot::Secure(user) => secure::delete(user),
        }
    }
}

/// The store of the system; on Linux the keyring of the kernel, which is one of two.
mod system {
    use std::io;

    use super::{STORE_SERVICE, Wait};

    fn entry(user: &str) -> io::Result<keyring::Entry> {
        keyring::Entry::new(STORE_SERVICE, user).map_err(io::Error::other)
    }

    pub(super) fn write(user: &str, value: &str) -> io::Result<()> {
        entry(user)?.set_password(value).map_err(io::Error::other)
    }

    pub(super) fn read(user: &str, _: Wait) -> io::Result<Option<String>> {
        match entry(user)?.get_password() {
            Err(keyring::Error::NoEntry) => Ok(None),
            read => read.map(Some).map_err(io::Error::other),
        }
    }

    pub(super) fn delete(user: &str) -> io::Result<()> {
        match entry(user)?.delete_credential() {
            Err(keyring::Error::NoEntry) => Ok(()),
            removed => removed.map_err(io::Error::other),
        }
    }
}

/// `None` also if the store cannot say. No window opens.
pub fn credential(account: &Account) -> Option<String> {
    Slot::credential(account, test_store())
        .read()
        .ok()
        .flatten()
}

/// `None` if none is stored; an error if the secure store cannot say. For what a person asked for
/// just now: they may be asked to unlock their keyring.
pub fn stored_credential(account: &Account) -> io::Result<Option<String>> {
    Slot::credential(account, test_store()).read_waiting(Wait::ForPerson)
}

/// As [`stored_credential`], without waiting for anybody: [`is_out_of_reach`] says of the error
/// whether it is worth asking for it with [`credential`], again and again.
pub(crate) fn credential_at_hand(account: &Account) -> io::Result<Option<String>> {
    Slot::credential(account, test_store()).read_waiting(Wait::No)
}

/// Whether it may well be stored and cannot be read now, because the keyring of the desktop is
/// locked or does not answer. Only Linux has that.
pub(crate) fn is_out_of_reach(e: &io::Error) -> bool {
    e.get_ref().is_some_and(|why| why.is::<stores::NotNow>())
}

/// Whether the secure store can take seconds for an answer: the keyring of a desktop on Linux.
pub(crate) fn can_keep_waiting() -> bool {
    cfg!(target_os = "linux") && test_store().is_none()
}

/// Does `work`, which may wait. A thread that also serves others hands them on first.
#[cfg(any(target_os = "linux", feature = "lock-messages"))]
pub(crate) fn waiting<T>(work: impl FnOnce() -> T) -> T {
    use tokio::runtime::{Handle, RuntimeFlavor};
    match Handle::try_current().map(|h| h.runtime_flavor()) {
        Ok(RuntimeFlavor::MultiThread) => tokio::task::block_in_place(work),
        _ => work(),
    }
}

/// Goes on with what the keyring of the desktop did not let be done before ([`stores`]).
#[cfg(target_os = "linux")]
pub(crate) fn tidy(paths: &StatePaths) {
    if test_store().is_some() {
        return;
    }
    let _alone = alone();
    let (active, kept) = accounts(paths);
    let here = active
        .into_iter()
        .chain(kept.into_iter().map(|k| k.account));
    let here: Vec<_> = here.map(|account| login_name(&account)).collect();
    if let Err(e) = desktop::with(|stores| stores.tidy(&here)) {
        tracing::warn!(kind = ?e.kind(), "the keyring was not put in order");
    }
}

fn login_name(account: &Account) -> String {
    format!("{}|{}", account.server, account.device_id)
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
