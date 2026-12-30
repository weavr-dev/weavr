#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use super::*;

const LOGIN: &str = "https://weavr.example.org|dev_1";
const KEY: &str = "https://weavr.example.org|dev_1|remote";
const TEAM_KEY: &str = "https://weavr.example.org|dev_1|team";

/// What becomes of a call to the keyring of the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Is {
    Open,
    /// A person who is asked says no.
    Locked,
    /// There is none, or it does not answer.
    Silent,
    /// What is written arrives after nobody waits any more.
    Slow,
}

struct Computer {
    kernel: RefCell<BTreeMap<String, String>>,
    desktop: RefCell<BTreeMap<String, String>>,
    is: Cell<Is>,
    /// How often its person was asked, and how often it was called at all.
    asked: Cell<usize>,
    called: Cell<usize>,
    /// How often its person could have been asked.
    may_ask: Cell<usize>,
    dir: tempfile::TempDir,
}

struct InMemory<'a>(&'a Computer);

impl Kernel for InMemory<'_> {
    fn read(&self, entry: &str) -> io::Result<Option<String>> {
        Ok(self.0.kernel.borrow().get(entry).cloned())
    }

    fn write(&self, entry: &str, value: &str) -> io::Result<()> {
        let mut all = self.0.kernel.borrow_mut();
        all.insert(entry.into(), value.into());
        Ok(())
    }

    fn delete(&self, entry: &str) -> io::Result<()> {
        self.0.kernel.borrow_mut().remove(entry);
        Ok(())
    }
}

impl Desktop for InMemory<'_> {
    fn read(&self, entry: &str, wait: Wait) -> Said {
        self.0.is_called(wait);
        match self.0.is.get() {
            Is::Open | Is::Slow => {
                let there = self.0.desktop.borrow().get(entry).cloned();
                there.map_or(Said::NotHere, Said::Here)
            }
            Is::Locked => {
                self.0.asks(wait);
                Said::Nothing
            }
            Is::Silent => Said::Nothing,
        }
    }

    fn write(&self, entry: &str, value: &str, wait: Wait) -> io::Result<()> {
        self.0.is_called(wait);
        let is = self.0.is.get();
        if matches!(is, Is::Open | Is::Slow) {
            let mut all = self.0.desktop.borrow_mut();
            all.insert(entry.into(), value.into());
        }
        match is {
            Is::Open => Ok(()),
            Is::Slow => Err(io::ErrorKind::TimedOut.into()),
            Is::Locked => {
                self.0.asks(wait);
                Err(not_now())
            }
            Is::Silent => Err(io::Error::other("no bus")),
        }
    }

    fn delete(&self, entry: &str) -> io::Result<()> {
        self.0.called.set(self.0.called.get() + 1);
        match self.0.is.get() {
            Is::Open | Is::Slow => {
                self.0.desktop.borrow_mut().remove(entry);
                Ok(())
            }
            _ => Err(not_now()),
        }
    }
}

fn computer(is: Is) -> Computer {
    Computer {
        kernel: RefCell::default(),
        desktop: RefCell::default(),
        is: Cell::new(is),
        asked: Cell::new(0),
        called: Cell::new(0),
        may_ask: Cell::new(0),
        dir: tempfile::tempdir().unwrap(),
    }
}

