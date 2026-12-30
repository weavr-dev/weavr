//! How a message leaves: for each of its readers locked, as before, or not now (M-1, M-2, 3.5).

use std::collections::BTreeSet;

use weavr_client::{LineCase, TalkState, TalkView, now_ms};
use weavr_protocol::sealed::{MOST_BOXES, NotSealed, SealedTalkBody};
use weavr_protocol::{Envelope, Kind, ReceiptBody, TalkBody};

use super::super::{AT_ONCE, Kept, Talk, envelope, from_here, held, waits};
use super::{Look, Sealing, Way, about, names};
use crate::account::Account;
use crate::team_keys::{AccountId, Here, Person, Room, Talk as Letter, There};

/// What is to be sent of one message.
struct Job {
    view: TalkView,
    /// The computers it is locked for, and the accounts that the envelope names.
    boxes: Vec<There>,
    to: Vec<String>,
    /// The accounts it goes to unlocked; `None`: to everybody, as before there were keys.
    unlocked: Option<Vec<String>>,
    /// The server may hold it for whoever is away.
    hold: bool,
    /// Whether its readers are asked to tell that they read it.
    asks_read: bool,
}

impl Job {
    /// The locked one first: another computer of this person gets both, and shows this one.
    fn envelopes(&self, look: &Look, now: i64) -> Vec<Envelope> {
        let view = &self.view;
        let locked = look.own.as_ref().filter(|_| !self.boxes.is_empty());
        let locked = locked.and_then(|here| self.lock(here, now));
        let to_all = view.room == view.team;
        let unlocked = match &self.unlocked {
            None => Some(envelope(view, None)),
            Some(to) if to.is_empty() => None,
            Some(to) => {
                let body = serde_json::to_value(TalkBody {
                    text: view.text.clone(),
                    to_all,
                    to: to.clone(),
                    from: None,
                });
                let body = body.unwrap_or_default();
                let id = view.id.clone();
                Some(from_here(
                    Kind::Talk,
                    id,
                    Some(&view.team),
                    view.at_ms,
                    body,
                ))
            }
        };
        locked.into_iter().chain(unlocked).collect()
    }

    fn lock(&self, here: &Here, now: i64) -> Option<Envelope> {
        let view = &self.view;
        let about = about(Some(&view.team), &view.id)?;
        let room = match view.room == view.team {
            true => Room::Everyone,
            false => Room::With(AccountId::read(&view.room).ok()?),
        };
        let letter = Letter {
            room,
            written_at: view.at_ms,
            locked_at: now,
            asks_read: self.asks_read,
            text: view.text.clone(),
        };
        let locked = here.lock_talk(&about, &self.boxes, &letter);
        let locked = locked.inspect_err(|e| tracing::warn!(error = %e, "a message was not locked"));
        let locked = locked.ok()?;
        let body = serde_json::to_value(SealedTalkBody {
            to: self.to.clone(),
            content: locked.content,
            boxes: locked.boxes,
            hold: self.hold,
        });
        let (id, body) = (view.id.clone(), body.ok()?);
        let team = Some(view.team.as_str());
        Some(from_here(Kind::SealedTalk, id, team, view.at_ms, body))
    }
}

