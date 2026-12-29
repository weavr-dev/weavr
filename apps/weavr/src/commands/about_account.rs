//! Logging in and out, the devices of the account, and `weavr status`.

use super::{
    EXIT_REFUSED, Failure, Outcome, account_failure, account_here, browser_url, call, confirm,
    failure, open_browser, print_json, printable, remote_failure, text_field, unexpected,
};
use crate::accounts::{self, Switch, called};
use crate::ipc::AccountView;
use crate::ipc::{Connection, Request, Response};
use crate::login::Finished;
use crate::messages::Messages;
use crate::output::aligned;
use crate::output::iso8601_utc;
use crate::paths::StatePaths;
use crate::{account, login};

pub(super) async fn log_in(
    paths: &StatePaths,
    m: &Messages,
    server: Option<String>,
    name: Option<String>,
    dev: Option<String>,
) -> Outcome {
    let server = server.unwrap_or_else(login::default_server);
    let name = name.unwrap_or_else(login::computer_name);
    let start = login::begin(paths, m, server, name, dev.as_deref()).await?;
    let Some(pending) = start else {
        let existing = account_here(paths, m)?;
        let args = [
            ("login", existing.login.as_str()),
            ("server", existing.server.as_str()),
        ];
        println!("{}", m.fmt("login.already", &args));
        return Ok(());
    };
    if dev.is_none() {
        show_code(m, &pending);
    }
    let new = match pending.finish(m, paths).await? {
        Finished::In(done) => done.account,
        Finished::Live(..) => return Err(failure(EXIT_REFUSED, m.get("error.live_now"))),
    };
    let args = [
        ("login", new.login.as_str()),
        ("name", new.device_name.as_str()),
    ];
    println!("{}", m.fmt("login.done", &args));
    Ok(())
}

fn show_code(m: &Messages, pending: &login::Pending) {
    let (url, code) = (
        printable(&pending.start.verification_uri),
        printable(&pending.start.user_code),
    );
    let args = [("url", url.as_str()), ("code", code.as_str())];
    println!("{}", m.fmt("login.open", &args));
    if let Some(safe) = browser_url(&pending.start.verification_uri) {
        open_browser(safe);
    }
}

pub(super) async fn accounts_list(conn: &mut Connection, m: &Messages, json: bool) -> Outcome {
    let all = accounts::list(conn, m).await?;
    if json {
        return print_json(&all, m);
    }
    if all.is_empty() {
        println!("{}", m.get("whoami.local"));
        return Ok(());
    }
    let mut lines = vec![m.get("accounts.header")];
    for account in &all {
        let (mark, state) = match (account.active, account.login_needed) {
            (true, false) => ("*", "accounts.active"),
            (true, true) => ("*", "accounts.active_login_needed"),
            (false, true) => (" ", "accounts.login_needed"),
            (false, false) => (" ", "accounts.kept"),
        };
        let (login, server) = (called(account), printable(&account.server));
        lines.push(format!("{mark} {login}\t{server}\t{}", m.get(state)));
    }
    println!("{}", aligned(&lines.join("\n")));
    Ok(())
}

/// Goes on with an account that is kept here, without a browser as long as the relay accepts it
/// (`identity-3` A-3, A-4).
pub(super) async fn account_use(
    conn: &mut Connection,
    paths: &StatePaths,
    m: &Messages,
    wanted: &str,
    yes: bool,
) -> Outcome {
    let all = accounts::list(conn, m).await?;
    let to = accounts::named(m, &all, wanted)?.clone();
    let now = match switched(conn, m, &to, yes).await? {
        Some(now) => now,
        None => {
            let login = printable(&to.login);
            println!("{}", m.fmt("accounts.refused", &[("login", &login)]));
            let pending = login::begin_adding(paths, m, to.server.clone()).await?;
            show_code(m, &pending);
            match pending.finish(m, paths).await? {
                Finished::In(done) => {
                    println!("{}", done.told(m));
                    return Ok(());
                }
                Finished::Live(came, _) => {
                    let came = came.unwrap_or(to);
                    let refused = || failure(EXIT_REFUSED, m.get("error.live_now"));
                    switched(conn, m, &came, yes).await?.ok_or_else(refused)?
                }
            }
        }
    };
    let login = printable(&now.login);
    println!("{}", m.fmt("accounts.done", &[("login", &login)]));
    Ok(())
}

