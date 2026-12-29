//! Which computers are known, and in which way (`conversation-10` 3.2). The list belongs to an
//! account and stays, as its messages do (K-4): over a logout, a new login, a removal and a
//! switch. What the server names is compared with it here, and nothing here removes anybody.
//!
//! One file has a part for each account. If it cannot be read, nothing is known and nothing is
//! taken: to begin a new list then would believe the server once more for everything.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize};
use weavr_protocol::{ComputersBody, PersonComputers, is_id};
use weavr_types::shown_text;

use super::who::{AccountId, Computer, DeviceId, PublicKey, There};
use super::word::Word;
use crate::account::Account;
use crate::kept;
use crate::paths::StatePaths;

const FILE: &str = "known-computers.json";
/// Raised when an older program would misunderstand the file; it then takes nothing from it.
const VERSION: u32 = 1;

/// People, computers and teams on the list of one account and in what the server names at a time. Far
/// more than any team has; it bounds the file.
pub(super) const MOST: usize = 5_000;

/// Room for the computers of one person, for each [`Kind`] by itself. What goes beyond it is theirs
/// alone and shuts nobody else out.
pub(super) const MOST_OF_ONE: usize = 100;

/// So long after its login a computer takes the list of another one of its account (N-5).
const TAKES_A_LIST_MS: i64 = 14 * 24 * 3600 * 1000;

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
    /// It and another one of its account have removed each other (N-7). No press brings it back.
    Disputed,
}

/// What a computer of somebody counts as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Known,
    Waits,
    Gone,
}

impl Way {
    fn kind(self) -> Kind {
        match self {
            Way::Gone => Kind::Gone,
            Way::NotConfirmed(_) => Kind::Waits,
            _ => Kind::Known,
        }
    }

    /// Whether what it writes is this person's (M-3).
    pub(crate) fn is_known(self) -> bool {
        !matches!(self, Way::NotConfirmed(_) | Way::Gone)
    }

    /// The more, the better it is known.
    fn trust(self) -> u8 {
        match self {
            Way::Gone => 0,
            Way::NotConfirmed(_) => 1,
            Way::Press => 2,
            Way::FirstSight => 3,
            Way::Introduced => 4,
            Way::Code => 5,
        }
    }