impl Computer {
    fn with<T>(&self, work: impl FnOnce(&Stores<'_>) -> T) -> T {
        work(&Stores {
            kernel: &InMemory(self),
            desktop: &InMemory(self),
            notes: self.notes(),
        })
    }

    fn notes(&self) -> PathBuf {
        self.dir.path().join("in-keyring.json")
    }

    fn read(&self, entry: &str) -> io::Result<Option<String>> {
        self.with(|s| s.read(entry, Wait::Briefly))
    }

    fn write(&self, entry: &str, value: &str) -> io::Result<()> {
        self.with(|s| s.write(entry, value))
    }

    fn lasts(&self) -> bool {
        self.with(|s| s.lasts(TEAM_KEY))
    }

    /// A start of the service, with this login here.
    fn starts(&self) {
        let _ = self.with(|s| s.tidy(&[LOGIN.to_owned()]));
    }

    fn is_called(&self, wait: Wait) {
        assert_ne!(wait, Wait::No);
        self.called.set(self.called.get() + 1);
        let person = usize::from(wait == Wait::ForPerson);
        self.may_ask.set(self.may_ask.get() + person);
    }

    fn asks(&self, wait: Wait) {
        let person = usize::from(wait == Wait::ForPerson);
        self.asked.set(self.asked.get() + person);
    }

    fn restarts(&self, is: Is) {
        self.kernel.borrow_mut().clear();
        self.is.set(is);
    }

    /// The names of what is there: in the kernel's, on the desktop, in the notes.
    fn names(&self) -> [Vec<String>; 3] {
        let of =
            |store: &RefCell<BTreeMap<String, String>>| store.borrow().keys().cloned().collect();
        let notes = self.with(|s| s.noted()).unwrap().into_keys().collect();
        [of(&self.kernel), of(&self.desktop), notes]
    }
}

fn is_not_now(read: io::Result<Option<String>>) -> bool {
    read.is_err_and(|e| e.get_ref().is_some_and(|why| why.is::<NotNow>()))
}

/// A server or a container: as it was before there was a second store.
#[test]
fn k_5_without_a_keyring_of_a_desktop_a_login_works_until_the_restart() {
    let pc = computer(Is::Silent);
    pc.write(LOGIN, "credential").unwrap();
    pc.write(KEY, "key").unwrap();
    assert!(!pc.lasts());
    let own = vec![LOGIN.to_owned(), KEY.to_owned()];
    assert_eq!(pc.names(), [own, vec![], vec![]]);
    let called = pc.called.get();
    assert_eq!(called, 1, "once, for the login");
    assert_eq!(pc.read(LOGIN).unwrap().unwrap(), "credential");
    pc.restarts(Is::Silent);
    // Gone, and nothing that could come back.
    assert_eq!(
        (pc.read(LOGIN).unwrap(), pc.read(KEY).unwrap()),
        (None, None)
    );
    pc.with(|s| s.delete(LOGIN)).unwrap();
    assert_eq!(pc.called.get(), called);
}

/// A login from before this version is only in the kernel's.
#[test]
fn a_login_from_before_is_found_and_the_desktop_is_not_asked() {
    let pc = computer(Is::Locked);
    pc.kernel.borrow_mut().insert(LOGIN.into(), "old".into());
    pc.kernel.borrow_mut().insert(KEY.into(), "old key".into());
    for wait in [Wait::No, Wait::Briefly, Wait::ForPerson] {
        let read = |entry| pc.with(|s| s.read(entry, wait)).unwrap().unwrap();
        assert_eq!((read(LOGIN), read(KEY)), ("old".into(), "old key".into()));
    }
    assert!(!pc.lasts());
    pc.with(|s| s.delete(LOGIN)).unwrap();
    assert_eq!(pc.read(LOGIN).unwrap(), None);
    assert_eq!(pc.called.get(), 0);
}

#[test]
fn what_the_desktop_keeps_is_there_after_a_restart() {
    let pc = computer(Is::Open);
    pc.write(LOGIN, "credential").unwrap();
    assert!(pc.lasts());
    pc.write(KEY, "key").unwrap();
    pc.write(TEAM_KEY, "team key").unwrap();
    // No copy of the key for the team is where it would end with a restart (K-5).
    assert_eq!(pc.names()[0], [LOGIN, KEY]);
    pc.restarts(Is::Open);
    assert!(pc.lasts());
    for (entry, value) in [(LOGIN, "credential"), (KEY, "key"), (TEAM_KEY, "team key")] {
        assert_eq!(pc.read(entry).unwrap().unwrap(), value);
    }
    // The desktop is not called for each request.
    let called = pc.called.get();
    assert_eq!(pc.read(LOGIN).unwrap().unwrap(), "credential");
    assert_eq!(pc.called.get(), called);
}

/// K-1: out of reach is neither "none" nor "lost", and no window opens for it.
#[test]
fn k_1_what_the_desktop_has_is_out_of_reach_while_it_is_locked_or_silent() {
    for is in [Is::Locked, Is::Silent] {
        let pc = computer(Is::Open);
        for entry in [LOGIN, KEY, TEAM_KEY] {
            pc.write(entry, "first").unwrap();
        }
        pc.restarts(is);
        assert!(pc.lasts(), "{is:?}");
        for entry in [LOGIN, KEY, TEAM_KEY] {
            assert!(is_not_now(pc.read(entry)), "{is:?} {entry}");
            assert!(is_not_now(pc.with(|s| s.read(entry, Wait::No))));
        }
        for entry in [KEY, TEAM_KEY] {
            assert!(pc.write(entry, "second").is_err(), "{is:?} {entry}");
        }
        assert_eq!(pc.asked.get(), 0, "{is:?}");
        // Its person was asked and did not unlock it.
        assert!(is_not_now(pc.with(|s| s.read(LOGIN, Wait::ForPerson))));
        pc.is.set(Is::Open);
        for entry in [LOGIN, KEY, TEAM_KEY] {
            assert_eq!(pc.read(entry).unwrap().unwrap(), "first", "{is:?}");
        }
    }
}

/// Somebody deleted it, or began a new keyring.
#[test]
fn k_1_what_an_open_keyring_does_not_have_is_gone() {
    let pc = computer(Is::Open);
    pc.write(LOGIN, "credential").unwrap();
    pc.write(TEAM_KEY, "team key").unwrap();
    pc.restarts(Is::Open);
    pc.desktop.borrow_mut().clear();
    assert_eq!(
        (pc.read(LOGIN).unwrap(), pc.read(TEAM_KEY).unwrap()),
        (None, None)
    );
    // It was made, and that is not forgotten.
    assert!(pc.lasts());
}

/// A login from before, or one that was dismissed at the time, is given to the desktop as soon as
/// that opens no window.
#[test]
fn a_login_only_in_the_kernels_is_given_to_the_desktop_when_that_is_open() {
    let pc = computer(Is::Silent);
    pc.kernel.borrow_mut().insert(LOGIN.into(), "old".into());
    pc.kernel.borrow_mut().insert(KEY.into(), "old key".into());
    for is in [Is::Silent, Is::Locked] {
        pc.is.set(is);
        pc.starts();
        assert!(!pc.lasts() && pc.desktop.borrow().is_empty() && !pc.notes().exists());
    }
    assert_eq!(pc.asked.get(), 0);
    pc.is.set(Is::Open);
    pc.starts();
    assert!(pc.lasts());
    let called = pc.called.get();
    pc.starts();
    assert_eq!(pc.called.get(), called, "once");
    // Nor would it, were it locked just then.
    assert_eq!(pc.may_ask.get(), 0);
    pc.restarts(Is::Open);
    assert_eq!(pc.read(LOGIN).unwrap().unwrap(), "old");
    assert_eq!(pc.read(KEY).unwrap().unwrap(), "old key");
}

#[test]
fn a_login_that_its_person_did_not_unlock_the_keyring_for_is_as_without_one() {
    let pc = computer(Is::Locked);
    pc.write(LOGIN, "credential").unwrap();
    assert_eq!((pc.asked.get(), pc.lasts()), (1, false));
    assert_eq!(pc.names(), [vec![LOGIN.to_owned()], vec![], vec![]]);
    // One that may still arrive there stays noted.
    let pc = computer(Is::Slow);
    pc.write(LOGIN, "credential").unwrap();
    assert_eq!(pc.names()[2], [LOGIN]);
    pc.restarts(Is::Open);
    assert_eq!(pc.read(LOGIN).unwrap().unwrap(), "credential");
}

/// `identity-3` A-12.
#[test]
fn a_12_what_was_not_deleted_is_said_and_tried_again() {
    let pc = computer(Is::Open);
    for entry in [LOGIN, KEY, TEAM_KEY] {
        pc.write(entry, "first").unwrap();
    }
    let all: Vec<String> = [LOGIN, KEY, TEAM_KEY].map(str::to_owned).into();
    // Nobody is named as being here: that alone deletes nothing.
    pc.with(|s| s.tidy(&[])).unwrap();
    assert_eq!(pc.names()[1], all);
    pc.is.set(Is::Locked);
    assert!(pc.with(|s| s.delete(LOGIN)).is_err() && pc.with(|s| s.delete(KEY)).is_err());
    assert_eq!(pc.names(), [vec![], all.clone(), all.clone()]);
    pc.with(|s| s.tidy(&[])).unwrap();
    assert_eq!(pc.names()[2], all);
    pc.is.set(Is::Open);
    pc.with(|s| s.tidy(&[])).unwrap();
    // What nobody wanted to delete stays: the key for the team ends when its own list says so
    // (`conversation-10` K-3), and that a login is not named may be a fault of its file.
    let team = vec![TEAM_KEY.to_owned()];
    assert_eq!(pc.names(), [vec![], team.clone(), team]);
    pc.with(|s| s.delete(TEAM_KEY)).unwrap();
    assert!(pc.names().iter().all(Vec::is_empty));
}

/// Whoever deletes it has a note of their own that it was made.
#[test]
fn a_key_for_the_team_is_looked_for_also_without_a_note() {
    let pc = computer(Is::Open);
    pc.desktop
        .borrow_mut()
        .insert(TEAM_KEY.into(), "key".into());
    pc.is.set(Is::Silent);
    assert!(pc.with(|s| s.delete(TEAM_KEY)).is_err());
    pc.is.set(Is::Open);
    pc.with(|s| s.delete(TEAM_KEY)).unwrap();
    assert!(pc.desktop.borrow().is_empty());
}

#[test]
fn notes_that_cannot_be_read_make_nothing_lost() {
    let pc = computer(Is::Open);
    pc.write(LOGIN, "credential").unwrap();
    pc.restarts(Is::Silent);
    std::fs::write(pc.notes(), "?").unwrap();
    assert!(pc.read(LOGIN).is_err());
    assert!(pc.lasts());
    assert!(pc.with(|s| s.delete(LOGIN)).is_err());
}

/// Notes that were damaged are written anew from what the keyring has.
#[test]
fn notes_that_were_damaged_are_put_aside_and_made_anew() {
    let pc = computer(Is::Open);
    for entry in [LOGIN, KEY, TEAM_KEY] {
        pc.write(entry, "value").unwrap();
    }
    let whole = std::fs::read_to_string(pc.notes()).unwrap();
    pc.restarts(Is::Silent);
    std::fs::write(pc.notes(), "?").unwrap();
    // Out of reach, and not lost; also after another start.
    pc.starts();
    assert!(is_not_now(pc.read(LOGIN)));
    pc.restarts(Is::Locked);
    pc.starts();
    assert!(is_not_now(pc.read(LOGIN)) && is_not_now(pc.read(KEY)));
    assert!(pc.lasts());
    let files = std::fs::read_dir(pc.dir.path()).unwrap();
    let names = files.map(|f| f.unwrap().file_name().into_string().unwrap());
    let aside = names.filter(|name| name.contains("unreadable-"));
    assert_eq!(aside.count(), 1);

    // Once it is open it says what is there, and a start makes the notes whole.
    pc.is.set(Is::Open);
    assert_eq!(pc.read(LOGIN).unwrap().as_deref(), Some("value"));
    pc.restarts(Is::Silent);
    assert!(is_not_now(pc.read(LOGIN)));
    pc.is.set(Is::Open);
    pc.starts();
    assert_eq!(std::fs::read_to_string(pc.notes()).unwrap(), whole);

    // From then on what is not noted is not there, and the keyring is not asked for it.
    let called = pc.called.get();
    assert_eq!(pc.read("https://weavr.example.org|dev_2").unwrap(), None);
    assert_eq!(pc.called.get(), called);
}

/// A login of the time in between is given to the keyring with everything of it.
#[test]
fn what_came_while_the_notes_were_not_whole_lasts_too() {
    let pc = computer(Is::Silent);
    std::fs::write(pc.notes(), "?").unwrap();
    pc.write(LOGIN, "credential").unwrap();
    pc.write(KEY, "key").unwrap();
    pc.is.set(Is::Open);
    pc.starts();
    pc.restarts(Is::Open);
    assert_eq!(pc.read(LOGIN).unwrap().as_deref(), Some("credential"));
    assert_eq!(pc.read(KEY).unwrap().as_deref(), Some("key"));
    // Also what came for a login that the keyring has.
    std::fs::write(pc.notes(), "?").unwrap();
    pc.with(|s| s.delete(KEY)).unwrap();
    pc.is.set(Is::Silent);
    pc.write(KEY, "another key").unwrap();
    pc.is.set(Is::Open);
    pc.starts();
    pc.restarts(Is::Open);
    assert_eq!(pc.read(KEY).unwrap().as_deref(), Some("another key"));
    // What is to go is looked for there also where nothing is noted of it.
    std::fs::write(pc.notes(), "?").unwrap();
    pc.with(|s| s.delete(LOGIN)).unwrap();
    assert!(!pc.desktop.borrow().contains_key(LOGIN));
}