impl Sealing {
    /// Decides how `kept` goes to those of its readers who wait, or to `only` one of them, and
    /// notes it there. `false` beside it: nothing of the message changed.
    fn plan(&self, look: &Look, kept: &mut Kept, only: Option<&str>) -> (bool, Option<Job>) {
        let team = kept.view.team.clone();
        if look.seals && !self.is_told(&team) {
            return (false, None);
        }
        let before = (kept.view.clone(), kept.lock.clone());
        let changed = |kept: &Kept| (&kept.view, &kept.lock) != (&before.0, &before.1);
        if look.seals && self.keys.has_left(&team) {
            kept.view.state = TalkState::Refused("not_available".into());
            kept.view.waits_for.clear();
            return (true, None);
        }
        let first = kept.view.state == TalkState::Sending;
        let to_all = kept.view.room == team;
        // N-11: the list came only after it was written, and has somebody else there.
        let seen = kept.lock.seen.as_deref();
        if first && !to_all && names::is_for_another(&look.known, &kept.view.room, seen) {
            kept.view.state = TalkState::Refused("other_person".into());
            return (true, None);
        }
        if kept.lock.readers.is_none() {
            if first && to_all && !look.seals {
                if look.nobody {
                    // The server does not say who reads there, and nobody needs a lock.
                    return self.as_before(look, kept);
                }
                let is_other = |p: &Person| p.account.as_str() != look.me.account_id;
                if !look.known.members(&team).any(is_other) {
                    // Who reads there is not known, and this server does not say it.
                    return (false, None);
                }
            }
            let readers: BTreeSet<String> = match (first, to_all) {
                (false, _) => kept.view.waits_for.iter().cloned().collect(),
                (true, false) => BTreeSet::from([kept.view.room.clone()]),
                (true, true) => {
                    let members = look.known.members(&team).map(|p| &p.account);
                    let others = members.filter(|a| a.as_str() != look.me.account_id);
                    others.map(|a| a.as_str().to_owned()).collect()
                }
            };
            kept.view.waits_for = readers.iter().cloned().collect();
            kept.lock.readers = Some(readers);
        }
        let mut job = Job {
            view: kept.view.clone(),
            boxes: Vec::new(),
            to: Vec::new(),
            unlocked: Some(Vec::new()),
            hold: self.does_hold() && kept.may_be_held(self.now()),
            asks_read: self.tells_read(),
        };
        let (mut plain, mut wait) = (Vec::new(), Vec::new());
        let meant = |a: &&String| only.is_none_or(|only| only == a.as_str());
        for account in job.view.waits_for.iter().filter(meant) {
            match look.way(&team, account) {
                Way::Locked(computers) => {
                    job.boxes.extend(computers);
                    job.to.push(account.clone());
                }
                Way::Unlocked => plain.push(account.clone()),
                Way::Waits => wait.push(account.clone()),
                Way::Left => leaves(kept, account),
            }
        }
        let own = look.own_others(&team);
        if job.boxes.len() + own.len() > MOST_BOXES {
            if first {
                let code = NotSealed::TooManyComputers.as_str().to_owned();
                kept.view.state = TalkState::Refused(code);
                kept.view.waits_for.clear();
            }
            return (changed(kept), None);
        }
        // One's own others get it also where no reader can: nobody else would show it there.
        let is_new = |c: &There| !kept.lock.went.contains(c.computer.device.as_str());
        if !job.boxes.is_empty() || own.iter().any(is_new) {
            job.boxes.extend(own);
        }
        if job.to.is_empty() {
            job.to = [&plain[..], &wait].concat();
        }
        if job.to.is_empty() {
            job.boxes.clear();
        }
        for account in &job.to {
            kept.lock.unlocked.remove(account);
        }
        let devices = job.boxes.iter().map(|c| c.computer.device.as_str());
        kept.lock.went.extend(devices.map(str::to_owned));
        kept.lock.went.extend(plain.iter().cloned());
        kept.lock.unlocked.extend(plain.iter().cloned());
        if !plain.is_empty() {
            kept.view.locked = Some(false);
        } else if !job.boxes.is_empty() {
            kept.view.locked.get_or_insert(true);
        }
        kept.lock.asks_read |= job.asks_read && !job.boxes.is_empty();
        let goes = !job.boxes.is_empty() || !plain.is_empty();
        if first && !goes {
            // It is where it can be now, and says for whom it waits.
            kept.view.state = TalkState::Sent;
        }
        job.unlocked = Some(plain);
        (changed(kept), goes.then_some(job))
    }

    fn as_before(&self, look: &Look, kept: &mut Kept) -> (bool, Option<Job>) {
        let mute = look.nothing_locked_here();
        if look.over || mute.is_some_and(|case| case != LineCase::NotLockedHere) {
            return (false, None);
        }
        let changed = kept.view.locked.replace(false) != Some(false);
        let job = Job {
            view: kept.view.clone(),
            boxes: Vec::new(),
            to: Vec::new(),
            unlocked: None,
            hold: false,
            asks_read: false,
        };
        (changed, Some(job))
    }

    /// Whether there is a way for `kept` that it did not take on this link.
    fn has_new_way(&self, look: &Look, kept: &Kept) -> bool {
        let new = |went: &str| !kept.lock.went.contains(went);
        if kept.lock.readers.is_none() {
            return true;
        }
        let mut waiting = kept.view.waits_for.iter();
        waiting.any(|account| match look.way(&kept.view.team, account) {
            Way::Locked(all) => all.iter().any(|c| new(c.computer.device.as_str())),
            Way::Unlocked => new(account),
            Way::Left => true,
            Way::Waits => false,
        })
    }
}

fn leaves(kept: &mut Kept, account: &str) {
    kept.view.waits_for.retain(|a| a != account);
    kept.may_be_there.remove(account);
    if !kept.view.left.iter().any(|a| a == account) {
        kept.view.left.push(account.to_owned());
    }
}

