//! What a computer says about the others of its account, and what is taken from such a word
//! (`conversation-10` N-4, N-5, N-7, N-8). Pure: how it gets there is in `joining`.
//!
//! A word always says everything, so of several only the newest matters. Its number rises when
//! something else is said than before.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use weavr_protocol::{ComputerKey, PersonComputers};

use super::known::{
    At, Doubt, Known, KnownComputer, MOST, MOST_OF_ONE, Person, Said, SaidComputer, Way, is_login,
    shown_name,
};
use super::note::{Introduced, Note};
use super::who::{AccountId, DeviceId, PublicKey, There};
use crate::account::Account;

/// The most computers of one account that a word names, and the most that it says are gone: the
/// newest of these. So it fits into a note.
const MOST_NAMED: usize = 40;
const MOST_GONE: usize = 60;

/// The most bytes of people in one note of a list.
const PART: usize = 14 * 1024;

/// What was said last.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Word {
    pub n: u64,
    /// The registration that said it: another one says it anew.
    by: Option<DeviceId>,
    here: Vec<(DeviceId, PublicKey)>,
    gone: Vec<DeviceId>,
}

/// What became of a word that came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Heard {
    Taken,
    /// It, or a newer one, was taken before.
    Before,
    /// Whoever said it has no right to.
    No,
}

/// What a computer that is not confirmed waits for (N-4).
#[derive(Debug, PartialEq, Eq)]
pub(super) enum WaitsFor<'a> {
    /// Its person can confirm it there.
    Another(&'a KnownComputer),
    /// Nobody else could: whoever sits here may say whose it is.
    APress,
}

impl Way {
    /// Whether only comparing by a code brings it back (N-7).
    fn needs_a_code(self) -> bool {
        matches!(self, Way::Gone | Way::NotConfirmed(Doubt::Disputed))
    }
}

impl Person {
    /// Another computer has them under this login. Where it is not that of this list, nobody can
    /// tell whose name it is, and a room has that name.
    fn has_the_login(&mut self, login: &str, now: i64) {
        if self.login.eq_ignore_ascii_case(login) {
            return;
        }
        (self.called, self.same_login) = (Some(login.to_owned()), true);
        for computer in &mut self.computers {
            if computer.way == Way::FirstSight {
                computer.is_in_doubt(Doubt::SameLogin, now);
            }
        }
    }
}

impl KnownComputer {
    /// Another computer has it with this key. Of two nobody can tell which is right (N-10).
    fn has_the_key(&mut self, key: &PublicKey, now: i64) {
        if self.key.as_ref().is_some_and(|known| known != key) {
            self.told_other.get_or_insert(now);
        }
    }
}

impl Known {
    /// Whose computer this is, and where both stand.
    fn place(&self, device: &DeviceId) -> Option<(usize, usize)> {
        let mut people = self.people.iter().enumerate();
        people.find_map(|(who, person)| {
            let its = person.computers.iter().position(|c| c.device == *device);
            Some((who, its?))
        })
    }

    fn computer(&mut self, device: &DeviceId) -> Option<&mut KnownComputer> {
        let (who, its) = self.place(device)?;
        Some(&mut self.people[who].computers[its])
    }

    pub(super) fn is_here(&self, own: &Account, device: &DeviceId) -> bool {
        let mut registrations = self.registrations.iter();
        device.as_str() == own.device_id || registrations.any(|r| r.device == *device)
    }

    fn myself(&self, own: &Account) -> Option<&Person> {
        let mut people = self.people.iter();
        people.find(|p| p.account.as_str() == own.account_id)
    }

    /// The computers that a word is for: those of teammates and of this account that get messages.
    pub(super) fn hearers(&self, own: &Account) -> Vec<There> {
        let teams = self.people.iter().flat_map(|p| {
            let team = p.teams.keys().next();
            team.map(|team| self.readers(own, team, p.account.as_str()))
        });
        let others = self.readers(own, "", &own.account_id);
        teams.flatten().chain(others).collect()
    }