    /// Whether it may introduce and remove others of its account.
    pub(crate) fn may_introduce(self) -> bool {
        self.is_known() && self != Way::Press
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct KnownComputer {
    pub device: DeviceId,
    /// The one that it came with, for good, made by [`shown_name`].
    pub name: String,
    /// What the server calls it now, if that is something else.
    #[serde(default)]
    pub called: Option<String>,
    /// Since when it is on the list.
    #[serde(default)]
    pub first_ms: i64,
    /// The first one, for good (N-10).
    pub key: Option<PublicKey>,
    pub way: Way,
    /// Since when it is known in this way.
    pub since_ms: i64,
    /// Since when the server names its person without it (N-9).
    pub unnamed: Option<i64>,
    /// Since when the server names another key for it (N-10).
    pub other_key: Option<i64>,
    /// The same for another computer of its person, or for its own word while the two compared.
    #[serde(default)]
    pub told_other: Option<i64>,
    /// The number of the last word that was taken from it (N-8).
    #[serde(default)]
    pub heard: u64,
    /// The computer that removed it; `None` also where that was this one (N-7).
    #[serde(default)]
    pub removed_by: Option<DeviceId>,
    /// Another computer alone said whose it is; the server never named it for them.
    #[serde(default)]
    pub by_word: bool,
}

impl KnownComputer {
    pub(super) fn new(device: DeviceId, name: String, way: Way, now: i64) -> KnownComputer {
        KnownComputer {
            device,
            name,
            key: None,
            way,
            since_ms: now,
            unnamed: None,
            other_key: None,
            told_other: None,
            heard: 0,
            removed_by: None,
            by_word: false,
            called: None,
            first_ms: now,
        }
    }

    /// Its name as a sentence says it. The first one comes first: a server could give a computer the
    /// name of another one.
    pub(crate) fn in_words(&self) -> String {
        match &self.called {
            Some(called) => format!("{} ({called})", self.name),
            None => self.name.clone(),
        }
    }

    /// Whether it has a key, and was known to be its person's.
    fn has_their_key(&self) -> bool {
        self.key.is_some() && (self.way.is_known() || self.way == Way::Gone)
    }

    /// Which goes first where there is no room: `None` for one that stays. One that is gone and was
    /// never seen here only says that a word of before may not bring it in.
    fn goes(&self) -> Option<(bool, i64)> {
        match self.way {
            Way::Gone => Some((self.key.is_some() || !self.name.is_empty(), self.since_ms)),
            Way::NotConfirmed(Doubt::Disputed) => None,
            _ => self.unnamed.map(|at| (false, at)),
        }
    }

    /// Whether nobody names another key for it than the known one.
    pub(super) fn is_undoubted(&self) -> bool {
        self.other_key.is_none() && self.told_other.is_none()
    }

    /// Whether messages to its person are locked for it, once it has a key.
    fn gets_messages(&self) -> bool {
        self.way.is_known() && self.unnamed.is_none() && self.is_undoubted()
    }

    /// The computer with the key that stands here; `None` as long as it has none.
    pub(super) fn there(&self, account: &AccountId) -> Option<There> {
        let computer = Computer {
            account: account.clone(),
            device: self.device.clone(),
        };
        let key = self.key.clone()?;
        Some(There { computer, key })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Person {
    pub account: AccountId,
    /// The one that they came with (N-11).
    pub login: String,
    /// What the server calls them now, if that is something else.
    pub called: Option<String>,
    /// They came with the login of somebody else who was known.
    pub same_login: bool,
    /// The teams in which the server names them; with the time where they were new there (N-2).
    pub teams: BTreeMap<String, Option<i64>>,
    pub computers: Vec<KnownComputer>,
    /// A key of theirs was known, whatever became of its computer since.
    #[serde(default)]
    pub had_key: bool,
}

impl Person {
    pub(super) fn new(account: AccountId, login: String) -> Person {
        Person {
            account,
            login,
            called: None,
            same_login: false,
            teams: BTreeMap::new(),
            computers: Vec::new(),
            had_key: false,
        }
    }

    /// Whether a key of theirs is known, so that nothing goes to them or comes from them unlocked
    /// any more (3.5). One of a computer that was never confirmed is not known to be theirs.
    pub(crate) fn has_key(&self) -> bool {
        self.had_key || self.computers.iter().any(KnownComputer::has_their_key)
    }

    fn count(&self, kind: Kind) -> usize {
        let computers = self.computers.iter();
        computers.filter(|c| c.way.kind() == kind).count()
    }

    /// Leaves at most `most` of this kind, as far as others may go. The server's word alone is no
    /// reason to forget one that is known: ask this for [`Kind::Known`] only where somebody confirmed
    /// another one.
    fn makes_room(&mut self, kind: Kind, most: usize) {
        while self.count(kind) > most {
            let all = self.computers.iter().enumerate();
            let its = all.filter(|(_, c)| c.way.kind() == kind);
            let Some((_, first)) = its.filter_map(|(n, c)| Some((c.goes()?, n))).min() else {
                return;
            };
            self.computers.remove(first);
        }
    }

    /// Whether one more that nobody confirmed has room.
    pub(super) fn has_room(&mut self, way: Way) -> bool {
        let kind = way.kind();
        if kind != Kind::Known {
            self.makes_room(kind, MOST_OF_ONE - 1);
        }
        self.count(kind) < MOST_OF_ONE
    }

    /// Whether so many of these can become known: those that the server names now stay.
    pub(super) fn has_room_for(&self, devices: &[&DeviceId]) -> bool {
        let stays = |c: &&KnownComputer| c.way.is_known() && c.unnamed.is_none();
        let known = |d: &&&DeviceId| {
            let mut computers = self.computers.iter();
            !computers.any(|c| c.device == ***d && stays(&c))
        };
        let new = devices.iter().filter(known).count();
        self.computers.iter().filter(stays).count() + new <= MOST_OF_ONE
    }

    /// After somebody confirmed or removed some of them.
    pub(super) fn is_within_its_room(&mut self) {
        for kind in [Kind::Known, Kind::Waits, Kind::Gone] {
            self.makes_room(kind, MOST_OF_ONE);
        }
    }

    /// Whether every computer of theirs waits for a confirmation or is gone.
    pub(crate) fn is_doubted(&self) -> bool {
        !self.computers.is_empty() && self.computers.iter().all(|c| !c.way.is_known())
    }
}

/// A registration of this computer that made a key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Registration {
    pub server: String,
    pub device: DeviceId,
    pub key: PublicKey,
    /// Its key goes as soon as this login is not here any more (K-2, K-3).
    pub ends: bool,
    /// Since when the server names another key for it (N-10).
    pub other_key: Option<i64>,
    /// Of an earlier one: since when it introduces its successor, and who confirmed that (K-3).
    #[serde(default)]
    pub introduces: Option<i64>,
    #[serde(default)]
    pub confirmed: BTreeSet<DeviceId>,
}

impl Registration {
    pub(super) fn new(server: &str, device: DeviceId, key: PublicKey) -> Registration {
        Registration {
            server: server.to_owned(),
            device,
            key,
            ends: false,
            other_key: None,
            introduces: None,
            confirmed: BTreeSet::new(),
        }
    }
}

/// Whose list it is, as the server said at the login.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Whose {
    server: String,
    account: String,
    login: String,
}

impl Whose {
    fn of(account: &Account) -> Whose {
        Whose {
            server: account.server.trim_end_matches('/').to_owned(),
            account: account.account_id.clone(),
            login: account.login.clone(),
        }
    }

    fn has_the_login_of(&self, other: &Whose) -> bool {
        self.server == other.server && are_the_same(&self.login, &other.login)
    }
}

/// The part of one account.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Known {
    /// The one in use, and earlier ones whose key has still to introduce its successor (K-3).
    pub registrations: Vec<Registration>,
    /// Something was taken from the server: the first day has begun, and there is no other.
    pub begun: bool,
    /// Said with everything that is taken; so it is there where a list has begun.
    pub whose: Option<Whose>,
    /// Since when it goes on with the list of another account of the same login (N-13).
    pub went_on: Option<i64>,
    /// The teams that were named so far.
    pub teams: BTreeSet<String>,
    pub people: Vec<Person>,
    /// What this computer says of the others of its account, and who confirmed which number of it.
    #[serde(default)]
    pub word: Word,
    #[serde(default)]
    pub confirmed: BTreeMap<DeviceId, u64>,
    /// The computers that were taken out of the account here, the newest last (N-7).
    #[serde(default)]
    pub removed: Vec<DeviceId>,
    /// This computer, since its login: no other one of the account has said that it knows it (N-5).
    #[serde(default)]
    pub joins: Option<DeviceId>,
    #[serde(default)]
    pub joins_since: i64,
    /// This registration, if its list began with it: see [`Known::is_new_here`]. Whoever was there
    /// before has nothing to learn from the list of another one.
    #[serde(default)]
    pub takes_a_list: Option<DeviceId>,
    /// Since when the first day of this login stands in the place of a list of another login.
    #[serde(default)]
    pub first_day_again: Option<i64>,
    /// Of an earlier state of this version; it says nothing any more.
    #[serde(default, skip_serializing, deserialize_with = "nothing")]
    leaving: (),
}

fn nothing<'de, D: Deserializer<'de>>(from: D) -> Result<(), D::Error> {
    IgnoredAny::deserialize(from).map(|_| ())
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
    // Whoever holds it can be waiting for the secure store.
    crate::credentials::waiting(|| ONE.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Does `work` on a thread of its own while the list and its keys are held.
#[cfg(test)]
pub(crate) fn while_nobody_else<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> std::thread::JoinHandle<T> {
    let (tell, held) = std::sync::mpsc::channel();
    let working = std::thread::spawn(move || {
        let _one = alone();
        let _ = tell.send(());
        work()
    });
    let _ = held.recv();
    working
}

fn file(paths: &StatePaths) -> PathBuf {
    paths.root.join(FILE)
}

/// The files as they were read or written last: to ask of each key once more whether it protects
/// anything takes longer than all the rest.
static LAST: Mutex<BTreeMap<PathBuf, (Vec<u8>, All)>> = Mutex::new(BTreeMap::new());

fn last() -> MutexGuard<'static, BTreeMap<PathBuf, (Vec<u8>, All)>> {
    LAST.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Every account's part; nobody's where there is no file. An error if there is one that is not
/// this program's, or not whole.
pub(super) fn load(paths: &StatePaths) -> io::Result<All> {
    let text = match std::fs::read(file(paths)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(All::new()),
        read => read?,
    };
    if let Some((before, accounts)) = last().get(&file(paths))
        && *before == text
    {
        return Ok(accounts.clone());
    }
    let foreign = |why| io::Error::new(io::ErrorKind::InvalidData, why);
    // Without the words of the parser, which quotes what it found.
    let read: File<All> = serde_json::from_slice(&text).map_err(|_| foreign("not a list"))?;
    if read.version != VERSION {
        return Err(foreign("of another version"));
    }
    match read.accounts.values().all(Known::is_sound) {
        true => {
            let now = (text, read.accounts.clone());
            last().insert(file(paths), now);
            Ok(read.accounts)
        }
        false => Err(foreign("it contradicts itself")),
    }
}

pub(super) fn save(paths: &StatePaths, accounts: &All) -> io::Result<()> {
    paths.ensure_root()?;
    let version = VERSION;
    let text = serde_json::to_vec_pretty(&File { version, accounts }).map_err(io::Error::other)?;
    let written = crate::files::write(&file(paths), &text);
    CHANGES.fetch_add(1, Ordering::Relaxed);
    written?;
    if accounts.values().all(Known::is_sound) {
        last().insert(file(paths), (text, accounts.clone()));
    }
    Ok(())
}

/// Rises with every writing of a list, so that whoever keeps one in memory knows when to read it
/// again: reading asks of every key in it whether it protects.
static CHANGES: AtomicU64 = AtomicU64::new(0);

pub(super) fn changes() -> u64 {
    CHANGES.load(Ordering::Relaxed)
}

/// Changes what is known for `account`, and writes it down if that changed anything. After an error
/// nothing has changed.
pub(super) fn change<T>(
    paths: &StatePaths,
    account: &Account,
    change: impl FnOnce(&mut Known) -> T,
) -> io::Result<T> {
    change_beside(paths, account, |known, _| change(known))
}

/// As [`change`], with the lists of the other accounts of this computer to read.
pub(super) fn change_beside<T>(
    paths: &StatePaths,
    account: &Account,
    change: impl FnOnce(&mut Known, &All) -> T,
) -> io::Result<T> {
    let _one = alone();
    let mut all = load(paths)?;
    let id = kept::id(account);
    let mut known = all.remove(&id).unwrap_or_default();
    let before = known.clone();
    let done = change(&mut known, &all);
    if known != before {
        all.insert(id, known);
        save(paths, &all)?;
    }
    Ok(done)
}

/// What is known for `account`.
pub(crate) fn of(paths: &StatePaths, account: &Account) -> io::Result<Known> {
    let _one = alone();
    let its = load(paths)?.remove(&kept::id(account));
    Ok(its.unwrap_or_default())
}

/// Whether nobody was ever known here for `account`: it has no list that began, and in none of
/// another account with its login does anybody have a key (3.5, N-13).
pub(super) fn is_nobody_known(paths: &StatePaths, account: &Account) -> io::Result<bool> {
    let _one = alone();
    let all = load(paths)?;
    let here = Whose::of(account);
    let its = |known: &&Known| {
        let whose = known.whose.as_ref();
        whose.is_some_and(|whose| whose.has_the_login_of(&here))
    };
    let has_begun = all.get(&kept::id(account)).is_some_and(|known| known.begun);
    let mut same = all.values().filter(its);
    Ok(!has_begun && !same.any(|known| known.people.iter().any(Person::has_key)))
}

/// What the server names: the people of `team`, or, without one, the account itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Whole {
    pub team: Option<String>,
    pub people: Vec<PersonComputers>,
}

/// What somebody says of one person, read: whoever has it need not ask what is an id or a key.
pub(super) struct Said<'a> {
    pub account: AccountId,
    pub login: &'a str,
    pub computers: Vec<SaidComputer<'a>>,
}

pub(super) struct SaidComputer<'a> {
    pub device: DeviceId,
    pub name: &'a str,
    pub key: Option<PublicKey>,
}

