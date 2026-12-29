//! Messages that only the computers of their readers can open (`conversation-10` 3.3 to 3.5, 4.4).
//! The service decides for whom a message is locked, what it takes, and what a message may start.
//!
//! In a room of its own: the list of known computers and the lock are of `team_keys`, and what is
//! sent when, and kept, is of [`super`].

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use weavr_client::{LineCase, TalkLine, now_ms};
use weavr_protocol::sealed::SEALED;

use super::last_day::LastDay;
use super::lines::{self, DAY_MS, Noticed};
use super::{Kept, Talk, held};
use crate::account::Account;
use crate::team_keys::{About, Here, Keys, Known, MessageId, Own, Person, TeamId, There};

mod names;
mod sending;
mod surfaces;
mod taking;

pub(super) use sending::on_receipt;

/// The most computers of which it is noted that they wrote and are not known.
const MOST_MISSED: usize = 1_000;
/// So long the id of a message is known after it left the list (M-5): longer than its writer goes
/// on sending it.
const REMEMBERED_MS: i64 = 16 * DAY_MS;
/// The most of these. What the server repeats does not hang on them: it was locked too long ago.
const MOST_REMEMBERED: usize = 20_000;

/// What the messages of a computer that locks them hang on.
pub(super) struct Sealing {
    keys: Arc<Keys>,
    day: Arc<LastDay>,
    /// Whether the relay of the last link names the feature.
    seals: Mutex<Option<bool>>,
    /// Why nothing leaves here at all, and since when.
    stuck: Mutex<Option<(LineCase, i64)>>,
    clock: Box<dyn Fn() -> i64 + Send + Sync>,
    /// Computers that wrote before they were known here, or, with a team, before their person was
    /// named there.
    missed: Mutex<BTreeSet<(String, Option<String>)>>,
    /// The lines and permissions of the last answer: when they change, so does its number.
    shown: Mutex<Shown>,
}

type Shown = (Vec<TalkLine>, Vec<Option<bool>>);

/// What is kept with a message besides what surfaces see.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Locked {
    /// Of a message written here: the accounts it is for, from the moment it could first leave.
    /// Whoever joins the team later is no reader of it (M-2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    readers: Option<BTreeSet<String>>,
    /// Those of them it went to unlocked. Only of these the server can say that they have it.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    unlocked: BTreeSet<String>,
    /// The computer that locked it, with its key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    by: Option<By>,
    /// It is this person's, and was not locked at another computer of theirs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    elsewhere: bool,
    /// The login under which its writer saw the person it is for (N-11).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seen: Option<String>,
    /// The computers it went to on this link, and the accounts it went to unlocked.
    #[serde(skip)]
    went: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct By {
    /// Whose it is, by the list of known computers. Not in the view that is kept: beside it stands
    /// the account of this computer, by the same name.
    account: String,
    device: String,
    key: String,
}

impl By {
    fn of(there: &There) -> By {
        By {
            account: there.computer.account.as_str().to_owned(),
            device: there.computer.device.as_str().to_owned(),
            key: there.key.clone().into(),
        }
    }
}

/// What is kept beside the messages, each for one account of this computer.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Remembered {
    /// Computers whose card the owner gave to an agent once (M-8).
    pressed: Vec<(String, By)>,
    /// Messages that left the list: for whom, whose, which, and when they left it.
    past: Vec<(String, String, String, i64)>,
    noticed: Vec<Noticed>,
}

impl Remembered {
    pub fn is_empty(&self) -> bool {
        self.pressed.is_empty() && self.past.is_empty() && self.noticed.is_empty()
    }

    /// `gone` leave the list, and must not come back as new ones.
    pub fn note_past<'a>(&mut self, gone: impl Iterator<Item = &'a Kept>, now: i64) {
        for kept in gone.filter(|k| k.lock.by.is_some()) {
            let author = kept.lock.author().unwrap_or_default().to_owned();
            let id = kept.view.id.clone();
            self.past.push((kept.account.clone(), author, id, now));
        }
        self.past.retain(|(.., at)| now - at <= REMEMBERED_MS);
        let surplus = self.past.len().saturating_sub(MOST_REMEMBERED);
        self.past.drain(..surplus);
    }

    fn had(&self, me: &str, author: &str, id: &str) -> bool {
        let same = |(of, by, what, _): &&(String, String, String, i64)| {
            (of.as_str(), by.as_str(), what.as_str()) == (me, author, id)
        };
        self.past.iter().any(|past| same(&past))
    }
}

