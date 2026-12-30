//! Messages that only the computers of their readers can open (`conversation-10` 3.3 to 3.5, 4.4).
//! The service decides for whom a message is locked, what it takes, and what a message may start.
//!
//! In a room of its own: the list of known computers and the lock are of `team_keys`, and what is
//! sent when, and kept, is of [`super`].

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use weavr_client::{LineCase, TalkLine, TalkSign, now_ms};
use weavr_protocol::Envelope;
use weavr_protocol::sealed::{Held, SEALED, SEALED_HELD};

use super::last_day::LastDay;
use super::lines::{self, DAY_MS, Noticed};
use super::{Kept, Talk, held};
use crate::account::Account;
use crate::paths::StatePaths;
use crate::team_keys::{
    About, Doubt, Here, Keys, Known, KnownComputer, KnownWay, MessageId, Own, Person, TeamId, There,
};

mod held_here;
mod names;
mod reading;
mod sending;
mod surfaces;
mod taking;

pub(crate) use reading::GATHERS;
pub(super) use sending::on_receipt;

/// The most computers of which it is noted that they wrote and are not known.
const MOST_MISSED: usize = 1_000;
/// The most messages that are kept until their writer is named, and how long: the server tells of a
/// change within seconds, or some ten where there were many.
const MOST_EARLY: usize = 100;
const EARLY_MS: i64 = 10 * 60 * 1000;
/// So long ago a message may have been locked (`conversation-12` L-1): it may have waited for three
/// days on its way, and clocks differ by up to one. That one alone counts for what is ahead.
const LOCKED_BEFORE_MS: i64 = 4 * DAY_MS;
const LOCKED_AHEAD_MS: i64 = DAY_MS;
/// So long the id of a message is known after it left the list (L-2): its writer locks it for the last
/// time after 14 days, it can be taken for [`LOCKED_BEFORE_MS`], and two days are left for clocks.
const REMEMBERED_MS: i64 = 20 * DAY_MS;
/// What was written so long before it came does not start anything by itself (L-3).
const LATE_MS: i64 = 3600 * 1000;
/// The most of these. What the server repeats does not hang on them: it was locked too long ago.
const MOST_REMEMBERED: usize = 20_000;

/// What the messages of a computer that locks them hang on.
pub(super) struct Sealing {
    keys: Arc<Keys>,
    day: Arc<LastDay>,
    /// Whether the relay of the last link names the feature.
    seals: Mutex<Option<bool>>,
    /// Whether it holds what is for a computer that is away, and how far this one is with what was held
    /// for it.
    holds: Mutex<Holds>,
    /// Why nothing leaves here at all, and since when.
    stuck: Mutex<Option<(LineCase, i64)>>,
    clock: Box<dyn Fn() -> i64 + Send + Sync>,
    /// Computers that wrote before they were known here, or, with a team, before their person was
    /// named there.
    missed: Mutex<BTreeSet<(String, Option<String>)>>,
    /// What came from computers of which the server had not told this one yet, or not their key.
    early: Mutex<Vec<Early>>,
    /// The lines and permissions of the last answer: when they change, so does its number.
    shown: Mutex<Shown>,
    reads: reading::Switch,
}

/// `conversation-12` 3, on one link.
#[derive(Debug, Default)]
struct Holds {
    /// The server does it.
    does: bool,
    asked: bool,
    /// What this computer is done with and has not said yet.
    done: Vec<Held>,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Shown {
    lines: Vec<TalkLine>,
    permissions: Vec<Option<bool>>,
    signs: Vec<Option<TalkSign>>,
    own_logins: Vec<String>,
}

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
    /// It came long after it was written: a command in it shows its card.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    late: bool,
    /// Its writer wants to know when it was read: of one from here, that it said so once; of one from
    /// elsewhere, as long as nobody read it here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    asks_read: bool,
    /// It was read, and its writer is to hear of it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    tells_read: bool,
    /// The login under which its writer saw the person it is for (N-11).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seen: Option<String>,
    /// The computers it went to on this link, and the accounts it went to unlocked.
    #[serde(skip)]
    went: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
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

    /// The server does not know locked messages, and nobody was ever named here: what becomes of all
    /// that is written. Nobody is there whose line could say it.
    pub fn nobody_is_named(&self) -> Option<LineCase> {
        let is_old = self.nobody && !self.seals;
        is_old.then_some(match self.over {
            true => LineCase::ServerTooOld,
            false => LineCase::NotLockedYet,
        })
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
        let is_shown = person.is_none_or(|person| {
            let mut all = person.computers.iter();
            match all.find(|c| Some(c.device.as_str()) == device) {
                Some(computer) if self.is_as_before(person, computer) => true,
                computer => !is_doubted(person) && computer.is_none_or(|c| c.way.is_known()),
            }
        });
        match is_shown {
            true => Unlocked::Taken,
            false => Unlocked::Silently,
        }
    }