impl Said<'_> {
    /// `None` if a key in it protects nothing.
    pub(super) fn read(person: &PersonComputers) -> Option<Said<'_>> {
        let computers = person.computers.iter().map(|c| {
            Some(SaidComputer {
                device: DeviceId::read(&c.device).ok()?,
                name: &c.name,
                key: c.key.as_deref().map(PublicKey::read).transpose().ok()?,
            })
        });
        Some(Said {
            account: AccountId::read(&person.account).ok()?,
            login: &person.login,
            computers: computers.collect::<Option<_>>()?,
        })
    }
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

/// Whether GitHub could have issued it (N-11). Asked of every login before it is written down,
/// whether the server says it or another computer in a note.
pub(super) fn is_login(text: &str) -> bool {
    let fits = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    (1..=39).contains(&text.len()) && text.bytes().all(fits)
}

fn are_the_same(one: &str, other: &str) -> bool {
    one.eq_ignore_ascii_case(other)
}

/// Whether the server may name so many people with so many computers each.
fn fit(computers: impl Iterator<Item = usize>) -> bool {
    let (people, all) = computers.fold((0, 0), |(people, all), its| (people + 1, all + its));
    people <= MOST && all <= MOST
}

impl Whole {
    /// Everybody in it, or why nothing of it is taken. Then the server contradicts itself, or names
    /// a key that protects nothing.
    fn read(&self, own: &Account) -> Result<Vec<Said<'_>>, &'static str> {
        // Also what stands twice in two envelopes that belong together.
        let joined = ComputersBody {
            people: self.people.clone(),
            more: false,
        };
        let its = |p: &PersonComputers| p.account == own.account_id;
        if !joined.is_valid() {
            return Err("not valid");
        }
        if !fit(self.people.iter().map(|p| p.computers.len())) {
            return Err("too many");
        }
        match &self.team {
            Some(team) if !is_id(team, "team_") => Err("no team"),
            None if self.people.len() != 1 || !self.people.iter().all(its) => {
                Err("not the account itself")
            }
            _ => {
                let people = self.people.iter().map(Said::read);
                people.collect::<Option<_>>().ok_or("a weak key")
            }
        }
    }
}