    /// Notes what there is to say now, with a new number if that is something else than before.
    /// Whether it is anything at all; if `anyway`, also nothing has a number.
    pub(super) fn has_word(&mut self, own: &Account, anyway: bool) -> bool {
        let mine = self.myself(own).into_iter().flat_map(|p| &p.computers);
        // N-5: never one that only the server named.
        let joined = mine.filter(|c| matches!(c.way, Way::Code | Way::Introduced));
        let joined = joined.filter(|c| c.is_undoubted());
        let here = joined.filter_map(|c| Some((c.device.clone(), c.key.clone()?)));
        let here: Vec<_> = here.take(MOST_NAMED).collect();
        let is_something = anyway || !here.is_empty() || !self.removed.is_empty();
        if !is_something && self.word.n == 0 {
            return false;
        }
        let word = Word {
            n: self.word.n,
            by: DeviceId::read(&own.device_id).ok(),
            here,
            gone: self.removed.clone(),
        };
        if word != self.word {
            let n = word.n + 1;
            self.word = Word { n, ..word };
        }
        is_something
    }

    /// Whether the word names anybody.
    pub(super) fn says_something(&self) -> bool {
        !self.word.here.is_empty() || !self.word.gone.is_empty()
    }

    /// The word as a note, from an earlier key with its `successor`.
    pub(super) fn note(&self, own: &Account, successor: Option<Introduced>) -> Note {
        let mine = self.myself(own);
        let name = |device: &DeviceId| {
            let mut all = mine.into_iter().flat_map(|p| &p.computers);
            let its = all.find(|c| c.device == *device);
            its.map(|c| c.name.clone()).unwrap_or_default()
        };
        let here = self.word.here.iter().map(|(device, key)| Introduced {
            device: device.clone(),
            name: name(device),
            key: key.clone(),
        });
        let mut here: Vec<_> = here.chain(successor).collect();
        // The names are for people, who have them from the server, too.
        if here.iter().map(|c| c.name.len()).sum::<usize>() > 6 * 1024 {
            here.iter_mut().for_each(|c| c.name.clear());
        }
        Note::Introduction {
            n: self.word.n,
            here,
            gone: self.word.gone.clone(),
        }
    }

    /// Whom to answer or open a note from. One that is gone may still name whoever removed it.
    /// Never for a message.
    pub(super) fn noter(&self, device: &str) -> Option<There> {
        let device = DeviceId::read(device).ok()?;
        let (who, its) = self.place(&device)?;
        let (person, computer) = (&self.people[who], &self.people[who].computers[its]);
        let may = computer.way.is_known() || computer.way == Way::Gone;
        computer.there(&person.account).filter(|_| may)
    }

    /// Takes the word of `from` about its own account (N-8).
    pub(super) fn hears(&mut self, own: &Account, from: &DeviceId, note: &Note, now: i64) -> Heard {
        let Note::Introduction { n, here, gone } = note else {
            return Heard::No;
        };
        let Some((who, its)) = self.place(from) else {
            return Heard::No;
        };
        let speaker = &mut self.people[who].computers[its];
        // N-7: that both did it cannot depend on whose word came first.
        if speaker.way == Way::Gone
            && let Some(remover) = speaker.removed_by.clone().filter(|by| gone.contains(by))
        {
            for device in [from, &remover] {
                if let Some(computer) = self.computer(device) {
                    computer.way = Way::NotConfirmed(Doubt::Disputed);
                    computer.since_ms = now;
                }
            }
            return Heard::No;
        }
        if !speaker.way.may_introduce() {
            return Heard::No;
        }
        if *n <= speaker.heard {
            return Heard::Before;
        }
        // All of it or nothing: whoever said it is told by no answer, and nobody else is concerned.
        let person = &self.people[who];
        let brings: Vec<_> = here.iter().map(|c| &c.device).collect();
        if here.len().max(gone.len()) > MOST_OF_ONE || !person.has_room_for(&brings) {
            tracing::warn!("a word that names more computers than a person has room for");
            return Heard::No;
        }
        self.people[who].computers[its].heard = *n;
        // A word gives no more than its writer has. For teammates both ways are one; but of this
        // account they are told only who was joined by a code, over however many steps.
        let is_own = self.people[who].account.as_str() == own.account_id;
        let gives = match self.people[who].computers[its].way {
            Way::FirstSight if is_own => Way::FirstSight,
            _ => Way::Introduced,
        };
        for computer in here.iter().filter(|c| c.device != *from) {
            self.is_introduced(own, who, computer, gives, now);
        }
        for device in gone.iter().filter(|d| *d != from) {
            self.is_removed(own, who, device, Some(from), now);
        }
        self.people[who].is_within_its_room();
        self.notes_who_has_a_key();
        Heard::Taken
    }

