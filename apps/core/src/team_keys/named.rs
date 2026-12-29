//! What the server names on this link (`conversation-10` 4.2 `computers`): put together, and given
//! to the list of known computers. What an earlier link brought does not count for the next (R-5).

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use weavr_client::now_ms;
use weavr_protocol::{ComputersBody, Envelope, Kind, PersonComputers, RELAY_ACCOUNT};

use super::joining::{Joins, Moment};
use super::key::{Keeper, Own};
use super::known::{self, At, Known, MOST, Whole};
use super::who::Here;
use crate::account::Account;
use crate::kept;
use crate::paths::StatePaths;

/// The first day is over so long after the list began, and with the link if that ends sooner (N-1).
const FIRST_DAY_MS: i64 = 10 * 60 * 1000;

/// The keys of this computer and what is known of others, for the account that is linked.
pub(crate) struct Keys {
    pub(super) paths: StatePaths,
    pub(super) keeper: Keeper,
    /// Whether the last day of messages that are not locked is over (3.5).
    last_day_over: Box<dyn Fn() -> bool + Send + Sync>,
    link: Mutex<Option<OnLink>>,
    /// The list as it was read last, for which account, and at which count of changes.
    read: Mutex<Option<(u64, String, Arc<Known>)>>,
    pub(super) joins: Mutex<Joins>,
}

/// A team, or, without one, the account itself.
type About = Option<String>;

pub(super) struct OnLink {
    pub(super) account: Account,
    pub(super) own: Own,
    /// This computer as earlier registrations that have still to introduce this one (K-3).
    pub(super) earlier: Vec<Here>,
    /// When the list began, if that was on this link (N-1).
    began_ms: Option<i64>,
    /// Of whom the whole was named and taken.
    told: BTreeSet<About>,
    /// Teams of which the server names nobody: this account is not in them any more.
    left: BTreeSet<String>,
    /// What came so far of a whole that goes on; `None` where something of it was refused, and
    /// what is still to come of it is not the whole.
    parts: BTreeMap<About, Option<Vec<PersonComputers>>>,
    /// What could not be written down; the next turn tries again.
    unwritten: BTreeMap<About, Vec<PersonComputers>>,
    /// It named more than any server has: nothing more is taken on this link.
    given_up: bool,
}

impl OnLink {
    fn new(account: Account, own: Own) -> OnLink {
        OnLink {
            account,
            own,
            earlier: Vec::new(),
            began_ms: None,
            told: BTreeSet::new(),
            left: BTreeSet::new(),
            parts: BTreeMap::new(),
            unwritten: BTreeMap::new(),
            given_up: false,
        }
    }

    /// Puts an envelope to those before it; the people once all of them are there.
    fn join(&mut self, about: &About, body: serde_json::Value) -> Option<Vec<PersonComputers>> {
        if self.given_up {
            return None;
        }
        // Said also where the rest cannot be read, so that the end of it is found.
        let more = body["more"] == true;
        let body = serde_json::from_value::<ComputersBody>(body);
        let body = body.ok().filter(ComputersBody::is_valid);
        let before = self.parts.remove(about).unwrap_or(Some(Vec::new()));
        let people = before.zip(body).map(|(mut people, body)| {
            people.extend(body.people);
            people
        });
        if people.is_none() {
            self.refuse(about, "not valid");
        }
        if !more {
            return people;
        }
        self.parts.insert(about.clone(), people);
        let waiting = self.parts.values().flatten().flatten();
        let waiting: usize = waiting.map(|p| 1 + p.computers.len()).sum();
        if self.parts.len() + waiting > 2 * MOST {
            tracing::warn!("the server names computers without an end");
            self.told.clear();
            self.parts.clear();
            self.unwritten.clear();
            self.given_up = true;
        }
        None
    }

    /// What was named before is not how it is now, and how it is now nobody knows.
    fn refuse(&mut self, about: &About, why: &str) {
        tracing::warn!(why, "what the server names as computers is not taken");
        self.told.remove(about);
        self.unwritten.remove(about);
    }
}

impl Keys {
    pub(crate) fn new(
        paths: &StatePaths,
        last_day_over: Box<dyn Fn() -> bool + Send + Sync>,
    ) -> Keys {
        Keys {
            paths: paths.clone(),
            keeper: Keeper::of(paths),
            last_day_over,
            link: Mutex::new(None),
            read: Mutex::default(),
            joins: Mutex::default(),
        }
    }

    /// What is known for `account`.
    pub(crate) fn known(&self, account: &Account) -> io::Result<Arc<Known>> {
        let mut read = self.read.lock().unwrap_or_else(PoisonError::into_inner);
        // Before the file: what changes meanwhile is read again the next time.
        let (changes, id) = (known::changes(), kept::id(account));
        if let Some((at, whose, known)) = &*read
            && (*at, whose) == (changes, &id)
        {
            return Ok(Arc::clone(known));
        }
        *read = None;
        let known = Arc::new(known::of(&self.paths, account)?);
        *read = Some((changes, id, Arc::clone(&known)));
        Ok(known)
    }

    /// Whether nobody was ever known here for `account`, nor for another one with its login. Only
    /// then can a server that does not know locked messages be taken at its word (3.5). An error:
    /// the list cannot be read, and nobody can tell.
    pub(crate) fn knows_nobody(&self, account: &Account) -> io::Result<bool> {
        known::is_nobody_known(&self.paths, account)
    }

    /// Whether the server said on this link that this account is not in `team` any more.
    pub(crate) fn has_left(&self, team: &str) -> bool {
        self.link().as_ref().is_some_and(|l| l.left.contains(team))
    }