/// The server's receipt for a message whose readers are written down. It says whom to try again and
/// who left the team; that somebody has it, only of those who got it unlocked (M-6).
pub(in crate::talk) fn on_receipt(kept: &mut Kept, body: &ReceiptBody, now: i64) -> bool {
    let Some(readers) = &kept.lock.readers else {
        return false;
    };
    let gone = body.gone.iter().filter(|a| readers.contains(*a)).cloned();
    let gone: Vec<String> = gone.collect();
    gone.iter().for_each(|account| {
        if kept.view.waits_for.contains(account) {
            leaves(kept, account);
        }
    });
    let unlocked = |a: &&String| kept.lock.unlocked.contains(*a);
    let reached: Vec<&String> = body.reached.iter().filter(unlocked).collect();
    for account in reached {
        kept.has(account, now);
    }
    if kept.view.state == TalkState::Sending {
        kept.view.state = TalkState::Sent;
        kept.tries = 1;
    }
    kept.is_held(&body.held, &body.missing, now);
    let waits = &kept.view.waits_for;
    let there = &mut kept.may_be_there;
    there.extend(body.on_the_way.iter().cloned());
    there.retain(|a| waits.contains(a) && !body.missing.contains(a));
    true
}

impl Talk {
    /// As [`Talk::carry_these`], each message locked for whoever has a key.
    pub(in crate::talk) fn carry_sealed(
        &self,
        seal: &Sealing,
        which: impl Fn(&Kept) -> bool,
        only: Option<&str>,
        most: usize,
    ) {
        let Some(me) = self.account() else { return };
        let Ok(look) = seal.look(&me) else { return };
        let now = seal.now();
        let mut jobs = Vec::new();
        {
            let mut store = held(&self.store);
            let mut changed = false;
            let mine = |k: &&mut Kept| k.view.mine && k.account == me.account_id;
            let these = store.messages.iter_mut().filter(mine);
            for kept in these.filter(|k| waits(k) && which(k)).take(most) {
                let (its, job) = seal.plan(&look, kept, only);
                changed |= its;
                // Also one that finds no way now: it must not stand before the others at each turn.
                kept.tried_ms = now_ms();
                kept.tries = kept.tries.saturating_add(1);
                jobs.extend(job);
            }
            if changed {
                store.revision += 1;
                self.write(&mut store);
            }
        }
        for job in jobs {
            for envelope in job.envelopes(&look, now) {
                if !(self.carry)(&me.account_id, &envelope) {
                    return;
                }
            }
        }
    }

    /// What is known of computers may have changed: what waits goes to whoever can get it now.
    /// `true`: a teammate's computer is known now that wrote before. What it wrote waits there for
    /// the server's word that somebody is here, which comes with a new link.
    pub(crate) fn computers_changed(&self) -> bool {
        self.take_new_ways();
        self.ask_for_held(false);
        let (Some(seal), Some(me)) = (&self.seal, self.account()) else {
            return false;
        };
        let Ok(look) = seal.look(&me) else {
            return false;
        };
        let is_named =
            |device: &str| look.known.writer(device).is_some() || look.is_unconfirmed(device);
        // Each as if it came now, with everything that is asked then.
        for envelope in seal.takes_early(&me, is_named) {
            self.on_sealed(&envelope);
        }
        let mut is_known = false;
        held(&seal.missed).retain(|(device, team)| match look.known.writer(device) {
            Some(there) if look.is_there(there.computer.account.as_str(), team.as_deref()) => {
                is_known |= there.computer.account.as_str() != me.account_id;
                false
            }
            _ => true,
        });
        is_known
    }

    pub(in crate::talk) fn take_new_ways(&self) {
        let (Some(seal), Some(me)) = (&self.seal, self.account()) else {
            return;
        };
        let Ok(look) = seal.look(&me) else { return };
        self.note_logins(&look, seal.now());
        let goes = |k: &Kept| seal.has_new_way(&look, k);
        self.carry_sealed(seal, goes, None, AT_ONCE);
    }

    /// M-9, before it is written: afterwards it could only be refused.
    pub(in crate::talk) fn has_too_many_readers(
        &self,
        me: &Account,
        team: &str,
        to: Option<&str>,
    ) -> bool {
        let look = self.seal.as_ref().and_then(|seal| seal.look(me).ok());
        look.is_some_and(|look| {
            let of = |account: &str| look.known.readers(me, team, account).len();
            let readers: usize = match to {
                Some(to) => of(to),
                None => {
                    let members = look.known.members(team).map(|p| p.account.as_str());
                    members.filter(|a| *a != me.account_id).map(of).sum()
                }
            };
            readers + look.own_others(team).len() > MOST_BOXES
        })
    }
}