    /// Whether the server named this computer, and it waits for somebody's word (N-3) or is gone.
    fn is_unconfirmed(&self, device: &str) -> bool {
        let mut computers = self.known.people.iter().flat_map(|p| &p.computers);
        computers.any(|c| c.device.as_str() == device && !c.way.is_known())
    }

    /// Whether `computer` is a new one of somebody of whom no key was ever known here, and has none
    /// either: one more login of theirs on a system that keeps no key, or an older Weavr. Until the
    /// last day what is written there is shown with its mark, and nobody is asked about it.
    pub fn is_as_before(&self, person: &Person, computer: &KnownComputer) -> bool {
        let is_new = computer.way == KnownWay::NotConfirmed(Doubt::New);
        let has_key = person.has_key() || computer.key.is_some();
        is_new && !has_key && !person.same_login && !self.over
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

/// A message that was faster than the list with its writer in it: as it came, so nobody has read it,
/// and only in memory. It counts for nothing before it is taken as one that comes then.
struct Early {
    /// The account it came for, and the computer it is said to be from.
    of: String,
    device: String,
    envelope: Envelope,
    at_ms: i64,
}

impl Sealing {
    /// Keeps what came from `device` too early until the next list. If there are too many, the first
    /// one goes of the computer that has most: nobody takes the place of another one.
    fn keeps_early(&self, me: &Account, device: &str, envelope: &Envelope) {
        let mut early = held(&self.early);
        self.forgets_early(me, &mut early);
        early.push(Early {
            of: me.account_id.clone(),
            device: device.to_owned(),
            envelope: envelope.clone(),
            at_ms: self.now(),
        });
        if early.len() > MOST_EARLY {
            let mut of: BTreeMap<&str, usize> = BTreeMap::new();
            early
                .iter()
                .for_each(|one| *of.entry(&one.device).or_default() += 1);
            let most = of.values().max().copied();
            let first = early
                .iter()
                .position(|one| of.get(&*one.device).copied() == most);
            if let Some(at) = first {
                self.misses(&early.remove(at).device, None);
            }
        }
    }

    /// What came for another account, or too long ago, is not kept any more. Once its computer is
    /// known, its writer is asked for it, if it still waits there.
    fn forgets_early(&self, me: &Account, early: &mut Vec<Early>) {
        early.retain(|one| {
            let stays = self.is_in_time(me, one);
            if !stays && one.of == me.account_id {
                self.misses(&one.device, None);
            }
            stays
        });
    }

    /// Whether it is still worth looking at for this account.
    fn is_in_time(&self, me: &Account, one: &Early) -> bool {
        one.of == me.account_id && (0..EARLY_MS).contains(&(self.now() - one.at_ms))
    }

    /// Takes out what came too early for this account from computers that `is_named` knows by now. The
    /// rest stays, with the time it came.
    fn takes_early(&self, me: &Account, is_named: impl Fn(&str) -> bool) -> Vec<Envelope> {
        let mut early = held(&self.early);
        self.forgets_early(me, &mut early);
        let all = std::mem::take(&mut *early).into_iter();
        let (named, rest): (Vec<_>, Vec<_>) = all.partition(|one| is_named(&one.device));
        *early = rest;
        named.into_iter().map(|one| one.envelope).collect()
    }

    /// What `device` wrote was not taken yet, so its writer keeps it.
    fn misses(&self, device: &str, team: Option<&str>) {
        let mut missed = held(&self.missed);
        if missed.len() < MOST_MISSED {
            missed.insert((device.to_owned(), team.map(str::to_owned)));
        }
    }

    fn new(keys: Arc<Keys>, day: Arc<LastDay>, paths: &StatePaths) -> Sealing {
        Sealing {
            keys,
            day,
            seals: Mutex::default(),
            holds: Mutex::default(),
            stuck: Mutex::default(),
            clock: Box::new(now_ms),
            missed: Mutex::default(),
            early: Mutex::default(),
            shown: Mutex::default(),
            reads: reading::Switch::load(paths),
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

    fn is_told_own(&self) -> bool {
        self.keys.is_told(None)
    }

    /// Whether the server named on this link who reads in `team`. Before that nobody can tell.
    fn is_told(&self, team: &str) -> bool {
        self.keys.is_told(Some(team)) && self.keys.is_told(None)
    }

    pub fn linked(&self, features: &[String]) {
        let names = |feature: &str| features.iter().any(|f| f == feature);
        *held(&self.seals) = Some(names(SEALED));
        *held(&self.holds) = Holds {
            does: names(SEALED) && names(SEALED_HELD),
            ..Holds::default()
        };
    }
}

impl Talk {
    /// Locks the messages from now on, with these keys, and until that day also takes what is not.
    pub(crate) fn sealing(mut self, keys: Arc<Keys>, day: Arc<LastDay>) -> Talk {
        self.seal = Some(Sealing::new(keys, day, &self.paths));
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
