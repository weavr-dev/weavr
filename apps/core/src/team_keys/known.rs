//! Which computers are known, and in which way (`conversation-10` 3.2). The list belongs to an
//! account and stays, as its messages do (K-4): over a logout, a new login, a removal and a
//! switch. What the server names is compared with it here, and nothing here removes anybody.
//!
//! One file has a part for each account. If it cannot be read, nothing is known and nothing is
//! taken: to begin a new list then would believe the server once more for everything.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use weavr_protocol::sealed::is_team_key;
use weavr_protocol::{ComputerKey, ComputersBody, PersonComputers, is_id};
use weavr_types::shown_text;

use super::key::is_weak;
use crate::account::Account;
use crate::kept;
use crate::paths::StatePaths;

const FILE: &str = "known-computers.json";
/// Raised when an older program would misunderstand the file; it then takes nothing from it.
const VERSION: u32 = 1;

/// People, computers and teams on the list of one account and in what the server names at a time. Far
/// more than any team has; it bounds the file.
pub(super) const MOST: usize = 5_000;

/// The longest name of a computer that is kept, in characters.
const LONGEST_NAME: usize = 64;

/// In which way a computer is known (the table of 3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Way {
    /// N-1, N-2. One of the account's own that only the server named is not told to teammates.
    FirstSight,
    /// N-5 at home, N-6 with a teammate.
    Code,
    /// N-5, by a computer that may.
    Introduced,
    /// N-4.
    Press,
    /// N-3.
    NotConfirmed(Doubt),
    /// N-7. Only comparing by a code brings it back, whatever the server names.
    Gone,
}

/// Why a computer is not confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Doubt {
    /// A new computer of somebody known.
    New,
    /// Its first key came after the last day (3.5).
    LateKey,
    /// Its account came with the login of somebody else who is known.
    SameLogin,
}

#[cfg_attr(
    not(test),
    allow(dead_code, reason = "asked by messages and introductions")
)]
impl Way {
    /// Whether what it writes is this person's (M-3).
    pub(crate) fn is_known(self) -> bool {
        !matches!(self, Way::NotConfirmed(_) | Way::Gone)
    }

