//! What a room says about computers and locked messages, as far as it comes from the messages and
//! from what the server names (`conversation-10` section 5). Pure: made anew for each answer.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use weavr_client::{LineCase, TalkLine};

use super::sealed::{Look, Way};
use crate::team_keys::{KnownComputer, Person};

const HOUR_MS: i64 = 3600 * 1000;
pub(super) const DAY_MS: i64 = 24 * HOUR_MS;
/// So long a room says what happened once: somebody who is away for some days still sees it.
const FORTNIGHT_MS: i64 = 14 * DAY_MS;

/// Something that happened, and is not to be seen in the list of known computers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Noticed {
    /// The account of this computer.
    pub of: String,
    pub case: LineCase,
    pub room: Option<String>,
    /// Whom it is about.
    pub account: String,
    pub device: Option<String>,
    /// For [`LineCase::OtherLogin`]: the login that the server has now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub called: Option<String>,
    pub at_ms: i64,
}

impl Noticed {
    fn lasts(&self) -> i64 {
        match self.case {
            LineCase::OtherLogin => FORTNIGHT_MS,
            _ => DAY_MS,
        }
    }

    pub fn is_over(&self, now: i64) -> bool {
        now - self.at_ms >= self.lasts()
    }
}

/// Notes `new`, at most once an hour for each person and case (M-4). That somebody has another login
/// is news once: as long as the server says the same one, the note stays as it is.
pub(super) fn notice(all: &mut Vec<Noticed>, new: Noticed) -> bool {
    let same = |n: &Noticed| (&n.of, n.case, &n.account) == (&new.of, new.case, &new.account);
    if let Some(before) = all.iter_mut().find(|n| same(n)) {
        let is_soon = (0..HOUR_MS).contains(&(new.at_ms - before.at_ms));
        let is_said = is_soon || new.case == LineCase::OtherLogin;
        if is_said && before.called == new.called {
            return false;
        }
        *before = new;
        return true;
    }
    all.push(new);
    true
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

fn about(person: &Person, case: LineCase, at_ms: i64) -> TalkLine {
    TalkLine {
        account: Some(person.account.as_str().to_owned()),
        login: Some(person.login.clone()),
        ..line(case, at_ms)
    }
}

/// What holds for this whole computer, since `at_ms`.
pub(super) fn of_here(case: LineCase, at_ms: i64) -> TalkLine {
    line(case, at_ms)
}

/// All lines while the list can be read.
pub(super) fn all(
    look: &Look,
    noticed: &[Noticed],
    used_up: Option<i64>,
    now: i64,
) -> Vec<TalkLine> {
    let mut lines = of_people(look, now);
    // What a computer waits for is decided where it is confirmed (N-4), so its line is, too.
    let its = look.known.lines(&look.me, used_up, now).into_iter();
    lines.extend(its.filter(|line| !is_about_one_as_before(look, line)));
    lines.extend(noticed.iter().filter(|n| !n.is_over(now)).filter_map(|n| {
        let person = look.known.person(&n.account)?;
        let named = person.computers.iter();
        let mut named = named.filter(|c| Some(c.device.as_str()) == n.device.as_deref());
        let mut line = about(person, n.case, n.at_ms);
        line.room.clone_from(&n.room);
        line.device.clone_from(&n.device);
        line.computer = named.next().map(KnownComputer::in_words);
        if let Some(called) = &n.called {
            line.other = line.login.replace(called.clone());
        }
        Some(line)
    }));
    // A press on one of them asks for a computer, so of two alike the first is enough.
    let mut seen = BTreeSet::new();
    let which = |l: &TalkLine| {
        let named = (l.room.clone(), l.account.clone(), l.device.clone());
        (format!("{:?}", l.case), named)
    };
    lines.retain(|l| seen.insert(which(l)));
    lines
}

/// Whether it asks about a new computer whose messages are shown as before (3.5).
fn is_about_one_as_before(look: &Look, line: &TalkLine) -> bool {
    let person = line.account.as_deref().and_then(|a| look.known.person(a));
    person.is_some_and(|person| {
        let mut all = person.computers.iter();
        let its = all.find(|c| Some(c.device.as_str()) == line.device.as_deref());
        its.is_some_and(|computer| look.is_as_before(person, computer))
    })
}

fn of_people(look: &Look, now: i64) -> Vec<TalkLine> {
    let mut lines = Vec::new();
    for person in &look.known.people {
        let account = person.account.as_str();
        // What is about one's own computers belongs to no room.
        let is_own = account == look.me.account_id;
        let own_room = (!is_own).then(|| account.to_owned());
        for computer in &person.computers {
            let of_it = |case, at_ms| TalkLine {
                room: own_room.clone(),
                device: Some(computer.device.as_str().to_owned()),
                computer: Some(computer.in_words()),
                ..about(person, case, at_ms)
            };
            if let Some(at) = computer.other_key {
                lines.push(of_it(LineCase::OtherKey, at));
            }
            // N-9; and N-4: next to one that waits for a press it is the reason to call.
            let waits = person.computers.iter().any(|c| !c.way.is_known());
            if let Some(at) = computer.unnamed.filter(|_| computer.way.is_known())
                && (waits || now - at < FORTNIGHT_MS)
            {
                lines.push(of_it(LineCase::ComputerNotNamed, at));
            }
        }
        if is_own {
            continue;
        }
        for (team, came) in &person.teams {
            if let Some(at) = came.filter(|at| now - at < FORTNIGHT_MS) {
                lines.push(TalkLine {
                    room: Some(team.clone()),
                    ..about(person, LineCase::NewPerson, at)
                });
            }
            let Some(case) = at_the_field(look, team, person) else {
                continue;
            };
            let since = person.computers.iter().map(|c| c.since_ms).max();
            for room in [account, team] {
                lines.push(TalkLine {
                    room: Some(room.to_owned()),
                    ..about(person, case, since.unwrap_or(0))
                });
            }
        }
    }
    let its = look.known.registrations.iter();
    let mut its = its.filter(|r| r.device.as_str() == look.me.device_id);
    if let Some(at) = its.next().and_then(|own| own.other_key) {
        lines.push(TalkLine {
            account: Some(look.me.account_id.clone()),
            login: Some(look.me.login.clone()),
            device: Some(look.me.device_id.clone()),
            computer: Some(look.me.device_name.clone()),
            ..line(LineCase::OtherKey, at)
        });
    }
    let here = look.nothing_locked_here();
    if let Some(case) = here.or(look.nobody_is_named()) {
        lines.push(line(case, 0));
    }
    lines
}

/// What becomes of that which is written to `person` in `team` now, where it is not simply locked.
fn at_the_field(look: &Look, team: &str, person: &Person) -> Option<LineCase> {
    if look.nothing_locked_here().is_some() {
        return None;
    }
    match look.way(team, person.account.as_str()) {
        Way::Unlocked => Some(LineCase::NotLocked),
        // That it waits for a confirmation says the line of that computer.
        Way::Waits if !look.seals && person.has_key() => Some(LineCase::ServerTooOld),
        Way::Waits if !person.has_key() && !person.is_doubted() => Some(LineCase::NoKey),
        _ => None,
    }
}
