//! The accounts of this computer (`identity-3`), for the commands and for the interface's team
//! window. The service keeps them and decides; this asks, and says it in words.

use crate::account::Account;
use crate::commands::{
    EXIT_UNREACHABLE, EXIT_USAGE, Failure, account_failure, call, failure, printable,
    remote_failure,
};
use crate::ipc::{AccountView, Connection, RemoteStatus, Request, Response};
use crate::messages::Messages;

/// All of them, the active one first.
pub(crate) async fn list(conn: &mut Connection, m: &Messages) -> Result<Vec<AccountView>, Failure> {
    match call(conn, m, Request::Accounts).await? {
        Response::Accounts { accounts } => Ok(accounts),
        other => Err(account_failure(m, "", "", remote_failure, other)),
    }
}

/// What came of asking for a switch.
#[derive(Debug)]
pub(crate) enum Switch {
    Done(Account),
    /// Nothing changed: this would end, and the person has not said yes to that.
    Live(Vec<String>),
    /// Nothing changed: the relay no longer accepts this computer for that account.
    NeedsLogin,
}

pub(crate) async fn switch(
    conn: &mut Connection,
    m: &Messages,
    to: &AccountView,
    end_live: bool,
) -> Result<Switch, Failure> {
    let request = Request::AccountUse {
        account: to.id.clone(),
        end_live,
    };
    match call(conn, m, request).await? {
        Response::LoggedIn { account, .. } => Ok(Switch::Done(*account)),
        Response::Error { code } if code == "live_now" => Ok(Switch::Live(live(conn, m).await)),
        Response::Error { code } if code == "login_needed" => Ok(Switch::NeedsLogin),
        other => {
            let (server, login) = (&to.server, &to.login);
            Err(account_failure(m, server, login, remote_failure, other))
        }
    }
}

/// Takes `account` off this computer; `false` if the relay could not be told.
pub(crate) async fn remove(
    conn: &mut Connection,
    m: &Messages,
    account: &AccountView,
) -> Result<bool, Failure> {
    let request = Request::AccountRemove {
        account: account.id.clone(),
    };
    match call(conn, m, request).await? {
        Response::LoggedOut { relay } => Ok(relay.is_none()),
        // Somebody was faster.
        Response::Error { code } if code == "account_not_found" => Ok(true),
        other => Err(account_failure(
            m,
            &account.server,
            &account.login,
            remote_failure,
            other,
        )),
    }
}

/// What a switch would end; empty if that is over by now, or nobody can say.
pub(crate) async fn live(conn: &mut Connection, m: &Messages) -> Vec<String> {
    match conn.call(Request::RemoteStatus {}).await {
        Ok(Response::Remote(status)) => live_in(&status, m),
        _ => Vec::new(),
    }
}

fn live_in(status: &RemoteStatus, m: &Messages) -> Vec<String> {
    let browsers = status.connected.iter().map(|b| {
        let browser = printable(&b.label);
        m.fmt("accounts.live_browser", &[("browser", &browser)])
    });
    let shared = status.shared.iter().filter(|s| !s.ended).map(|s| {
        let (terminal, login) = (printable(&s.alias), printable(&s.login));
        let args = [("terminal", terminal.as_str()), ("login", login.as_str())];
        m.fmt("accounts.live_terminal", &args)
    });
    browsers.chain(shared).collect()
}

pub(crate) fn called(account: &AccountView) -> String {
    format!("@{}", printable(&account.login))
}

/// The one that `wanted` names, by login (`@` optional) or id. Several are shown, not guessed at.
pub(crate) fn named<'a>(
    m: &Messages,
    all: &'a [AccountView],
    wanted: &str,
) -> Result<&'a AccountView, Failure> {
    let login = wanted.trim_start_matches('@');
    let fits = |a: &&AccountView| a.id == wanted || a.login.eq_ignore_ascii_case(login);
    let found: Vec<_> = all.iter().filter(fits).collect();
    let shown = printable(login);
    match found[..] {
        [one] => Ok(one),
        [] => Err(failure(
            EXIT_UNREACHABLE,
            m.fmt("error.account_unknown", &[("login", &shown)]),
        )),
        _ => {
            let row = |a: &&AccountView| format!("  {}  {}  {}", called(a), a.server, a.id);
            let rows: Vec<String> = found.iter().map(|a| printable(&row(a))).collect();
            let several = m.fmt("error.account_ambiguous", &[("login", &shown)]);
            Err(failure(
                EXIT_USAGE,
                format!("{several}\n{}", rows.join("\n")),
            ))
        }
    }
}

/// The account that a login brought in, by the lists from before and after it; `None` where they
/// do not say.
pub(crate) fn came(before: &[AccountView], after: &[AccountView]) -> Option<AccountView> {
    let was = |a: &AccountView| before.iter().find(|b| b.id == a.id);
    let news = |a: &&AccountView| was(a).is_none_or(|b| b.login_needed && !a.login_needed);
    let mut new = after.iter().filter(|a| !a.active).filter(news);
    let first = new.next()?;
    new.next().is_none().then(|| first.clone())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn view(id: &str, login: &str, login_needed: bool) -> AccountView {
        AccountView {
            id: id.into(),
            login: login.into(),
            server: format!("https://{id}.test"),
            active: id == "1",
            login_needed,
        }
    }

    /// AC-16.
    #[test]
    fn ac_16_an_account_is_found_by_login_or_id_and_never_guessed() {
        let all = [
            view("1", "elif", false),
            view("2", "Deniz", false),
            view("3", "elif", false),
        ];
        for lang in ["en", "tr"] {
            let m = Messages::for_language(lang);
            let id = |wanted: &str| named(&m, &all, wanted).ok().map(|a| a.id.as_str());
            assert_eq!((id("@deniz"), id("3")), (Some("2"), Some("3")));
            let both = named(&m, &all, "elif").unwrap_err();
            assert_eq!(both.code, EXIT_USAGE);
            for server in ["https://1.test", "https://3.test"] {
                assert!(both.message.contains(server), "{}", both.message);
            }
            let none = named(&m, &all, "can").unwrap_err();
            assert_eq!(none.code, EXIT_UNREACHABLE);
        }
    }

    /// 3.3: where something is live, the login is written down and its account is asked about.
    #[test]
    fn the_account_that_a_login_brought_is_known_or_left_open() {
        let elif = view("1", "elif", false);
        let deniz = |needs| view("2", "deniz", needs);
        let can = view("3", "can", false);
        let before = [elif.clone(), deniz(true)];
        let id = |after: &[AccountView]| came(&before, after).map(|a| a.id);
        assert_eq!(id(&[elif.clone(), deniz(false)]).as_deref(), Some("2"));
        let after = [elif.clone(), deniz(true), can.clone()];
        assert_eq!(id(&after).as_deref(), Some("3"));
        assert_eq!(id(&before), None, "it was kept and works");
        assert_eq!(id(&[elif, deniz(false), can]), None, "two at once");
    }
}
