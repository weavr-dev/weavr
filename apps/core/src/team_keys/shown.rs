//! What a person gets to see of the list of known computers: the list itself, and a line for each
//! case of `conversation-10` section 5 that is about a computer. Pure: made anew for each answer.

use weavr_client::{KnownBy, KnownPerson, LineCase, TalkLine};

use super::known::{Doubt, Known, KnownComputer, Person, Way};
use super::who::DeviceId;
use super::word::WaitsFor;
use crate::account::Account;

/// So long a room says what happened once: who is away for some days still sees it.
const FORTNIGHT_MS: i64 = 14 * 24 * 3600 * 1000;
/// So long the others of an account have to answer a new computer, before it asks for its code.
const ANSWER_WITHIN_MS: i64 = 15_000;

impl Known {
    /// The people of `team`, or the person of this computer alone.
    pub(super) fn shown(&self, own: &Account, team: Option<&str>) -> Vec<KnownPerson> {
        let is_meant = |p: &&Person| match team {
            Some(team) => p.teams.contains_key(team),
            None => p.account.as_str() == own.account_id,
        };
        let people = self.people.iter().filter(is_meant);
        people
            .map(|person| self.person_shown(own, person))
            .collect()
    }

    /// One computer, with the account and the login of its person.
    pub(super) fn shown_one(
        &self,
        own: &Account,
        device: &str,
    ) -> Option<(String, String, weavr_client::KnownComputer)> {
        let mut people = self.people.iter().map(|p| self.person_shown(own, p));
        people.find_map(|person| {
            let mut computers = person.computers.into_iter();
            let computer = computers.find(|c| c.device == device)?;
            Some((person.account, person.login, computer))
        })
    }

    fn person_shown(&self, own: &Account, person: &Person) -> KnownPerson {
        // One that others only ever said to be gone has no name.
        let named = person.computers.iter().filter(|c| !c.name.is_empty());
        let computers = named.map(|c| weavr_client::KnownComputer {
            device: c.device.as_str().to_owned(),
            name: c.called.as_ref().unwrap_or(&c.name).clone(),
            known: known_by(c.way),
            has_key: c.key.is_some(),
            by_press: self.waits_for(own, person, c) == Some(WaitsFor::APress),
            before: c.called.is_some().then(|| c.name.clone()),
            since_ms: c.first_ms,
        });
        KnownPerson {
            account: person.account.as_str().to_owned(),
            login: person.login.clone(),
            computers: computers.collect(),
        }
    }

    /// How each computer is known, as far as there is something to say. What the server names, and
    /// somebody new, have their lines beside those of messages. `used_up`: since when the code that
    /// is shown here does not work any more.
    pub(crate) fn lines(&self, own: &Account, used_up: Option<i64>, now: i64) -> Vec<TalkLine> {
        let mut lines = Vec::new();
        for person in &self.people {
            let is_own = person.account.as_str() == own.account_id;
            // Nobody who shares no team with this account has a room.
            if !is_own && person.teams.is_empty() {
                continue;
            }
            for computer in &person.computers {
                let said = self.cases(own, person, computer, now).into_iter();
                lines.extend(said.flatten().map(|(case, at_ms, other)| TalkLine {
                    room: (!is_own).then(|| person.account.as_str().to_owned()),
                    account: Some(person.account.as_str().to_owned()),
                    login: Some(person.login.clone()),
                    device: Some(computer.device.as_str().to_owned()),
                    computer: Some(computer.in_words()),
                    other,
                    ..line(case, at_ms)
                }));
            }
        }
        if let Some(at) = self.asks_for_its_code(own, now) {
            lines.push(line(LineCase::OwnNotJoined, at));
        }
        if let Some(at) = self.went_on.filter(|at| is_news(*at, now)) {
            lines.push(line(LineCase::WentOn, at));
        }
        if let Some(at) = self.first_day_again.filter(|at| is_news(*at, now)) {
            lines.push(line(LineCase::FirstDayAgain, at));
        }
        lines.extend(used_up.map(|at| line(LineCase::CodeUsedUp, at)));
        lines
    }