/// How a message gets to one of its readers now.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Way {
    /// For these computers of theirs.
    Locked(Vec<There>),
    /// As before, readable for the server.
    Unlocked,
    /// Not now.
    Waits,
    /// They are not in the team any more.
    Left,
}

/// How things stand while one question is answered.
pub(super) struct Look {
    pub me: Account,
    pub known: Arc<Known>,
    /// This computer with its key; `None`: its system keeps none (K-5).
    own: Option<Arc<Here>>,
    pub seals: bool,
    over: bool,
    /// Nobody was ever named here to this person: all is as it was before there were keys.
    nobody: bool,
}

impl Look {
    /// The person of this computer, by their other ones.
    fn myself(&self) -> Option<&Person> {
        self.known.person(&self.me.account_id)
    }

    /// On a computer that cannot keep a key: what that means now.
    pub fn nothing_locked_here(&self) -> Option<LineCase> {
        match (&self.own, self.over) {
            (Some(_), _) => None,
            (None, true) => Some(LineCase::NoKeyHere),
            // Everybody else refuses what comes unlocked from somebody with a key.
            (None, false) if self.myself().is_some_and(Person::has_key) => {
                Some(LineCase::NotSentHere)
            }
            (None, false) => Some(LineCase::NotLockedHere),
        }
    }

    /// The table of 3.5, for one reader.
    pub fn way(&self, team: &str, account: &str) -> Way {
        let person = self.known.person(account);
        // Of somebody who is not on the list nobody can say whether they have a key.
        if person.is_none() && (self.seals || !self.nobody) {
            return Way::Waits;
        }
        if self.seals {
            if person.is_some_and(|p| !p.teams.contains_key(team)) {
                return Way::Left;
            }
            let computers = self.known.readers(&self.me, team, account);
            if self.own.is_some() && !computers.is_empty() {
                return Way::Locked(computers);
            }
        }
        let goes = match self.nothing_locked_here() {
            Some(case) => case == LineCase::NotLockedHere,
            None => !person.is_some_and(Person::has_key),
        };
        match goes && !self.over && !person.is_some_and(is_doubted) {
            true => Way::Unlocked,
            false => Way::Waits,
        }
    }

    /// The other computers of this person that read along.
    fn own_others(&self, team: &str) -> Vec<There> {
        match self.seals && self.own.is_some() {
            true => self.known.readers(&self.me, team, &self.me.account_id),
            false => Vec::new(),
        }
    }

    /// Whether what comes unlocked in the name of `account` is taken (3.5), to everybody in `team`
    /// or, without one, to this person alone.
    fn takes_unlocked(&self, account: &str, device: Option<&str>, team: Option<&str>) -> Unlocked {
        let is_own = account == self.me.account_id;
        // The own system decides that, never the server: a computer without a key gets nothing else.
        let keeps_none = self.own.is_none();
        let person = self.known.person(account);
        let has_key = person.is_some_and(Person::has_key) || is_own && !keeps_none;
        if self.over || has_key && !keeps_none {
            return if is_own {
                Unlocked::Silently
            } else {
                Unlocked::Refused
            };
        }
        if !is_own && !self.nobody && !self.is_there(account, team) {
            return Unlocked::Silently;
        }
        // N-3: nothing of a computer that is not confirmed.
        let named = person.and_then(|p| {
            let mut all = p.computers.iter();
            all.find(|c| Some(c.device.as_str()) == device)
        });
        let doubted = person.is_some_and(is_doubted);
        match doubted || named.is_some_and(|c| !c.way.is_known()) {
            true => Unlocked::Silently,
            false => Unlocked::Taken,
        }
    }
}

impl Look {
    /// Whether `account` is on the list, and in `team` if there is one, as the list was last told
    /// (M-3). What somebody else writes to everybody waits at its writer.
    fn is_there(&self, account: &str, team: Option<&str>) -> bool {
        let person = self.known.person(account);
        person.is_some_and(|p| team.is_none_or(|team| p.teams.contains_key(team)))
    }
}

/// Whether nobody confirmed yet that any computer of theirs is theirs. Of somebody who came with the
/// login of another person that holds without a computer, too.
fn is_doubted(person: &Person) -> bool {
    let is_known = || person.computers.iter().any(|c| c.way.is_known());
    person.is_doubted() || person.same_login && !is_known()
}

enum Unlocked {
    Taken,
    /// With a line that says so.
    Refused,
    /// What comes in one's own name is one's own message to somebody without a key, and the locked
    /// one is beside it. Of a computer that is not confirmed its own line tells.
    Silently,
}

