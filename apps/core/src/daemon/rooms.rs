//! The teams and people whose rooms the owner's phone shows (`conversation-9`). The relay knows
//! them; it is asked while a phone looks at messages, and what it said is used again for a moment.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;

use super::DaemonHandler;
use crate::desk::text;
use crate::ipc::{RelayError, Request, Response};
use crate::remote_access::messages::{Person, Teams};
use crate::remote_access::ops::No;

/// So long an answer of the relay is good enough.
const FRESH: Duration = Duration::from_secs(60);
/// And after so long it is asked again when it gave none.
const AGAIN: Duration = Duration::from_secs(15);

#[derive(Default)]
pub(super) struct Rooms(Mutex<Known>);

/// What is known, all of it of one account.
#[derive(Default)]
struct Known {
    account: String,
    teams: Arc<Teams>,
    /// When the teams are to be asked for again.
    due: Option<Instant>,
    people: HashMap<String, (Instant, Vec<Person>)>,
}

impl Rooms {
    fn of(&self, account: &str) -> MutexGuard<'_, Known> {
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if known.account != account {
            *known = Known {
                account: account.to_owned(),
                ..Known::default()
            };
        }
        known
    }
}

impl DaemonHandler {
    /// What is known of the teams now. Asks the relay beside that if it is time to.
    pub(super) fn teams_of(&self, account: &str) -> Arc<Teams> {
        let mut known = self.rooms.of(account);
        let now = Instant::now();
        if known.due.is_none_or(|due| due <= now)
            && let Some(me) = self.me.upgrade()
        {
            // Nobody else asks meanwhile.
            known.due = Some(now + FRESH);
            let account = account.to_owned();
            self.runtime.spawn_blocking(move || me.ask_teams(&account));
        }
        Arc::clone(&known.teams)
    }

    fn ask_teams(&self, account: &str) {
        let teams = self.read_teams(account);
        let mut known = self.rooms.of(account);
        match teams {
            Ok(teams) => known.teams = Arc::new(teams),
            Err(_) => known.due = Some(Instant::now() + AGAIN),
        }
    }

    fn read_teams(&self, account: &str) -> Result<Teams, No> {
        let Response::Teams { teams, active } = asked(self.read_account(Request::Teams))? else {
            return Err(No::refused("internal"));
        };
        let teams = teams.iter().map(|t| (text(t, "id"), text(t, "name")));
        let mut teams: Vec<(String, String)> = teams.filter(|(id, _)| !id.is_empty()).collect();
        teams.sort_by_key(|(id, _)| Some(id) != active.as_ref());
        let people = match teams.first() {
            Some((first, _)) => self.people_of(account, first)?,
            None => Vec::new(),
        };
        if !self.is_here(account) {
            return Err(No::refused("not_allowed"));
        }
        Ok(Teams { teams, people })
    }

    /// The people of a team without `account`; waits for the relay if nobody asked lately.
    pub(super) fn people_of(&self, account: &str, team: &str) -> Result<Vec<Person>, No> {
        if let Some((at, people)) = self.rooms.of(account).people.get(team)
            && at.elapsed() < FRESH
        {
            return Ok(people.clone());
        }
        let members = Request::TeamMembers {
            team: team.to_owned(),
        };
        let reply = asked(self.read_account(members))?;
        let Response::Json { value } = reply else {
            return Err(No::refused("internal"));
        };
        if !self.is_here(account) {
            return Err(No::refused("not_allowed"));
        }
        let people = people_in(&value, account);
        let mut known = self.rooms.of(account);
        let answer = (Instant::now(), people.clone());
        known.people.insert(team.to_owned(), answer);
        Ok(people)
    }
}

impl DaemonHandler {
    /// The relay was asked as whoever is here now: its answer is theirs.
    fn is_here(&self, account: &str) -> bool {
        crate::account::load(&self.paths).is_some_and(|a| a.account_id == account)
    }
}

fn people_in(members: &Value, account: &str) -> Vec<Person> {
    let all = members.as_array().into_iter().flatten();
    let all = all.map(|m| Person {
        account: text(m, "account_id"),
        login: text(m, "login"),
    });
    all.filter(|p| p.account != account && !p.account.is_empty() && !p.login.is_empty())
        .collect()
}

/// The answer, or why there is none, in the words of the contract.
fn asked(reply: Response) -> Result<Response, No> {
    match reply {
        Response::Error { code } => Err(No::refused(code)),
        Response::RelayRefused { error } => Err(No::refused(match error {
            RelayError::Unauthorized => "unauthenticated".to_owned(),
            RelayError::Unreachable(_) => "server_unreachable".to_owned(),
            RelayError::Failed(_, code) => code,
        })),
        reply => Ok(reply),
    }
}