    fn is_introduced(
        &mut self,
        own: &Account,
        who: usize,
        said: &Introduced,
        gives: Way,
        now: i64,
    ) {
        if self.is_here(own, &said.device) {
            return;
        }
        let name = shown_name(&said.name);
        let is_own = self.people[who].account.as_str() == own.account_id;
        let Some((owner, its)) = self.place(&said.device) else {
            let device = said.device.clone();
            let new = KnownComputer::new(device, name, gives, now);
            self.people[who].computers.push(KnownComputer {
                key: Some(said.key.clone()),
                // So far the server does not name it.
                unnamed: Some(now),
                by_word: true,
                ..new
            });
            return;
        };
        let computer = &mut self.people[owner].computers[its];
        if owner != who || computer.way.needs_a_code() {
            return;
        }
        if computer.key.as_ref().is_some_and(|key| *key != said.key) {
            if computer.way.is_known() {
                computer.told_other.get_or_insert(now);
                return;
            }
            // The key that stood here was the server's word alone, and it names that one still.
            computer.other_key = Some(now);
        }
        computer.key = Some(said.key.clone());
        let is_better = match computer.way {
            Way::Press | Way::NotConfirmed(_) => true,
            Way::FirstSight => is_own && gives == Way::Introduced,
            _ => false,
        };
        if is_better {
            (computer.way, computer.since_ms) = (gives, now);
        }
        if computer.name.is_empty() {
            computer.name = name;
        }
    }

    /// One of the person at `who` is gone; noted also where it was never seen, or a word of before
    /// could bring it in.
    fn is_removed(
        &mut self,
        own: &Account,
        who: usize,
        device: &DeviceId,
        by: Option<&DeviceId>,
        now: i64,
    ) {
        if self.is_here(own, device) {
            return;
        }
        let Some((owner, its)) = self.place(device) else {
            let new = KnownComputer::new(device.clone(), String::new(), Way::Gone, now);
            let removed_by = by.cloned();
            self.people[who].computers.push(KnownComputer {
                removed_by,
                by_word: true,
                ..new
            });
            return;
        };
        let computer = &mut self.people[owner].computers[its];
        if owner == who && !computer.way.needs_a_code() {
            (computer.way, computer.since_ms) = (Way::Gone, now);
            computer.removed_by = by.cloned();
        }
    }

    /// The person takes `device` out of the account at this computer (N-7): it is gone here and that
    /// is said from now on, whatever the server does about it.
    pub(super) fn takes_out(&mut self, own: &Account, device: &DeviceId, now: i64) {
        let is_anothers = |(who, its): (usize, usize)| {
            let person = &self.people[who];
            person.account.as_str() != own.account_id && !person.computers[its].by_word
        };
        if self.is_here(own, device) || self.place(device).is_some_and(is_anothers) {
            return;
        }
        self.removed.retain(|d| d != device);
        self.removed.push(device.clone());
        let surplus = self.removed.len().saturating_sub(MOST_GONE);
        self.removed.drain(..surplus);
        let mut people = self.people.iter();
        if let Some(me) = people.position(|p| p.account.as_str() == own.account_id) {
            self.is_removed(own, me, device, None, now);
            self.people[me].is_within_its_room();
        }
    }

