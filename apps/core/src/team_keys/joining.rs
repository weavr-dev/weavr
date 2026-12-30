//! How a computer gets to be known at others (`conversation-10` K-3, N-5, N-7): notes that wait for
//! whoever is away, and the code that a person carries from one computer to another. Which word
//! counts, `word` decides; whoever calls this carries the envelopes, for nothing here knows a link.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use weavr_client::{KnownComputer, KnownPerson, PairCode, now_ms};
use weavr_protocol::{Envelope, KeyCheckBody, Kind, PersonComputers, SealedNoteBody};
use weavr_types::iso8601_utc;

use super::check::{Code, NotCompared, Showing, Typing};
use super::key::Own;
use super::known::{self, Known};
use super::lock::About;
use super::named::Keys;
use super::note::{Introduced, Note};
use super::who::{DeviceId, Here, MessageId, There};
use super::word::Heard;
use crate::account::Account;
use crate::conversation::new_id;
use crate::remote_access::pair::new_code;

/// A code lives so long and for so many attempts (4.1); so long the list of the other one is taken.
const CODE_LIFE: Duration = Duration::from_secs(5 * 60);
const CODE_TRIES: u32 = 5;

/// So long an earlier key waits for whoever is to hear of its successor, as a message does. Then it
/// goes, and who was away until then sees a new computer (N-3).
const INTRODUCES_MS: i64 = 14 * 24 * 3600 * 1000;

/// A note that nobody confirmed goes again after this time, then after twice of it and so on.
const AGAIN_AFTER_MS: i64 = 30_000;
/// At most so often doubled: about an hour.
const MOST_DOUBLED: u32 = 7;
/// So many notes go at a turn; what is above a limit of the server goes at a later one (R-7).
const AT_A_TURN: usize = 10;
/// Notes whose confirmation is still looked for.
const REMEMBERED: usize = 1_000;

/// Now, for what stands in a file and for what lives only here.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Moment {
    ms: i64,
    at: Instant,
}

impl Moment {
    pub(crate) fn now() -> Moment {
        Moment {
            ms: now_ms(),
            at: Instant::now(),
        }
    }

    pub(super) fn ms(self) -> i64 {
        self.ms
    }
}

/// Something that one computer has to confirm.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum What {
    /// A part of the list, for one that has just joined.
    List(usize),
    /// From the key of this earlier registration: its successor.
    Successor(DeviceId),
    /// The word with this number.
    Word(u64),
}

/// How often something went, and when the last time.
struct Tried {
    times: u32,
    last_ms: i64,
}

/// A code that this computer shows.
struct Shown {
    code: Code,
    /// The account of whoever types it.
    whose: String,
    until: Instant,
    tries: u32,
    /// The checks that wait for their last message.
    answered: BTreeMap<DeviceId, Showing>,
}

/// A code that was typed here, and is tried at each computer that could show it.
struct Typed {
    checks: BTreeMap<DeviceId, Typing>,
    done: Sender<DeviceId>,
}

/// The list goes to a computer whose code was right.
struct Owed {
    to: There,
    parts: BTreeMap<usize, Vec<PersonComputers>>,
    until: Instant,
}

/// The computer of this account that was just compared: its list comes, each part once.
struct Trusted {
    device: DeviceId,
    /// Whether it is taken: only where this computer joins (N-5).
    takes: bool,
    until: Instant,
    taken: BTreeSet<String>,
    /// When the first part was taken.
    since: Option<i64>,
}

#[derive(Default)]
pub(crate) struct Joins {
    tried: BTreeMap<(DeviceId, What), Tried>,
    /// What went, to whom and in which note.
    sent: VecDeque<(String, DeviceId, What)>,
    shown: Option<Shown>,
    typed: Option<Typed>,
    owed: Option<Owed>,
    trusted: Option<Trusted>,
    /// Since when a code that was shown here is used up by wrong ones.
    used_up: Option<i64>,
}

impl Joins {
    /// On a new link everything that waits goes at once. A code that is shown goes on.
    pub(super) fn begins(&mut self) {
        self.tried.clear();
    }

