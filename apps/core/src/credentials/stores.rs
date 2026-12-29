//! Linux has two stores. The keyring of the kernel is on every computer and is empty after a
//! restart. That of the desktop (the Secret Service) lasts, but many computers have none, and one
//! that is there can be locked or not answer. Which of them counts is decided here, without
//! either: [`super::desktop`] has the real ones.
//!
//! What was given to the desktop is noted in a file by its name, first. Without that note a
//! computer that has no such keyring is not to be told from one whose keyring is locked, and what
//! is only out of reach would be taken for lost. A file that was damaged is put aside, and the next
//! one says that it is not whole until the keyring was asked for all that belongs to a login here.

use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

/// How the entries of a registration end that are not its login.
const REMOTE: &str = "|remote";
const TEAM: &str = "|team";

/// Noted in the place of an entry: something may be missing in the notes.
const NOT_WHOLE: &str = "";

/// How long whoever reads can wait for the keyring of the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wait {
    /// It is not asked at all.
    No,
    /// For its answer, not for a person: what is locked stays so, and no window opens.
    Briefly,
    /// A person asked for this just now, and may be asked to unlock it.
    ForPerson,
}

/// What the keyring of the desktop says about an entry.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Said {
    Here(String),
    /// It is open and has no such entry.
    NotHere,
    /// There is no keyring, it does not answer, it is locked, or its person did not unlock it.
    Nothing,
}

/// What is noted of an entry that the desktop was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Note {
    Kept,
    /// It is to be deleted, and that did not work yet.
    Leaves,
}

pub(crate) trait Kernel {
    fn read(&self, entry: &str) -> io::Result<Option<String>>;
    fn write(&self, entry: &str, value: &str) -> io::Result<()>;
    fn delete(&self, entry: &str) -> io::Result<()>;
}

/// Without [`Wait::ForPerson`] what is locked is an error, and no window opens.
pub(crate) trait Desktop {
    fn read(&self, entry: &str, wait: Wait) -> Said;
    /// With `TimedOut` it may have been stored all the same.
    fn write(&self, entry: &str, value: &str, wait: Wait) -> io::Result<()>;
    /// Also `Ok` if it was not there.
    fn delete(&self, entry: &str) -> io::Result<()>;
}

/// The store that lasts cannot be read now. That is neither "nothing is stored" nor "it is lost".
#[derive(Debug, thiserror::Error)]
#[error("the keyring is locked or does not answer")]
pub(super) struct NotNow;

pub(super) fn not_now() -> io::Error {
    io::Error::new(io::ErrorKind::ResourceBusy, NotNow)
}

pub(crate) struct Stores<'a> {
    pub kernel: &'a dyn Kernel,
    pub desktop: &'a dyn Desktop,
    /// The file with the names of what the desktop was given.
    pub notes: PathBuf,
}

/// Held while the notes are read and written.
fn alone() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The name of the login that belongs to the same registration.
fn login_of(entry: &str) -> &str {
    let other = entry.strip_suffix(REMOTE);
    other.or(entry.strip_suffix(TEAM)).unwrap_or(entry)
}