impl Known {
    pub(super) fn registration(&mut self, account: &Account) -> Option<&mut Registration> {
        let mut all = self.registrations.iter_mut();
        all.find(|r| r.device.as_str() == account.device_id)
    }

    /// N-13: where `own` has no list yet, it goes on with those of other accounts of the same login.
    /// Which of several is right nobody can tell, so all count: whoever stands in one is known, and
    /// known no better than in any other. Their registrations stay theirs.
    pub(super) fn goes_on<'a>(
        &mut self,
        own: &Account,
        others: impl Iterator<Item = &'a Known>,
        now: i64,
    ) {
        if self.begun {
            return;
        }
        let here = Whose::of(own);
        for earlier in others {
            let whose = earlier.whose.as_ref();
            let Some(whose) = whose.filter(|whose| whose.has_the_login_of(&here)) else {
                continue;
            };
            (self.begun, self.went_on) = (true, Some(now));
            self.takes_a_list = None;
            self.whose = Some(here.clone());
            self.teams.extend(earlier.teams.iter().cloned());
            for person in &earlier.people {
                let mut person = person.clone();
                if person.account.as_str() == here.account {
                    person.same_login = false;
                    person.is_in_doubt(Doubt::New, now);
                } else if person.account.as_str() == whose.account {
                    person.same_login = true;
                    person.is_in_doubt(Doubt::SameLogin, now);
                }
                self.learns(person, now);
            }
        }
        for person in &mut self.people {
            let is_here = |c: &KnownComputer| c.device.as_str() == own.device_id;
            person.computers.retain(|c| !is_here(c));
            person.is_within_its_room();
        }
    }

    /// Whether the computer `here` takes the list of another one of its account right after a code
    /// (N-5): it logged in not long ago, its list began with that login, and no other one of the
    /// account knows it yet.
    pub(super) fn is_new_here(&self, here: &DeviceId, now: i64) -> bool {
        let is_it = |device: &Option<DeviceId>| device.as_ref() == Some(here);
        self.logged_in_lately(now) && is_it(&self.joins) && is_it(&self.takes_a_list)
    }

    pub(super) fn logged_in_lately(&self, now: i64) -> bool {
        (0..TAKES_A_LIST_MS).contains(&(now - self.joins_since))
    }

    /// `own` logs in, and no list goes on: whether this first day stands in the place of another one.
    /// `works`: whose login here works (N-1).
    pub(super) fn begins_again(
        &mut self,
        own: &Account,
        others: &All,
        works: &BTreeSet<String>,
        now: i64,
    ) {
        let here = Whose::of(own);
        let of_here = |known: &Known| {
            let whose = known.whose.as_ref();
            whose.is_some_and(|whose| whose.server == here.server)
        };
        let has_the_login = |known: &Known| {
            let whose = known.whose.as_ref();
            whose.is_some_and(|whose| whose.has_the_login_of(&here))
        };
        let mut lost = others.iter().filter(|(id, _)| !works.contains(*id));
        let is_again = !self.begun
            && !others.values().any(has_the_login)
            && lost.any(|(_, known)| of_here(known));
        self.first_day_again = is_again.then_some(now);
    }

    /// Puts what another list has of a person to what stands here.
    fn learns(&mut self, mut person: Person, now: i64) {
        let computers = std::mem::take(&mut person.computers);
        let there = self.people.iter().position(|p| p.account == person.account);
        let who = match there {
            Some(who) => {
                let known = &mut self.people[who];
                known.same_login |= person.same_login;
                known.had_key |= person.had_key;
                known.called = known.called.take().or(person.called);
                for (team, came) in person.teams {
                    known.teams.entry(team).or_insert(came);
                }
                who
            }
            None => {
                self.people.push(person);
                self.people.len() - 1
            }
        };
        for computer in computers {
            let has = |p: &Person| p.computers.iter().position(|c| c.device == computer.device);
            let mut everybody = self.people.iter().enumerate();
            match everybody.find_map(|(n, p)| Some((n, has(p)?))) {
                Some((n, i)) => self.people[n].computers[i].learns(computer, n == who, now),
                None => self.people[who].computers.push(computer),
            }
        }
    }

    /// Takes what the server names, as far as 3.2 lets it: nobody becomes known by it but on first
    /// sight. After an error nothing of it is taken.
    pub(super) fn take(&mut self, own: &Account, all: &Whole, at: At) -> Result<(), &'static str> {
        let people = all.read(own)?;
        let mut next = self.clone();
        (next.begun, next.whose) = (true, Some(Whose::of(own)));
        // Whom only a word gave to somebody is bounded by their own room.
        let named = next.people.iter().flat_map(|p| &p.computers);
        let mut room = MOST.saturating_sub(named.filter(|c| !c.by_word).count());
        let team = all.team.as_ref();
        let named_before = team.is_some_and(|team| !next.teams.insert(team.clone()));
        for said in &people {
            let there = next.people.iter().position(|p| p.account == said.account);
            let is_new = there.is_none();
            let Some(who) = there.or_else(|| next.newcomer(own, &people, said)) else {
                tracing::warn!("somebody without a possible login, or a place, is not taken");
                continue;
            };
            let is_own = said.account.as_str() == own.account_id;
            // N-2: who joined without a computer is met with their first one.
            let person = &next.people[who];
            let had_none = !is_own && person.computers.is_empty() && !person.had_key;
            next.meet(own, who, said, (is_new || had_none, at), &mut room);
            let person = &mut next.people[who];
            let comes_now = had_none && !is_new && !person.computers.is_empty();
            if comes_now && !person.same_login && !at.first_day {
                let teams = person.teams.values_mut();
                teams.for_each(|came| *came = Some(at.now));
            }
            if let Some(team) = team.filter(|_| !is_own) {
                // N-2. Whoever was known already when this team was first named was there before.
                let shown = named_before || is_new && !at.first_day;
                let teams = &mut next.people[who].teams;
                teams.entry(team.clone()).or_insert(shown.then_some(at.now));
            }
        }
        if let Some(team) = team {
            let named: BTreeSet<_> = people.iter().map(|p| &p.account).collect();
            for left in &mut next.people {
                if !named.contains(&left.account) {
                    left.teams.remove(team);
                }
            }
        }
        if team.is_none() {
            // Alone in its account it has nobody to join, and whoever comes later is the new one.
            let mut named = people.iter().flat_map(|p| &p.computers);
            if named.all(|c| next.is_here(own, &c.device)) {
                (next.joins, next.takes_a_list) = (None, None);
            }
        }
        if next.teams.len() > MOST {
            return Err("too many teams");
        }
        let computers = next.people.iter().flat_map(|p| &p.computers);
        let there: BTreeSet<_> = computers.map(|c| &c.device).collect();
        next.confirmed.retain(|device, _| there.contains(device));
        next.notes_who_has_a_key();
        *self = next;
        Ok(())
    }

    /// Writes down somebody of whom nothing is known, without their computers; where they stand
    /// then. `None`: they have no login that could be one, or there is no place.
    fn newcomer(&mut self, own: &Account, all: &[Said], said: &Said) -> Option<usize> {
        let is_own = said.account.as_str() == own.account_id;
        let login = match is_login(said.login) {
            true => said.login,
            false if is_own && is_login(&own.login) => &own.login,
            false => return None,
        };
        if self.people.len() >= MOST {
            return None;
        }
        let has_it = |other: &str| are_the_same(other, login);
        let known = |p: &Person| has_it(&p.login) || p.called.as_deref().is_some_and(has_it);
        // Of two who come with one login nobody can tell whose it is.
        let beside = |p: &Said| p.account != said.account && has_it(p.login);
        let same_login = !is_own
            && (has_it(&own.login) || self.people.iter().any(known) || all.iter().any(beside));
        self.people.push(Person {
            same_login,
            ..Person::new(said.account.clone(), login.to_owned())
        });
        Some(self.people.len() - 1)
    }

    /// Compares what the server says of the person at `who` with what is known of them, and whether
    /// this is the first that is heard of a computer of theirs. So many computers as there is `room`
    /// for become new ones.
    fn meet(&mut self, own: &Account, who: usize, said: &Said, how: (bool, At), room: &mut usize) {
        let (is_new, at) = how;
        let person = &mut self.people[who];
        if is_login(said.login) {
            let other = !are_the_same(said.login, &person.login);
            person.called = other.then(|| said.login.to_owned());
        }
        // One's own others are taken on the first day alone, whenever the server first names them:
        // the list is of an account that is there from the beginning (N-1).
        let is_own = said.account.as_str() == own.account_id;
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
            let mut there = everybody.find_map(|(n, p)| Some((n, has(p)?)));
            // Whose it is, the first word of the server decides, and not another computer before it.
            if let Some((n, i)) = there.filter(|(n, _)| *n != who)
                && self.people[n].computers[i].by_word
            {
                self.people[n].computers.remove(i);
                there = None;
            }
            match there {
                Some((n, i)) if n == who => self.people[n].computers[i].meet(computer, at),
                // It stays with the person it is known of, who is named without it.
                Some((n, i)) => {
                    let its = &mut self.people[n].computers[i];
                    its.unnamed.get_or_insert(at.now);
                }
                None => {
                    let is_out = is_own && self.removed.contains(&computer.device);
                    let way = if is_out { Way::Gone } else { way };
                    if *room == 0 || !self.people[who].has_room(way) {
                        tracing::warn!("a computer more than its person has room for is not taken");
                        continue;
                    }
                    *room -= 1;
                    let name = shown_name(computer.name);
                    let new = KnownComputer::new(computer.device.clone(), name, way, at.now);
                    let key = computer.key.clone();
                    self.people[who]
                        .computers
                        .push(KnownComputer { key, ..new });
                }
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
        named: &SaidComputer,
        now: i64,
    ) -> bool {
        let is_in_use = named.device.as_str() == own.device_id;
        if is_in_use
            && let Some(its) = self.registration(own)
            && let Some(key) = named.key.as_ref().filter(|_| is_own)
        {
            its.other_key = (its.key != *key).then(|| its.other_key.unwrap_or(now));
        }
        let mut earlier = self.registrations.iter();
        is_in_use || earlier.any(|r| r.device == named.device)
    }

    /// The computers of `account` for which a message in `team` is locked. Nobody is in a team that
    /// the server does not name there; one's own others read along in every one.
    pub(crate) fn readers(&self, own: &Account, team: &str, account: &str) -> Vec<There> {
        let its = |p: &&Person| {
            let is_there = account == own.account_id || p.teams.contains_key(team);
            p.account.as_str() == account && is_there
        };
        let person = self.people.iter().find(its);
        let computers = person.into_iter().flat_map(|p| &p.computers);
        let reads = computers.filter(|c| c.gets_messages());
        reads.filter_map(|c| c.there(&person?.account)).collect()
    }

    /// The computer `device` with the key to open what it wrote with (M-3), and whose it is: from
    /// the list, whatever the envelope says. `None` if it is not known, or without a key.
    pub(crate) fn writer(&self, device: &str) -> Option<There> {
        let its = |c: &&KnownComputer| c.device.as_str() == device && c.way.is_known();
        let mut people = self.people.iter();
        people.find_map(|p| p.computers.iter().find(its)?.there(&p.account))
    }

    pub(crate) fn person(&self, account: &str) -> Option<&Person> {
        self.people.iter().find(|p| p.account.as_str() == account)
    }

    /// To be said after everything that makes a computer known: that its person has a key stays noted
    /// when the computer is in doubt later, or not on the list any more.
    pub(super) fn notes_who_has_a_key(&mut self) {
        for person in &mut self.people {
            person.had_key = person.has_key();
        }
    }

    /// Everybody but the account itself whom the server names in `team`.
    pub(crate) fn members<'a>(&'a self, team: &'a str) -> impl Iterator<Item = &'a Person> {
        let is_there = move |p: &&Person| p.teams.contains_key(team);
        self.people.iter().filter(is_there)
    }

    /// Whether it can be a list that [`Known::take`] made.
    fn is_sound(&self) -> bool {
        let computers = || self.people.iter().flat_map(|p| &p.computers);
        let accounts: BTreeSet<_> = self.people.iter().map(|p| &p.account).collect();
        let devices: BTreeSet<_> = computers().map(|c| &c.device).collect();
        let own: BTreeSet<_> = self.registrations.iter().map(|r| &r.device).collect();
        accounts.len() == self.people.len()
            && devices.len() == computers().count()
            && own.len() == self.registrations.len()
            && self.people.iter().all(|p| is_login(&p.login))
            && (self.begun || self.people.is_empty())
            && self.begun == self.whose.is_some()
    }
}