    /// Whether it is time for this, and that it goes now.
    fn goes(&mut self, to: &DeviceId, what: &What, now: i64) -> bool {
        let first = || Tried {
            times: 0,
            last_ms: 0,
        };
        let which = (to.clone(), what.clone());
        let tried = self.tried.entry(which).or_insert_with(first);
        let doubled = tried.times.saturating_sub(1).min(MOST_DOUBLED);
        // Also where the clock was set back.
        let since = (now - tried.last_ms).unsigned_abs();
        if tried.times > 0 && since < AGAIN_AFTER_MS.unsigned_abs() << doubled {
            return false;
        }
        (tried.times, tried.last_ms) = (tried.times.saturating_add(1), now);
        true
    }

    fn remember(&mut self, id: String, to: DeviceId, what: What) {
        self.sent.push_back((id, to, what));
        let surplus = self.sent.len().saturating_sub(REMEMBERED);
        self.sent.drain(..surplus);
    }

    /// Wrong codes used up the one that is shown.
    fn is_used_up(&mut self, now: i64) {
        let done = |s: &mut Shown| s.tries >= CODE_TRIES && s.answered.is_empty();
        if self.shown.take_if(done).is_some() {
            self.used_up = Some(now);
        }
    }
}

/// Why no code is shown, or none is tried; with the code that every surface gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoCode {
    NotLinked,
    KeyUnreadable,
    KeyLost,
    /// This system keeps no key over a restart (K-5).
    KeyNotKept,
    /// It is none, or there is no computer that could show it.
    NotAccepted,
    /// There is no computer that could take it.
    Nobody,
    NotMade,
}

impl NoCode {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            NoCode::NotLinked => "not_linked",
            NoCode::KeyUnreadable => "key_unreadable",
            NoCode::KeyLost => "key_lost",
            NoCode::KeyNotKept => "key_not_kept",
            NoCode::NotAccepted => "code_not_accepted",
            NoCode::Nobody => "nobody_to_compare",
            NoCode::NotMade => "internal",
        }
    }
}

/// This computer while it is linked.
struct Linked {
    account: Account,
    here: Arc<Here>,
}

impl Keys {
    pub(super) fn joins(&self) -> MutexGuard<'_, Joins> {
        self.joins.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn linked(&self) -> Result<Linked, NoCode> {
        let link = self.link();
        let link = link.as_ref().ok_or(NoCode::NotLinked)?;
        let here = match &link.own {
            Own::Ready(here) => Arc::clone(here),
            Own::Lost => return Err(NoCode::KeyLost),
            Own::NotKept => return Err(NoCode::KeyNotKept),
            Own::Unreadable | Own::ListUnreadable => return Err(NoCode::KeyUnreadable),
        };
        let account = link.account.clone();
        Ok(Linked { account, here })
    }

    fn change<T>(&self, account: &Account, change: impl FnOnce(&mut Known) -> T) -> Option<T> {
        let changed = known::change(&self.paths, account, change);
        let warn = |e: &io::Error| {
            tracing::warn!(kind = ?e.kind(), "the list of known computers was not changed");
        };
        changed.inspect_err(warn).ok()
    }

    // ---- Notes that wait --------------------------------------------------------------------