    /// Whether it may introduce and remove others of its account.
    pub(crate) fn may_introduce(self) -> bool {
        self.is_known() && self != Way::Press
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Computer {
    pub device: String,
    /// As the server names it, without what cannot be seen.
    pub name: String,
    /// The first one, for good (N-10).
    pub key: Option<String>,
    pub way: Way,
    /// Since when it is known in this way.
    pub since_ms: i64,
    /// Since when the server names its person without it (N-9).
    pub unnamed: Option<i64>,
    /// Since when the server names another key for it (N-10).
    pub other_key: Option<i64>,
}

#[cfg_attr(not(test), allow(dead_code, reason = "asked by messages"))]
impl Computer {
    /// Whether messages to its person are locked for it.
    pub(crate) fn gets_messages(&self) -> bool {
        let as_known = self.unnamed.is_none() && self.other_key.is_none();
        self.way.is_known() && as_known && self.key.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Person {
    pub account: String,
    /// The one that they came with (N-11).
    pub login: String,
    /// What the server calls them now, if that is something else.
    pub called: Option<String>,
    /// They came with the login of somebody else who was known.
    pub same_login: bool,
    /// The teams in which the server names them; with the time where they were new there (N-2).
    pub teams: BTreeMap<String, Option<i64>>,
    pub computers: Vec<Computer>,
}

/// A registration of this computer that made a key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Registration {
    pub server: String,
    pub device: String,
    /// The public key.
    pub key: String,
    /// Its key goes as soon as this login is not here any more (K-2, K-3).
    pub ends: bool,
    /// Since when the server names another key for it (N-10).
    pub other_key: Option<i64>,
}

/// The part of one account.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Known {
    /// The one in use, and earlier ones whose key has still to introduce its successor (K-3).
    pub registrations: Vec<Registration>,
    /// Something was taken from the server: the first day has begun, and there is no other.
    pub begun: bool,
    /// The teams that were named so far.
    pub teams: BTreeSet<String>,
    pub people: Vec<Person>,
}

/// By the name that an account has on this computer.
pub(super) type All = BTreeMap<String, Known>;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File<A> {
    version: u32,
    accounts: A,
}

/// Held while the list is read and written, and with it the keys that it notes.
pub(super) fn alone() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn file(paths: &StatePaths) -> PathBuf {
    paths.root.join(FILE)
}

/// Every account's part; nobody's where there is no file. An error if there is one that is not
/// this program's, or not whole.
pub(super) fn load(paths: &StatePaths) -> io::Result<All> {
    let text = match std::fs::read(file(paths)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(All::new()),
        read => read?,
    };
    let foreign = |why| io::Error::new(io::ErrorKind::InvalidData, why);
    // Without the words of the parser, which quotes what it found.
    let read: File<All> = serde_json::from_slice(&text).map_err(|_| foreign("not a list"))?;
    if read.version != VERSION {
        return Err(foreign("of another version"));
    }
    match read.accounts.values().all(Known::is_sound) {
        true => Ok(read.accounts),
        false => Err(foreign("it contradicts itself")),
    }
}

pub(super) fn save(paths: &StatePaths, accounts: &All) -> io::Result<()> {
    paths.ensure_root()?;
    let version = VERSION;
    let text = serde_json::to_vec_pretty(&File { version, accounts }).map_err(io::Error::other)?;
    crate::files::write(&file(paths), &text)
}

/// What is known for `account`.
#[cfg_attr(not(test), allow(dead_code, reason = "read by messages and the list"))]
pub(crate) fn of(paths: &StatePaths, account: &Account) -> io::Result<Known> {
    let _one = alone();
    let its = load(paths)?.remove(&kept::id(account));
    Ok(its.unwrap_or_default())
}

/// What the server names: the people of `team`, or, without one, the account itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Whole {
    pub team: Option<String>,
    pub people: Vec<PersonComputers>,
}

/// When it was named.
#[derive(Debug, Clone, Copy)]
pub(super) struct At {
    pub now: i64,
    /// On the link on which the list began.
    pub first_day: bool,
    /// The last day of messages that are not locked is over (3.5).
    pub last_day_over: bool,
}

/// One that is neither is not taken for a login of GitHub (N-11).
fn is_login(text: &str) -> bool {
    let fits = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    (1..=39).contains(&text.len()) && text.bytes().all(fits)
}

fn are_the_same(one: &str, other: &str) -> bool {
    one.eq_ignore_ascii_case(other)
}

/// Whether there is room for people with so many computers each.
fn fit(computers: impl Iterator<Item = usize>) -> bool {
    let (people, all) = computers.fold((0, 0), |(people, all), its| (people + 1, all + its));
    people <= MOST && all <= MOST
}

impl Whole {
    /// Why nothing of it is taken, if so. Then the server contradicts itself, or names a key that
    /// protects nothing.
    fn refused(&self, own: &Account) -> Option<&'static str> {
        // Also what stands twice in two envelopes that belong together.
        let joined = ComputersBody {
            people: self.people.clone(),
            more: false,
        };
        let computers = || self.people.iter().flat_map(|p| &p.computers);
        let its = |p: &PersonComputers| p.account == own.account_id;
        if !joined.is_valid() {
            return Some("not valid");
        }
        if !fit(self.people.iter().map(|p| p.computers.len())) {
            return Some("too many");
        }
        match &self.team {
            Some(team) if !is_id(team, "team_") => Some("no team"),
            None if self.people.len() != 1 || !self.people.iter().all(its) => {
                Some("not the account itself")
            }
            _ if computers().filter_map(|c| c.key.as_deref()).any(is_weak) => Some("a weak key"),
            _ => None,
        }
    }
}

impl Known {
    pub(super) fn registration(&mut self, account: &Account) -> Option<&mut Registration> {
        let mut all = self.registrations.iter_mut();
        all.find(|r| r.device == account.device_id)
    }

