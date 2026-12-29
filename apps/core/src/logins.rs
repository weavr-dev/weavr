//! Logging this computer in (`identity-1`). A surface starts it, shows the code and asks again
//! until its person has confirmed it; when it stops asking, nothing more happens. The relay's
//! own id of the login and the credential it ends with stay here.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::account::Account;
use crate::desk::{relay_refused, text};
use crate::ipc::{Response, refusal};
use crate::relay::Relay;

/// More at a time than any person needs; the one closest to its end makes room.
const MOST: usize = 8;

const SHORTEST_WAIT: Duration = Duration::from_millis(200);

/// What becomes of the account that is active once a login is confirmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Active {
    /// It is kept (`identity-3`).
    Stays,
    /// It leaves, if it is still the one with this computer id (`identity-2`); `None`: there was
    /// none when the login began, and none is replaced.
    Leaves(Option<String>),
}

/// A login waiting for its person to confirm the code in a browser.
struct Waiting {
    server: String,
    device_name: String,
    relay: Relay,
    login_id: String,
    interval: Duration,
    /// Not asked for again before.
    next: Instant,
    ends: Instant,
    active: Active,
}

/// What asking once led to.
pub enum Step {
    /// The answer for the surface.
    Reply(Response),
    /// Confirmed: to be stored, together with its credential.
    Done(Account, String, Active),
}

#[derive(Default)]
pub struct Logins {
    waiting: Mutex<HashMap<String, Waiting>>,
    finishing: tokio::sync::Mutex<()>,
}

impl Logins {
    fn waiting(&self) -> MutexGuard<'_, HashMap<String, Waiting>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Held from the question to the relay until its answer is stored.
    pub async fn alone(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.finishing.lock().await
    }

    fn keep(&self, login: String, one: Waiting) {
        let mut all = self.waiting();
        let now = Instant::now();
        all.retain(|_, w| w.ends > now);
        if all.len() >= MOST
            && let Some(first) = all
                .iter()
                .min_by_key(|(_, w)| w.ends)
                .map(|(id, _)| id.clone())
        {
            all.remove(&first);
        }
        all.insert(login, one);
    }

    pub async fn start(
        &self,
        server: String,
        device_name: String,
        dev: Option<&str>,
        active: Active,
    ) -> Response {
        let relay = Relay::new(&server);
        let started = relay
            .login_start(&device_name, std::env::consts::OS, dev)
            .await;
        let start = match started {
            Ok(start) => start,
            Err(e) => return relay_refused(e),
        };
        let now = Instant::now();
        let ends = Duration::from_secs(start.expires_in.max(1));
        let login = crate::conversation::new_id("lgn");
        let one = Waiting {
            server,
            device_name,
            relay,
            login_id: start.login_id,
            interval: Duration::from_secs(start.interval),
            next: now,
            // A relay's nonsense is no reason to stop working.
            ends: now
                .checked_add(ends)
                .unwrap_or(now + Duration::from_secs(3600)),
            active,
        };
        self.keep(login.clone(), one);
        Response::LoginStarted {
            login,
            user_code: start.user_code,
            verification_uri: start.verification_uri,
        }
    }

    /// Whether `login` waits for its person and may not take the place of `here`: it began
    /// without the wish to, or when another account was here.
    pub fn is_barred_by(&self, login: &str, here: &Account) -> bool {
        let waiting = self.waiting();
        waiting.get(login).is_some_and(|one| match &one.active {
            Active::Stays => false,
            Active::Leaves(one) => one.as_ref() != Some(&here.device_id),
        })
    }