    /// What is to go to other computers now. To be asked at each turn of the link, and after
    /// everything that changes the list.
    pub(crate) fn due(&self, now: Moment) -> Vec<Envelope> {
        let Ok(Linked { account, here }) = self.linked() else {
            return Vec::new();
        };
        let has_earlier = self.link().as_ref().is_some_and(|l| !l.earlier.is_empty());
        // The number of a word is written down before anybody hears it (N-8).
        let known = self.change(&account, |known| {
            let is_new = known.joins.is_some();
            known.has_word(&account, has_earlier || is_new);
            let own = here.computer.device.clone();
            let earlier = known.registrations.iter_mut().filter(|r| r.device != own);
            for registration in earlier.filter(|_| has_earlier) {
                registration.introduces.get_or_insert(now.ms);
            }
            known.clone()
        });
        let Some(known) = known.filter(|known| known.begun) else {
            return Vec::new();
        };
        let hearers = known.hearers(&account);
        let mut waits: Vec<(What, There)> = Vec::new();
        let mut joins = self.joins();
        if joins.owed.take_if(|owed| now.at >= owed.until).is_some() {
            tracing::warn!("a computer that joined did not get the whole list");
        }
        if let Some(owed) = &joins.owed {
            let parts = owed.parts.keys();
            waits.extend(parts.map(|n| (What::List(*n), owed.to.clone())));
        }
        let ended = self.successors(&known, &hearers, now.ms, &mut waits);
        let n = known.word.n;
        let has_it = |there: &There| known.confirmed.get(&there.computer.device) == Some(&n);
        // A new computer says it to the others of its account also where there is nothing to say:
        // whoever answers knows it (N-5).
        let is_new = known.joins.as_ref() == Some(&here.computer.device);
        let hears = |there: &&There| {
            let is_own = there.computer.account == here.computer.account;
            !has_it(there) && (known.says_something() || is_new && is_own)
        };
        let others = hearers.iter().filter(hears);
        waits.extend(others.map(|there| (What::Word(n), there.clone())));
        let mut envelopes = Vec::new();
        for (what, to) in waits {
            if envelopes.len() == AT_A_TURN {
                break;
            }
            if joins.goes(&to.computer.device, &what, now.ms) {
                let note = self.note(&account, &here, &known, &joins, &what, &to);
                if let Some((id, envelope)) = note {
                    joins.remember(id, to.computer.device, what);
                    envelopes.push(envelope);
                }
            }
        }
        drop(joins);
        for device in ended {
            if let Some(link) = self.link().as_mut() {
                link.earlier.retain(|here| here.computer.device != device);
            }
            self.keeper.introduced(&account, device.as_str());
        }
        envelopes
    }

    /// Who has still to hear of this registration from an earlier key; gives the earlier ones that
    /// have done their work, or waited long enough (K-3).
    fn successors(
        &self,
        known: &Known,
        hearers: &[There],
        now: i64,
        waits: &mut Vec<(What, There)>,
    ) -> Vec<DeviceId> {
        let mut ended = Vec::new();
        // Before that the list may lack one of the account's own.
        let is_told = self.is_told(None);
        let link = self.link();
        for earlier in link.iter().flat_map(|link| &link.earlier) {
            let device = &earlier.computer.device;
            let mut registrations = known.registrations.iter();
            let Some(registration) = registrations.find(|r| r.device == *device) else {
                continue;
            };
            let since = registration.introduces.unwrap_or(now);
            let left = |there: &&There| !registration.confirmed.contains(&there.computer.device);
            let left: Vec<_> = hearers.iter().filter(left).cloned().collect();
            if now - since >= INTRODUCES_MS || is_told && left.is_empty() {
                ended.push(device.clone());
                continue;
            }
            let what = What::Successor(device.clone());
            waits.extend(left.into_iter().map(|there| (what.clone(), there)));
        }
        ended
    }

    fn note(
        &self,
        account: &Account,
        here: &Here,
        known: &Known,
        joins: &Joins,
        what: &What,
        to: &There,
    ) -> Option<(String, Envelope)> {
        let successor = Introduced {
            device: here.computer.device.clone(),
            name: account.device_name.clone(),
            key: here.key.public().clone(),
        };
        match what {
            What::List(n) => {
                let people = joins.owed.as_ref()?.parts.get(n)?.clone();
                locked(here, to, &Note::Known { people }, None)
            }
            What::Word(_) => locked(here, to, &known.note(account, None), None),
            What::Successor(device) => {
                let link = self.link();
                let mut all = link.as_ref()?.earlier.iter();
                let earlier = all.find(|here| here.computer.device == *device)?;
                locked(
                    earlier,
                    to,
                    &known.note(account, Some(successor)),
                    Some(device),
                )
            }
        }
    }

