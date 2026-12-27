//! Logging this computer in to a relay (`identity-1`): one flow for `weavr login` and for the
//! interface's team window. The service does it; this shows the code and waits.

use std::time::Duration;

use crate::account::Account;
use crate::accounts;
use crate::commands::{
    EXIT_REFUSED, Failure, account_failure, call, connect_failure, failure, printable,
    remote_failure, unexpected,
};
use crate::ipc::{self, AccountView, Connection, Request, Response};
use crate::messages::Messages;
use crate::paths::StatePaths;

/// Where an account lives unless another relay is named (session-4 D-1).
const DEFAULT_SERVER: &str = "https://app.weavr.dev";

/// `WEAVR_SERVER`, for whoever develops Weavr, or else Weavr's own.
pub(crate) fn default_server() -> String {
    std::env::var("WEAVR_SERVER")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_SERVER.to_owned())
}

pub(crate) fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "computer".to_owned())
}

/// What the person needs to confirm a login.
pub(crate) struct LoginStart {
    pub user_code: String,
    pub verification_uri: String,
}

/// A login waiting for its owner to confirm the code in a browser.
pub(crate) struct Pending {
    server: String,
    login: String,
    /// The accounts that were here when another one was to be added; `None` at any other login.
    before: Option<Vec<AccountView>>,
    pub start: LoginStart,
}

async fn connected(paths: &StatePaths, m: &Messages) -> Result<Connection, Failure> {
    ipc::connect(paths)
        .await
        .map_err(|e| connect_failure(m, paths, e))
}

/// `None`: this computer is logged in already.
pub(crate) async fn begin(
    paths: &StatePaths,
    m: &Messages,
    server: String,
    name: String,
    dev: Option<&str>,
) -> Result<Option<Pending>, Failure> {
    let as_whom = AsWhom::First;
    start(paths, m, server, name, dev, as_whom).await
}

/// The same from the interface, which also offers it when the relay has removed this computer:
/// the new login then takes the old one's place.
pub(crate) async fn begin_again(
    paths: &StatePaths,
    m: &Messages,
    server: String,
) -> Result<Option<Pending>, Failure> {
    start(paths, m, server, computer_name(), None, AsWhom::Again).await
}

/// For another account beside those that are here (`identity-3`). The active one stays active
/// until it is confirmed, and is kept then.
pub(crate) async fn begin_adding(
    paths: &StatePaths,
    m: &Messages,
    server: String,
) -> Result<Pending, Failure> {
    let mut conn = connected(paths, m).await?;
    let before = accounts::list(&mut conn, m).await?;
    let request = Request::AccountAdd {
        server: server.clone(),
        name: computer_name(),
        dev: None,
    };
    let reply = call(&mut conn, m, request).await?;
    Pending::of(m, server, reply, Some(before))
}

/// What becomes of an account that is here already.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AsWhom {
    /// It stays, and nobody else is logged in.
    First,
    /// It goes if the relay no longer lets it in.
    Again,
}

async fn start(
    paths: &StatePaths,
    m: &Messages,
    server: String,
    name: String,
    dev: Option<&str>,
    as_whom: AsWhom,
) -> Result<Option<Pending>, Failure> {
    let request = Request::LoginStart {
        server: server.clone(),
        name,
        dev: dev.map(str::to_owned),
        replace_removed: as_whom != AsWhom::First,
        change: false,
    };
    match call(&mut connected(paths, m).await?, m, request).await? {
        Response::Error { code } if code == "already_logged_in" => Ok(None),
        reply => Pending::of(m, server, reply, None).map(Some),
    }
}

impl Pending {
    /// The login that `reply` began, or why it did not.
    fn of(
        m: &Messages,
        server: String,
        reply: Response,
        before: Option<Vec<AccountView>>,
    ) -> Result<Pending, Failure> {
        match reply {
            Response::LoginStarted {
                login,
                user_code,
                verification_uri,
            } => Ok(Pending {
                server,
                login,
                before,
                start: LoginStart {
                    user_code,
                    verification_uri,
                },
            }),
            other => Err(account_failure(m, &server, "", remote_failure, other)),
        }
    }

