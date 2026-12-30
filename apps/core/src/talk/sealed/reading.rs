//! That a message was read (`conversation-12` 4.4): its reader's computer tells the writer's, if both
//! want that.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::super::{AT_ONCE, Kept, Talk, held};
use super::{By, Locked, Sealing};
use crate::ipc::{Response, refusal};
use crate::paths::StatePaths;
use crate::team_keys::{FILLED, MessageId, Note};

/// So long what was read is gathered before its writers hear of it.
pub(crate) const GATHERS: Duration = Duration::from_secs(8);

/// What a note has room for beside `{"type":"read","message_ids":[]}`.
const ROOM: usize = FILLED - 32;

/// "Tell that I read", for every account of this computer.
pub(super) struct Switch {
    on: Mutex<bool>,
    /// Somebody waits for the end of [`GATHERS`].
    gathers: Mutex<bool>,
}

#[derive(Serialize, Deserialize)]
struct Written {
    on: bool,
}

impl Switch {
    /// On without a file. One that cannot be read may say off, so it counts as that.
    pub fn load(paths: &StatePaths) -> Switch {
        let on = match std::fs::read(file(paths)) {
            Ok(text) => serde_json::from_slice::<Written>(&text).is_ok_and(|w| w.on),
            Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        };
        Switch {
            on: Mutex::new(on),
            gathers: Mutex::default(),
        }
    }

    fn save(&self, paths: &StatePaths, on: bool) -> std::io::Result<()> {
        paths.ensure_root()?;
        let text = serde_json::to_vec_pretty(&Written { on }).map_err(std::io::Error::other)?;
        crate::files::write(&file(paths), &text)
    }
}

fn file(paths: &StatePaths) -> PathBuf {
    paths.root.join("read-notes.json")
}

impl Locked {
    /// Its person read it. `tells`: this computer says so. What was read while it does not is not told
    /// later (D-5).
    pub fn was_read(&mut self, tells: bool) {
        self.tells_read = std::mem::take(&mut self.asks_read) && tells;
    }
}

impl Sealing {
    pub fn tells_read(&self) -> bool {
        *held(&self.reads.on)
    }
}

impl Talk {
    pub fn read_notes(&self) -> Response {
        match &self.seal {
            Some(seal) => Response::ReadNotes {
                on: seal.tells_read(),
            },
            None => refusal("unsupported_request"),
        }
    }

    /// It holds only once it is written down: otherwise it would be another after a restart.
    pub fn set_read_notes(&self, on: bool) -> Response {
        let Some(seal) = &self.seal else {
            return self.read_notes();
        };
        {
            let mut now = held(&seal.reads.on);
            if let Err(e) = seal.reads.save(&self.paths, on) {
                tracing::warn!(kind = ?e.kind(), on, "the switch for read notes could not be saved");
                return refusal("read_notes_not_saved");
            }
            *now = on;
        }
        if !on {
            self.settle_told(|_| true);
        }
        self.read_notes()
    }

    /// Whether somebody is to call [`Talk::tell_read`] after [`GATHERS`]; one at a time.
    pub fn gathers_read(&self) -> bool {
        let Some(seal) = &self.seal else {
            return false;
        };
        let any = held(&self.store).messages.iter().any(|k| k.lock.tells_read);
        any && !std::mem::replace(&mut *held(&seal.reads.gathers), true)
    }

    /// Tells those who wrote it what was read here. What cannot go now stays for the next time.
    pub fn tell_read(&self) {
        let (Some(seal), Some(me)) = (&self.seal, self.account()) else {
            return;
        };
        *held(&seal.reads.gathers) = false;
        if *held(&self.carried) != Some(true) {
            return;
        }
        let Ok(look) = seal.look(&me) else { return };
        let Some(own) = look.own.as_ref().filter(|_| look.seals) else {
            return;
        };
        let mut read: BTreeMap<By, Vec<MessageId>> = BTreeMap::new();
        for kept in &held(&self.store).messages {
            let its = kept.lock.by.as_ref();
            let its = its.filter(|_| kept.lock.tells_read && kept.account == me.account_id);
            if let (Some(by), Ok(id)) = (its, MessageId::read(&kept.view.id)) {
                read.entry(by.clone()).or_default().push(id);
            }
        }
        let mut notes = 0;
        for (by, ids) in read {
            let to = look.known.writer(&by.device);
            let to = to.filter(|there| there.computer.account.as_str() == by.account);
            for part in parts(ids) {
                // A computer that is not known any more hears nothing.
                if let Some(to) = &to {
                    let note = Note::Read {
                        message_ids: part.clone(),
                    };
                    if notes == AT_ONCE || !self.tell(own, to, &note) {
                        return;
                    }
                    notes += 1;
                }
                self.settle_told(|kept| {
                    let its = |id: &MessageId| id.as_str() == kept.view.id;
                    kept.account == me.account_id
                        && kept.lock.by.as_ref() == Some(&by)
                        && part.iter().any(its)
                });
            }
        }
    }

    /// Of these nothing is to be told any more.
    fn settle_told(&self, which: impl Fn(&Kept) -> bool) {
        let mut store = held(&self.store);
        let these = store.messages.iter_mut();
        let these = these.filter(|k| k.lock.tells_read && which(k));
        if these.map(|k| k.lock.tells_read = false).count() > 0 {
            self.write(&mut store);
        }
    }

    /// `reader` says that they read these. What did not ask for it, or was not for them, stays as it is.
    pub(super) fn hears_read(&self, me: &str, reader: &str, ids: &[MessageId], now: i64) {
        if !self.seal.as_ref().is_some_and(Sealing::tells_read) {
            return;
        }
        self.update(|all| {
            let mine = |k: &&mut Kept| k.view.mine && k.lock.by.is_none() && k.account == me;
            let named = |k: &&mut Kept| ids.iter().any(|id| id.as_str() == k.view.id);
            let asked = |k: &&mut Kept| {
                let readers = k.lock.readers.as_ref();
                k.lock.asks_read && readers.is_some_and(|all| all.contains(reader))
            };
            let these = all.iter_mut().filter(mine).filter(named).filter(asked);
            let changed = these.map(|kept| {
                // Whoever read it has it, also if their word on that got lost.
                let is_new = kept.arrives(reader, now);
                let its = kept.readers.entry(reader.to_owned()).or_default();
                is_new | its.read_ms.replace(its.read_ms.unwrap_or(now)).is_none()
            });
            changed.filter(|changed| *changed).count() > 0
        });
    }
}

/// So many ids in each that every note has the same length.
fn parts(ids: Vec<MessageId>) -> Vec<Vec<MessageId>> {
    let mut parts: Vec<Vec<MessageId>> = Vec::new();
    let mut long = 0;
    for id in ids {
        // Its quotes and a comma.
        let adds = id.as_str().len() + 3;
        match parts.last_mut() {
            Some(part) if long + adds <= ROOM => part.push(id),
            _ => {
                parts.push(vec![id]);
                long = 0;
            }
        }
        long += adds;
    }
    parts
}
