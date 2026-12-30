//! What is taken of that which comes in, and what is said about it (M-3 to M-6, 3.5).

use weavr_client::{LineCase, TalkState, TalkView, now_ms};
use weavr_protocol::sealed::{SealedNoteBody, SealedTalkRead};
use weavr_protocol::{Envelope, Kind, TalkBody};
use weavr_types::shown_text;

use super::super::lines::Noticed;
use super::super::{Kept, Talk, from_here, held, insert, said_login};
use super::held_here::Came;
use super::{By, LATE_MS, LOCKED_AHEAD_MS, LOCKED_BEFORE_MS, Sealing, Unlocked, about};
use crate::account::Account;
use crate::team_keys::{Here, MessageId, NotOpened, Note, Room, There};

impl Talk {
    /// Under which login a message that is not locked is taken: that of the list, whatever the
    /// server says. `None`: it is not taken, and the room says so, where that helps.
    pub(in crate::talk) fn takes_unlocked(&self, seal: &Sealing, e: &Envelope) -> Option<String> {
        let (me, from, team) = (
            self.account()?,
            e.sender_account_id.as_ref()?,
            e.team_id.as_ref()?,
        );
        // Without the list nobody can tell whether a key of theirs is known.
        let look = seal.look(&me).ok()?;
        let to_all = e.body["to_all"] == true;
        let device = e.sender_device_id.as_deref();
        match look.takes_unlocked(from, device, to_all.then_some(team)) {
            Unlocked::Taken if *from == me.account_id => Some(me.login),
            Unlocked::Taken => match look.known.person(from) {
                Some(person) => Some(person.login.clone()),
                None => {
                    let body = serde_json::from_value::<TalkBody>(e.body.clone()).ok()?;
                    Some(said_login(body.from))
                }
            },
            Unlocked::Silently => None,
            Unlocked::Refused => {
                let room = if to_all { team } else { from };
                self.notice(&look, LineCase::RefusedNotLocked, from, room, None);
                None
            }
        }
    }

    /// A message that a computer locked for this one.
    pub(in crate::talk) fn on_sealed(&self, e: &Envelope) {
        let read = serde_json::from_value::<SealedTalkRead>(e.body.clone()).ok();
        let left = read.as_ref().and_then(|read| read.held_left);
        let came = self.takes_sealed(e, read);
        self.held_came(e, left, came);
    }

    fn takes_sealed(&self, e: &Envelope, read: Option<SealedTalkRead>) -> Came {
        let (Some(seal), Some(me)) = (&self.seal, self.account()) else {
            return Came::NotYet;
        };
        let Ok(look) = seal.look(&me) else {
            return Came::NotYet;
        };
        // Whose it is says the list, whatever the server adds (M-3). What a computer writes that is
        // not known here waits there (N-3).
        let device = e.sender_device_id.as_deref();
        let Some(from) = device.and_then(|device| look.known.writer(device)) else {
            match device {
                Some(device) if look.is_unconfirmed(device) => seal.misses(device, None),
                Some(device) => seal.keeps_early(&me, device, e),
                None => {}
            }
            return Came::NotYet;
        };
        let Some(own) = &look.own else {
            return Came::NotYet;
        };
        let author = from.computer.account.as_str();
        let device = from.computer.device.as_str();
        let refused = |case| self.notice(&look, case, author, author, Some(device));
        let about = e
            .team_id
            .as_deref()
            .and_then(|t| about(Some(t), &e.message_id));
        let letter = read.ok_or(NotOpened).and_then(|read| {
            let about = about.as_ref().ok_or(NotOpened)?;
            own.open_talk(about, &from, &read)
        });
        let Ok(letter) = letter else {
            refused(LineCase::NotOpened);
            return Came::Done;
        };
        let now = seal.now();
        // Carried in whole seconds.
        let since = (now.div_euclid(1000) - letter.locked_at.div_euclid(1000)) * 1000;
        if !(-LOCKED_AHEAD_MS..=LOCKED_BEFORE_MS).contains(&since) {
            refused(LineCase::ClocksDiffer);
            return Came::NotYet;
        }
        let mine = author == me.account_id;
        let team = e.team_id.clone().unwrap_or_default();
        // M-3. Its writer keeps it, and it comes once the server names them there.
        if !mine && letter.room == Room::Everyone && !look.is_there(author, Some(&team)) {
            seal.misses(device, Some(&team));
            return Came::NotYet;
        }
        let room = match &letter.room {
            Room::Everyone => team.clone(),
            Room::With(reader) if reader.as_str() != me.account_id => reader.as_str().to_owned(),
            Room::With(_) => author.to_owned(),
        };
        let text = shown_text(&letter.text).trim().to_owned();
        let login = look.known.person(author).map(|p| p.login.clone());
        let view = TalkView {
            id: e.message_id.clone(),
            team,
            room,
            login: login.unwrap_or_default(),
            account: None,
            mine,
            text,
            // Another computer's clock may be ahead.
            at_ms: letter.written_at.min(now),
            unread: !mine,
            state: TalkState::Sent,
            waits_for: Vec::new(),
            written_on: None,
            locked: Some(true),
            may_run: None,
            left: Vec::new(),
            sign: None,
            tries_until_ms: None,
        };
        if view.text.is_empty() {
            return Came::Done;
        }
        let late = now - letter.written_at > LATE_MS;
        let asks_read = letter.asks_read && !mine;
        if !self.take_letter(&me, view, By::of(&from), late, asks_read) {
            return Came::NotYet;
        }
        // AC-20: a clock counts only with a message that was taken.
        seal.day.saw(letter.locked_at);
        // It wrote something that was taken: the clocks agree, and Weavr is not old there.
        self.remember(|remembered| {
            let over = |n: &Noticed| {
                let cases = [LineCase::ClocksDiffer, LineCase::RefusedNotLocked];
                n.of == me.account_id && n.account == author && cases.contains(&n.case)
            };
            let before = remembered.noticed.len();
            remembered.noticed.retain(|n| !over(n));
            remembered.noticed.len() != before
        });
        // Also for one that was here already: the word on it may have got lost.
        if !self.is_written() {
            return Came::NotYet;
        }
        if !mine {
            self.tell_kept(own, &from, &e.message_id);
        }
        Came::Done
    }