    /// Takes what the server names, as far as 3.2 lets it: nobody becomes known by it but on first
    /// sight. After an error nothing of it is taken.
    pub(super) fn take(&mut self, own: &Account, all: &Whole, at: At) -> Result<(), &'static str> {
        if let Some(why) = all.refused(own) {
            return Err(why);
        }
        let mut next = self.clone();
        next.begun = true;
        let team = all.team.as_ref();
        let named_before = team.is_some_and(|team| !next.teams.insert(team.clone()));
        for said in &all.people {
            let there = next.people.iter().position(|p| p.account == said.account);
            let is_new = there.is_none();
            let Some(who) = there.or_else(|| next.newcomer(own, all, said)) else {
                tracing::warn!("somebody without a possible login is not taken");
                continue;
            };
            next.meet(own, who, said, (is_new, at));
            if let Some(team) = team.filter(|_| said.account != own.account_id) {
                // N-2. Whoever was known already when this team was first named was there before.
                let shown = named_before || is_new && !at.first_day;
                let teams = &mut next.people[who].teams;
                teams.entry(team.clone()).or_insert(shown.then_some(at.now));
            }
        }
        if let Some(team) = team {
            let named: BTreeSet<_> = all.people.iter().map(|p| &p.account).collect();
            for left in &mut next.people {
                if !named.contains(&left.account) {
                    left.teams.remove(team);
                }
            }
        }
        let computers = next.people.iter().map(|p| p.computers.len());
        if !fit(computers) || next.teams.len() > MOST {
            return Err("the list is full");
        }
        *self = next;
        Ok(())
    }

    /// Writes down somebody of whom nothing is known, without their computers; where they stand
    /// then. `None`: they have no login that could be one.
    fn newcomer(&mut self, own: &Account, all: &Whole, said: &PersonComputers) -> Option<usize> {
        let is_own = said.account == own.account_id;
        let login = match is_login(&said.login) {
            true => &said.login,
            false if is_own => &own.login,
            false => return None,
        };
        let has_it = |other: &str| are_the_same(other, login);
        let known = |p: &Person| has_it(&p.login) || p.called.as_deref().is_some_and(has_it);
        // Of two who come with one login nobody can tell whose it is.
        let beside = |p: &PersonComputers| p.account != said.account && has_it(&p.login);
        let same_login = !is_own
            && (has_it(&own.login)
                || self.people.iter().any(known)
                || all.people.iter().any(beside));
        self.people.push(Person {
            account: said.account.clone(),
            login: login.clone(),
            called: None,
            same_login,
            teams: BTreeMap::new(),
            computers: Vec::new(),
        });
        Some(self.people.len() - 1)
    }

    /// Compares what the server says of the person at `who` with what is known of them.
    fn meet(&mut self, own: &Account, who: usize, said: &PersonComputers, how: (bool, At)) {
        let (is_new, at) = how;
        let person = &mut self.people[who];
        if is_login(&said.login) {
            let other = !are_the_same(&said.login, &person.login);
            person.called = other.then(|| said.login.clone());
        }
        // One's own others are taken on the first day alone, whenever the server first names them:
        // the list is of an account that is there from the beginning (N-1).
        let is_own = said.account == own.account_id;
        let first_sight = is_new && !person.same_login && (!is_own || at.first_day);
        let way = match (first_sight, person.same_login) {
            (true, _) => Way::FirstSight,
            (false, true) => Way::NotConfirmed(Doubt::SameLogin),
            (false, false) => Way::NotConfirmed(Doubt::New),
        };
        for computer in &said.computers {
            if self.is_this_computer(own, is_own, computer, at.now) {
                continue;
            }
            let has = |p: &Person| p.computers.iter().position(|c| c.device == computer.device);
            let mut everybody = self.people.iter().enumerate();
            match everybody.find_map(|(n, p)| Some((n, has(p)?))) {
                Some((n, i)) if n == who => self.people[n].computers[i].meet(computer, at),
                // It stays with the person it is known of, who is named without it.
                Some((n, i)) => {
                    let its = &mut self.people[n].computers[i];
                    its.unnamed.get_or_insert(at.now);
                }
                None => self.people[who].computers.push(Computer {
                    device: computer.device.clone(),
                    name: name(&computer.name),
                    key: computer.key.clone(),
                    way,
                    since_ms: at.now,
                    unnamed: None,
                    other_key: None,
                }),
            }
        }
        let named: BTreeSet<_> = said.computers.iter().map(|c| &c.device).collect();
        for computer in &mut self.people[who].computers {
            if !named.contains(&computer.device) {
                computer.unnamed.get_or_insert(at.now);
            }
        }
    }

    /// Whether this is the computer itself, by a registration of now or before.
    fn is_this_computer(
        &mut self,
        own: &Account,
        is_own: bool,
        named: &ComputerKey,
        now: i64,
    ) -> bool {
        if named.device == own.device_id
            && let Some(its) = self.registration(own)
            && let Some(key) = named.key.as_ref().filter(|_| is_own)
        {
            its.other_key = (its.key != *key).then(|| its.other_key.unwrap_or(now));
        }
        let mut earlier = self.registrations.iter();
        named.device == own.device_id || earlier.any(|r| r.device == named.device)
    }

    /// The computers of `account` for which a message in `team` is locked. Nobody is in a team that
    /// the server does not name there; one's own others read along in every one.
    #[cfg_attr(not(test), allow(dead_code, reason = "asked by messages"))]
    pub(crate) fn readers(&self, own: &Account, team: &str, account: &str) -> Vec<&Computer> {
        let its = |p: &&Person| {
            let is_there = p.account == own.account_id || p.teams.contains_key(team);
            p.account == account && is_there
        };
        let person = self.people.iter().find(its);
        let computers = person.into_iter().flat_map(|p| &p.computers);
        computers.filter(|c| c.gets_messages()).collect()
    }

    /// Whether it can be a list that [`Known::take`] made.
    fn is_sound(&self) -> bool {
        let computers = || self.people.iter().flat_map(|p| &p.computers);
        let accounts: BTreeSet<_> = self.people.iter().map(|p| &p.account).collect();
        let devices: BTreeSet<_> = computers().map(|c| &c.device).collect();
        let own: BTreeSet<_> = self.registrations.iter().map(|r| &r.device).collect();
        let mut keys = computers().filter_map(|c| c.key.as_ref());
        let mut own_keys = self.registrations.iter().map(|r| &r.key);
        accounts.len() == self.people.len()
            && devices.len() == computers().count()
            && own.len() == self.registrations.len()
            && accounts.iter().all(|a| is_id(a, "acc_"))
            && self.people.iter().all(|p| is_login(&p.login))
            && devices.iter().all(|d| is_id(d, "dev_"))
            && keys.all(|key| is_team_key(key))
            && own_keys.all(|key| is_team_key(key))
            && (self.begun || self.people.is_empty())
    }
}

/// The name of a computer as people get to see it.
fn name(said: &str) -> String {
    let shown = shown_text(said).replace(['\n', '\t'], " ");
    shown.chars().take(LONGEST_NAME).collect()
}

impl Computer {
    /// Compares what the server says of it with what is known. It becomes known in no better way.
    fn meet(&mut self, said: &ComputerKey, at: At) {
        self.name = name(&said.name);
        self.unnamed = None;
        // A key that the server does not name any more is still the known one (3.5).
        let Some(named) = &said.key else { return };
        let Some(known) = &self.key else {
            self.key = Some(named.clone());
            if at.last_day_over && self.way.is_known() {
                (self.way, self.since_ms) = (Way::NotConfirmed(Doubt::LateKey), at.now);
            }
            return;
        };
        self.other_key = (known != named).then(|| self.other_key.unwrap_or(at.now));
    }
}

#[cfg(test)]
mod tests;