/// Switches, and asks before something live ends. `None`: it needs a login.
async fn switched(
    conn: &mut Connection,
    m: &Messages,
    to: &AccountView,
    yes: bool,
) -> Result<Option<account::Account>, Failure> {
    let mut end_live = yes;
    loop {
        match accounts::switch(conn, m, to, end_live).await? {
            Switch::Done(account) => return Ok(Some(account)),
            Switch::NeedsLogin => return Ok(None),
            Switch::Live(ends) => {
                let login = printable(&to.login);
                eprintln!("{}", m.fmt("accounts.ends", &[("login", &login)]));
                ends.iter().for_each(|one| eprintln!("  - {one}"));
                confirm(m, false, ("error.confirm_switch", "prompt.switch"), &[])?;
                end_live = true;
            }
        }
    }
}

/// Every account leaves this computer, whether the relay can be told or not (`identity-3` 5).
pub(super) async fn logout_all(conn: &mut Connection, m: &Messages) -> Outcome {
    let all = accounts::list(conn, m).await?;
    if all.is_empty() {
        println!("{}", m.get("whoami.local"));
        return Ok(());
    }
    for account in &all {
        if !accounts::remove(conn, m, account).await? {
            let (login, server) = (printable(&account.login), printable(&account.server));
            let args = [("login", login.as_str()), ("server", server.as_str())];
            eprintln!("{}", m.fmt("accounts.removed_untold", &args));
        }
    }
    let names: Vec<String> = all.iter().map(called).collect();
    let names = names.join(", ");
    println!("{}", m.fmt("login.logged_out_all", &[("accounts", &names)]));
    Ok(())
}

/// Asks the service about the account or its devices; `about` is the device a person named.
async fn account_call(
    conn: &mut Connection,
    m: &Messages,
    server: &str,
    about: &str,
    request: Request,
) -> Result<Response, Failure> {
    match call(conn, m, request).await? {
        reply @ (Response::Error { .. } | Response::RelayRefused { .. }) => {
            Err(account_failure(m, server, about, remote_failure, reply))
        }
        reply => Ok(reply),
    }
}

pub(super) async fn logout(conn: &mut Connection, paths: &StatePaths, m: &Messages) -> Outcome {
    let Some(current) = account::load(paths) else {
        println!("{}", m.get("whoami.local"));
        return Ok(());
    };
    let reply = account_call(conn, m, &current.server, "", Request::Logout).await?;
    if let Response::LoggedOut { relay: Some(e) } = reply {
        eprintln!("{}", remote_failure(m, &current.server, e).message);
    }
    println!("{}", m.get("login.logged_out"));
    // A service from before accounts stayed has none to name.
    if let Ok(Response::Accounts { accounts }) = conn.call(Request::Accounts).await
        && !accounts.is_empty()
    {
        let names: Vec<String> = accounts.iter().map(called).collect();
        let names = names.join(", ");
        println!("{}", m.fmt("login.still_kept", &[("accounts", &names)]));
    }
    Ok(())
}

pub(super) async fn whoami(conn: &mut Connection, paths: &StatePaths, m: &Messages) -> Outcome {
    let Some(current) = account::load(paths) else {
        println!("{}", m.get("whoami.local"));
        return Ok(());
    };
    account_call(conn, m, &current.server, "", Request::AccountCheck).await?;
    let args = [
        ("login", current.login.as_str()),
        ("name", current.device_name.as_str()),
        ("server", current.server.as_str()),
    ];
    println!("{}", m.fmt("whoami.account", &args));
    Ok(())
}

pub(super) async fn devices_list(
    conn: &mut Connection,
    paths: &StatePaths,
    m: &Messages,
    json: bool,
) -> Outcome {
    let server = account_here(paths, m)?.server;
    let reply = account_call(conn, m, &server, "", Request::Devices).await?;
    let Response::Json { value: list } = reply else {
        return Err(unexpected(m, format!("{reply:?}")));
    };
    if json {
        return print_json(&list, m);
    }
    println!("{}", m.get("devices.header"));
    for d in list.as_array().into_iter().flatten() {
        let state = if d.get("connected").and_then(serde_json::Value::as_bool) == Some(true) {
            m.get("devices.connected")
        } else {
            m.fmt(
                "devices.last_seen",
                &[("time", &text_field(d, "last_seen_at"))],
            )
        };
        let here = if d.get("current").and_then(serde_json::Value::as_bool) == Some(true) {
            m.get("devices.this")
        } else {
            String::new()
        };
        println!(
            "{}\t{}\t{}\t{}",
            printable(&text_field(d, "name")),
            printable(&text_field(d, "os")),
            state,
            here
        );
    }
    Ok(())
}

