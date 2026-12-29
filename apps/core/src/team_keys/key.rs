//! The key that this computer has for each registration (`conversation-10` 3.1): made once, kept in
//! the system's secure store, and noted in the list of known computers by its public part. Without
//! that note a key that got lost could not be told from one that was never made.

use std::collections::BTreeSet;
use std::io;
use std::path::PathBuf;

use snow::params::DHChoice;
use snow::resolvers::{CryptoResolver, DefaultResolver};

use super::known::{self, All, Registration};
use crate::account::Account;
use crate::credentials::{self, Slot, bytes_from, digits, key_from};
use crate::kept;
use crate::paths::StatePaths;
use crate::remote_access::noise::DeviceKey;

/// The key of the account in use.
#[derive(Debug, Clone)]
pub(crate) enum Own {
    Ready(DeviceKey),
    /// This system does not keep one over a restart, so none was made (K-5).
    NotKept,
    /// The secure store does not answer, or what was made could not be written down.
    Unreadable,
    /// The list of known computers cannot be read; without it nobody can tell what is missing.
    ListUnreadable,
    /// It was made and is gone. There is no second one for a registration (K-1).
    Lost,
}

/// Whether every exchange with this public key gives zero, so that anybody can open what is locked
/// for it. A copy of what `remote_access::noise` asks, until the lock brings one place for both.
pub(super) fn is_weak(public: &str) -> bool {
    let Ok(key) = bytes_from(public) else {
        return true;
    };
    let mut shared = [0u8; 32];
    let computed = DefaultResolver
        .resolve_dh(&DHChoice::Curve25519)
        .is_some_and(|mut dh| {
            // Any private key is a multiple of 8, so this one finds them all.
            dh.set(&[0u8; 32]);
            dh.dh(&key, &mut shared).is_ok()
        });
    !computed || shared == [0u8; 32]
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

    fn slot(&self, server: &str, device: &str) -> Slot {
        Slot::team_key(server, device, self.test.clone())
    }

    /// The key of this registration, made the first time. The order is: into the secure store, into
    /// the list, and only then to the server; so one that is not noted yet was never published.
    pub(super) fn own(&self, account: &Account) -> Own {
        let slot = self.slot(&account.server, &account.device_id);
        if !slot.outlasts_a_restart(self.os) {
            return Own::NotKept;
        }
        let _one = known::alone();
        let mut all = match known::load(&self.paths) {
            Ok(all) => all,
            Err(e) => {
                tracing::warn!(kind = ?e.kind(), "the list of known computers cannot be read");
                return Own::ListUnreadable;
            }
        };
        self.made_or_found(&slot, &mut all, account)
            .unwrap_or_else(|e| {
                tracing::warn!(kind = ?e.kind(), "the key for the team is not there now");
                Own::Unreadable
            })
    }

    fn made_or_found(&self, slot: &Slot, all: &mut All, account: &Account) -> io::Result<Own> {
        let known = all.entry(kept::id(account)).or_default();
        let noted = known.registration(account).map(|r| r.key.clone());
        let key = match (slot.read()?, &noted) {
            (None, Some(_)) => return Ok(Own::Lost),
            (None, None) => {
                let key = DeviceKey::generate().map_err(io::Error::other)?;
                slot.write(&digits(key.private()))?;
                key
            }
            (Some(stored), _) => match key_from(&stored) {
                Ok(key) => key,
                Err(_) => return Ok(Own::Lost),
            },
        };
        let public = digits(&key.public());
        match noted {
            Some(noted) if noted == public => {}
            Some(_) => return Ok(Own::Lost),
            None => {
                known.registrations.push(Registration {
                    server: account.server.clone(),
                    device: account.device_id.clone(),
                    key: public,
                    ends: false,
                    other_key: None,
                });
                known::save(&self.paths, all)?;
            }
        }
        Ok(Own::Ready(key))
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

    /// The keys of earlier registrations of `account`, by their computer: each has still to
    /// introduce the one in use (K-3).
    #[cfg_attr(not(test), allow(dead_code, reason = "asked by introductions"))]
    pub(crate) fn earlier(&self, account: &Account) -> io::Result<Vec<(String, DeviceKey)>> {
        let _one = known::alone();
        let its = known::load(&self.paths)?.remove(&kept::id(account));
        let mut keys = Vec::new();
        for of in its.into_iter().flat_map(|known| known.registrations) {
            if of.ends || of.device == account.device_id {
                continue;
            }
            if let Some(stored) = self.slot(&of.server, &of.device).read()? {
                keys.push((of.device, key_from(&stored)?));
            }
        }
        Ok(keys)
    }

    /// The earlier key of `device` has introduced the one in use: that is written down, and only
    /// then the earlier key goes (K-3).
    #[cfg_attr(not(test), allow(dead_code, reason = "said by introductions"))]
    pub(crate) fn introduced(&self, account: &Account, device: &str) {
        self.note_the_end(account, |r| {
            r.device == device && device != account.device_id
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
                    if self.is_here(&of.server, &of.device) {
                        changed |= std::mem::take(&mut of.ends);
                        continue;
                    }
                    match delete(&self.slot(&of.server, &of.device)) {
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

fn delete(slot: &Slot) -> io::Result<()> {
    crate::files::may()?;
    slot.delete()
}

#[cfg(test)]
mod tests;