    /// Waits for the confirmation. The service then has the account and links; when this stops
    /// waiting, nothing comes of the login.
    pub async fn finish(self, m: &Messages, paths: &StatePaths) -> Result<Finished, Failure> {
        let mut conn = connected(paths, m).await?;
        loop {
            let login = self.login.clone();
            match call(&mut conn, m, Request::LoginWait { login }).await? {
                Response::LoginWaiting { again_in_ms } => {
                    tokio::time::sleep(Duration::from_millis(again_in_ms)).await;
                }
                Response::LoggedIn {
                    account,
                    same,
                    relay,
                } => {
                    let untold = relay.is_some();
                    let account = *account;
                    return Ok(Finished::In(Done {
                        account,
                        same,
                        untold,
                    }));
                }
                Response::LoginRefused { reason } => {
                    return Err(failure(EXIT_REFUSED, self.not_completed(m, &reason)));
                }
                Response::Error { code } if self.before.is_some() && code == "login_expired" => {
                    return Err(failure(EXIT_REFUSED, self.not_completed(m, "expired")));
                }
                Response::Error { code } if code == "live_now" => {
                    let after = accounts::list(&mut conn, m).await?;
                    let came = accounts::came(self.before.as_deref().unwrap_or_default(), &after);
                    let ends = accounts::live(&mut conn, m).await;
                    return Ok(Finished::Live(came, ends));
                }
                other @ (Response::Error { .. } | Response::RelayRefused { .. }) => {
                    let server = &self.server;
                    return Err(account_failure(m, server, "", remote_failure, other));
                }
                other => return Err(unexpected(m, format!("{other:?}"))),
            }
        }
    }

    fn not_completed(&self, m: &Messages, reason: &str) -> String {
        match reason {
            // The advice for a first login would end in "already logged in".
            reason if self.before.is_some() && reason != "too_many_devices" => {
                m.fmt("accounts.not_added", &[("reason", &printable(reason))])
            }
            _ => not_completed(m, reason),
        }
    }
}

/// What came of waiting for a login.
pub(crate) enum Finished {
    In(Done),
    /// Confirmed and kept, but not switched to, because this would end. Which account it is, if
    /// that can be told.
    Live(Option<AccountView>, Vec<String>),
}

/// What came of a confirmed login.
#[derive(Debug)]
pub(crate) struct Done {
    pub account: Account,
    /// It was the account that is here already.
    pub same: bool,
    /// The relay could not be told that something ended: an earlier login or this one, if it was
    /// not needed.
    pub untold: bool,
}

impl Done {
    /// For whoever added an account.
    pub fn told(&self, m: &Messages) -> String {
        let login = [("login", self.account.login.as_str())];
        if self.same {
            return m.fmt("accounts.same", &login);
        }
        let mut told = m.fmt("accounts.done", &login);
        if self.untold {
            told = format!("{told} {}", m.get("accounts.login_untold"));
        }
        told
    }
}

/// Why the relay did not let this computer in. Trying again does not help against a limit.
fn not_completed(m: &Messages, reason: &str) -> String {
    match reason {
        "too_many_devices" => m.get("error.too_many_devices"),
        _ => m.fmt("error.login_failed", &[("reason", &printable(reason))]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_with_too_many_computers_is_told_what_helps() {
        for lang in ["en", "tr"] {
            let m = Messages::for_language(lang);
            let text = not_completed(&m, "too_many_devices");
            assert!(text.contains("weavr devices remove"), "{text}");
            assert!(!text.contains("weavr login"), "{text}");
            assert!(not_completed(&m, "expired").contains("(expired)"));
            assert!(not_completed(&m, "a\u{1b}[2J\nb").contains("(a[2Jb)"));
        }
    }

    /// There is one server, and it is Weavr's (ADR-0014).
    #[test]
    fn a_server_of_ones_own_is_not_promised() {
        for lang in ["en", "tr"] {
            let m = Messages::for_language(lang);
            for key in ["help.arg.login.server", "tui.input.server_hint"] {
                let text = m.get(key);
                assert!(text.contains(DEFAULT_SERVER), "{key}: {text}");
            }
        }
    }

    /// `identity-3` 3.3.
    #[test]
    fn who_added_an_account_hears_whose_account_is_here() {
        for lang in ["en", "tr"] {
            let m = Messages::for_language(lang);
            let told = |login: &str, same, untold| {
                let account = Account {
                    server: "https://ornek.test".into(),
                    account_id: "acc_1".into(),
                    login: login.into(),
                    device_id: "dev_1".into(),
                    device_name: "Masaustu".into(),
                    team: None,
                };
                let done = Done {
                    account,
                    same,
                    untold,
                };
                done.told(&m)
            };
            let changed = told("deniz", false, false);
            assert!(changed.contains("@deniz"), "{changed}");
            let untold = told("deniz", false, true);
            let more = untold.strip_prefix(&changed);
            assert!(more.is_some_and(|more| !more.trim().is_empty()), "{untold}");
            let same = told("elif", true, false);
            assert!(same.contains("@elif") && same != told("elif", false, false));
        }
    }
}