    /// Somebody's computer has just come: what waits for it goes at once.
    pub(crate) fn is_present(&self, account: &str) {
        let Ok(linked) = self.linked() else { return };
        let Ok(known) = known::of(&self.paths, &linked.account) else {
            return;
        };
        let people = known
            .people
            .iter()
            .filter(|p| p.account.as_str() == account);
        let its: BTreeSet<_> = people
            .flat_map(|p| &p.computers)
            .map(|c| &c.device)
            .collect();
        self.joins().tried.retain(|(to, _), _| !its.contains(to));
    }

    /// Takes a note that is about computers, and gives what goes back; `None` if it is about
    /// something else, or does not open.
    pub(crate) fn on_note(&self, e: &Envelope, now: Moment) -> Option<Vec<Envelope>> {
        if e.kind != Kind::SealedNote {
            return None;
        }
        let Linked { account, here } = self.linked().ok()?;
        let body = serde_json::from_value::<SealedNoteBody>(e.body.clone()).ok()?;
        if !body.is_valid() || body.device != here.computer.device.as_str() {
            return None;
        }
        let sender = e.sender_device_id.as_deref()?;
        let writer = body.by.as_deref().unwrap_or(sender);
        let known = known::of(&self.paths, &account).ok()?;
        let from = known.noter(writer)?;
        let message = MessageId::read(&e.message_id).ok()?;
        let about = About {
            team: None,
            message: message.clone(),
        };
        let note = here.open_note(&about, &from, &body.r#box).ok()?;
        let device = &from.computer.device;
        let is_taken = match &note {
            Note::Kept { message_id } => {
                return self
                    .is_confirmed(&account, device, message_id)
                    .then(Vec::new);
            }
            Note::Introduction { .. } => {
                let heard = self.change(&account, |known| {
                    let heard = known.hears(&account, device, &note, now.ms);
                    if heard != Heard::No && from.computer.account.as_str() == account.account_id {
                        // Another one of the account knows this computer (N-5).
                        known.joins = None;
                    }
                    heard
                });
                matches!(heard, Some(Heard::Taken | Heard::Before))
            }
            Note::Known { people } => self.takes(&account, device, message.as_str(), people, now),
            Note::Read { .. } | Note::Later => return None,
        };
        if !is_taken {
            return Some(Vec::new());
        }
        // To the computer that sent it: an earlier registration is nobody that could be reached.
        let known = known::of(&self.paths, &account);
        let to = known.ok().and_then(|known| known.noter(sender));
        let kept = Note::Kept {
            message_id: message,
        };
        let kept = to.and_then(|to| locked(&here, &to, &kept, None));
        Some(kept.map(|(_, envelope)| envelope).into_iter().collect())
    }

    /// `device` has what went to it in that note; `false` if none of these did.
    fn is_confirmed(&self, account: &Account, device: &DeviceId, note: &MessageId) -> bool {
        let mut joins = self.joins();
        let its = |(id, to, _): &&(String, DeviceId, What)| id == note.as_str() && to == device;
        let Some(what) = joins.sent.iter().find(its).map(|(.., what)| what.clone()) else {
            return false;
        };
        if let What::List(n) = what {
            if let Some(owed) = &mut joins.owed {
                owed.parts.remove(&n);
            }
            joins.owed.take_if(|owed| owed.parts.is_empty());
        }
        drop(joins);
        self.change(account, |known| {
            let mut people = known.people.iter();
            let me = people.find(|p| p.account.as_str() == account.account_id);
            if me.is_some_and(|me| me.computers.iter().any(|c| c.device == *device)) {
                known.joins = None;
            }
            match &what {
                What::List(_) => {}
                What::Word(n) => {
                    let had = known.confirmed.entry(device.clone()).or_default();
                    *had = (*had).max(*n);
                }
                What::Successor(earlier) => {
                    let mut all = known.registrations.iter_mut();
                    if let Some(registration) = all.find(|r| r.device == *earlier) {
                        registration.confirmed.insert(device.clone());
                    }
                }
            }
        });
        true
    }

    /// Takes a part of the list of a computer, or only compares it, right after the two compared and
    /// each part once.
    /// Whether it is to be confirmed.
    fn takes(
        &self,
        account: &Account,
        from: &DeviceId,
        id: &str,
        people: &[PersonComputers],
        now: Moment,
    ) -> bool {
        let mut joins = self.joins();
        let trusted = joins.trusted.as_mut();
        let Some(trusted) = trusted.filter(|t| t.device == *from && now.at < t.until) else {
            tracing::warn!("a list that nobody asked for is not taken");
            return false;
        };
        if trusted.taken.contains(id) {
            return true;
        }
        let (since, at) = (trusted.since, self.at(now));
        let take = |known: &mut Known| match trusted.takes {
            true => known.takes_list(account, people, since, at),
            false => known.compares_list(account, people, at),
        };
        let is_taken = self.change(account, take).is_some();
        if is_taken {
            trusted.taken.insert(id.to_owned());
            trusted.since.get_or_insert(now.ms);
        }
        is_taken
    }

    // ---- The code -----------------------------------------------------------------------------

    /// A new code for `whose` computers to type, and for how long. The one before does not work
    /// any more.
    pub(crate) fn show_code(
        &self,
        whose: &str,
        now: Moment,
    ) -> Result<(PairCode, Duration), NoCode> {
        let Linked { account, .. } = self.linked()?;
        let known = known::of(&self.paths, &account).map_err(|_| NoCode::KeyUnreadable)?;
        if known.to_compare(&account, Some(whose)).is_empty() {
            return Err(NoCode::Nobody);
        }
        let shown = new_code().map_err(|_| NoCode::NotMade)?;
        let code = Code::read(&shown.0).map_err(|_| NoCode::NotMade)?;
        let mut joins = self.joins();
        joins.used_up = None;
        joins.shown = Some(Shown {
            code,
            whose: whose.to_owned(),
            until: now.at + CODE_LIFE,
            tries: 0,
            answered: BTreeMap::new(),
        });
        Ok((shown, CODE_LIFE))
    }

    /// Tries a code at every computer of `whose` that could show it, or at `device` alone. The one
    /// that does comes out of the receiver; all others are silent.
    pub(crate) fn enter_code(
        &self,
        code: &PairCode,
        whose: &str,
        device: Option<&str>,
    ) -> Result<(Vec<Envelope>, Receiver<DeviceId>), NoCode> {
        let Linked { account, here } = self.linked()?;
        let code = Code::read(&code.0).map_err(|_| NoCode::NotAccepted)?;
        let known = known::of(&self.paths, &account).map_err(|_| NoCode::KeyUnreadable)?;
        let all = known.to_compare(&account, Some(whose)).into_iter();
        let all = all.filter(|t| device.is_none_or(|d| t.computer.device.as_str() == d));
        let (mut envelopes, mut checks) = (Vec::new(), BTreeMap::new());
        for there in all {
            let (first, typing) =
                Typing::begin(&here, &there, &code).map_err(|_| NoCode::NotMade)?;
            envelopes.push(step(&there.computer.device, 1, first));
            checks.insert(there.computer.device, typing);
        }
        if checks.is_empty() {
            return Err(NoCode::NotAccepted);
        }
        let (done, compared) = channel();
        self.joins().typed = Some(Typed { checks, done });
        Ok((envelopes, compared))
    }

    /// Nobody waits for an answer to the code that was typed any more.
    pub(crate) fn stops_typing(&self) {
        self.joins().typed = None;
    }

    /// Takes a message of two computers that compare; gives what goes back. `None`: it is about
    /// something else.
    pub(crate) fn on_check(&self, e: &Envelope, now: Moment) -> Option<Vec<Envelope>> {
        if e.kind != Kind::KeyCheck {
            return None;
        }
        let answer = || {
            let linked = self.linked().ok()?;
            let body = serde_json::from_value::<KeyCheckBody>(e.body.clone()).ok()?;
            let is_for_here = body.device == linked.here.computer.device.as_str();
            let sender = DeviceId::read(e.sender_device_id.as_deref()?).ok()?;
            match body.step {
                _ if !body.is_valid() || !is_for_here => None,
                1 => self.answers(&linked, &sender, &body.data, now),
                2 => self.finishes(&linked, &sender, &body.data, now),
                _ => self.ends_check(&linked, &sender, &body.data, now),
            }
        };
        Some(answer().into_iter().collect())
    }

    /// At the computer that shows the code. Every try counts, also one that is never finished.
    fn answers(&self, own: &Linked, from: &DeviceId, first: &str, now: Moment) -> Option<Envelope> {
        let mut joins = self.joins();
        joins.shown.take_if(|shown| now.at >= shown.until);
        let shown = joins.shown.as_mut()?;
        let known = known::of(&self.paths, &own.account).ok()?;
        let listed = known.to_compare(&own.account, Some(&shown.whose));
        let there = listed.into_iter().find(|t| t.computer.device == *from)?;
        if shown.tries >= CODE_TRIES {
            return None;
        }
        shown.tries += 1;
        let answered = Showing::answer(&own.here, &there, &shown.code, first);
        let second = answered.ok().map(|(second, showing)| {
            shown.answered.insert(from.clone(), showing);
            step(from, 2, second)
        });
        joins.is_used_up(now.ms);
        second
    }

    /// At the computer where the code was typed: the other one showed that it has the code, and
    /// its key is the one of the list or it is not.
    fn finishes(
        &self,
        own: &Linked,
        from: &DeviceId,
        second: &str,
        now: Moment,
    ) -> Option<Envelope> {
        let mut joins = self.joins();
        let typed = joins.typed.as_mut()?;
        let third = match typed.checks.remove(from)?.finish(second) {
            Ok(third) => third,
            Err(NotCompared::OtherKey) => {
                // Whoever waits hears that nobody took it.
                joins.typed = None;
                drop(joins);
                self.change(&own.account, |known| known.has_another_key(from, now.ms));
                return None;
            }
            Err(NotCompared::Failed) => return None,
        };
        self.have_compared(own, &mut joins, from, now)?;
        if let Some(typed) = joins.typed.take() {
            let _ = typed.done.send(from.clone());
        }
        Some(step(from, 3, third))
    }

    /// At the computer that shows the code, the last message: from now on it is used.
    fn ends_check(
        &self,
        own: &Linked,
        from: &DeviceId,
        third: &str,
        now: Moment,
    ) -> Option<Envelope> {
        let mut joins = self.joins();
        joins.shown.take_if(|shown| now.at >= shown.until);
        let shown = joins.shown.as_mut()?;
        let ended = shown.answered.remove(from)?.finish(third);
        if let Err(why) = ended {
            joins.is_used_up(now.ms);
            drop(joins);
            if why == NotCompared::OtherKey {
                self.change(&own.account, |known| known.has_another_key(from, now.ms));
            }
            return None;
        }
        joins.shown = None;
        self.have_compared(own, &mut joins, from, now);
        None
    }

    /// The code was right and so is the key. Two of one account give each other their list, whichever
    /// of them showed the code: nobody can tell from that which one is new.
    fn have_compared(
        &self,
        own: &Linked,
        joins: &mut Joins,
        with: &DeviceId,
        now: Moment,
    ) -> Option<()> {
        let known = self.change(&own.account, |known| {
            let takes = known.is_new_here(&own.here.computer.device, now.ms);
            let is_there = known.has_compared(&own.account, with, now.ms);
            is_there.then(|| (known.clone(), takes))
        });
        let (known, takes) = known.flatten()?;
        let mut mine = known.to_compare(&own.account, None).into_iter();
        let to = mine.find(|t| t.computer.device == *with);
        joins.trusted = to.is_some().then(|| Trusted {
            device: with.clone(),
            takes,
            until: now.at + CODE_LIFE,
            taken: BTreeSet::new(),
            since: None,
        });
        joins.owed = to.map(|to| Owed {
            to,
            parts: known.list_for(with).into_iter().enumerate().collect(),
            until: now.at + CODE_LIFE,
        });
        Some(())
    }

    // ---- What the person sees and does -----------------------------------------------------------

    /// The people of `team`, or the person of this computer alone, with all their computers and how
    /// each is known.
    pub(crate) fn people(
        &self,
        account: &Account,
        team: Option<&str>,
    ) -> io::Result<Vec<KnownPerson>> {
        Ok(known::of(&self.paths, account)?.shown(account, team))
    }

    /// Whose computer this is, and how it is known.
    pub(crate) fn person_of(
        &self,
        account: &Account,
        device: &DeviceId,
    ) -> Option<(String, String, KnownComputer)> {
        let known = known::of(&self.paths, account).ok()?;
        known.shown_one(account, device.as_str())
    }

    /// The one of this person's own computers that has or had that name, or has that id, if the list
    /// has just one.
    pub(crate) fn own_computer(&self, account: &Account, wanted: &str) -> Option<KnownComputer> {
        let own = self.people(account, None).ok()?;
        let all = own.into_iter().flat_map(|person| person.computers);
        let wanted_name = wanted.to_lowercase();
        let is_called = |name: &String| name.to_lowercase() == wanted_name;
        let mut its = all.filter(|c| {
            c.device == wanted || is_called(&c.name) || c.before.as_ref().is_some_and(is_called)
        });
        its.next().filter(|_| its.next().is_none())
    }

    /// Since when the code that is shown here does not work any more, if wrong ones used it up.
    pub(crate) fn used_up(&self) -> Option<i64> {
        self.joins().used_up
    }

    /// "It is elif" (N-4). `None`: that could not be written down; `false`: it is not offered.
    pub(crate) fn confirms(&self, account: &Account, device: &str, now: Moment) -> Option<bool> {
        self.change(account, |known| known.press(account, device, now.ms))
    }

    /// This computer has just been logged in: until another one of the account knows it, it says
    /// that it is new (N-5). `works`: the accounts of this computer whose login works.
    pub(crate) fn is_logged_in(&self, account: &Account, works: &BTreeSet<String>, now: Moment) {
        let Ok(device) = DeviceId::read(&account.device_id) else {
            return;
        };
        let now = now.ms;
        let noted = known::change_beside(&self.paths, account, |known, others| {
            known.begins_again(account, others, works, now);
            known.takes_a_list = (!known.begun).then(|| device.clone());
            (known.joins, known.joins_since) = (Some(device), now);
        });
        if let Err(e) = noted {
            tracing::warn!(kind = ?e.kind(), "that this computer is new was not written down");
        }
    }

    /// The person takes `device` out of the account here (N-7). Whether that is written down.
    pub(crate) fn takes_out(&self, account: &Account, device: &str) -> bool {
        let Ok(device) = DeviceId::read(device) else {
            return false;
        };
        let taken = self.change(account, |known| known.takes_out(account, &device, now_ms()));
        taken.is_some()
    }
}

/// A note for `to`, with its id; from an earlier registration if `by` names one.
fn locked(
    here: &Here,
    to: &There,
    note: &Note,
    by: Option<&DeviceId>,
) -> Option<(String, Envelope)> {
    let id = new_id("msg");
    let about = About {
        team: None,
        message: MessageId::read(&id).ok()?,
    };
    let locked = here.lock_note(&about, to, note);
    let warn = |e: &super::lock::NotLocked| tracing::warn!(error = %e, "a note was not locked");
    let body = SealedNoteBody {
        hold: false,
        held_left: None,
        device: to.computer.device.as_str().to_owned(),
        r#box: locked.inspect_err(warn).ok()?,
        by: by.map(|by| by.as_str().to_owned()),
    };
    let envelope = from_here(
        Kind::SealedNote,
        id.clone(),
        serde_json::to_value(body).ok()?,
    );
    Some((id, envelope))
}

fn step(to: &DeviceId, step: u8, data: String) -> Envelope {
    let device = to.as_str().to_owned();
    let body = serde_json::to_value(KeyCheckBody { device, step, data });
    from_here(Kind::KeyCheck, new_id("msg"), body.unwrap_or_default())
}

fn from_here(kind: Kind, message_id: String, body: serde_json::Value) -> Envelope {
    let sent_at = iso8601_utc(now_ms());
    let envelope = weavr_protocol::from_relay(kind, message_id, sent_at, body);
    Envelope {
        sender_device_id: None,
        sender_account_id: None,
        ..envelope
    }
}

#[cfg(test)]
mod tests;
