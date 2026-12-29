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

/// Without those whom this computer does not know: they cannot be written to alone yet, and the
/// phone could not say so (`conversation-10` N-11).
fn people_in(members: &Value, account: &str) -> Vec<Person> {
    let all = members.as_array().into_iter().flatten();
    let all = all.filter(|m| m["known"] != false);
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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use serde_json::json;

    use super::*;
    use crate::ipc::refusal;

    #[test]
    fn people_are_the_others_who_have_a_name() {
        let members = json!([{"account_id": "acc_1", "login": "can", "role": "owner"},
            {"account_id": "acc_2", "login": "elif"}, {"account_id": "acc_3"},
            {"login": "deniz"}, {"account_id": "acc_4", "login": "mert", "known": false}, 7]);
        let elif = Person {
            account: "acc_2".into(),
            login: "elif".into(),
        };
        assert_eq!(people_in(&members, "acc_1"), [elif]);
        assert_eq!(people_in(&json!({"error": "x"}), "acc_1"), []);
    }

    #[test]
    fn why_the_relay_said_nothing_has_a_code() {
        let relay = |error| Response::RelayRefused { error };
        for (reply, code) in [
            (refusal("not_logged_in"), "not_logged_in"),
            (relay(RelayError::Unauthorized), "unauthenticated"),
            (
                relay(RelayError::Unreachable("10.0.0.1".into())),
                "server_unreachable",
            ),
            (
                relay(RelayError::Failed(404, "not_found".into())),
                "not_found",
            ),
        ] {
            assert_eq!(asked(reply), Err(No::refused(code)));
        }
    }

    /// Nothing of an account is for the next one here.
    #[test]
    fn what_is_known_belongs_to_one_account() {
        let rooms = Rooms::default();
        let teams = Arc::new(Teams {
            teams: vec![("team_1".into(), "Shop".into())],
            people: Vec::new(),
        });
        {
            let mut known = rooms.of("acc_1");
            known.teams = Arc::clone(&teams);
            known
                .people
                .insert("team_1".into(), (Instant::now(), vec![]));
        }
        assert_eq!(rooms.of("acc_1").teams, teams);
        let other = rooms.of("acc_2");
        assert!(other.teams.teams.is_empty() && other.people.is_empty() && other.due.is_none());
    }
}