impl Sealing {
    /// What `device` wrote was not taken yet, so its writer keeps it.
    fn misses(&self, device: &str, team: Option<&str>) {
        let mut missed = held(&self.missed);
        if missed.len() < MOST_MISSED {
            missed.insert((device.to_owned(), team.map(str::to_owned)));
        }
    }

    fn new(keys: Arc<Keys>, day: Arc<LastDay>) -> Sealing {
        Sealing {
            keys,
            day,
            seals: Mutex::default(),
            stuck: Mutex::default(),
            clock: Box::new(now_ms),
            missed: Mutex::default(),
            shown: Mutex::default(),
        }
    }

    /// What time it is here, in milliseconds since the Unix epoch.
    fn now(&self) -> i64 {
        (self.clock)()
    }

    /// `Err`: nothing leaves here and nothing can be opened. Why, unless there was no link yet.
    fn look(&self, me: &Account) -> Result<Look, Option<LineCase>> {
        let stuck = |case| Err(Some(case));
        let own = match self.keys.own() {
            None => return Err(None),
            Some(Own::Ready(here)) if here.computer.device.as_str() == me.device_id => Some(here),
            // Of the account that was here a moment ago.
            Some(Own::Ready(_)) => return Err(None),
            Some(Own::NotKept) => None,
            Some(Own::Unreadable) => return stuck(LineCase::KeyUnreadable),
            Some(Own::ListUnreadable) => return stuck(LineCase::ListUnreadable),
            Some(Own::Lost) => return stuck(LineCase::KeyLost),
        };
        let Ok(known) = self.keys.known(me) else {
            return stuck(LineCase::ListUnreadable);
        };
        let Ok(nobody) = self.is_nobody_known(me, &known) else {
            return stuck(LineCase::ListUnreadable);
        };
        Ok(Look {
            me: me.clone(),
            known,
            own,
            seals: self.names_people(),
            over: self.day.is_over(),
            nobody,
        })
    }

    /// Whether nobody was ever named here to this person.
    fn is_nobody_known(&self, me: &Account, known: &Known) -> std::io::Result<bool> {
        Ok(!known.begun && self.keys.knows_nobody(me)?)
    }

    /// Whether the server of the last link names computers. Until a link says otherwise, it does.
    fn names_people(&self) -> bool {
        held(&self.seals).unwrap_or(true)
    }

    /// Whether the server named on this link who reads in `team`. Before that nobody can tell.
    fn is_told(&self, team: &str) -> bool {
        self.keys.is_told(Some(team)) && self.keys.is_told(None)
    }

    pub fn linked(&self, features: &[String]) {
        *held(&self.seals) = Some(features.iter().any(|f| f == SEALED));
    }
}

impl Talk {
    /// Locks the messages from now on, with these keys, and until that day also takes what is not.
    pub(crate) fn sealing(mut self, keys: Arc<Keys>, day: Arc<LastDay>) -> Talk {
        self.seal = Some(Sealing::new(keys, day));
        self
    }

    fn remember(&self, change: impl FnOnce(&mut Remembered) -> bool) {
        let mut store = held(&self.store);
        if change(&mut store.seal) {
            self.write(&mut store);
        }
    }

    /// The room says once in an hour that something of `person` was not taken.
    fn notice(&self, look: &Look, case: LineCase, account: &str, room: &str, device: Option<&str>) {
        let is_own = account == look.me.account_id;
        let new = Noticed {
            of: look.me.account_id.clone(),
            case,
            room: (!is_own).then(|| room.to_owned()),
            account: account.to_owned(),
            device: device.map(str::to_owned),
            called: None,
            at_ms: self.seal.as_ref().map_or_else(now_ms, Sealing::now),
        };
        self.remember(|remembered| lines::notice(&mut remembered.noticed, new));
    }
}

fn about(team: Option<&str>, id: &str) -> Option<About> {
    Some(About {
        team: team.map(TeamId::read).transpose().ok()?,
        message: MessageId::read(id).ok()?,
    })
}

impl Locked {
    /// Who wrote it, where the lock proved that.
    fn author(&self) -> Option<&str> {
        self.by.as_ref().map(|by| by.account.as_str())
    }

    pub fn is_empty(&self) -> bool {
        *self == Locked::default()
    }

    /// On a new link nothing went anywhere yet.
    pub fn forget_ways(&mut self) {
        self.went.clear();
    }

    pub fn set_elsewhere(&mut self) {
        self.elsewhere = true;
    }

    pub fn set_seen(&mut self, login: Option<&str>) {
        self.seen = login.map(str::to_owned);
    }
}

#[cfg(test)]
mod tests;