    /// What there is to say of one computer: how it is known, and its key.
    fn cases(
        &self,
        own: &Account,
        person: &Person,
        computer: &KnownComputer,
        now: i64,
    ) -> [Option<(LineCase, i64, Option<String>)>; 2] {
        let is_own = person.account.as_str() == own.account_id;
        let joins = self.joins.as_ref().map(DeviceId::as_str);
        let since = computer.since_ms;
        let case = match computer.way {
            _ if computer.name.is_empty() => None,
            Way::Code => is_news(since, now).then_some(LineCase::Compared),
            // Its person knows what they took out here.
            Way::Gone if is_own && computer.removed_by.is_none() => None,
            Way::Gone => is_news(since, now).then_some(LineCase::ComputerRemoved),
            Way::NotConfirmed(Doubt::Disputed) => Some(LineCase::ComputerRemoved),
            // The new one here is this computer itself, and it asks for its own code.
            Way::NotConfirmed(_) if is_own && joins == Some(&*own.device_id) => None,
            // One without a key can show no code. `weavr devices` has it.
            Way::NotConfirmed(_) if is_own => {
                let can = computer.key.is_some() && computer.unnamed.is_none();
                (can && computer.is_undoubted()).then_some(LineCase::OwnNewComputer)
            }
            Way::NotConfirmed(why) => match self.waits_for(own, person, computer) {
                Some(WaitsFor::Another(other)) => {
                    let new = (LineCase::NewComputer, since, Some(other.in_words()));
                    return [Some(new), None];
                }
                Some(WaitsFor::APress) => Some(match why {
                    Doubt::LateKey => LineCase::FirstKeyLate,
                    Doubt::SameLogin => LineCase::OtherAccount,
                    Doubt::New | Doubt::Disputed => LineCase::NewComputerAlone,
                }),
                None => None,
            },
            // The server alone brought it in, and it reads along (N-1).
            Way::FirstSight if is_own => {
                let reads = computer.unnamed.is_none() && computer.is_undoubted();
                (reads && is_news(since, now)).then_some(LineCase::OwnFirstSeen)
            }
            Way::FirstSight | Way::Introduced | Way::Press => None,
        };
        // Another key that the server names has its line where all of its words have theirs.
        let key = computer.told_other;
        [
            case.map(|case| (case, since, None)),
            key.map(|at| (LineCase::OtherKey, at, None)),
        ]
    }

    /// Since when this computer is new in its account and nobody has answered that they know it;
    /// `None` also where nobody is there who could take its code (N-5).
    fn asks_for_its_code(&self, own: &Account, now: i64) -> Option<i64> {
        let joins = self.joins.as_ref()?;
        let since = self.joins_since;
        let has_waited = now - since >= ANSWER_WITHIN_MS;
        let could =
            |c: &KnownComputer| c.key.is_some() && c.unnamed.is_none() && c.way != Way::Gone;
        let mut people = self.people.iter();
        let me = people.find(|p| p.account.as_str() == own.account_id)?;
        let is_here = joins.as_str() == own.device_id;
        let asks = is_here && has_waited && me.computers.iter().any(could);
        asks.then_some(since)
    }
}

fn is_news(at: i64, now: i64) -> bool {
    now - at < FORTNIGHT_MS
}

fn known_by(way: Way) -> KnownBy {
    match way {
        Way::FirstSight => KnownBy::FirstSight,
        Way::Code => KnownBy::Code,
        Way::Introduced => KnownBy::Introduced,
        Way::Press => KnownBy::Press,
        Way::NotConfirmed(_) => KnownBy::NotConfirmed,
        Way::Gone => KnownBy::Gone,
    }
}

fn line(case: LineCase, at_ms: i64) -> TalkLine {
    TalkLine {
        case,
        at_ms,
        room: None,
        account: None,
        login: None,
        device: None,
        computer: None,
        other: None,
    }
}

#[cfg(test)]
mod tests;