    /// Puts it among the others, once. `false`: it found no place there, and is not here.
    fn take_letter(
        &self,
        me: &Account,
        view: TalkView,
        by: By,
        late: bool,
        asks_read: bool,
    ) -> bool {
        let mut store = held(&self.store);
        let author = &by.account;
        if store.seal.had(&me.account_id, author, &view.id) {
            return true;
        }
        let its = |k: &Kept| k.account == me.account_id && k.view.id == view.id;
        let is_same = |k: &Kept| match k.lock.author() {
            Some(account) => account == author,
            // It came unlocked before, in that person's name: this one is surely theirs.
            None => k.view.login.eq_ignore_ascii_case(&view.login),
        };
        let mut unread = view.unread;
        if let Some(at) = store.messages.iter().position(|k| its(k) && is_same(k)) {
            if store.messages[at].lock.by.is_some() {
                return true;
            }
            // An id of a message that was written here is no other computer's.
            if store.messages[at].view.mine && !store.messages[at].lock.elsewhere {
                return true;
            }
            let before = store.messages.remove(at);
            unread &= before.view.unread || before.view.text != view.text;
        }
        let mut kept = Kept::new(me.account_id.clone(), TalkView { unread, ..view });
        let (id, by_whom) = (kept.view.id.clone(), by.clone());
        kept.lock.by = Some(by);
        kept.lock.late = late;
        kept.lock.asks_read = asks_read && unread;
        insert(&mut store.messages, kept);
        self.settle_store(&mut store, |k| {
            let same = k.account == me.account_id && k.view.id == id;
            same && k.lock.by.as_ref() == Some(&by_whom)
        })
    }

    /// This computer's word that it has the message, for the computer that wrote it alone.
    fn tell_kept(&self, own: &Here, to: &There, id: &str) {
        if let Ok(message_id) = MessageId::read(id) {
            self.tell(own, to, &Note::Kept { message_id });
        }
    }

    /// `false`: it did not leave.
    pub(super) fn tell(&self, own: &Here, to: &There, note: &Note) -> bool {
        let note_id = crate::conversation::new_id("msg");
        let locked = about(None, &note_id).map(|about| own.lock_note(&about, to, note));
        let Some(Ok(r#box)) = locked else {
            return false;
        };
        let body = serde_json::to_value(SealedNoteBody {
            device: to.computer.device.as_str().to_owned(),
            r#box,
            by: None,
            hold: self.seal.as_ref().is_some_and(Sealing::does_hold),
            held_left: None,
        });
        let body = body.unwrap_or_default();
        let note = from_here(Kind::SealedNote, note_id, None, now_ms(), body);
        (self.carry)(own.computer.account.as_str(), &note)
    }

    /// A reader's word that they have a message of this computer (M-6); `false` for any other note.
    pub(in crate::talk) fn on_note(&self, e: &Envelope) -> bool {
        let (Some(seal), Some(me)) = (&self.seal, self.account()) else {
            return false;
        };
        let Ok(look) = seal.look(&me) else {
            return false;
        };
        let from = e.sender_device_id.as_deref();
        let from = from.and_then(|device| look.known.writer(device));
        let body = serde_json::from_value::<SealedNoteBody>(e.body.clone());
        let about = about(None, &e.message_id);
        let (Some(own), Some(from), Ok(body), Some(about)) = (&look.own, from, body, about) else {
            return false;
        };
        // Whatever it says, it is not needed there any more.
        self.held_came(e, body.held_left, Came::Done);
        let reader = from.computer.account.as_str();
        let message_id = match own.open_note(&about, &from, &body.r#box) {
            Ok(Note::Kept { message_id }) => message_id,
            Ok(Note::Read { message_ids }) => {
                self.hears_read(&me.account_id, reader, &message_ids, seal.now());
                return true;
            }
            _ => return false,
        };
        let its = |k: &&mut Kept| {
            let mine = k.view.mine && k.lock.by.is_none() && k.account == me.account_id;
            mine && k.view.id == message_id.as_str()
        };
        let mut is_message = false;
        self.update(|all| {
            let Some(kept) = all.iter_mut().find(its) else {
                return false;
            };
            is_message = true;
            kept.arrives(reader, seal.now())
        });
        is_message
    }
}

impl Kept {
    /// By their own word `reader` has it. `false`: that was known.
    pub(super) fn arrives(&mut self, reader: &str, now: i64) -> bool {
        let waiting = self.view.waits_for.len();
        self.has(reader, now);
        if self.view.waits_for.len() == waiting {
            return false;
        }
        let ended = self.view.state == TalkState::GivenUp && self.view.waits_for.is_empty();
        if ended || self.view.state == TalkState::Sending {
            self.view.state = TalkState::Sent;
        }
        true
    }
}
