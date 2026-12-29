//! The key that this computer has for each registration (`conversation-10` 3.1): made once, kept in
//! the system's secure store, and noted in the list of known computers by its public part. Without
//! that note a key that got lost could not be told from one that was never made.

use std::collections::BTreeSet;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use super::known::{self, All, Registration};
use super::who::{AccountId, Computer, DeviceId, Here, NotValid, TeamKey, hex, overwrite, unhex};
use crate::account::Account;
use crate::credentials::{self, Slot};
use crate::kept;
use crate::paths::StatePaths;

/// The key of the account in use.
#[derive(Debug, Clone)]
pub(crate) enum Own {
    /// Shared, not copied: a message may still be locked with it while its link ends.
    Ready(Arc<Here>),
    /// This computer does not keep one over a restart, so none was made (K-5).
    NotKept,
    /// The secure store does not answer, or what was made could not be written down.
    Unreadable,
    /// The list of known computers cannot be read; without it nobody can tell what is missing.
    ListUnreadable,
    /// It was made and is gone. There is no second one for a registration (K-1).
    Lost,
}

/// Makes, reads and deletes the keys of this computer.
pub(crate) struct Keeper {
    paths: StatePaths,
    /// In place of the secure store.
    test: Option<PathBuf>,
    /// The name of the system.
    os: &'static str,
}

impl Keeper {
    pub(crate) fn of(paths: &StatePaths) -> Keeper {
        Keeper {
            paths: paths.clone(),
            test: credentials::test_store(),
            os: std::env::consts::OS,
        }
    }

    /// With a store of a test's own, on a system that keeps it.
    #[cfg(test)]
    pub(super) fn in_test(paths: &StatePaths, store: PathBuf) -> Keeper {
        Keeper {
            paths: paths.clone(),
            test: Some(store),
            os: "linux",
        }
    }

    fn slot(&self, server: &str, device: &str) -> Slot {
        Slot::team_key(server, device, self.test.clone())
    }

    /// The key of this registration, made the first time. The order is: into the secure store, into
    /// the list, and only then to the server; so one that is not noted yet was never published.
    pub(super) fn own(&self, account: &Account) -> Own {
        let slot = self.slot(&account.server, &account.device_id);
        let lasts = slot.outlasts_a_restart(self.os);
        let _one = known::alone();
        let mut all = match known::load(&self.paths) {
            Ok(all) => all,
            Err(e) => {
                tracing::warn!(kind = ?e.kind(), "the list of known computers cannot be read");
                return Own::ListUnreadable;
            }
        };
        // One that was made is looked for all the same (K-1).
        let known = all.get_mut(&kept::id(account));
        if !lasts && known.is_none_or(|known| known.registration(account).is_none()) {
            return Own::NotKept;
        }
        self.made_or_found(&slot, &mut all, account)
            .unwrap_or_else(|e| {
                tracing::warn!(kind = ?e.kind(), "the key for the team is not there now");
                Own::Unreadable
            })
    }

    fn made_or_found(&self, slot: &Slot, all: &mut All, account: &Account) -> io::Result<Own> {
        // First, so that no key is made for what cannot be the id of a computer.
        let computer = computer(&account.account_id, &account.device_id)?;
        let known = all.entry(kept::id(account)).or_default();
        let noted = known.registration(account).map(|r| r.key.clone());
        let key = match (slot.read()?, &noted) {
            (None, Some(_)) => return Ok(Own::Lost),
            (None, None) => {
                let key = TeamKey::generate().map_err(io::Error::other)?;
                let digits = hex(key.private());
                let written = slot.write(&digits);
                overwrite(&mut digits.into_bytes());
                written?;
                key
            }
            (Some(stored), _) => match key_from(stored) {
                Ok(key) => key,
                Err(NotValid) => return Ok(Own::Lost),
            },
        };
        match noted {
            Some(noted) if noted == *key.public() => {}
            Some(_) => return Ok(Own::Lost),
            None => {
                let (server, device) = (&account.server, computer.device.clone());
                let new = Registration::new(server, device, key.public().clone());
                known.registrations.push(new);
                known::save(&self.paths, all)?;
            }
        }
        Ok(Own::Ready(Arc::new(Here { computer, key })))
    }

    /// The person of `account` leaves it on this computer: its keys go with it (K-2). Said before
    /// anything else of it goes, so that the next start goes on where this one stopped.
    pub(crate) fn ends(&self, account: &Account) {
        self.note_the_end(account, |_| true);
    }

    /// `account` is not here any more.
    pub(crate) fn ended(&self, account: &Account) {
        let id = kept::id(account);
        self.delete(|whose, _| *whose == id);
        // Also one that could not be noted, or whose note cannot be read.
        let slot = self.slot(&account.server, &account.device_id);
        if slot.outlasts_a_restart(self.os) && !self.is_here(&account.server, &account.device_id) {
            let _one = known::alone();
            if let Err(e) = delete(&slot) {
                tracing::warn!(kind = ?e.kind(), "the key for the team was not deleted");
            }
        }
    }