    /// N-4, in one place: for the line, the list and the press itself.
    pub(super) fn waits_for<'a>(
        &self,
        own: &Account,
        person: &'a Person,
        computer: &KnownComputer,
    ) -> Option<WaitsFor<'a>> {
        let waits = matches!(computer.way, Way::NotConfirmed(why) if why != Doubt::Disputed);
        let is_there = computer.unnamed.is_none() && computer.is_undoubted();
        if !waits || !is_there || person.account.as_str() == own.account_id {
            return None;
        }
        // It has to be able to lock a word, and to be there for its person to go to.
        let can =
            |c: &&KnownComputer| c.way.may_introduce() && c.key.is_some() && c.unnamed.is_none();
        let another = person.computers.iter().find(can);
        Some(another.map_or(WaitsFor::APress, WaitsFor::Another))
    }

    /// "It is elif" (N-4); `false` where that is not offered.
    pub(super) fn press(&mut self, own: &Account, device: &str, now: i64) -> bool {
        let place = DeviceId::read(device).ok().and_then(|d| self.place(&d));
        let Some((who, its)) = place else {
            return false;
        };
        let person = &self.people[who];
        if self.waits_for(own, person, &person.computers[its]) != Some(WaitsFor::APress) {
            return false;
        }
        let computer = &mut self.people[who].computers[its];
        (computer.way, computer.since_ms) = (Way::Press, now);
        self.people[who].is_within_its_room();
        self.notes_who_has_a_key();
        true
    }

    /// The computers with which this one could compare: of `account`, or its own others. However
    /// they are known: that is what comparing is for.
    pub(super) fn to_compare(&self, own: &Account, account: Option<&str>) -> Vec<There> {
        let account = account.unwrap_or(&own.account_id);
        let mut people = self.people.iter();
        let person = people.find(|p| p.account.as_str() == account);
        let named = person.into_iter().flat_map(|p| {
            let its = p.computers.iter().filter(|c| c.unnamed.is_none());
            its.filter_map(|c| c.there(&p.account))
        });
        named.collect()
    }

    /// The two compared, and the key of the list is right; `false` if it is not on it any more.
    pub(super) fn has_compared(&mut self, own: &Account, device: &DeviceId, now: i64) -> bool {
        let Some((who, its)) = self.place(device) else {
            return false;
        };
        self.removed.retain(|d| d != device);
        if self.people[who].account.as_str() == own.account_id {
            (self.joins, self.takes_a_list) = (None, None);
        }
        let computer = &mut self.people[who].computers[its];
        (computer.way, computer.since_ms) = (Way::Code, now);
        (computer.told_other, computer.removed_by) = (None, None);
        self.people[who].is_within_its_room();
        self.notes_who_has_a_key();
        true
    }

    /// The code was right, and the key that came with it was another one.
    pub(super) fn has_another_key(&mut self, device: &DeviceId, now: i64) {
        if let Some(computer) = self.computer(device) {
            computer.told_other.get_or_insert(now);
        }
    }

    /// Whom this computer knows, for one of its own that has just joined, in parts that fit into a
    /// note each. A press is not passed on, nor anybody in doubt: the new one asks for itself.
    pub(super) fn list_for(&self, new: &DeviceId) -> Vec<Vec<PersonComputers>> {
        let passed_on =
            |c: &&KnownComputer| c.way.is_known() && c.way != Way::Press && c.device != *new;
        let people = self.people.iter().filter(|p| !p.same_login).map(|p| {
            let its = p.computers.iter().filter(passed_on).map(|c| ComputerKey {
                device: c.device.clone().into(),
                name: c.name.clone(),
                key: c.key.clone().map(String::from),
            });
            PersonComputers {
                account: p.account.clone().into(),
                login: p.login.clone(),
                computers: its.collect(),
            }
        });
        let (mut parts, mut filled) = (vec![Vec::new()], 0);
        for person in people {
            let size = serde_json::to_vec(&person).map_or(PART, |text| text.len());
            // Nobody has so many computers; the server lets nobody.
            if size > PART {
                tracing::warn!("somebody with too many computers is not in the list");
                continue;
            }
            if filled + size > PART {
                parts.push(Vec::new());
                filled = 0;
            }
            filled += size;
            parts.last_mut().unwrap_or(&mut Vec::new()).push(person);
        }
        parts
    }

    /// The list of an earlier computer of this account, or a part of it (N-5). It adds whom nobody
    /// named here so far. Of whoever stands here it makes nothing better: where it says something
    /// else, nothing goes there until people have compared. `since`: when its first part came.
    /// Whoever is in no part is new in the team, for the earlier computer does not know them.
    pub(super) fn takes_list(
        &mut self,
        own: &Account,
        people: &[PersonComputers],
        since: Option<i64>,
        at: At,
    ) {
        let (first_ms, now) = (since.unwrap_or(at.now), at.now);
        let is_own = |account: &AccountId| account.as_str() == own.account_id;
        if since.is_none() {
            for person in self.people.iter_mut().filter(|p| !is_own(&p.account)) {
                let teams = person.teams.values_mut();
                teams.for_each(|came| *came = Some(came.unwrap_or(now)));
            }
        }
        for said in people.iter().filter_map(Said::read) {
            if !is_login(said.login) {
                continue;
            }
            let there = self.people.iter().position(|p| p.account == said.account);
            if there.is_none() && self.people.len() >= MOST {
                continue;
            }
            let who = there.unwrap_or_else(|| {
                let (account, login) = (said.account.clone(), said.login.to_owned());
                self.people.push(Person::new(account, login));
                self.people.len() - 1
            });
            let person = &mut self.people[who];
            for came in person.teams.values_mut() {
                came.take_if(|at| *at == first_ms);
            }
            if !is_own(&said.account) {
                person.has_the_login(said.login, now);
            }
            let named: BTreeSet<_> = said.computers.iter().map(|c| &c.device).collect();
            for computer in &mut person.computers {
                if computer.way == Way::FirstSight && !named.contains(&computer.device) {
                    computer.is_in_doubt(Doubt::New, now);
                }
            }
            for computer in &said.computers {
                self.is_listed(own, (who, there.is_none()), computer, at);
            }
        }
        self.notes_who_has_a_key();
    }

    /// The same list where it is not taken: only what it has otherwise is noted, as if it were.
    pub(super) fn compares_list(&mut self, own: &Account, people: &[PersonComputers], at: At) {
        // A computer that was there before has its own name for them, and they may have changed it.
        let is_new = self.logged_in_lately(at.now);
        for said in people.iter().filter_map(Said::read) {
            let Some(who) = self.people.iter().position(|p| p.account == said.account) else {
                continue;
            };
            let is_own = said.account.as_str() == own.account_id;
            if is_new && !is_own && is_login(said.login) {
                self.people[who].has_the_login(said.login, at.now);
            }
            let person = &mut self.people[who];
            for said in &said.computers {
                let its = person
                    .computers
                    .iter_mut()
                    .find(|c| c.device == said.device);
                if let (Some(computer), Some(key)) = (its, &said.key)
                    && !computer.way.needs_a_code()
                {
                    computer.has_the_key(key, at.now);
                }
            }
        }
    }

    fn is_listed(&mut self, own: &Account, whose: (usize, bool), said: &SaidComputer, at: At) {
        let ((who, is_new), now) = (whose, at.now);
        if self.is_here(own, &said.device) {
            return;
        }
        let Some((owner, its)) = self.place(&said.device) else {
            let (device, name) = (said.device.clone(), shown_name(said.name));
            let way = match is_new {
                true => Way::FirstSight,
                false => Way::NotConfirmed(Doubt::New),
            };
            if self.people[who].has_room(way) {
                self.people[who].computers.push(KnownComputer {
                    key: said.key.clone(),
                    unnamed: Some(now),
                    by_word: true,
                    ..KnownComputer::new(device, name, way, now)
                });
            }
            return;
        };
        let computer = &mut self.people[owner].computers[its];
        if owner != who || computer.way.needs_a_code() {
            return;
        }
        let Some(named) = &said.key else { return };
        match computer.key {
            Some(_) => computer.has_the_key(named, now),
            None => computer.has_its_first_key(named, at),
        }
    }
}

#[cfg(test)]
mod tests;
