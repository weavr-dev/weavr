//! Whether remote access is on, and which browsers this computer knows (`remote-1` §3.4).
//! `remote.json` holds public keys, names and dates; this computer's own key is in the secure
//! store (see [`crate::account`]).

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::paths::StatePaths;
pub use weavr_client::Owner;

/// A pairing not used for this long ends (`remote-1` D-6), in milliseconds.
const PAIRING_LIFE: i64 = 90 * 24 * 60 * 60 * 1000;

/// A browser that was paired. Times are milliseconds since the Unix epoch.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Browser {
    pub id: String,
    /// 64 hexadecimal digits.
    pub public_key: String,
    /// As the browser or the phone called itself.
    pub label: String,
    /// What its owner calls it (`remote-1`), in the place of the label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub paired_at: i64,
    pub last_used_at: i64,
    /// Whether its owner may decide on questions there (`conversation-6` S-1).
    #[serde(default)]
    pub remote_approval: bool,
    /// Whether they may read and write the messages of their teams there (`conversation-9` S-1);
    /// `None`: nobody ever set it, and [`weavr_policy::messages_on`] says what that is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_messages: Option<bool>,
}

/// What a paired browser or phone may do beside the terminals, each only if its owner says so for
/// this one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    /// Deciding on questions of teammates.
    Questions,
    /// Reading and writing messages of the team.
    Messages,
}

impl Browser {
    fn turn(&mut self, switch: Switch, on: bool) {
        match switch {
            Switch::Questions => self.remote_approval = on,
            Switch::Messages => self.remote_messages = Some(on),
        }
    }

    /// One that completed a pairing just now.
    pub(super) fn new(key: [u8; 32], label: &str, now: i64) -> io::Result<Browser> {
        let mut random = [0u8; 12];
        getrandom::fill(&mut random).map_err(io::Error::other)?;
        Ok(Browser {
            id: format!("rbr_{}", hex(&random)),
            public_key: hex(&key),
            label: label.to_owned(),
            name: None,
            paired_at: now,
            last_used_at: now,
            remote_approval: false,
            remote_messages: None,
        })
    }

    /// What surfaces call it.
    pub fn shown(&self) -> String {
        self.name.as_ref().unwrap_or(&self.label).clone()
    }

    /// Whether the phone app paired it. That calls itself after Weavr, in every language; a browser
    /// calls itself after its own name.
    pub fn is_app(&self) -> bool {
        self.label.contains("Weavr")
    }

    pub(super) fn has(&self, key: &[u8; 32]) -> bool {
        self.public_key == hex(key)
    }
}

/// Without the key: even public ones stay out of logs.
impl fmt::Debug for Browser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Browser")
            .field("id", &self.id)
            .field("label", &self.label)
            .finish_non_exhaustive()
    }
}

/// The local service's copy of `remote.json`; the service alone writes the file. What takes
/// access away counts at once, even if the file cannot be written; what gives access counts
/// only once it is written.
#[derive(Debug)]
pub struct Store {
    paths: StatePaths,
    kept: Kept,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    /// Whose settings these are. A file that outlived a logout is worth nothing to the next.
    owner: Option<Owner>,
    on: bool,
    /// Paired devices may also come straight to it in the same network (`remote-6`).
    #[serde(default)]
    near: bool,
    browsers: Vec<Browser>,
}

impl Kept {
    /// The switches end with remote access and do not come back with it (`conversation-6` S-4,
    /// `conversation-9` S-3). What somebody turned off stays what they said.
    fn no_switches(&mut self) {
        self.near = false;
        for browser in &mut self.browsers {
            browser.remote_approval = false;
            browser.remote_messages = browser.remote_messages.filter(|on| !on);
        }
    }
}

fn file(paths: &StatePaths) -> PathBuf {
    paths.root.join("remote.json")
}

/// Forgets every pairing and turns remote access off: this computer left its account.
pub fn forget_all(paths: &StatePaths) -> io::Result<()> {
    crate::files::remove(&file(paths))
}

/// Whose settings `file` holds; `None` if it does not say so.
pub(crate) fn owner_in(file: &Path) -> io::Result<Option<Owner>> {
    let kept = serde_json::from_slice::<Kept>(&std::fs::read(file)?).ok();
    Ok(kept.and_then(|kept| kept.owner))
}