    /// Goes on with every end that was noted. Where the login is still here it came to nothing: the
    /// key stays, and the note of its end goes.
    pub(crate) fn settle(&self) {
        self.delete(|_, registration| registration.ends);
    }

    /// This computer as each earlier registration of `account` that has still to introduce the one
    /// in use (K-3).
    pub(crate) fn earlier(&self, account: &Account) -> io::Result<Vec<Here>> {
        let _one = known::alone();
        let its = known::load(&self.paths)?.remove(&kept::id(account));
        let mut earlier = Vec::new();
        for of in its.into_iter().flat_map(|known| known.registrations) {
            let device = of.device.as_str();
            if of.ends || device == account.device_id {
                continue;
            }
            if let Some(stored) = self.slot(&of.server, device).read()? {
                let key = key_from(stored).map_err(not_ours)?;
                let computer = computer(&account.account_id, device)?;
                earlier.push(Here { computer, key });
            }
        }
        Ok(earlier)
    }

    /// The earlier key of `device` has introduced the one in use: that is written down, and only
    /// then the earlier key goes (K-3).
    pub(crate) fn introduced(&self, account: &Account, device: &str) {
        self.note_the_end(account, |r| {
            r.device.as_str() == device && device != account.device_id
        });
        self.settle();
    }

    fn note_the_end(&self, account: &Account, its: impl Fn(&Registration) -> bool) {
        let _one = known::alone();
        let noted = known::load(&self.paths).and_then(|mut all| {
            let known = all.get_mut(&kept::id(account));
            let ends = known.into_iter().flat_map(|k| &mut k.registrations);
            let mut changed = false;
            for registration in ends.filter(|r| its(r) && !r.ends) {
                (registration.ends, changed) = (true, true);
            }
            match changed {
                true => known::save(&self.paths, &all),
                false => Ok(()),
            }
        });
        if let Err(e) = noted {
            tracing::warn!(kind = ?e.kind(), "the end of a key for the team was not noted");
        }
    }

    /// Whether this login is on this computer, in use or kept.
    fn is_here(&self, server: &str, device: &str) -> bool {
        let (active, kept) = credentials::accounts(&self.paths);
        let mut all = active
            .into_iter()
            .chain(kept.into_iter().map(|k| k.account));
        all.any(|a| a.server == server && a.device_id == device)
    }

    /// Deletes the keys of `these` registrations whose login is not here, and their notes after
    /// them; a note whose key could not be deleted stays for the next time.
    fn delete(&self, these: impl Fn(&String, &Registration) -> bool) {
        let _one = known::alone();
        let deleted = known::load(&self.paths).and_then(|mut all| {
            let mut gone = BTreeSet::new();
            let mut changed = false;
            for (id, known) in &mut all {
                for of in known.registrations.iter_mut().filter(|r| these(id, r)) {
                    if self.is_here(&of.server, of.device.as_str()) {
                        changed |= std::mem::take(&mut of.ends);
                        continue;
                    }
                    match delete(&self.slot(&of.server, of.device.as_str())) {
                        Ok(()) => drop(gone.insert((id.clone(), of.device.clone()))),
                        Err(e) => {
                            tracing::warn!(kind = ?e.kind(), "a key for the team was not deleted");
                        }
                    }
                }
            }
            for (id, known) in &mut all {
                let stays = |r: &Registration| !gone.contains(&(id.clone(), r.device.clone()));
                known.registrations.retain(stays);
            }
            match changed || !gone.is_empty() {
                true => known::save(&self.paths, &all),
                false => Ok(()),
            }
        });
        if let Err(e) = deleted {
            tracing::warn!(kind = ?e.kind(), "the list of known computers was not changed");
        }
    }
}

fn not_ours(e: NotValid) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e)
}

fn computer(account: &str, device: &str) -> io::Result<Computer> {
    Ok(Computer {
        account: AccountId::read(account).map_err(not_ours)?,
        device: DeviceId::read(device).map_err(not_ours)?,
    })
}

/// The key that was stored as `digits`, which are overwritten.
fn key_from(digits: String) -> Result<TeamKey, NotValid> {
    let mut bytes = unhex(&digits).unwrap_or_default();
    overwrite(&mut digits.into_bytes());
    let private = bytes.as_slice().try_into().map_err(|_| NotValid);
    let key = private.and_then(TeamKey::from_private);
    overwrite(&mut bytes);
    key
}

fn delete(slot: &Slot) -> io::Result<()> {
    crate::files::may()?;
    slot.delete()
}

#[cfg(test)]
mod tests;