/// The id and name of the device named or identified by `wanted`.
async fn device(
    conn: &mut Connection,
    m: &Messages,
    server: &str,
    wanted: &str,
) -> Result<(String, String), Failure> {
    let request = Request::DeviceFind {
        device: wanted.to_owned(),
    };
    match account_call(conn, m, server, wanted, request).await? {
        Response::Json { value } => Ok((text_field(&value, "id"), text_field(&value, "name"))),
        other => Err(unexpected(m, format!("{other:?}"))),
    }
}

pub(super) async fn devices_rename(
    conn: &mut Connection,
    paths: &StatePaths,
    m: &Messages,
    wanted: &str,
    name: &str,
) -> Outcome {
    let server = account_here(paths, m)?.server;
    let (id, _) = device(conn, m, &server, wanted).await?;
    let request = Request::DeviceRename {
        device: id,
        name: name.to_owned(),
    };
    account_call(conn, m, &server, wanted, request).await?;
    println!("{}", m.fmt("devices.renamed", &[("name", name)]));
    Ok(())
}

pub(super) async fn devices_remove(
    conn: &mut Connection,
    paths: &StatePaths,
    m: &Messages,
    wanted: &str,
    yes: bool,
) -> Outcome {
    let server = account_here(paths, m)?.server;
    let (id, name) = device(conn, m, &server, wanted).await?;
    let refusal = "error.confirm_device_remove";
    let known = match yes {
        true => None,
        false => crate::computers::before_removing(conn, m, &id).await,
    };
    match known {
        Some((name, day)) => {
            let names = [("name", &*name), ("day", &*day)];
            confirm(m, yes, (refusal, "prompt.device_remove_known"), &names)?;
        }
        None => confirm(
            m,
            yes,
            (refusal, "prompt.device_remove"),
            &[("name", &name)],
        )?,
    }
    account_call(
        conn,
        m,
        &server,
        wanted,
        Request::DeviceRemove { device: id },
    )
    .await?;
    println!("{}", m.fmt("devices.removed", &[("name", &name)]));
    Ok(())
}

/// This computer is the new one: it shows its code and waits until another one took it.
pub(super) async fn devices_code(
    conn: &mut Connection,
    paths: &StatePaths,
    m: &Messages,
) -> Outcome {
    let account = account_here(paths, m)?;
    crate::computers::are_known(conn, m, &account.server).await?;
    crate::team::person(conn, m).await?;
    crate::computers::show_code(conn, m, &account, None).await
}

/// One of the person's own that is new: the code that it shows is typed here (`conversation-10`
/// N-5). The code is asked for and never on the command line, where others could read it.
pub(super) async fn devices_confirm(
    conn: &mut Connection,
    paths: &StatePaths,
    m: &Messages,
    wanted: &str,
) -> Outcome {
    let server = account_here(paths, m)?.server;
    crate::computers::are_known(conn, m, &server).await?;
    crate::team::person(conn, m).await?;
    let (id, name) = device(conn, m, &server, wanted).await?;
    crate::computers::confirm_own(conn, m, &server, id, &name).await
}

pub(super) async fn status(
    conn: &mut Connection,
    paths: &StatePaths,
    m: &Messages,
    json: bool,
) -> Outcome {
    let current = account::load(paths);
    let state = match call(conn, m, Request::LinkStatus).await? {
        Response::Link { state } => state,
        other => return Err(unexpected(m, format!("{other:?}"))),
    };
    if json {
        let out = serde_json::json!({
            "logged_in": current.is_some(),
            "login": current.as_ref().map(|a| a.login.clone()),
            "server": current.as_ref().map(|a| a.server.clone()),
            "link": state,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&out).map_err(|e| unexpected(m, e))?
        );
        return Ok(());
    }
    let Some(current) = current else {
        println!("{}", m.get("status.local"));
        return Ok(());
    };
    let server = current.server.as_str();
    let line = match state {
        crate::ipc::LinkState::Connected { since_ms } => {
            let since = iso8601_utc(since_ms);
            m.fmt(
                "status.connected",
                &[
                    ("login", current.login.as_str()),
                    ("server", server),
                    ("since", &since),
                ],
            )
        }
        crate::ipc::LinkState::Disconnected {
            retry_in_secs,
            detail,
        } => {
            let seconds = retry_in_secs.to_string();
            m.fmt(
                "status.disconnected",
                &[
                    ("server", server),
                    ("seconds", &seconds),
                    ("detail", &detail),
                ],
            )
        }
        crate::ipc::LinkState::Removed => m.get("status.removed"),
        crate::ipc::LinkState::CredentialMissing => m.get("status.credential_missing"),
        crate::ipc::LinkState::Connecting | crate::ipc::LinkState::Local => {
            m.fmt("status.connecting", &[("server", server)])
        }
    };
    println!("{line}");
    Ok(())
}
