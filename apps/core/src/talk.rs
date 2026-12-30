//! What people of a team write to each other (`conversation-4`). The relay carries a message and
//! keeps none, so it stays here and at its readers, in `talk.json`, readable only by its user.
//! For whoever has no computer on it waits here, and goes when the relay says that one is back.
//! It waits until the reader's service says that it has it, where both sides can (#52): a
//! computer that fell asleep still counts as linked for a while.
//! Beside the messages: which team commands each side shows, by name (`conversation-5`).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use weavr_client::{TalkList, TalkState, TalkView, now_ms};
use weavr_protocol::{
    Envelope, ErrorCode, Kind, LONGEST_TALK, PresentBody, RELAY_ACCOUNT, ReceiptBody, STATE_KEPT,
    TALK, TALK_COMMANDS, TALK_KEPT, TalkBody, TalkCommandsBody, are_command_names, is_id,
};
use weavr_types::{iso8601_utc, ms_of_iso8601, shown_text};

use crate::account::Account;
use crate::ipc::{Response, refusal};
use crate::paths::StatePaths;

mod commands;
#[cfg(feature = "lock-messages")]
pub(crate) mod last_day;
#[cfg(feature = "lock-messages")]
mod lines;
#[cfg(feature = "lock-messages")]
mod sealed;
use commands::{Commands, Word};
#[cfg(feature = "lock-messages")]
pub(crate) use sealed::GATHERS;

/// Messages kept for each account of this computer, besides those that still wait for a reader.
/// TODO(OQ-09): how long they are kept is undecided; this only bounds the file.
const KEPT: usize = 2_000;
/// So long a message waits for a reader whose computers are off.
const WAITS_MS: i64 = 14 * 24 * 3600 * 1000;
/// So long of these the server holds it, if it can (`conversation-12` H-4).
#[cfg(feature = "lock-messages")]
const HELD_MS: i64 = 3 * 24 * 3600 * 1000;
/// One of which the relay said nothing within this time is sent again. So is one that nobody
/// confirmed, then after twice the time and so on: it may be their word on it that got lost.
const RESEND_AFTER_MS: i64 = 30_000;
/// So many are sent again at once; the next turns take the others.
const AT_ONCE: usize = 25;
/// So many of those that wait go at a turn. The relay takes only some in a minute, and what is
/// written now must have room beside them.
const AT_A_TURN: usize = 10;

/// So many messages a minute are taken from all paired phones and browsers together
/// (`conversation-9`).
const FROM_PHONES: usize = 10;
const MINUTE_MS: i64 = 60_000;

/// A message that its writer sends from a paired phone or browser.
pub struct FromPhone<'a> {
    /// The phone made it: the same one again is the same message (WR-CODE-15).
    pub id: &'a str,
    /// The label of the device.
    pub device: &'a str,
    /// Asked right before it is taken: whether it still may (WR-SEC-04).
    pub may: &'a dyn Fn() -> bool,
}

/// Why nothing was written, or did not have to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotWritten {
    /// With the code that every surface gets.
    Refused(&'static str),
    /// It may not any more.
    NotAllowed,
    /// This id has another message.
    Taken,
    TooMany,
}

/// Sends an envelope of an account, by its id, if that one is linked; `false` otherwise.
type Carry = Box<dyn Fn(&str, &Envelope) -> bool + Send + Sync>;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Kept {
    /// The account of this computer when it came: another one does not see it.
    account: String,
    #[serde(flatten)]
    view: TalkView,
    /// When it was last sent.
    #[serde(default)]
    tried_ms: i64,
    /// Those of `waits_for` who may have a computer on: the next turns try them again.
    #[serde(skip)]
    may_be_there: BTreeSet<String>,
    /// How far it came with each of its readers. Nobody is told (`conversation-12` B-3).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    readers: BTreeMap<String, Reader>,
    /// How often it was sent since the last news of them.
    #[serde(skip)]
    tries: u32,
    #[cfg(feature = "lock-messages")]
    #[serde(default, skip_serializing_if = "sealed::Locked::is_empty")]
    lock: sealed::Locked,
}

/// Times are by the clock of this computer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Reader {
    /// Since when the server held it for them first, and whether it does so now.
    #[serde(skip_serializing_if = "Option::is_none")]
    server_ms: Option<i64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    at_server: bool,
    /// Since when a computer of theirs has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    got_ms: Option<i64>,
    /// Since when they have read it.
    #[serde(skip_serializing_if = "Option::is_none")]
    read_ms: Option<i64>,
}

impl Kept {
    fn new(account: String, view: TalkView) -> Kept {
        Kept {
            account,
            view,
            tried_ms: 0,
            may_be_there: BTreeSet::new(),
            readers: BTreeMap::new(),
            tries: 0,
            #[cfg(feature = "lock-messages")]
            lock: sealed::Locked::default(),
        }
    }

    /// Whether the server may be asked to hold it: for three days from the first time on (H-4).
    #[cfg(feature = "lock-messages")]
    fn may_be_held(&self, now: i64) -> bool {
        let since = self.readers.values().filter_map(|r| r.server_ms).min();
        since.is_none_or(|since| now - since < HELD_MS)
    }

    /// The server said for whom it holds it, and of whom nobody has it.
    #[cfg(feature = "lock-messages")]
    fn is_held(&mut self, held: &[String], missing: &[String], now: i64) {
        for account in held.iter().filter(|a| self.view.waits_for.contains(a)) {
            let reader = self.readers.entry(account.clone()).or_default();
            reader.server_ms.get_or_insert(now);
            reader.at_server = true;
        }
        for account in missing {
            if let Some(reader) = self.readers.get_mut(account) {
                reader.at_server = false;
            }
        }
    }

    /// Whether it waits at the server for `account`.
    fn waits_there(&self, account: &str) -> bool {
        self.readers.get(account).is_some_and(|r| r.at_server)
    }

    /// A computer of `account` has it, since now unless that was known.
    #[cfg(feature = "lock-messages")]
    fn has(&mut self, account: &str, now: i64) {
        let waited = self.view.waits_for.iter().any(|a| a == account);
        self.view.waits_for.retain(|a| a != account);
        self.may_be_there.remove(account);
        if waited {
            let reader = self.readers.entry(account.to_owned()).or_default();
            reader.got_ms.get_or_insert(now);
            reader.at_server = false;
        }
    }