    /// Now, for what is learnt from another computer and not from the server.
    pub(super) fn at(&self, now: Moment) -> At {
        At {
            now: now.ms(),
            first_day: false,
            last_day_over: (self.last_day_over)(),
        }
    }

    pub(super) fn link(&self) -> MutexGuard<'_, Option<OnLink>> {
        self.link.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A link of `account` is about to begin. Gives the public key that it names, if there is one.
    pub(crate) fn begins(&self, account: &Account) -> Option<String> {
        // The store is not asked again for each new link of one login.
        let before = self.link().take().filter(|link| link.account == *account);
        let own = match before.map(|link| link.own) {
            Some(Own::Ready(here)) => Own::Ready(here),
            _ => self.keeper.own(account),
        };
        let public = match &own {
            Own::Ready(here) => Some(here.key.public().clone().into()),
            _ => None,
        };
        let earlier = match &own {
            Own::Ready(_) => self.keeper.earlier(account).unwrap_or_else(|e| {
                tracing::warn!(kind = ?e.kind(), "an earlier key for the team cannot be read now");
                Vec::new()
            }),
            _ => Vec::new(),
        };
        let link = OnLink::new(account.clone(), own);
        self.is_linked_as(OnLink { earlier, ..link });
        public
    }

    /// The list goes on with the one of another account before the server says anything (N-13).
    fn is_linked_as(&self, link: OnLink) {
        let goes_on = known::change_beside(&self.paths, &link.account, |known, others| {
            known.goes_on(&link.account, others.values(), now_ms());
        });
        if let Err(e) = goes_on {
            tracing::warn!(kind = ?e.kind(), "whether a list goes on cannot be told now");
        }
        *self.link() = Some(link);
        self.joins().begins();
    }

    /// As [`Keys::begins`], with a key that no store was asked for.
    #[cfg(test)]
    pub(crate) fn begins_with(&self, account: &Account, own: Own) {
        self.is_linked_as(OnLink::new(account.clone(), own));
    }

    /// The account that was linked is not the one in use any more; its key is forgotten here.
    pub(crate) fn ends(&self) {
        *self.link() = None;
        *self.joins() = Joins::default();
    }

    /// The key of the account that is linked, or why there is none; `None` before its first link.
    pub(crate) fn own(&self) -> Option<Own> {
        self.link().as_ref().map(|link| link.own.clone())
    }

    /// Whether the server named the people of `team` on this link, or, without one, the computers
    /// of the account itself. Before that nobody can tell who reads there.
    pub(crate) fn is_told(&self, team: Option<&str>) -> bool {
        let about = team.map(str::to_owned);
        let link = self.link();
        link.as_ref().is_some_and(|link| link.told.contains(&about))
    }

    /// Takes what the server names; `false` if the envelope is about something else.
    pub(crate) fn on_envelope(&self, envelope: &Envelope) -> bool {
        if envelope.kind != Kind::Computers {
            return false;
        }
        // Only the server's own word: a teammate names no computers.
        if envelope.sender_account_id.as_deref() != Some(RELAY_ACCOUNT) {
            tracing::warn!("computers that somebody else names are not taken");
            return true;
        }
        if let Some(link) = self.link().as_mut()
            && let Some(people) = link.join(&envelope.team_id, envelope.body.clone())
        {
            self.take(link, envelope.team_id.clone(), people);
        }
        true
    }

    /// Tries again what could not be read or written down. `true`: the key is there now, and the
    /// server was not told of it when this link began.
    pub(crate) fn turn(&self) -> bool {
        let link = self
            .link()
            .as_ref()
            .map(|l| (l.account.clone(), l.own.clone()));
        // `NotKept` too: a login can be given to a store that lasts later on.
        let stuck = link.filter(|(_, own)| !matches!(own, Own::Ready(_) | Own::Lost));
        // Not while the link is held: the secure store can take long.
        let now = stuck.map(|(account, _)| (self.keeper.own(&account), account));
        let is_back = now.is_some_and(|(own, account)| {
            let mut link = self.link();
            let its = link.as_mut().filter(|link| link.account == account);
            its.is_some_and(|link| {
                link.own = own;
                matches!(link.own, Own::Ready(_))
            })
        });
        if let Some(link) = self.link().as_mut() {
            for (team, people) in std::mem::take(&mut link.unwritten) {
                self.take(link, team, people);
            }
        }
        is_back
    }

    fn take(&self, link: &mut OnLink, team: About, people: Vec<PersonComputers>) {
        link.unwritten.remove(&team);
        let whole = Whole { team, people };
        let now = now_ms();
        let last_day_over = (self.last_day_over)();
        let written = known::change_beside(&self.paths, &link.account, |known, others| {
            // Also here: when the link began, the lists could perhaps not be read.
            known.goes_on(&link.account, others.values(), now);
            let begins = !known.begun;
            let lasts = |began: i64| (0..FIRST_DAY_MS).contains(&(now - began));
            let first_day = begins || link.began_ms.is_some_and(lasts);
            let at = At {
                now,
                first_day,
                last_day_over,
            };
            known.take(&link.account, &whole, at).map(|()| begins)
        });
        match written {
            Ok(Ok(begins)) => {
                if begins {
                    link.began_ms = Some(now);
                }
                if let Some(team) = &whole.team {
                    match whole.people.is_empty() {
                        true => drop(link.left.insert(team.clone())),
                        false => drop(link.left.remove(team)),
                    }
                }
                link.told.insert(whole.team);
            }
            Ok(Err(why)) => link.refuse(&whole.team, why),
            // Nobody becomes known by what a restart would forget.
            Err(e) => {
                tracing::warn!(kind = ?e.kind(), "the list of known computers was not written");
                link.told.remove(&whole.team);
                link.unwritten.insert(whole.team, whole.people);
            }
        }
    }
}

#[cfg(test)]
mod tests;