/// The name of a computer as people get to see it. Every name goes through here before it is
/// written down, whether the server says it or another computer in a note.
pub(super) fn shown_name(said: &str) -> String {
    let shown = shown_text(said).replace(['\n', '\t'], " ");
    shown.chars().take(LONGEST_NAME).collect()
}

impl Person {
    /// None of their computers is confirmed; one that is gone stays so.
    fn is_in_doubt(&mut self, why: Doubt, now: i64) {
        for computer in &mut self.computers {
            computer.is_in_doubt(why, now);
        }
    }
}

impl KnownComputer {
    pub(super) fn is_in_doubt(&mut self, why: Doubt, now: i64) {
        if self.way != Way::Gone {
            (self.way, self.since_ms) = (Way::NotConfirmed(why), now);
        }
    }

    /// Another list has it too, for the same person if `is_theirs`.
    fn learns(&mut self, other: KnownComputer, is_theirs: bool, now: i64) {
        if other.way.trust() < self.way.trust() {
            (self.way, self.since_ms) = (other.way, other.since_ms);
        }
        self.unnamed = self.unnamed.or(other.unnamed);
        self.other_key = self.other_key.or(other.other_key);
        self.told_other = self.told_other.or(other.told_other);
        self.heard = self.heard.max(other.heard);
        self.removed_by = self.removed_by.take().or(other.removed_by);
        self.by_word &= other.by_word;
        self.first_ms = self.first_ms.min(other.first_ms);
        let is_same_key = match (&self.key, other.key) {
            (Some(key), Some(other)) => *key == other,
            (None, other) => {
                self.key = other;
                true
            }
            (Some(_), None) => true,
        };
        if !is_theirs || !is_same_key {
            self.is_in_doubt(Doubt::New, now);
        }
    }

    /// Compares what the server says of it with what is known. It becomes known in no better way.
    fn meet(&mut self, said: &SaidComputer, at: At) {
        let called = shown_name(said.name);
        match self.name.is_empty() {
            true => self.name = called,
            false => self.called = Some(called).filter(|c| !c.is_empty() && *c != self.name),
        }
        (self.unnamed, self.by_word) = (None, false);
        // A key that the server does not name any more is still the known one (3.5).
        let Some(named) = &said.key else { return };
        let Some(known) = &self.key else {
            return self.has_its_first_key(named, at);
        };
        self.other_key = (known != named).then(|| self.other_key.unwrap_or(at.now));
    }

    /// Taken as it is until the last day (3.5).
    pub(super) fn has_its_first_key(&mut self, key: &PublicKey, at: At) {
        self.key = Some(key.clone());
        if at.last_day_over && self.way.is_known() {
            (self.way, self.since_ms) = (Way::NotConfirmed(Doubt::LateKey), at.now);
        }
    }
}

#[cfg(test)]
pub(super) mod tests;