impl Stores<'_> {
    pub(crate) fn read(&self, entry: &str, wait: Wait) -> io::Result<Option<String>> {
        // A key for the team is never in the kernel's (`conversation-10` K-5).
        let team = entry.ends_with(TEAM);
        if !team {
            if let Some(value) = self.kernel.read(entry)? {
                return Ok(Some(value));
            }
            if !self.may_be_there(entry)? {
                return Ok(None);
            }
        }
        if wait == Wait::No {
            return Err(not_now());
        }
        match self.desktop.read(entry, wait) {
            Said::Here(value) => {
                // From here on it is at hand, until the next restart.
                if !team && let Err(e) = self.kernel.write(entry, &value) {
                    tracing::warn!(kind = ?e.kind(), "a value was not kept at hand");
                }
                if self.is_noted(NOT_WHOLE)?
                    && !self.is_noted(entry)?
                    && let Err(e) = self.note(entry, Some(Note::Kept))
                {
                    tracing::warn!(kind = ?e.kind(), "what the keyring has was not noted");
                }
                Ok(Some(value))
            }
            Said::NotHere => Ok(None),
            Said::Nothing => Err(not_now()),
        }
    }

    pub(crate) fn write(&self, entry: &str, value: &str) -> io::Result<()> {
        let login = login_of(entry);
        if entry == login {
            self.kernel.write(entry, value)?;
            // Without a store that lasts, a login works until the restart.
            if let Err(e) = self.write_lasting(entry, value, Wait::ForPerson) {
                tracing::warn!(kind = ?e.kind(), "this login ends with a restart of the computer");
            }
            return Ok(());
        }
        if entry.ends_with(TEAM) {
            return self.write_lasting(entry, value, Wait::Briefly);
        }
        if self.is_noted(login)? {
            self.write_lasting(entry, value, Wait::Briefly)?;
        }
        self.kernel.write(entry, value)
    }

    /// Deletes it in both; an error if it may still be in one of them.
    pub(crate) fn delete(&self, entry: &str) -> io::Result<()> {
        let team = entry.ends_with(TEAM);
        let kernel = match team {
            true => Ok(()),
            false => self.kernel.delete(entry),
        };
        let desktop = match self.may_be_there(entry) {
            // Whoever deletes a key for the team has a note of its own that there is one.
            Ok(false) if !team => Ok(()),
            noted => {
                let deleted = self.desktop.delete(entry);
                let left = deleted.is_err() && noted.unwrap_or(true);
                let note = self.note(entry, left.then_some(Note::Leaves));
                deleted.and(note.map(drop))
            }
        };
        kernel.and(desktop)
    }

    /// Whether what is stored for this registration is still there after a restart: the desktop
    /// was given something of it.
    #[cfg(any(test, feature = "lock-messages"))]
    pub(crate) fn lasts(&self, entry: &str) -> bool {
        let noted = |entry| self.may_be_there(entry).unwrap_or(true);
        noted(entry) || noted(login_of(entry))
    }

    /// Goes on with what could not be done before, where no person is needed for it: what was to be
    /// deleted is, and a login that is `here` and only in the kernel's keyring is given to the
    /// desktop.
    pub(crate) fn tidy(&self, here: &[String]) -> io::Result<()> {
        if self.is_noted(NOT_WHOLE)? {
            self.notes_what_is_there(here)?;
        }
        let notes = self.noted()?;
        for (entry, _) in notes.iter().filter(|(_, note)| **note == Note::Leaves) {
            if let Err(e) = self.delete(entry) {
                tracing::warn!(kind = ?e.kind(), "what a login left in the keyring is still there");
            }
        }
        for login in here.iter().filter(|login| !notes.contains_key(*login)) {
            let its = [login.clone(), format!("{login}{REMOTE}")];
            for entry in its {
                let Some(value) = self.kernel.read(&entry)? else {
                    break;
                };
                if self.desktop.read(&entry, Wait::Briefly) != Said::NotHere {
                    break;
                }
                self.write_lasting(&entry, &value, Wait::Briefly)?;
            }
        }
        Ok(())
    }

    /// Makes the notes whole again, if the keyring says of everything whether it is there. What it
    /// has not and the kernel has, it is given.
    fn notes_what_is_there(&self, here: &[String]) -> io::Result<()> {
        for login in here {
            for of in ["", REMOTE, TEAM] {
                let entry = format!("{login}{of}");
                match self.desktop.read(&entry, Wait::Briefly) {
                    Said::Here(_) => drop(self.note(&entry, Some(Note::Kept))?),
                    Said::NotHere if of == TEAM => {}
                    Said::NotHere => {
                        if let Some(value) = self.kernel.read(&entry)? {
                            self.write_lasting(&entry, &value, Wait::Briefly)?;
                        }
                    }
                    Said::Nothing => return Ok(()),
                }
            }
        }
        self.note(NOT_WHOLE, None).map(drop)
    }

    fn write_lasting(&self, entry: &str, value: &str, wait: Wait) -> io::Result<()> {
        let before = self.note(entry, Some(Note::Kept))?;
        let written = self.desktop.write(entry, value, wait);
        if let Err(e) = &written
            && e.kind() != io::ErrorKind::TimedOut
        {
            self.note(entry, before)?;
        }
        written
    }

    fn is_noted(&self, entry: &str) -> io::Result<bool> {
        Ok(self.noted()?.contains_key(entry))
    }

    /// Whether the desktop was given it, or nobody can say because the notes are not whole.
    fn may_be_there(&self, entry: &str) -> io::Result<bool> {
        let notes = self.noted()?;
        Ok(notes.contains_key(entry) || notes.contains_key(NOT_WHOLE))
    }

    fn noted(&self) -> io::Result<BTreeMap<String, Note>> {
        let _alone = alone();
        self.noted_alone()
    }

    /// While nobody else changes the notes.
    fn noted_alone(&self) -> io::Result<BTreeMap<String, Note>> {
        let is_there = self.notes.exists();
        if let Some(notes) = crate::files::read_or_put_aside(&self.notes)? {
            return Ok(notes);
        }
        let mut notes = BTreeMap::new();
        if is_there {
            notes.insert(NOT_WHOLE.to_owned(), Note::Kept);
            self.save(&notes)?;
        }
        Ok(notes)
    }

    fn save(&self, notes: &BTreeMap<String, Note>) -> io::Result<()> {
        crate::files::write(&self.notes, &serde_json::to_vec_pretty(notes)?)
    }

    /// Notes this about `entry`, or with `None` nothing any more. Gives what was noted before.
    fn note(&self, entry: &str, note: Option<Note>) -> io::Result<Option<Note>> {
        let _alone = alone();
        let mut notes = self.noted_alone()?;
        let before = match note {
            Some(note) => notes.insert(entry.to_owned(), note),
            None => notes.remove(entry),
        };
        if before != note {
            self.save(&notes)?;
        }
        Ok(before)
    }
}

#[cfg(test)]
mod tests;