    /// Asks the relay once whether the person confirmed `login`.
    pub async fn step(&self, login: &str) -> Step {
        // Taken out while the relay is asked: a second surface asking meanwhile finds none.
        let taken = self.waiting().remove(login);
        let Some(mut one) = taken.filter(|w| Instant::now() <= w.ends) else {
            return Step::Reply(refusal("login_expired"));
        };
        let early = one.next.saturating_duration_since(Instant::now());
        if !early.is_zero() {
            self.keep(login.to_owned(), one);
            return Step::Reply(waiting(early));
        }
        let reply = match one.relay.login_poll(&one.login_id).await {
            Ok(reply) => reply,
            Err(e) => return Step::Reply(relay_refused(e)),
        };
        match reply["status"].as_str() {
            Some("done") => {
                let active = one.active.clone();
                let (account, credential) = confirmed(one, &reply);
                return Step::Done(account, credential, active);
            }
            Some("pending") => {}
            Some("slow_down") => one.interval += Duration::from_secs(5),
            _ => {
                let reason = reason(&reply);
                return Step::Reply(Response::LoginRefused { reason });
            }
        }
        let wait = one.interval.max(SHORTEST_WAIT);
        one.next = Instant::now() + wait;
        self.keep(login.to_owned(), one);
        Step::Reply(waiting(wait))
    }
}

/// Why a login ends without an account: the words of the relay and of GitHub behind it.
const REASONS: [&str; 6] = [
    "access_denied",
    "device_flow_disabled",
    "expired_or_used",
    "expired_token",
    "incorrect_device_code",
    "too_many_devices",
];

/// One of [`REASONS`], or `failed` (WR-SEC-06).
fn reason(reply: &Value) -> String {
    let said = reply["reason"].as_str().unwrap_or_default();
    let known = REASONS.into_iter().find(|known| *known == said);
    known.unwrap_or("failed").to_owned()
}

fn waiting(again: Duration) -> Response {
    Response::LoginWaiting {
        again_in_ms: u64::try_from(again.as_millis()).unwrap_or(u64::MAX),
    }
}

fn confirmed(one: Waiting, reply: &Value) -> (Account, String) {
    let account = Account {
        server: one.server,
        account_id: text(reply, "account_id"),
        login: text(reply, "login"),
        device_id: text(reply, "device_id"),
        device_name: one.device_name,
        team: None,
    };
    (account, text(reply, "credential"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::panic)]
    use super::*;

    fn one(ends_in: u64) -> Waiting {
        let now = Instant::now();
        Waiting {
            server: String::new(),
            device_name: String::new(),
            relay: Relay::new("http://127.0.0.1:9"),
            login_id: String::new(),
            interval: Duration::from_secs(5),
            next: now + Duration::from_secs(5),
            ends: now + Duration::from_secs(ends_in),
            active: Active::Leaves(None),
        }
    }

    #[tokio::test]
    async fn asking_too_early_does_not_reach_the_relay_and_an_unknown_login_has_ended() {
        let logins = Logins::default();
        logins.keep("lgn_1".into(), one(60));
        for _ in 0..2 {
            let Step::Reply(Response::LoginWaiting { again_in_ms }) = logins.step("lgn_1").await
            else {
                panic!("still waiting");
            };
            assert!((1..=5000).contains(&again_in_ms), "{again_in_ms}");
        }
        assert!(matches!(
            logins.step("lgn_2").await,
            Step::Reply(Response::Error { code }) if code == "login_expired"
        ));
    }

    #[test]
    fn a_login_is_refused_for_a_reason_that_surfaces_know() {
        for known in REASONS {
            assert_eq!(reason(&serde_json::json!({"reason": known})), known);
        }
        for other in ["", "unexpected reply", "one\u{1b}[2Jtwo"] {
            assert_eq!(reason(&serde_json::json!({"reason": other})), "failed");
        }
        assert_eq!(reason(&Value::Null), "failed");
    }

    #[test]
    fn only_a_few_logins_wait_at_a_time() {
        let logins = Logins::default();
        for n in 0..20 {
            logins.keep(format!("lgn_{n}"), one(100 + n));
        }
        let left = logins.waiting();
        assert_eq!(left.len(), MOST);
        assert!(left.contains_key("lgn_19") && !left.contains_key("lgn_0"));
    }
}