/// Turns remote access off in a file that is not in use.
pub(crate) fn turn_off_in(file: &Path) -> io::Result<()> {
    let kept = serde_json::from_slice::<Kept>(&std::fs::read(file)?).ok();
    match kept.filter(|kept| kept.on) {
        Some(mut kept) => {
            kept.on = false;
            kept.no_switches();
            write(file, &kept)
        }
        None => Ok(()),
    }
}

fn write(file: &Path, kept: &Kept) -> io::Result<()> {
    let text = serde_json::to_vec_pretty(kept).map_err(io::Error::other)?;
    crate::files::write(file, &text)
}

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl Store {
    /// Reads the file and drops pairings not used for 90 days. Without a file, or with one
    /// that cannot be read or is not `owner`'s, remote access is off and no browser is known.
    pub fn load(paths: &StatePaths, owner: Option<Owner>, now: i64) -> Store {
        let kept = std::fs::read(file(paths))
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .filter(|kept: &Kept| kept.owner.is_some() && kept.owner == owner)
            .unwrap_or(Kept {
                owner,
                ..Kept::default()
            });
        let mut store = Store {
            paths: paths.clone(),
            kept,
        };
        if let Err(e) = store.drop_unused(now) {
            tracing::warn!(kind = ?e.kind(), "could not save the remote access settings");
        }
        store
    }

    pub fn is_on(&self) -> bool {
        self.kept.on
    }

    pub fn browsers(&self) -> &[Browser] {
        &self.kept.browsers
    }

    /// Ends pairings not used for 90 days. A service can run longer than that, so this is
    /// called again before a browser is looked up.
    pub fn drop_unused(&mut self, now: i64) -> io::Result<()> {
        let before = self.kept.browsers.len();
        self.kept
            .browsers
            .retain(|b| now.saturating_sub(b.last_used_at) < PAIRING_LIFE);
        if self.kept.browsers.len() == before {
            return Ok(());
        }
        self.save()
    }

    pub fn set_on(&mut self, on: bool) -> io::Result<()> {
        if !(on && self.kept.on) {
            self.kept.no_switches();
        }
        self.kept.on = on;
        let saved = self.save();
        if saved.is_err() {
            self.kept.on = false;
            self.kept.no_switches();
        }
        saved
    }

    pub fn is_near(&self) -> bool {
        self.kept.on && self.kept.near
    }

    pub fn set_near(&mut self, near: bool) -> io::Result<()> {
        self.kept.near = near && self.kept.on;
        let saved = self.save();
        if saved.is_err() {
            self.kept.near = false;
        }
        saved
    }

    /// Remembers a browser that completed a pairing.
    pub fn add(&mut self, key: [u8; 32], label: &str, now: i64) -> io::Result<Browser> {
        let browser = Browser::new(key, label, now)?;
        let before = self.kept.browsers.clone();
        self.kept
            .browsers
            .retain(|b| b.public_key != browser.public_key);
        self.kept.browsers.push(browser.clone());
        if let Err(e) = self.save() {
            self.kept.browsers = before;
            return Err(e);
        }
        Ok(browser)
    }

    /// The browser with this key connected just now.
    pub fn touch(&mut self, key: &[u8; 32], now: i64) -> io::Result<()> {
        let key = hex(key);
        let Some(browser) = self.kept.browsers.iter_mut().find(|b| b.public_key == key) else {
            return Ok(());
        };
        browser.last_used_at = now;
        self.save()
    }

    /// Forgets one browser; `None` if there is none with this id.
    pub fn forget(&mut self, id: &str) -> io::Result<Option<Browser>> {
        let Some(at) = self.kept.browsers.iter().position(|b| b.id == id) else {
            return Ok(None);
        };
        let browser = self.kept.browsers.remove(at);
        self.save()?;
        Ok(Some(browser))
    }

    /// Gives one browser a name, `None` its own label again; `false` if there is none with this id.
    pub fn rename(&mut self, id: &str, name: Option<String>) -> io::Result<bool> {
        let before = self.kept.browsers.clone();
        let Some(browser) = self.kept.browsers.iter_mut().find(|b| b.id == id) else {
            return Ok(false);
        };
        browser.name = name;
        if let Err(e) = self.save() {
            self.kept.browsers = before;
            return Err(e);
        }
        Ok(true)
    }

    /// Turns a switch on for one browser; `false` if there is none with this id.
    pub fn allow(&mut self, switch: Switch, id: &str) -> io::Result<bool> {
        let before = self.kept.browsers.clone();
        let Some(browser) = self.kept.browsers.iter_mut().find(|b| b.id == id) else {
            return Ok(false);
        };
        browser.turn(switch, true);
        if let Err(e) = self.save() {
            self.kept.browsers = before;
            return Err(e);
        }
        Ok(true)
    }

    /// Turns it off for one browser, or for all.
    pub fn end(&mut self, switch: Switch, id: Option<&str>) -> io::Result<bool> {
        let all = self.kept.browsers.iter_mut();
        let meant = all.filter(|b| id.is_none_or(|id| b.id == id));
        let turned = meant.map(|browser| browser.turn(switch, false)).count();
        if turned == 0 && id.is_some() {
            return Ok(false);
        }
        // Also if nothing changed: the last time it may not have been saved.
        self.save()?;
        Ok(true)
    }

    pub fn find(&self, key: &[u8; 32]) -> Option<&Browser> {
        let key = hex(key);
        self.kept.browsers.iter().find(|b| b.public_key == key)
    }

    /// Forgets every pairing and turns remote access off, here and in the file. Nothing is left
    /// that a later [`Store::touch`] could write back. From now on it is `next`'s.
    pub fn clear(&mut self, next: Option<Owner>) -> io::Result<()> {
        self.kept = Kept {
            owner: next,
            ..Kept::default()
        };
        forget_all(&self.paths)
    }

    fn save(&self) -> io::Result<()> {
        // What is written now would take the place of the browsers that were paired before.
        if crate::kept::pairings_wait(&self.paths) {
            return Err(io::Error::other("the paired browsers are not in place yet"));
        }
        self.paths.ensure_root()?;
        write(&file(&self.paths), &self.kept)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    const DAY: i64 = 24 * 60 * 60 * 1000;
    const NOW: i64 = 1_800_000_000_000;

    fn load(paths: &StatePaths, now: i64) -> Store {
        let owner = Owner {
            server: "https://weavr.example.org".into(),
            account_id: "acc_1".into(),
            device_id: "dev_1".into(),
        };
        Store::load(paths, Some(owner), now)
    }

    fn home() -> (tempfile::TempDir, StatePaths) {
        let dir = tempfile::tempdir().unwrap();
        let paths = StatePaths::at(&dir.path().join("weavr"));
        (dir, paths)
    }

    #[test]
    fn ac_4_a_new_computer_has_remote_access_off() {
        let (_dir, paths) = home();
        let mut store = load(&paths, NOW);
        assert!(!store.is_on());
        assert!(store.browsers().is_empty());
        assert!(!file(&paths).exists(), "looking writes nothing");
        store.set_on(true).unwrap();
        assert!(load(&paths, NOW).is_on(), "on until turned off");
        store.set_on(false).unwrap();
        assert!(!load(&paths, NOW).is_on());
    }

    #[test]
    fn a_paired_browser_is_found_after_a_restart_until_it_is_forgotten() {
        let (_dir, paths) = home();
        let mut store = load(&paths, NOW);
        let phone = store.add([1; 32], "Chrome · Android", NOW).unwrap();
        let desk = store.add([2; 32], "Firefox", NOW + 1).unwrap();
        assert!(phone.id.starts_with("rbr_") && phone.id.len() == 28);
        assert_ne!(phone.id, desk.id);
        store.touch(&[1; 32], NOW + DAY).unwrap();
        store.touch(&[9; 32], NOW + DAY).unwrap();

        let mut store = load(&paths, NOW + DAY);
        let found = store.find(&[1; 32]).unwrap();
        assert_eq!(found.label, "Chrome · Android");
        assert_eq!((found.paired_at, found.last_used_at), (NOW, NOW + DAY));
        assert_eq!(store.find(&[9; 32]), None);
        assert_eq!(store.forget("rbr_yok").unwrap(), None);
        assert_eq!(store.forget(&phone.id).unwrap().unwrap().id, phone.id);
        assert_eq!(store.find(&[1; 32]), None);
        let store = load(&paths, NOW + DAY);
        assert_eq!(store.browsers(), [desk], "forgotten for good");
    }

    #[test]
    fn wr_sec_07_a_browsers_key_is_not_in_debug_output() {
        let (_dir, paths) = home();
        let mut store = load(&paths, NOW);
        let browser = store.add([0xab; 32], "Chrome", NOW).unwrap();
        let shown = format!("{store:?}");
        assert!(shown.contains(&browser.id));
        assert!(!shown.contains(&browser.public_key));
    }

    #[test]
    fn a_browser_paired_again_replaces_its_old_pairing() {
        let (_dir, paths) = home();
        let mut store = load(&paths, NOW);
        let old = store.add([1; 32], "eski", NOW).unwrap();
        let new = store.add([1; 32], "yeni", NOW + 1).unwrap();
        assert_ne!(old.id, new.id);
        assert_eq!(store.browsers(), [new]);
    }

    #[test]
    fn ac_22_a_pairing_ends_after_ninety_days_without_use() {
        // Just before the limit, exactly at it, and after it.
        for (unused, kept) in [
            (90 * DAY - 1, true),
            (90 * DAY, false),
            (90 * DAY + 1, false),
        ] {
            let (_dir, paths) = home();
            let mut store = load(&paths, NOW);
            store.add([1; 32], "Chrome", NOW - 5 * DAY).unwrap();
            store.touch(&[1; 32], NOW).unwrap();
            let later = load(&paths, NOW + unused);
            assert_eq!(later.find(&[1; 32]).is_some(), kept, "{unused}");
            // It does not come back when the clock is set back (WR-TEST-12).
            let again = load(&paths, NOW);
            assert_eq!(again.find(&[1; 32]).is_some(), kept, "{unused}");
            // The same in a service that kept running.
            store.drop_unused(NOW + unused).unwrap();
            assert_eq!(store.find(&[1; 32]).is_some(), kept, "{unused}");
        }
    }

    /// `conversation-6`: a pairing from before the switch goes on without it, and remote access
    /// that is turned on brings back none that a file still has.
    #[test]
    fn a_missing_switch_is_off_and_an_old_one_does_not_come_back() {
        let (_dir, paths) = home();
        let mut store = load(&paths, NOW);
        store.add([1; 32], "Chrome", NOW).unwrap();
        store.set_on(true).unwrap();
        let text = std::fs::read(file(&paths)).unwrap();
        let mut kept: serde_json::Value = serde_json::from_slice(&text).unwrap();
        let mut read = |on: bool, switch: Option<bool>| {
            kept["on"] = on.into();
            let browser = kept["browsers"][0].as_object_mut().unwrap();
            browser.remove("remote_approval");
            browser.extend(switch.map(|on| ("remote_approval".to_owned(), on.into())));
            std::fs::write(file(&paths), kept.to_string()).unwrap();
            let store = load(&paths, NOW);
            assert_eq!(store.browsers().len(), 1);
            store
        };
        assert!(!read(true, None).browsers()[0].remote_approval);
        assert!(read(true, Some(true)).browsers()[0].remote_approval);
        let mut store = read(false, Some(true));
        store.set_on(true).unwrap();
        assert!(!store.browsers()[0].remote_approval);
        assert!(!load(&paths, NOW).browsers()[0].remote_approval);
    }

    /// `conversation-9`: a yes ends with remote access, and a no stays one, also if another
    /// default should ever hold for those that nobody set.
    #[test]
    fn a_no_to_messages_outlives_remote_access_and_a_yes_does_not() {
        let (_dir, paths) = home();
        let mut store = load(&paths, NOW);
        store.set_on(true).unwrap();
        let ids = [1, 2, 3].map(|n| store.add([n; 32], "Pixel 8", NOW).unwrap().id);
        assert!(store.allow(Switch::Messages, &ids[0]).unwrap());
        assert!(store.end(Switch::Messages, Some(&ids[1])).unwrap());
        let told = |store: &Store| -> Vec<Option<bool>> {
            store.browsers().iter().map(|b| b.remote_messages).collect()
        };
        assert_eq!(told(&store), [Some(true), Some(false), None]);
        assert_eq!(told(&load(&paths, NOW)), told(&store));
        store.set_on(false).unwrap();
        store.set_on(true).unwrap();
        assert_eq!(told(&store), [None, Some(false), None]);
        let kept = std::fs::read_to_string(file(&paths)).unwrap();
        assert_eq!(kept.matches("remote_messages").count(), 1, "{kept}");
        // The one does not open the other (WR-SEC-03).
        store.allow(Switch::Messages, &ids[2]).unwrap();
        assert!(!store.browsers()[2].remote_approval);
        store.allow(Switch::Questions, &ids[0]).unwrap();
        assert_eq!(store.browsers()[0].remote_messages, None);
    }

    #[test]
    fn a_broken_file_counts_as_off_and_empty() {
        let (_dir, paths) = home();
        let mut store = load(&paths, NOW);
        store.add([1; 32], "Chrome", NOW).unwrap();
        store.set_on(true).unwrap();
        let whole = std::fs::read_to_string(file(&paths)).unwrap();
        for broken in [
            "",
            "{",
            "null",
            r#"{"on":true}"#,
            r#"{"on":"yes","browsers":[]}"#,
            &whole[..whole.len() - 3],
            &whole.replace("last_used_at", "used"),
            &whole.replace("owner", "whose"),
            &whole.replace("dev_1", "dev_2"),
        ] {
            std::fs::write(file(&paths), broken).unwrap();
            let store = load(&paths, NOW);
            assert!(!store.is_on(), "{broken}");
            assert!(store.browsers().is_empty(), "{broken}");
        }
        std::fs::write(file(&paths), whole.replacen('{', r#"{"later":1,"#, 1)).unwrap();
        assert!(load(&paths, NOW).is_on(), "an unknown field is fine");
    }

    /// The file cannot be written: a folder is in its place.
    #[test]
    fn wr_sec_05_access_is_taken_away_even_if_that_cannot_be_saved() {
        let (_dir, paths) = home();
        let mut store = load(&paths, NOW);
        let browser = store.add([1; 32], "Chrome", NOW).unwrap();
        store.set_on(true).unwrap();
        std::fs::remove_file(file(&paths)).unwrap();
        std::fs::create_dir(file(&paths)).unwrap();
        std::fs::write(file(&paths).join("dolu"), "").unwrap();

        assert!(store.add([2; 32], "Firefox", NOW).is_err());
        assert_eq!(store.find(&[2; 32]), None, "not known unless it is saved");
        assert!(store.set_on(false).is_err());
        assert!(!store.is_on());
        assert!(store.set_on(true).is_err());
        assert!(!store.is_on(), "not on unless it is saved");
        assert!(store.forget(&browser.id).is_err());
        assert_eq!(store.find(&[1; 32]), None);
    }

    #[test]
    fn a_name_stands_in_the_place_of_the_label_and_is_kept() {
        let (_dir, paths) = home();
        let mut store = load(&paths, NOW);
        let id = store.add([1; 32], "Chrome", NOW).unwrap().id;
        let phone = store.add([2; 32], "başka bir cihaz üzerindeki Weavr", NOW);
        assert!(phone.unwrap().is_app());
        assert!(store.rename(&id, Some("İş dizüstüm".into())).unwrap());
        assert!(!store.rename("rbr_0", Some("x".into())).unwrap());
        let mut store = load(&paths, NOW);
        assert_eq!(store.browsers()[0].shown(), "İş dizüstüm");
        assert!(!store.browsers()[0].is_app());
        assert!(store.rename(&id, None).unwrap());
        assert_eq!(store.browsers()[0].shown(), "Chrome");
    }

    #[test]
    fn forget_all_leaves_nothing_behind() {
        let (_dir, paths) = home();
        forget_all(&paths).unwrap();
        let mut store = load(&paths, NOW);
        store.add([1; 32], "Chrome", NOW).unwrap();
        store.set_on(true).unwrap();
        forget_all(&paths).unwrap();
        assert!(!file(&paths).exists());
        let store = load(&paths, NOW);
        assert!(!store.is_on() && store.browsers().is_empty());
    }
}