    /// Whether it is time to send it again.
    fn is_due(&self, now: i64) -> bool {
        let doubled = match self.view.state {
            TalkState::Sending => 0,
            _ if self.may_be_there.is_empty() => return false,
            _ => self.tries.saturating_sub(1).min(16),
        };
        waits(self) && now - self.tried_ms > RESEND_AFTER_MS << doubled
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Store {
    messages: Vec<Kept>,
    #[serde(default)]
    commands: Commands,
    #[cfg(feature = "lock-messages")]
    #[serde(default, skip_serializing_if = "sealed::Remembered::is_empty")]
    seal: sealed::Remembered,
    #[serde(skip)]
    revision: u64,
    /// The file does not have the last change.
    #[serde(skip)]
    unwritten: bool,
    /// The file there could neither be read nor put aside yet, so nothing is written over it.
    #[serde(skip)]
    foreign: bool,
}

pub struct Talk {
    paths: StatePaths,
    carry: Carry,
    store: Mutex<Store>,
    /// Whether the relay of the last link knows messages.
    carried: Mutex<Option<bool>>,
    /// Whether it also passes on a reader's word that they have one.
    confirmed: Mutex<bool>,
    /// Whether it carries the names of commands.
    carries_names: Mutex<bool>,
    /// It did not take them the last time, but may at the next turn.
    names_again: Mutex<bool>,
    /// When the last ones came from paired phones and browsers.
    from_phones: Mutex<VecDeque<i64>>,
    /// What locks the messages; `None`: nothing does.
    #[cfg(feature = "lock-messages")]
    seal: Option<sealed::Sealing>,
}

fn held<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

fn file_of(paths: &StatePaths) -> PathBuf {
    paths.root.join("talk.json")
}

impl Talk {
    pub fn new(paths: StatePaths, carry: Carry) -> Talk {
        let kept = crate::files::read_or_put_aside::<Store>(&file_of(&paths));
        let foreign = kept.is_err();
        let mut store = kept.ok().flatten().unwrap_or_default();
        store.foreign = foreign;
        // Not the number a surface may still have from an earlier service.
        store.revision = now_ms().unsigned_abs();
        Talk {
            paths,
            carry,
            store: Mutex::new(store),
            carried: Mutex::default(),
            confirmed: Mutex::default(),
            carries_names: Mutex::default(),
            names_again: Mutex::default(),
            from_phones: Mutex::default(),
            #[cfg(feature = "lock-messages")]
            seal: None,
        }
    }

    /// Changes the messages, and writes them down if `change` says that it did.
    fn update(&self, change: impl FnOnce(&mut Vec<Kept>) -> bool) -> bool {
        let mut store = held(&self.store);
        if !change(&mut store.messages) {
            return false;
        }
        self.settle_store(&mut store, |_| false);
        true
    }

    /// The messages changed: those beyond the limit go, and the rest is written down. `false`: the
    /// one that `is_new` names found no place, and was never here.
    fn settle_store(&self, store: &mut Store, is_new: impl Fn(&Kept) -> bool) -> bool {
        let mut gone = make_room(&mut store.messages);
        let all = gone.len();
        gone.retain(|kept| !is_new(kept));
        let has_place = gone.len() == all;
        #[cfg(feature = "lock-messages")]
        store.seal.note_past(gone.iter(), now_ms());
        store.revision += 1;
        self.write(store);
        has_place
    }

    /// Changes the names of commands for `account`, and writes them down if that changed any. A
    /// surface hears of it only where it would show others.
    fn update_commands(&self, account: &str, change: impl FnOnce(&mut Commands)) -> bool {
        let mut store = held(&self.store);
        let before = store.commands.clone();
        store.commands.only_of(account);
        change(&mut store.commands);
        if store.commands == before {
            return false;
        }
        if store.commands.all_shown() != before.all_shown() {
            store.revision += 1;
        }
        self.write(&mut store);
        true
    }

    /// What nobody said again for long, and what was another account's, is not kept.
    fn forget_commands(&self) {
        if let Some(account) = self.account() {
            self.update_commands(&account.account_id, |c| c.forget_old(now_ms()));
        }
    }

    fn write(&self, store: &mut Store) {
        let file = file_of(&self.paths);
        store.foreign = store.foreign && crate::files::put_aside(&file).is_err();
        let bytes = serde_json::to_vec(store).map_err(std::io::Error::from);
        let written = bytes.and_then(|b| match store.foreign {
            true => Err(std::io::ErrorKind::AlreadyExists.into()),
            false => crate::ipc::transport::write_private_file(&file, &b),
        });
        store.unwritten = written.is_err();
    }

    /// Whether the file has everything; what did not work is tried once more.
    fn is_written(&self) -> bool {
        let mut store = held(&self.store);
        if store.unwritten {
            self.write(&mut store);
        }
        !store.unwritten
    }

    fn account(&self) -> Option<Account> {
        crate::account::load(&self.paths)
    }

    // ---- For surfaces -----------------------------------------------------------------------

    pub fn list(&self, known: Option<u64>) -> Response {
        self.list_for(known, true)
    }

    /// `sealed`: the surface goes by what the service says a message may start (`conversation-10`
    /// 4.4). One that does not is not given what could start something there.
    pub fn list_for(&self, known: Option<u64>, sealed: bool) -> Response {
        self.forget_commands();
        let account = self.account();
        #[cfg(feature = "lock-messages")]
        if let (Some(seal), Some(account)) = (&self.seal, &account) {
            return self.list_sealed(seal, account, known, sealed);
        }
        let _ = sealed;
        let account = account.map(|a| a.account_id);
        let store = held(&self.store);
        let changed = known != Some(store.revision);
        let mine = |kept: &&Kept| Some(&kept.account) == account.as_ref();
        let all = || {
            let all = store.messages.iter().filter(mine);
            all.map(|kept| kept.view.clone()).collect()
        };
        Response::Talk(Box::new(TalkList {
            revision: store.revision,
            carried: *held(&self.carried),
            messages: changed.then(all),
            commands: changed.then(|| store.commands.shown(account.as_deref())),
            lines: None,
            own_logins: Vec::new(),
        }))
    }

    /// What a stream of `account` shows; `None` while another account is here.
    pub fn list_of(&self, account: &str, known: Option<u64>) -> Option<TalkList> {
        if self.account()?.account_id != account {
            return None;
        }
        match self.list(known) {
            Response::Talk(list) => {
                #[cfg(feature = "lock-messages")]
                let list = self.for_a_phone(list);
                Some(*list)
            }
            _ => None,
        }
    }

    #[cfg(test)]
    pub(crate) fn send(&self, team: &str, to: Option<&str>, text: &str) -> Response {
        self.send_to(team, to, None, text)
    }

    /// Writes to `to`, whom the surface showed under the login `seen`, or to everybody in the team.
    pub fn send_to(
        &self,
        team: &str,
        to: Option<&str>,
        seen: Option<&str>,
        text: &str,
    ) -> Response {
        match self.write_to(None, team, (to, seen), text, None) {
            Ok(()) => Response::Saved,
            Err(NotWritten::Refused(code)) => refusal(code),
            // Only what comes from a phone.
            Err(_) => refusal("internal"),
        }
    }

    /// The same for one of the owner's paired phones, on a stream of `account`.
    pub fn send_from(
        &self,
        account: &str,
        team: &str,
        to: Option<&str>,
        text: &str,
        phone: &FromPhone<'_>,
    ) -> Result<(), NotWritten> {
        // Its names are the ones that the service gave it.
        self.write_to(Some(account), team, (to, None), text, Some(phone))
    }

    fn write_to(
        &self,
        of: Option<&str>,
        team: &str,
        (to, _seen): (Option<&str>, Option<&str>),
        text: &str,
        phone: Option<&FromPhone<'_>>,
    ) -> Result<(), NotWritten> {
        let refused = |code| Err(NotWritten::Refused(code));
        let text = shown_text(text).trim().to_owned();
        if text.is_empty() {
            return refused("empty_message");
        }
        if text.len() > LONGEST_TALK {
            return refused("message_too_long");
        }
        let Some(account) = self.account() else {
            return refused("not_logged_in");
        };
        if of.is_some_and(|of| of != account.account_id) {
            return Err(NotWritten::NotAllowed);
        }
        if !is_id(team, "") || !to.is_none_or(|to| is_id(to, "") && to != account.account_id) {
            return refused("member_not_found");
        }
        if *held(&self.carried) == Some(false) {
            return refused("server_too_old");
        }
        #[cfg(feature = "lock-messages")]
        if let (Some(seal), Some(to)) = (&self.seal, to) {
            let may = self.may_write_to(seal, &account, to, _seen);
            may.map_err(NotWritten::Refused)?;
        }
        #[cfg(feature = "lock-messages")]
        if self.has_too_many_readers(&account, team, to) {
            return refused("too_many_computers");
        }
        let view = TalkView {
            id: phone.map_or_else(|| crate::conversation::new_id("msg"), |p| p.id.to_owned()),
            team: team.to_owned(),
            room: to.unwrap_or(team).to_owned(),
            login: account.login,
            mine: true,
            text,
            at_ms: now_ms(),
            unread: false,
            state: TalkState::Sending,
            waits_for: Vec::new(),
            written_on: phone.map(|p| p.device.to_owned()),
            account: None,
            locked: None,
            may_run: None,
            left: Vec::new(),
            sign: None,
            tries_until_ms: None,
        };
        let id = view.id.clone();
        let mut taken = Ok(());
        let is_new = self.update(|all| {
            if let Some(phone) = phone {
                let mine = |k: &&Kept| k.view.mine && k.account == account.account_id;
                if let Some(same) = all.iter().filter(mine).find(|k| k.view.id == view.id) {
                    let of = |v: &TalkView| (v.team.clone(), v.room.clone(), v.text.clone());
                    if of(&same.view) != of(&view) {
                        taken = Err(NotWritten::Taken);
                    }
                    return false;
                }
                if !(phone.may)() {
                    taken = Err(NotWritten::NotAllowed);
                    return false;
                }
                if !self.takes_one_more(view.at_ms) {
                    taken = Err(NotWritten::TooMany);
                    return false;
                }
            }
            #[allow(unused_mut, reason = "only what locks messages changes it")]
            let mut kept = Kept::new(account.account_id.clone(), view);
            #[cfg(feature = "lock-messages")]
            if to.is_some() {
                kept.lock.set_seen(_seen);
            }
            all.push(kept);
            true
        });
        if is_new {
            self.carry_these(|kept| kept.view.id == id, None, 1);
        }
        taken
    }

    /// Whether one more may come from a phone now, and notes it.
    fn takes_one_more(&self, now: i64) -> bool {
        let mut last = held(&self.from_phones);
        // A clock that was set back does not lock anybody out.
        last.retain(|at| (0..MINUTE_MS).contains(&(now - at)));
        let fits = last.len() < FROM_PHONES;
        if fits {
            last.push_back(now);
        }
        fits
    }

    /// Members of a team as the server gives them, for a surface: under the logins of the list of
    /// known computers, where there is one (`conversation-10` N-11).
    pub(crate) fn name_members(&self, _members: &mut Value) {
        #[cfg(feature = "lock-messages")]
        if let Some(seal) = &self.seal {
            self.name_by_list(seal, _members);
        }
    }

    /// Whether a login that goes to the server says there whom a person here means by it.
    pub(crate) fn is_one_person(&self, _login: &str) -> bool {
        #[cfg(feature = "lock-messages")]
        if let Some(seal) = &self.seal {
            return self.names_one(seal, _login);
        }
        true
    }

    /// The logins that the person with `login` has or had here, and that one.
    pub(crate) fn logins_of(&self, login: &str) -> Vec<String> {
        #[allow(unused_mut, reason = "only what locks messages changes it")]
        let mut all = vec![login.to_owned()];
        #[cfg(feature = "lock-messages")]
        if let Some(seal) = &self.seal {
            all.extend(self.logins_like(seal, login));
        }
        all
    }

    /// Another account may be here now: what a surface has is not to be shown as this one's.
    pub fn account_changed(&self) {
        held(&self.store).revision += 1;
    }

    /// Takes the names of all team commands that teammates may see from now on, and of all that
    /// this person has.
    pub fn show_commands(&self, names: Vec<String>, all: Vec<String>) -> Response {
        if !are_command_names(&names) || !are_command_names(&all) {
            return refusal("invalid_command_name");
        }
        let Some(account) = self.account().map(|a| a.account_id) else {
            return refusal("not_logged_in");
        };
        let mut tells = false;
        self.update_commands(&account, |c| {
            let before = c.own(&account).map(<[String]>::to_vec);
            c.show(&account, names, all);
            // What only its owner may know changed for nobody else.
            tells = c.own(&account) != before.as_deref();
        });
        if tells {
            self.tell_commands(None);
        }
        Response::Saved
    }

    /// All team commands of the person of `account`, for their own phone; none while another
    /// account is here.
    pub fn own_commands(&self, account: &str) -> Vec<String> {
        match self.account().is_some_and(|a| a.account_id == account) {
            true => held(&self.store).commands.mine(account),
            false => Vec::new(),
        }
    }

    pub fn read(&self, room: &str) -> Response {
        let account = self.account().map(|a| a.account_id);
        self.update(|all| {
            let of_room =
                |k: &&mut Kept| k.view.room == room && Some(&k.account) == account.as_ref();
            let unread = all.iter_mut().filter(of_room).filter(|k| k.view.unread);
            unread.map(|kept| self.was_read(kept)).count() > 0
        });
        Response::Saved
    }

    /// These messages of a room were read on a phone, on a stream of `account`: each by its id and
    /// who wrote it, for an id is its writer's.
    pub fn read_these(&self, account: &str, room: &str, these: &[(String, String)]) {
        if self.account().is_none_or(|a| a.account_id != account) {
            return;
        }
        self.update(|all| {
            let of_room = |k: &&mut Kept| k.view.room == room && k.account == account;
            let named = |v: &TalkView| these.iter().any(|(id, by)| *id == v.id && *by == v.login);
            let unread = all.iter_mut().filter(of_room).filter(|k| k.view.unread);
            let unread = unread.filter(|k| named(&k.view));
            unread.map(|kept| self.was_read(kept)).count() > 0
        });
    }

    fn was_read(&self, kept: &mut Kept) {
        kept.view.unread = false;
        #[cfg(feature = "lock-messages")]
        kept.lock
            .was_read(self.seal.as_ref().is_some_and(sealed::Sealing::tells_read));
    }

    // ---- To the relay -----------------------------------------------------------------------

    /// Sends the first `most` that `which` names: to `only` one account, or to all that still
    /// wait.
    fn carry_these(&self, which: impl Fn(&Kept) -> bool, only: Option<&str>, most: usize) {
        let Some(account) = self.account().map(|a| a.account_id) else {
            return;
        };
        // Not before the relay said that it can: an older one answers with an error only.
        if *held(&self.carried) != Some(true) {
            return;
        }
        #[cfg(feature = "lock-messages")]
        if let Some(seal) = &self.seal {
            return self.carry_sealed(seal, which, only, most);
        }
        let now = now_ms();
        let these: Vec<Kept> = {
            let mut store = held(&self.store);
            let mine = |k: &&mut Kept| k.view.mine && k.account == account;
            let these = store.messages.iter_mut().filter(mine);
            let these = these.filter(|k| which(k)).take(most);
            let tried = these.map(|kept| {
                kept.tried_ms = now;
                kept.tries = kept.tries.saturating_add(1);
                kept.clone()
            });
            tried.collect()
        };
        for kept in these {
            if !(self.carry)(&account, &envelope(&kept.view, only)) {
                return;
            }
        }
    }

    /// Tells `to`, or every teammate, which commands this computer shows, if it ever showed any.
    fn tell_commands(&self, to: Option<&str>) {
        let Some(account) = self.account().map(|a| a.account_id) else {
            return;
        };
        if !*held(&self.carries_names) {
            return;
        }
        // Held until it went out: of two changes at once the later one must arrive last.
        let store = held(&self.store);
        let Some(names) = store.commands.own(&account) else {
            return;
        };
        let body = serde_json::to_value(TalkCommandsBody {
            names: names.to_vec(),
            to: to.map(str::to_owned),
        });
        let (id, body) = (crate::conversation::new_id("msg"), body.unwrap_or_default());
        let names = from_here(Kind::TalkCommands, id, None, now_ms(), body);
        (self.carry)(&account, &names);
    }

    /// `account`, or everybody that is waited for, may have a computer on now: what waits for
    /// them goes, as much as may go at once, and the rest at the next turns.
    fn try_again(&self, account: Option<&str>) {
        let meant = |waiting: &String| account.is_none_or(|a| a == waiting);
        let now = now_ms();
        for kept in &mut held(&self.store).messages {
            let there = kept.view.waits_for.iter().filter(|a| meant(a));
            let there: Vec<String> = there.cloned().collect();
            if !there.is_empty() {
                // They get it from the server. It goes again only if nobody says so in a while.
                if account.is_some() && there.iter().all(|a| kept.waits_there(a)) {
                    kept.tried_ms = now;
                }
                kept.may_be_there.extend(there);
                kept.tries = 0;
            }
        }
        let theirs = |k: &Kept| {
            let mut all = k.view.waits_for.iter().filter(|a| meant(a));
            account.is_none() || all.any(|a| !k.waits_there(a))
        };
        self.carry_these(|k| waits(k) && theirs(k), account, AT_ONCE);
    }

    /// A link stands, and the relay named what it can do.
    pub fn linked(&self, features: &[String]) {
        let named = |feature: &str| features.iter().any(|f| f == feature);
        *held(&self.carried) = Some(named(TALK));
        *held(&self.confirmed) = named(TALK_KEPT);
        *held(&self.carries_names) = named(TALK_COMMANDS);
        #[cfg(feature = "lock-messages")]
        if let Some(seal) = &self.seal {
            seal.linked(features);
            let mut store = held(&self.store);
            store.messages.iter_mut().for_each(|k| k.lock.forget_ways());
        }
        self.try_again(None);
        self.tell_commands(None);
    }

    /// Now and then while linked: what got lost goes again, and what waited too long ends.
    pub fn turn(&self) {
        let now = now_ms();
        self.update(|all| {
            let late = |k: &&mut Kept| waits(k) && now - k.view.at_ms > WAITS_MS;
            let late = all.iter_mut().filter(late);
            late.map(|k| k.view.state = TalkState::GivenUp).count() > 0
        });
        #[cfg(feature = "lock-messages")]
        self.forget_lines();
        let unanswered = |k: &Kept| k.view.state == TalkState::Sending;
        self.carry_these(|k| unanswered(k) && k.is_due(now), None, AT_ONCE);
        self.carry_these(|k| !unanswered(k) && k.is_due(now), None, AT_A_TURN);
        #[cfg(feature = "lock-messages")]
        {
            self.take_new_ways();
            self.ask_for_held(true);
            self.tell_read();
        }
        self.forget_commands();
        if std::mem::take(&mut *held(&self.names_again)) {
            self.tell_commands(None);
        }
    }

    // ---- From the relay ---------------------------------------------------------------------

    /// Whether this envelope was for here.
    pub fn on_envelope(&self, e: &Envelope) -> bool {
        match e.kind {
            #[cfg(feature = "lock-messages")]
            Kind::Talk if self.seal.is_some() => {
                let seal = self.seal.as_ref();
                if let Some(login) = seal.and_then(|seal| self.takes_unlocked(seal, e)) {
                    self.on_talk(e, Some(login));
                }
            }
            Kind::Talk => self.on_talk(e, None),
            #[cfg(feature = "lock-messages")]
            Kind::SealedTalk => self.on_sealed(e),
            #[cfg(feature = "lock-messages")]
            Kind::SealedNote => return self.on_note(e),
            Kind::TalkCommands => self.on_commands(e),
            Kind::Present if e.sender_account_id.as_deref() == Some(RELAY_ACCOUNT) => {
                if let Ok(body) = serde_json::from_value::<PresentBody>(e.body.clone()) {
                    self.try_again(Some(&body.account));
                    self.tell_commands(Some(&body.account));
                }
            }
            Kind::Present => {}
            Kind::Receipt | Kind::Error if e.request_id.is_none() => return self.on_reply(e),
            _ => return false,
        }
        true
    }

    /// `login`: who wrote it, where this computer knows that better than the relay.
    fn on_talk(&self, e: &Envelope, login: Option<String>) {
        let (Some(me), Some(from), Some(team)) = (self.account(), &e.sender_account_id, &e.team_id)
        else {
            return;
        };
        let Ok(body) = serde_json::from_value::<TalkBody>(e.body.clone()) else {
            return;
        };
        let mine = *from == me.account_id;
        let room = match (body.to_all, mine) {
            (true, _) => Some(team),
            (false, false) => Some(from),
            // Written on another computer of this account.
            (false, true) => body.to.first(),
        };
        let Some(room) = room.filter(|room| is_id(room, "")) else {
            return;
        };
        let text = shown_text(&body.text).trim().to_owned();
        let names = is_id(&e.message_id, "msg_") && is_id(team, "") && is_id(from, "");
        if !names || text.is_empty() || body.text.len() > LONGEST_TALK {
            return;
        }
        let word = kept_receipt(&e.message_id, team, from);
        let now = now_ms();
        let view = TalkView {
            id: e.message_id.clone(),
            team: team.clone(),
            room: room.clone(),
            login: login.unwrap_or_else(|| said_login(body.from)),
            mine,
            text,
            // Another computer's clock may be ahead.
            at_ms: ms_of_iso8601(&e.sent_at).map_or(now, |at| at.min(now)),
            unread: !mine,
            state: TalkState::Sent,
            waits_for: Vec::new(),
            written_on: None,
            account: None,
            locked: None,
            may_run: None,
            left: Vec::new(),
            sign: None,
            tries_until_ms: None,
        };
        // The same id of somebody else is another message, and not a way to hide this one.
        let (id, login) = (view.id.clone(), view.login.clone());
        let same =
            |k: &Kept| k.account == me.account_id && (&k.view.id, &k.view.login) == (&id, &login);
        self.update(|all| {
            if all.iter().any(same) {
                return false;
            }
            #[allow(unused_mut, reason = "only what locks messages changes it")]
            let mut kept = Kept::new(me.account_id.clone(), view);
            #[cfg(feature = "lock-messages")]
            if self.seal.is_some() {
                kept.view.locked = Some(false);
                if mine {
                    kept.lock.set_elsewhere();
                }
            }
            insert(all, kept);
            true
        });
        // Also for one that was here already: the word on it may have got lost. Not for one that
        // found no place (S-7).
        let is_here = || held(&self.store).messages.iter().any(same);
        if !mine && *held(&self.confirmed) && self.is_written() && is_here() {
            (self.carry)(&me.account_id, &word);
        }
    }

    /// What a teammate's computer shows takes the place of what it showed before.
    fn on_commands(&self, e: &Envelope) {
        let (Some(me), Some(from), Some(device)) =
            (self.account(), &e.sender_account_id, &e.sender_device_id)
        else {
            return;
        };
        let teammate = is_id(from, "acc_") && *from != me.account_id && from != RELAY_ACCOUNT;
        let Ok(body) = serde_json::from_value::<TalkCommandsBody>(e.body.clone()) else {
            return;
        };
        if !teammate || !is_id(device, "dev_") || !are_command_names(&body.names) {
            return;
        }
        let word = Word {
            account: from.clone(),
            device: device.clone(),
            names: body.names,
            heard_ms: now_ms(),
        };
        self.update_commands(&me.account_id, |c| c.hear(&me.account_id, word));
    }

    /// The relay's word on a message of this computer; `false` if it is about something else.
    fn on_reply(&self, e: &Envelope) -> bool {
        let Some(id) = e.in_reply_to.as_deref().filter(|id| is_id(id, "msg_")) else {
            return false;
        };
        if e.sender_account_id.as_deref() != Some(RELAY_ACCOUNT) {
            return false;
        }
        let known = |k: &&mut Kept| k.view.mine && k.view.id == id;
        if e.kind == Kind::Error {
            let is_code = |v: &Value| serde_json::from_value::<ErrorCode>(v.clone()).is_ok();
            let code = Some(&e.body["code"]).filter(|v| is_code(v));
            let code = code.and_then(Value::as_str);
            let code = code.unwrap_or("failed");
            // Too many at once: it goes at a later turn.
            let later = code == "limit_exceeded" || code == "internal";
            let is_message = self.update(|all| {
                let kept = all.iter_mut().find(known);
                kept.is_some_and(|kept| {
                    if !later {
                        kept.view.state = TalkState::Refused(code.into());
                        kept.view.waits_for.clear();
                    }
                    true
                })
            });
            // Then it is about the names, or at worst they go once more for nothing.
            if later && !is_message {
                *held(&self.names_again) = true;
            }
            return is_message;
        }
        let Ok(body) = serde_json::from_value::<ReceiptBody>(e.body.clone()) else {
            return false;
        };
        self.update(|all| {
            let Some(kept) = all.iter_mut().find(known) else {
                return false;
            };
            #[cfg(feature = "lock-messages")]
            if sealed::on_receipt(kept, &body, now_ms()) {
                return true;
            }
            let first = kept.view.state == TalkState::Sending;
            if first && body.state == STATE_KEPT {
                // Who else is to get it, only the relay's own answer says.
                return true;
            }
            let waits = &mut kept.view.waits_for;
            if first {
                *waits = [&body.missing[..], &body.on_the_way].concat();
                kept.tries = 1;
            }
            let done: BTreeSet<&String> = body.reached.iter().chain(&body.gone).collect();
            waits.retain(|account| !done.contains(account) && is_id(account, ""));
            let there = &mut kept.may_be_there;
            there.extend(body.on_the_way);
            there.retain(|account| waits.contains(account) && !body.missing.contains(account));
            kept.view.state = TalkState::Sent;
            true
        })
    }
}

/// One that waited for this computer stands where it was written. Its time came in whole seconds:
/// within the same one it stands last, or an answer would precede its question.
fn insert(all: &mut Vec<Kept>, kept: Kept) {
    let second = |ms: i64| ms.div_euclid(1000);
    let at = all.partition_point(|k| second(k.view.at_ms) <= second(kept.view.at_ms));
    all.insert(at, kept);
}

/// Takes out what is beyond the limit, for each account of this computer by itself (S-7): the oldest
/// message of whoever wrote most, so that nobody's many messages take the place of another one's.
/// What still waits for a reader is not counted and stays.
fn make_room(all: &mut Vec<Kept>) -> Vec<Kept> {
    // By account, then by who wrote it; `None` is the person here, whatever their login was.
    let mut accounts: BTreeMap<&str, BTreeMap<Option<&str>, VecDeque<usize>>> = BTreeMap::new();
    for (at, kept) in all.iter().enumerate().filter(|(_, k)| !waits(k)) {
        let by = (!kept.view.mine).then_some(kept.view.login.as_str());
        let its = accounts.entry(&kept.account).or_default();
        its.entry(by).or_default().push_back(at);
    }
    let mut gone = BTreeSet::new();
    for mut by in accounts.into_values() {
        let kept: usize = by.values().map(VecDeque::len).sum();
        for _ in KEPT..kept {
            let most = by.values_mut();
            // Of two with as many, whose oldest one is older.
            let most = most.max_by_key(|its| (its.len(), std::cmp::Reverse(its.front().copied())));
            gone.extend(most.and_then(VecDeque::pop_front));
        }
    }
    if gone.is_empty() {
        return Vec::new();
    }
    let of = std::mem::take(all).into_iter().enumerate();
    let (out, left): (Vec<_>, Vec<_>) = of.partition(|(at, _)| gone.contains(at));
    *all = left.into_iter().map(|(_, kept)| kept).collect();
    out.into_iter().map(|(_, kept)| kept).collect()
}

/// The login that the relay says of a writer.
fn said_login(from: Option<weavr_protocol::From>) -> String {
    shown_text(&from.map(|f| f.login).unwrap_or_default())
}

/// Whether somebody is still to get it.
fn waits(kept: &Kept) -> bool {
    match kept.view.state {
        TalkState::Sending => true,
        TalkState::Sent => !kept.view.waits_for.is_empty(),
        _ => false,
    }
}

fn envelope(view: &TalkView, only: Option<&str>) -> Envelope {
    let to_all = view.room == view.team;
    let to = match (only, view.waits_for.as_slice()) {
        (Some(only), _) => vec![only.to_owned()],
        (None, []) if to_all => Vec::new(),
        (None, []) => vec![view.room.clone()],
        (None, waiting) => waiting.to_vec(),
    };
    let body = serde_json::to_value(TalkBody {
        text: view.text.clone(),
        to_all,
        to,
        from: None,
    });
    let (id, body) = (view.id.clone(), body.unwrap_or_default());
    from_here(Kind::Talk, id, Some(&view.team), view.at_ms, body)
}

/// This computer's word that it has the message `id`, which `author` wrote.
fn kept_receipt(id: &str, team: &str, author: &str) -> Envelope {
    let body = serde_json::to_value(ReceiptBody {
        message_id: id.to_owned(),
        state: STATE_KEPT.into(),
        author: Some(author.to_owned()),
        ..ReceiptBody::default()
    });
    let (own, body) = (crate::conversation::new_id("msg"), body.unwrap_or_default());
    let mut receipt = from_here(Kind::Receipt, own, Some(team), now_ms(), body);
    receipt.in_reply_to = Some(id.to_owned());
    receipt
}

fn from_here(
    kind: Kind,
    message_id: String,
    team: Option<&str>,
    at_ms: i64,
    body: Value,
) -> Envelope {
    Envelope {
        version: weavr_protocol::VERSION,
        kind,
        message_id,
        conversation_id: None,
        request_id: None,
        grant_id: None,
        in_reply_to: None,
        team_id: team.map(str::to_owned),
        sender_device_id: None,
        sender_account_id: None,
        target_session_id: None,
        sent_at: iso8601_utc(at_ms),
        body,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::sync::Arc;

    use serde_json::json;

    use super::*;

    struct Desk {
        talk: Talk,
        sent: Arc<Mutex<Vec<Envelope>>>,
        dir: tempfile::TempDir,
    }

    fn desk(login: &str) -> Desk {
        let dir = tempfile::tempdir().unwrap();
        log_in(&dir, login);
        let sent = Arc::new(Mutex::new(Vec::new()));
        let talk = open(&dir, &sent);
        talk.linked(&named(&[TALK, TALK_KEPT]));
        Desk { talk, sent, dir }
    }

    fn named(features: &[&str]) -> Vec<String> {
        features.iter().map(|&f| f.to_owned()).collect()
    }

    fn log_in(dir: &tempfile::TempDir, login: &str) {
        let account = json!({"server": "http://x", "account_id": format!("acc_{login}"), "login": login,
            "device_id": "dev_1", "device_name": "pc"});
        std::fs::write(dir.path().join("account.json"), account.to_string()).unwrap();
    }

    fn open(dir: &tempfile::TempDir, sent: &Arc<Mutex<Vec<Envelope>>>) -> Talk {
        let paths = StatePaths::at(dir.path());
        let (sent, here) = (Arc::clone(sent), paths.clone());
        let carry = move |account: &str, e: &Envelope| {
            assert_eq!(account, crate::account::load(&here).unwrap().account_id);
            held(&sent).push(e.clone());
            true
        };
        Talk::new(paths, Box::new(carry))
    }

    impl Desk {
        fn sent(&self) -> Vec<Envelope> {
            std::mem::take(&mut *held(&self.sent))
        }

        fn views(&self) -> Vec<TalkView> {
            match self.talk.list(None) {
                Response::Talk(list) => list.messages.unwrap(),
                other => panic!("{other:?}"),
            }
        }

        fn receipt(&self, id: &str, reached: &[&str], missing: &[&str]) {
            self.told(id, "sent", json!({"reached": reached, "missing": missing}));
        }

        /// The relay's receipt with `state` and with what `body` has beside it.
        fn told(&self, id: &str, state: &str, mut body: Value) {
            body["message_id"] = json!(id);
            body["state"] = json!(state);
            let mut e = weavr_protocol::from_relay(Kind::Receipt, "msg_r".into(), "x".into(), body);
            e.in_reply_to = Some(id.to_owned());
            assert!(self.talk.on_envelope(&e));
        }

        fn hears(&self, from: &str, id: &str, body: Value) {
            self.hears_at("2026-12-25T09:15:00Z", from, id, body);
        }

        fn hears_at(&self, at: &str, from: &str, id: &str, body: Value) {
            let body = json!({"from": {"login": from, "device": "pc"}, "text": body["text"], "to_all": body["to_all"],
                "to": body.get("to").cloned().unwrap_or(json!([]))});
            let mut e = weavr_protocol::from_relay(Kind::Talk, id.into(), at.into(), body);
            weavr_protocol::stamp_sender(&mut e, &format!("acc_{from}"), "dev_9");
            e.team_id = Some("team_1".into());
            self.talk.on_envelope(&e);
        }
    }

    fn present(account: &str) -> Envelope {
        let body = json!({"account": account});
        weavr_protocol::from_relay(Kind::Present, "msg_p".into(), "x".into(), body)
    }

    #[test]
    fn what_nobody_took_waits_and_goes_when_its_reader_is_back() {
        let d = desk("elif");
        assert_eq!(
            d.talk.send("team_1", None, " hello \u{1b}[2J"),
            Response::Saved
        );
        let first = d.sent().remove(0);
        assert_eq!(first.body, json!({"text": "hello [2J", "to_all": true}));
        assert_eq!(d.views()[0].state, TalkState::Sending);
        d.receipt(&first.message_id, &["acc_can"], &["acc_deniz"]);
        let view = d.views().remove(0);
        assert_eq!(
            (view.state, view.waits_for),
            (TalkState::Sent, vec!["acc_deniz".to_owned()])
        );
        // Somebody else is back.
        d.talk.on_envelope(&present("acc_can"));
        assert!(d.sent().is_empty());
        d.talk.on_envelope(&present("acc_deniz"));
        let again = d.sent().remove(0);
        assert_eq!(
            (&again.message_id, &again.sent_at),
            (&first.message_id, &first.sent_at)
        );
        assert_eq!(
            again.body,
            json!({"text": "hello [2J", "to_all": true, "to": ["acc_deniz"]})
        );
        d.receipt(&first.message_id, &["acc_deniz"], &[]);
        assert!(d.views()[0].waits_for.is_empty());
        d.talk.on_envelope(&present("acc_deniz"));
        assert!(d.sent().is_empty(), "it has it");
    }

    #[test]
    fn it_waits_for_a_link_and_over_a_restart() {
        let d = desk("elif");
        *held(&d.talk.carried) = None;
        assert_eq!(
            d.talk.send("team_1", Some("acc_deniz"), "later"),
            Response::Saved
        );
        assert!(d.sent().is_empty());
        let again = open(&d.dir, &d.sent);
        again.linked(&named(&[TALK]));
        let sent = d.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(
            sent[0].body,
            json!({"text": "later", "to_all": false, "to": ["acc_deniz"]})
        );
        again.turn();
        assert!(d.sent().is_empty(), "the relay still has time to answer");
    }

    const PHONES: &str = "msg_0102030405060708090a0b0c0d0e0f10";

    fn from_phone<'a>(id: &'a str, may: &'a dyn Fn() -> bool) -> FromPhone<'a> {
        FromPhone {
            id,
            device: "Weavr app on Pixel 8",
            may,
        }
    }

    /// `conversation-9` M-6, AC-5: whatever broke, the phone may send it once more.
    #[test]
    fn what_a_phone_sends_again_is_one_message() {
        let d = desk("elif");
        let yes = || true;
        let sends = |id: &str, to: Option<&str>, text: &str| {
            let phone = from_phone(id, &yes);
            d.talk.send_from("acc_elif", "team_1", to, text, &phone)
        };
        for _ in 0..3 {
            assert_eq!(sends(PHONES, None, " I look at it. "), Ok(()));
        }
        let sent = d.sent();
        assert_eq!(sent.len(), 1, "it went once");
        assert_eq!(sent[0].message_id, PHONES);
        // M-7: nobody else hears where it was written.
        assert!(!serde_json::to_string(&sent[0]).unwrap().contains("Pixel"));
        let view = d.views().remove(0);
        assert_eq!(view.written_on.as_deref(), Some("Weavr app on Pixel 8"));
        assert!(view.mine && !view.unread);
        // The same id is no way to change a message, nor to send it elsewhere.
        for (to, text) in [(None, "I do not."), (Some("acc_can"), "I look at it.")] {
            assert_eq!(sends(PHONES, to, text), Err(NotWritten::Taken));
        }
        assert_eq!(d.views().len(), 1);
        // One that a teammate gave their message is not this one.
        let theirs = "msg_1112131415161718191a1b1c1d1e1f20";
        d.hears("can", theirs, json!({"text": "hello", "to_all": true}));
        assert_eq!(sends(theirs, None, "hello"), Ok(()));
        assert_eq!(d.views().len(), 3);
        // Also after a restart, and on the owner's other computer that got it meanwhile.
        d.sent();
        let again = open(&d.dir, &d.sent);
        let phone = from_phone(PHONES, &yes);
        let text = "I look at it.";
        let sent_again = again.send_from("acc_elif", "team_1", None, text, &phone);
        assert_eq!((sent_again, d.sent().len()), (Ok(()), 0));
        let other = desk("elif");
        other.hears("elif", PHONES, json!({"text": text, "to_all": true}));
        let sent_there = other
            .talk
            .send_from("acc_elif", "team_1", None, text, &phone);
        assert_eq!((sent_there, other.sent().len()), (Ok(()), 0));
    }

    /// AC-7: the limit and one above it; what is there already takes no place.
    #[test]
    fn ten_messages_a_minute_come_from_phones() {
        let d = desk("elif");
        let yes = || true;
        let sends = |n: usize| {
            let id = format!("msg_{n:032x}");
            let phone = from_phone(&id, &yes);
            d.talk
                .send_from("acc_elif", "team_1", None, "hello", &phone)
        };
        for n in 0..FROM_PHONES {
            assert_eq!(sends(n), Ok(()));
            assert_eq!(sends(0), Ok(()));
        }
        assert_eq!(sends(99), Err(NotWritten::TooMany));
        assert_eq!(d.views().len(), FROM_PHONES);
        assert_eq!(d.talk.send("team_1", None, "at the desk"), Response::Saved);
        for at in held(&d.talk.from_phones).iter_mut() {
            *at -= MINUTE_MS;
        }
        assert_eq!(sends(99), Ok(()));
    }

    /// WR-SEC-04: asked once more when it is written, and never for another account.
    #[test]
    fn a_phone_whose_switch_went_off_writes_nothing() {
        let d = desk("elif");
        let (yes, no) = (|| true, || false);
        let phone = from_phone(PHONES, &no);
        let send = |account: &str, phone| d.talk.send_from(account, "team_1", None, "hello", phone);
        assert_eq!(send("acc_elif", &phone), Err(NotWritten::NotAllowed));
        let phone = from_phone(PHONES, &yes);
        assert_eq!(send("acc_can", &phone), Err(NotWritten::NotAllowed));
        assert!(d.views().is_empty() && d.sent().is_empty());
        assert_eq!(d.talk.list_of("acc_can", None), None);
        assert!(d.talk.list_of("acc_elif", None).is_some());
    }

    /// AC-4: only what is named was read, in that room and by that account.
    #[test]
    fn a_phone_reads_the_messages_that_it_showed() {
        let d = desk("elif");
        let ids = [1, 2, 3].map(|n| format!("msg_{n}"));
        for (id, second) in ids.iter().zip([1, 2, 3]) {
            let at = format!("2026-12-25T09:15:0{second}Z");
            d.hears_at(&at, "can", id, json!({"text": "hello", "to_all": true}));
        }
        d.hears(
            "can",
            "msg_4",
            json!({"text": "only for you", "to_all": false}),
        );
        let unread = || d.views().iter().map(|v| v.unread).collect::<Vec<_>>();
        assert_eq!(unread(), [true; 4]);
        let by = |login: &str| [&ids[0], &ids[1]].map(|id| (id.clone(), login.to_owned()));
        d.talk.read_these("acc_can", "team_1", &by("can"));
        d.talk.read_these("acc_elif", "team_1", &by("deniz"));
        d.talk.read_these("acc_elif", "acc_can", &by("can"));
        assert_eq!(unread(), [true; 4], "no such message there");
        d.talk.read_these("acc_elif", "team_1", &by("can"));
        let left = d.views().into_iter().filter(|v| v.unread).map(|v| v.id);
        assert_eq!(left.collect::<Vec<_>>(), ["msg_4", "msg_3"]);
    }

    /// Between computers a time has no parts of a second.
    #[test]
    fn a_quick_answer_stands_below_what_it_answers() {
        let d = desk("deniz");
        d.talk.send("team_1", None, "Could you look?");
        let asked = d.views().remove(0).at_ms;
        d.talk.update(|all| {
            all[0].view.at_ms = asked - asked % 1000 + 900;
            true
        });
        let same_second = iso8601_utc(asked);
        d.hears_at(
            &same_second,
            "elif",
            "msg_9",
            json!({"text": "Yes", "to_all": true}),
        );
        let texts: Vec<_> = d.views().into_iter().map(|v| v.text).collect();
        assert_eq!(texts, ["Could you look?", "Yes"]);
    }

    #[test]
    fn a_message_is_there_once_in_its_room_and_unread_until_it_is_read() {
        let d = desk("deniz");
        let said = json!({"text": "look\u{202e} at this", "to_all": false, "to": ["acc_deniz"]});
        d.hears("elif", "msg_1", said.clone());
        d.hears("elif", "msg_1", said);
        d.hears("can", "msg_2", json!({"text": "hi all", "to_all": true}));
        let views = d.views();
        assert_eq!(views.len(), 2);
        let rooms: Vec<_> = views
            .iter()
            .map(|v| (v.room.as_str(), v.unread, v.mine))
            .collect();
        assert_eq!(rooms, [("acc_elif", true, false), ("team_1", true, false)]);
        assert_eq!(views[0].text, "look at this");
        d.talk.read("acc_elif");
        assert_eq!(
            d.views().iter().map(|v| v.unread).collect::<Vec<_>>(),
            [false, true]
        );
        // From this person's other computer.
        d.hears(
            "deniz",
            "msg_3",
            json!({"text": "on it", "to_all": false, "to": ["acc_elif"]}),
        );
        let last = d.views().remove(2);
        assert_eq!(
            (last.room.as_str(), last.mine, last.unread),
            ("acc_elif", true, false)
        );
    }

    #[test]
    fn another_account_on_this_computer_sees_nothing_of_it() {
        let d = desk("deniz");
        d.hears(
            "elif",
            "msg_1",
            json!({"text": "private", "to_all": false, "to": ["acc_deniz"]}),
        );
        assert_eq!(d.sent().len(), 1, "that it is here");
        assert!(d.talk.on_envelope(&word("acc_elif", "dev_e", &["review"])));
        let Response::Talk(before) = d.talk.list(None) else {
            panic!("no list");
        };
        log_in(&d.dir, "mert");
        assert!(d.views().is_empty());
        // `identity-2` AC-6: nor does a surface that has the messages of the one before.
        d.talk.account_changed();
        let Response::Talk(now) = d.talk.list(Some(before.revision)) else {
            panic!("no list");
        };
        assert_eq!(now.messages, Some(Vec::new()));
        assert_eq!(now.commands, Some(Vec::new()));
        d.talk.linked(&named(&[TALK]));
        assert!(d.sent().is_empty());
    }

    #[test]
    fn an_older_relay_is_not_sent_any() {
        let d = desk("elif");
        d.talk.linked(&[]);
        assert_eq!(
            d.talk.send("team_1", None, "hello"),
            refusal("server_too_old")
        );
        assert!(d.sent().is_empty() && d.views().is_empty());
    }

    #[test]
    fn what_the_relay_refuses_says_why_and_what_is_too_much_goes_later() {
        let d = desk("elif");
        let refuse = |id: &str, code: &str| {
            let body = json!({"code": code, "detail": "x"});
            let mut e = weavr_protocol::from_relay(Kind::Error, "msg_e".into(), "x".into(), body);
            e.in_reply_to = Some(id.to_owned());
            assert!(d.talk.on_envelope(&e));
        };
        d.talk.send("team_1", None, "one");
        refuse(&d.sent()[0].message_id, "limit_exceeded");
        assert_eq!(d.views()[0].state, TalkState::Sending);
        refuse(&d.views()[0].id, "not_available");
        assert_eq!(
            d.views()[0].state,
            TalkState::Refused("not_available".into())
        );
        d.talk.send("team_1", None, "And now?");
        let last = d.views().last().unwrap().id.clone();
        refuse(&last, "one\u{1b}[2Jtwo");
        assert_eq!(
            d.views().last().unwrap().state,
            TalkState::Refused("failed".into()),
            "a code this version does not know"
        );
        assert_eq!(d.talk.send("team_1", None, " \n"), refusal("empty_message"));
        let long = "x".repeat(LONGEST_TALK + 1);
        assert_eq!(
            d.talk.send("team_1", None, &long),
            refusal("message_too_long")
        );
    }

    /// A surface that has the newest does not get all of them again.
    #[test]
    fn only_a_change_brings_the_messages() {
        let d = desk("elif");
        let Response::Talk(first) = d.talk.list(None) else {
            panic!()
        };
        let Response::Talk(same) = d.talk.list(Some(first.revision)) else {
            panic!()
        };
        assert_eq!((same.messages, same.carried), (None, Some(true)));
        d.talk.send("team_1", None, "one");
        let Response::Talk(new) = d.talk.list(Some(first.revision)) else {
            panic!()
        };
        assert_eq!(new.messages.unwrap().len(), 1);
    }

    /// The time since the messages were last sent, as if it had passed.
    fn pass(d: &Desk, ms: i64) {
        d.talk.update(|all| {
            all.iter_mut().for_each(|k| k.tried_ms -= ms);
            true
        });
    }

    fn waits_for(d: &Desk) -> Vec<String> {
        d.views().remove(0).waits_for
    }

    /// #52: a computer that fell asleep is sent a message and never takes it.
    #[test]
    fn a_reader_is_waited_for_until_their_computer_has_it() {
        let d = desk("elif");
        d.talk.send("team_1", None, "hello");
        let id = d.sent()[0].message_id.clone();
        let on_the_way = json!({"on_the_way": ["acc_deniz"], "missing": ["acc_can"]});
        d.told(&id, "sent", on_the_way);
        assert_eq!(d.views()[0].state, TalkState::Sent);
        let mut both = waits_for(&d);
        both.sort();
        assert_eq!(both, ["acc_can", "acc_deniz"]);
        // It slept, and is back.
        d.talk.on_envelope(&present("acc_deniz"));
        assert_eq!(d.sent()[0].body["to"], json!(["acc_deniz"]));
        d.told(&id, "sent", json!({"on_the_way": ["acc_deniz"]}));
        d.told(&id, STATE_KEPT, json!({"reached": ["acc_deniz"]}));
        assert_eq!(waits_for(&d), ["acc_can"]);
        d.talk.on_envelope(&present("acc_deniz"));
        assert!(d.sent().is_empty(), "it has it");
    }

    #[test]
    fn a_readers_word_before_the_relays_takes_nobody_else_off_the_list() {
        let d = desk("elif");
        d.talk.send("team_1", None, "hello");
        let id = d.sent()[0].message_id.clone();
        d.told(&id, STATE_KEPT, json!({"reached": ["acc_deniz"]}));
        assert_eq!(d.views()[0].state, TalkState::Sending);
        d.told(
            &id,
            "sent",
            json!({"missing": ["acc_can"], "reached": ["acc_deniz"]}),
        );
        assert_eq!(waits_for(&d), ["acc_can"]);
    }

    /// The receipt of a reader who stays linked can get lost.
    #[test]
    fn what_nobody_confirms_goes_again_and_ever_more_seldom() {
        let d = desk("elif");
        d.talk.send("team_1", None, "hello");
        let id = d.sent()[0].message_id.clone();
        d.told(&id, "sent", json!({"on_the_way": ["acc_deniz"]}));
        d.talk.turn();
        assert!(d.sent().is_empty(), "it had no time yet");
        for pauses in [1, 2, 4, 8] {
            pass(&d, pauses * RESEND_AFTER_MS - 1000);
            d.talk.turn();
            assert!(d.sent().is_empty(), "not before {pauses}");
            pass(&d, 2000);
            d.talk.turn();
            assert_eq!(d.sent().len(), 1, "after {pauses}");
        }
        // The relay closed the link of a computer that sleeps: now its return is waited for.
        d.told(&id, "sent", json!({"missing": ["acc_deniz"]}));
        pass(&d, WAITS_MS / 2);
        d.talk.turn();
        assert!(d.sent().is_empty());
        assert_eq!(waits_for(&d), ["acc_deniz"]);
    }

    #[test]
    fn all_that_waited_for_somebody_goes_when_they_are_back_not_only_the_first() {
        let d = desk("elif");
        for i in 0..AT_ONCE + 5 {
            d.talk.send("team_1", Some("acc_deniz"), &format!("no {i}"));
        }
        for e in d.sent() {
            d.receipt(&e.message_id, &[], &["acc_deniz"]);
        }
        pass(&d, RESEND_AFTER_MS + 1000);
        d.talk.turn();
        assert!(d.sent().is_empty(), "nobody is there");
        d.talk.on_envelope(&present("acc_deniz"));
        let first = d.sent();
        assert_eq!(first.len(), AT_ONCE);
        for e in &first {
            d.receipt(&e.message_id, &["acc_deniz"], &[]);
        }
        d.talk.turn();
        assert_eq!(d.sent().len(), 5);
    }

    /// Above its limit the relay takes nothing, so what waited leaves room for what is written now.
    #[test]
    fn what_is_new_does_not_stand_behind_what_waited() {
        let d = desk("elif");
        for i in 0..2 * AT_ONCE {
            d.talk.send("team_1", Some("acc_deniz"), &format!("no {i}"));
        }
        for e in d.sent() {
            d.receipt(&e.message_id, &[], &["acc_deniz"]);
        }
        d.talk.on_envelope(&present("acc_deniz"));
        d.sent();
        d.talk.send("team_1", Some("acc_can"), "new");
        assert_eq!(d.sent().len(), 1, "the relay says nothing to it");
        pass(&d, RESEND_AFTER_MS + 1000);
        d.talk.turn();
        let sent = d.sent();
        assert_eq!(sent[0].body["text"], "new");
        assert!(sent.len() <= AT_ONCE / 2, "{}", sent.len());
    }

    #[test]
    fn whoever_left_the_team_is_not_waited_for() {
        let d = desk("elif");
        d.talk.send("team_1", None, "hello");
        let id = d.sent()[0].message_id.clone();
        d.receipt(&id, &[], &["acc_can", "acc_deniz"]);
        // An answer about one of them says nothing of the other.
        d.receipt(&id, &[], &["acc_can"]);
        assert_eq!(waits_for(&d), ["acc_can", "acc_deniz"]);
        d.told(
            &id,
            "sent",
            json!({"missing": ["acc_can"], "gone": ["acc_deniz"]}),
        );
        assert_eq!(waits_for(&d), ["acc_can"]);
    }

    /// Also when it comes again: the first word on it may have been lost.
    #[test]
    fn a_reader_says_that_it_has_a_message_each_time_it_comes() {
        let d = desk("deniz");
        let said = json!({"text": "look", "to_all": true});
        for _ in 0..2 {
            d.hears("elif", "msg_1", said.clone());
            let word = d.sent().remove(0);
            assert_eq!(
                (word.kind, word.in_reply_to.as_deref(), &word.body),
                (
                    Kind::Receipt,
                    Some("msg_1"),
                    &json!({"message_id": "msg_1", "state": "kept", "author": "acc_elif"})
                )
            );
        }
        assert_eq!(d.views().len(), 1);
        // Neither its own, from another computer, nor what cannot be read.
        d.hears("deniz", "msg_2", said.clone());
        d.hears("elif", "msg_3", json!({"text": "\u{1b}", "to_all": true}));
        assert!(d.sent().is_empty());
        // A relay from before it would not know what this is.
        d.talk.linked(&named(&[TALK]));
        d.hears("elif", "msg_4", said);
        assert!(d.sent().is_empty());
        assert_eq!(d.views().len(), 3);
    }

    #[test]
    fn a_message_that_could_not_be_written_down_is_not_confirmed() {
        let d = desk("deniz");
        let file = file_of(&StatePaths::at(d.dir.path()));
        std::fs::create_dir(&file).unwrap();
        let said = json!({"text": "look", "to_all": true});
        d.hears("elif", "msg_1", said.clone());
        assert!(d.sent().is_empty());
        std::fs::remove_dir(&file).unwrap();
        d.hears("elif", "msg_1", said);
        assert_eq!(d.sent().len(), 1);
        assert!(std::fs::read_to_string(&file).unwrap().contains("look"));
        assert_eq!(d.views().len(), 1);
    }

    impl Desk {
        fn shows(&self, names: &[&str]) {
            self.has(names, &[]);
        }

        /// The same with all that this person has.
        fn has(&self, names: &[&str], all: &[&str]) {
            let [names, all] = [names, all].map(|l| l.iter().map(|&n| n.to_owned()).collect());
            assert_eq!(self.talk.show_commands(names, all), Response::Saved);
        }

        /// The names that were sent, and to whom.
        fn told_names(&self) -> Vec<Value> {
            let sent = self.sent().into_iter();
            let words = sent.inspect(|e| {
                assert_eq!((e.kind, &e.team_id), (Kind::TalkCommands, &None));
                assert!(is_id(&e.message_id, "msg_"));
            });
            words.map(|e| e.body).collect()
        }

        /// The names teammates show, if they changed since `known`, and the revision now.
        fn commands(&self, known: Option<u64>) -> (Option<Vec<(String, String)>>, u64) {
            let Response::Talk(list) = self.talk.list(known) else {
                panic!()
            };
            assert_eq!(list.commands.is_some(), list.messages.is_some());
            let of_one = |s: weavr_client::ShownCommands| (s.account, s.names.join(" "));
            let all = list.commands.map(|c| c.into_iter().map(of_one).collect());
            (all, list.revision)
        }
    }

    /// What the computer `device` of `from` shows, as the relay passes it on.
    fn word(from: &str, device: &str, names: &[&str]) -> Envelope {
        let mut e = weavr_protocol::from_relay(
            Kind::TalkCommands,
            "msg_n".into(),
            "x".into(),
            json!({"names": names}),
        );
        weavr_protocol::stamp_sender(&mut e, from, device);
        e
    }

    fn shown(account: &str, names: &str) -> Option<Vec<(String, String)>> {
        Some(vec![(account.to_owned(), names.to_owned())])
    }

    /// `conversation-5` R-4, N-5, AC-7; and AC-5: nothing but the names is in it.
    #[test]
    fn names_go_with_a_link_with_a_change_and_to_somebody_who_is_back() {
        let d = desk("elif");
        d.talk.linked(&named(&[TALK, TALK_COMMANDS]));
        d.shows(&[]);
        d.talk.on_envelope(&present("acc_deniz"));
        assert_eq!(d.told_names(), Vec::<Value>::new(), "it never showed any");

        d.shows(&["ship", "review", "Review"]);
        assert_eq!(d.told_names(), [json!({"names": ["Review", "ship"]})]);
        d.shows(&["Review", "ship"]);
        assert_eq!(d.told_names(), Vec::<Value>::new(), "nothing changed");
        d.talk.linked(&named(&[TALK, TALK_COMMANDS]));
        assert_eq!(d.told_names(), [json!({"names": ["Review", "ship"]})]);

        // Deniz was away meanwhile.
        d.shows(&[]);
        assert_eq!(d.told_names(), [json!({"names": []})]);
        d.talk.on_envelope(&present("acc_deniz"));
        let to_deniz = json!({"names": [], "to": "acc_deniz"});
        assert_eq!(d.told_names(), [to_deniz]);
        let mut false_word = present("acc_deniz");
        weavr_protocol::stamp_sender(&mut false_word, "acc_mallory", "dev_m");
        d.talk.on_envelope(&false_word);
        assert_eq!(d.told_names(), Vec::<Value>::new());
    }

    /// `conversation-9` AC-11: whoever has the envelopes and the lists of a teammate finds no hidden
    /// name, whatever leads to a word: a change, a link, somebody who is back, a later turn.
    #[test]
    fn ac_11_a_hidden_name_leaves_for_nobody() {
        let d = desk("elif");
        d.talk.linked(&named(&[TALK, TALK_COMMANDS]));
        let hears = desk("deniz");
        let gets_all = |sent: Vec<Envelope>| {
            for mut e in sent {
                let whole = serde_json::to_string(&e).unwrap();
                assert!(!whole.contains("diary"), "{whole}");
                weavr_protocol::stamp_sender(&mut e, "acc_elif", "dev_1");
                hears.talk.on_envelope(&e);
            }
            hears.sent();
        };
        // Whoever shows none says nothing, and neither does a change of what is hidden.
        for all in [&["diary"][..], &["diary", "ship"], &["diary"]] {
            d.has(&[], all);
            assert_eq!(d.sent(), [], "{all:?}");
        }
        d.talk.linked(&named(&[TALK, TALK_COMMANDS]));
        d.talk.on_envelope(&present("acc_deniz"));
        assert_eq!(d.sent(), [], "it never showed any");

        d.has(&["review"], &["diary", "review"]);
        let sent = d.sent();
        assert_eq!(sent[0].body, json!({"names": ["review"]}));
        gets_all(sent);
        d.has(&["review"], &["diary", "review", "ship"]);
        assert_eq!(d.sent(), [], "only a hidden one changed");
        d.talk.linked(&named(&[TALK, TALK_COMMANDS]));
        d.talk.on_envelope(&present("acc_deniz"));
        gets_all(d.sent());
        let again = open(&d.dir, &d.sent);
        again.linked(&named(&[TALK, TALK_COMMANDS]));
        again.turn();
        gets_all(d.sent());
        let (theirs, _) = hears.commands(None);
        assert_eq!(theirs, shown("acc_elif", "review"));
        // A shown one that is hidden from now on is taken back.
        d.has(&[], &["diary", "review"]);
        let sent = d.sent();
        assert_eq!(sent[0].body, json!({"names": []}));
        gets_all(sent);
        assert_eq!(hears.commands(None).0, Some(Vec::new()));
        // Nor does this computer's own list, which any surface reads, name it.
        let listed = json!(d.talk.list(None)).to_string();
        assert!(!listed.contains("diary"), "{listed}");
    }

    /// `conversation-9` AC-11: all of them for their owner, each once, after a restart too, and
    /// none for another account.
    #[test]
    fn ac_11_an_owner_has_all_of_their_own() {
        let d = desk("elif");
        let mine = |talk: &Talk| talk.own_commands("acc_elif").join(" ");
        assert_eq!(mine(&d.talk), "");
        d.has(&["review", "Ship"], &["ship", "diary", "Review", "audit"]);
        assert_eq!(mine(&d.talk), "audit diary review Ship");
        assert_eq!(mine(&open(&d.dir, &d.sent)), "audit diary review Ship");
        // An app from before says only what it shows: that is what it knows of.
        d.shows(&["review"]);
        assert_eq!(mine(&d.talk), "review");
        d.has(&[], &["diary"]);
        assert_eq!(mine(&d.talk), "diary");
        assert!(d.talk.own_commands("acc_deniz").is_empty());

        log_in(&d.dir, "mert");
        assert!(d.talk.own_commands("acc_elif").is_empty());
        assert!(d.talk.own_commands("acc_mert").is_empty());
        d.talk.turn();
        let file = std::fs::read_to_string(file_of(&StatePaths::at(d.dir.path()))).unwrap();
        assert!(!file.contains("diary"), "{file}");
        log_in(&d.dir, "elif");
        assert_eq!(mine(&d.talk), "", "gone, not only out of sight");
    }

    /// `conversation-5` AC-8, R-1.
    #[test]
    fn a_relay_that_does_not_know_names_is_not_sent_any_and_a_later_one_is() {
        let d = desk("elif");
        d.shows(&["review"]);
        d.talk.on_envelope(&present("acc_deniz"));
        assert_eq!(d.told_names(), Vec::<Value>::new());
        // The app is closed, and the service starts again.
        let again = open(&d.dir, &d.sent);
        again.turn();
        assert_eq!(d.told_names(), Vec::<Value>::new(), "there is no link yet");
        again.linked(&named(&[TALK, TALK_COMMANDS]));
        assert_eq!(d.told_names(), [json!({"names": ["review"]})]);
    }

    #[test]
    fn names_that_nobody_could_read_are_refused_and_none_goes() {
        let d = desk("elif");
        d.talk.linked(&named(&[TALK, TALK_COMMANDS]));
        let many = vec!["review".to_owned(); weavr_protocol::MOST_COMMANDS + 1];
        for wrong in [vec!["ship".to_owned(), "code review".to_owned()], many] {
            for (names, all) in [(wrong.clone(), vec![]), (vec![], wrong)] {
                let said = d.talk.show_commands(names, all);
                assert_eq!(said, refusal("invalid_command_name"));
            }
        }
        // As many as may be, of each.
        let most = |of: &str| -> Vec<String> {
            let names = 0..weavr_protocol::MOST_COMMANDS;
            names.map(|n| format!("{of}-{n}")).collect()
        };
        assert_eq!(
            d.talk.show_commands(most("shown"), most("hidden")),
            Response::Saved
        );
        d.sent();
        std::fs::remove_file(d.dir.path().join("account.json")).unwrap();
        let said = d.talk.show_commands(vec!["review".to_owned()], vec![]);
        assert_eq!(said, refusal("not_logged_in"));
        assert_eq!(d.told_names(), Vec::<Value>::new());
    }

    /// The relay answers names only when it did not carry them.
    #[test]
    fn names_that_were_too_much_go_at_a_later_turn() {
        let d = desk("elif");
        d.talk.linked(&named(&[TALK, TALK_COMMANDS]));
        d.shows(&["review"]);
        let refuse = |code: &str| {
            let body = json!({"code": code, "detail": "x"});
            let mut e = weavr_protocol::from_relay(Kind::Error, "msg_e".into(), "x".into(), body);
            e.in_reply_to = Some(d.sent().remove(0).message_id);
            d.talk.on_envelope(&e);
            assert_eq!(d.told_names(), Vec::<Value>::new(), "not at once");
            d.talk.turn();
        };
        refuse("limit_exceeded");
        assert_eq!(held(&d.sent).len(), 1);
        refuse("not_available");
        assert_eq!(d.told_names(), Vec::<Value>::new(), "it would be again");
    }

    /// `conversation-5` G-3, N-4, R-4.
    #[test]
    fn the_names_teammates_show_are_there_also_while_they_are_away() {
        let d = desk("deniz");
        let (none, first) = d.commands(None);
        assert_eq!(none, Some(Vec::new()));
        d.talk.on_envelope(&word("acc_elif", "dev_1", &["review"]));
        let (some, second) = d.commands(Some(first));
        assert_eq!(some, shown("acc_elif", "review"));
        // The same again, with their next link, brings a surface nothing.
        d.talk.on_envelope(&word("acc_elif", "dev_1", &["review"]));
        assert_eq!(d.commands(Some(second)), (None, second));
        d.talk.on_envelope(&word("acc_elif", "dev_2", &["ship"]));
        assert_eq!(d.commands(Some(second)).0, shown("acc_elif", "review ship"));
        let again = open(&d.dir, &d.sent);
        let Response::Talk(list) = again.list(None) else {
            panic!()
        };
        assert_eq!(list.commands.unwrap()[0].names, ["review", "ship"]);
        // Its own names are no news for a surface.
        let (_, now) = d.commands(None);
        d.shows(&["test"]);
        assert_eq!(d.commands(Some(now)), (None, now));
    }

    /// WR-CODE-14: only what the relay says of the sender counts, and names are checked again.
    #[test]
    fn names_of_nobody_the_relay_named_are_passed_over() {
        let d = desk("deniz");
        let mut unsigned = word("acc_elif", "dev_1", &["review"]);
        unsigned.sender_device_id = None;
        let mut nobody = word("acc_elif", "dev_1", &["review"]);
        nobody.sender_account_id = None;
        for e in [
            unsigned,
            nobody,
            word(RELAY_ACCOUNT, "dev_1", &["review"]),
            word("acc_elif", "relay", &["review"]),
            word("acc_elif\u{1b}[2J", "dev_1", &["review"]),
            // One's own, from another computer.
            word("acc_deniz", "dev_2", &["review"]),
            word("acc_elif", "dev_1", &["review", "rm -rf"]),
            word("acc_elif", "dev_1", &["review"; 51]),
        ] {
            assert!(d.talk.on_envelope(&e), "it was for here: {e:?}");
            assert_eq!(d.commands(None).0, Some(Vec::new()), "{e:?}");
        }
    }

    #[test]
    fn another_account_on_this_computer_shows_and_sees_no_names_of_the_last_one() {
        let d = desk("deniz");
        d.talk.on_envelope(&word("acc_elif", "dev_1", &["review"]));
        d.shows(&["ship"]);
        let (_, before) = d.commands(None);
        log_in(&d.dir, "mert");
        assert_eq!(d.commands(Some(before)).0, Some(Vec::new()));
        d.talk.linked(&named(&[TALK, TALK_COMMANDS]));
        assert_eq!(d.told_names(), Vec::<Value>::new());
        let file = std::fs::read_to_string(file_of(&StatePaths::at(d.dir.path()))).unwrap();
        assert!(!file.contains("ship") && !file.contains("review"), "{file}");
    }

    /// `conversation-5`, going back: each of the two services reads the file of the other.
    #[test]
    fn the_file_of_an_older_service_is_read_and_it_reads_this_one() {
        let d = desk("deniz");
        let of_before = json!({"messages": [{"account": "acc_deniz", "id": "msg_1",
            "team": "team_1", "room": "team_1", "login": "elif", "text": "hello", "at_ms": 1,
            "state": {"is": "sent"}, "tried_ms": 0}]});
        let file = file_of(&StatePaths::at(d.dir.path()));
        std::fs::write(&file, of_before.to_string()).unwrap();
        let talk = open(&d.dir, &d.sent);
        talk.on_envelope(&word("acc_elif", "dev_1", &["review"]));
        let now: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(now["messages"], of_before["messages"]);
        assert_eq!(now["commands"]["theirs"][0]["names"], json!(["review"]));
    }

    /// What `from` wrote to everybody at `at_ms`, as it is kept.
    fn heard(account: &str, from: &str, n: usize, at_ms: i64) -> Kept {
        let view = json!({"id": format!("msg_{from}{n}"), "team": "team_1", "room": "team_1",
            "login": from, "text": from, "at_ms": at_ms, "state": {"is": "sent"}});
        Kept::new(account.into(), serde_json::from_value(view).unwrap())
    }

    /// As much as is kept, from `from` to `account`.
    fn fills(d: &Desk, account: &str, from: &str, at_ms: i64) {
        let all = (0..KEPT).map(|n| heard(account, from, n, at_ms));
        let all: Vec<_> = all.collect();
        d.talk.update(|kept| {
            kept.extend(all);
            true
        });
    }

    fn ids(d: &Desk) -> Vec<String> {
        d.views().into_iter().map(|v| v.id).collect()
    }

    /// S-7: whoever writes much takes the place of their own messages, not of anybody else's.
    #[test]
    fn beyond_the_limit_the_oldest_of_whoever_wrote_most_goes() {
        let d = desk("elif");
        let all = json!({"text": "hello", "to_all": true});
        d.hears("deniz", "msg_d1", all.clone());
        d.talk.send("team_1", Some("acc_can"), "waits for can");
        d.talk.send("team_1", Some("acc_can"), "can has it");
        let sent = d.sent();
        let (waits, done) = (&sent[1].message_id, &sent[2].message_id);
        d.receipt(done, &["acc_can"], &[]);
        fills(&d, "acc_elif", "mert", now_ms());
        d.hears("deniz", "msg_d2", all);
        let left = ids(&d);
        for id in ["msg_d1", "msg_d2", waits, done] {
            assert!(left.iter().any(|l| l == id), "{id}");
        }
        assert!(!left.contains(&"msg_mert0".to_owned()));
        assert!(left.contains(&format!("msg_mert{}", KEPT - 1)));
        assert_eq!(left.len(), KEPT + 1, "what waits is not counted");
        // Once it has arrived it counts as any other.
        d.receipt(waits, &["acc_can"], &[]);
        assert_eq!(ids(&d).len(), KEPT);
        assert!(ids(&d).contains(waits));
    }

    /// S-7: neither does it go when there is nothing else, nor does the last of somebody else.
    #[test]
    fn what_waits_never_goes_to_make_room() {
        let d = desk("elif");
        let waiting = (0..KEPT + 10).map(|n| {
            let mut kept = heard("acc_elif", "elif", n, 1);
            kept.view.mine = true;
            kept.view.waits_for = vec!["acc_can".into()];
            kept
        });
        let all: Vec<_> = [heard("acc_elif", "deniz", 0, 0)]
            .into_iter()
            .chain(waiting)
            .collect();
        d.talk.update(|kept| {
            *kept = all;
            true
        });
        assert_eq!(ids(&d).len(), KEPT + 11);
    }

    /// S-7: two who wrote much make room in turn, the older message first.
    #[test]
    fn of_two_who_wrote_as_much_the_older_message_goes() {
        let d = desk("elif");
        for from in ["mert", "can"] {
            let half = (0..KEPT / 2).map(|n| heard("acc_elif", from, n, 1_000));
            let half: Vec<_> = half.collect();
            d.talk.update(|kept| {
                kept.extend(half);
                true
            });
        }
        let new = json!({"text": "hello", "to_all": true});
        d.hears("deniz", "msg_d1", new.clone());
        let is_there = |id: &str| ids(&d).contains(&id.to_owned());
        assert_eq!((is_there("msg_mert0"), is_there("msg_can0")), (false, true));
        d.hears("deniz", "msg_d2", new);
        assert_eq!((is_there("msg_mert1"), is_there("msg_can0")), (true, false));
        assert_eq!(ids(&d).len(), KEPT);
    }

    /// S-7: the limit is of each account that is here.
    #[test]
    fn what_comes_for_one_account_takes_nothing_from_another() {
        let d = desk("deniz");
        d.hears("elif", "msg_e", json!({"text": "hello", "to_all": true}));
        log_in(&d.dir, "mert");
        fills(&d, "acc_mert", "can", now_ms());
        fills(&d, "acc_mert", "can", now_ms());
        assert_eq!(ids(&d).len(), KEPT);
        log_in(&d.dir, "deniz");
        assert_eq!(ids(&d), ["msg_e"]);
    }

    /// S-6: the word says that it is there, so it is not said of one that found no place.
    #[test]
    fn a_message_that_found_no_place_is_not_confirmed() {
        let d = desk("elif");
        fills(&d, "acc_elif", "mert", now_ms());
        let hears = |from: &str, id: &str| {
            let before = "2026-12-01T09:15:00Z";
            d.hears_at(before, from, id, json!({"text": "before", "to_all": true}));
            let words = d.sent().into_iter().filter(|e| e.kind == Kind::Receipt);
            let its: Vec<_> = words.filter_map(|e| e.in_reply_to).collect();
            (ids(&d).contains(&id.to_owned()), its)
        };
        assert_eq!(hears("mert", "msg_m"), (false, vec![]));
        assert_eq!(hears("deniz", "msg_d"), (true, vec!["msg_d".to_owned()]));
        assert_eq!(hears("deniz", "msg_d"), (true, vec!["msg_d".to_owned()]));
    }

    fn files_aside(d: &Desk) -> Vec<PathBuf> {
        let all = std::fs::read_dir(d.dir.path()).unwrap();
        let all = all.map(|f| f.unwrap().path());
        let is = |f: &PathBuf| f.to_string_lossy().contains("talk.json.unreadable-");
        all.filter(is).collect()
    }

    /// S-8: what was kept is still there for whoever can read it.
    #[test]
    fn a_file_that_cannot_be_read_is_put_aside_and_not_written_over() {
        let d = desk("elif");
        assert!(files_aside(&d).is_empty());
        let file = file_of(&StatePaths::at(d.dir.path()));
        std::fs::write(&file, "{\"messages\": [").unwrap();
        let talk = open(&d.dir, &d.sent);
        talk.linked(&named(&[TALK]));
        assert_eq!(talk.send("team_1", None, "hello"), Response::Saved);
        let aside = files_aside(&d);
        assert_eq!(aside.len(), 1);
        assert_eq!(std::fs::read(&aside[0]).unwrap(), b"{\"messages\": [");
        assert!(std::fs::read_to_string(&file).unwrap().contains("hello"));
        // The new one is an ordinary one.
        drop(open(&d.dir, &d.sent));
        assert_eq!(files_aside(&d).len(), 1);
    }

    /// S-8: as long as it cannot be put aside, nothing is written over it and nothing confirmed.
    #[cfg(windows)]
    #[test]
    fn a_file_that_cannot_be_put_aside_stays_as_it_is() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = desk("elif");
        let file = file_of(&StatePaths::at(d.dir.path()));
        std::fs::write(&file, "of before").unwrap();
        let mut alone = std::fs::OpenOptions::new();
        let alone = alone.read(true).share_mode(0).open(&file).unwrap();
        let mut d = d;
        d.talk = open(&d.dir, &d.sent);
        d.talk.linked(&named(&[TALK, TALK_KEPT]));
        let said = json!({"text": "look", "to_all": true});
        d.hears("deniz", "msg_1", said.clone());
        assert!(d.sent().is_empty() && files_aside(&d).is_empty());
        drop(alone);
        assert_eq!(std::fs::read(&file).unwrap(), b"of before");
        d.hears("deniz", "msg_1", said);
        assert_eq!(d.sent().len(), 1);
        assert_eq!(std::fs::read(&files_aside(&d)[0]).unwrap(), b"of before");
        assert!(std::fs::read_to_string(&file).unwrap().contains("look"));
    }

    /// Nobody but the relay says who is there and what came of a message.
    #[test]
    fn only_the_relays_word_counts() {
        let d = desk("elif");
        d.talk.send("team_1", Some("acc_deniz"), "hello");
        let id = d.sent()[0].message_id.clone();
        d.receipt(&id, &[], &["acc_deniz"]);
        let mut false_word = present("acc_deniz");
        weavr_protocol::stamp_sender(&mut false_word, "acc_mallory", "dev_m");
        d.talk.on_envelope(&false_word);
        assert!(d.sent().is_empty());
    }
}
