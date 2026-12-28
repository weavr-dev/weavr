//! `weavr remote …` (`remote-1` §4.1), and how every surface names browsers and what they do.
//! The rules live in the local service; this surface says them.

use std::io::{IsTerminal, Write};
use std::time::Duration;

use weavr_types::Capability;

use crate::account;
use crate::commands::{
    EXIT_REFUSED, EXIT_TIMED_OUT, EXIT_UNEXPECTED, EXIT_UNREACHABLE, EXIT_USAGE, Failure, Outcome,
    call, confirmed, failure, interactive, logged_in, print_json, printable, unexpected,
};
use crate::ipc::{
    Connection, PairPicture, PairState, RemoteBrowser, RemoteCut, RemoteShared, RemoteStatus,
    Request, Response,
};
use crate::messages::Messages;
use crate::output::{iso8601_utc, now_ms};
use crate::paths::StatePaths;

/// From this contract on the service says what came of each live sharing.
const SAYS_WHAT_CAME: u32 = 13;

/// How often a waiting `weavr remote pair` looks for the browser.
const POLL: Duration = Duration::from_millis(500);

/// A browser as people see it: its name, or its id if it gave none.
pub(crate) fn shown(label: &str, id: &str) -> String {
    let name = printable(label);
    if name.trim().is_empty() {
        printable(id)
    } else {
        name
    }
}

/// Tells a surface when to ring.
#[derive(Default)]
pub(crate) struct Arrivals(Option<i64>);

impl Arrivals {
    /// Whether a browser came since the last time; `last` is [`RemoteStatus::last_arrival`].
    /// One that is there when a surface opens is on its screen at once.
    pub(crate) fn news(&mut self, last: i64) -> bool {
        let before = self.0.replace(last);
        last != 0 && before.is_some_and(|before| before != last)
    }
}

/// How long something has lasted, in words that need no time zone.
pub(crate) fn lasted(m: &Messages, ms: i64) -> String {
    let minutes = ms.max(0) / 60_000;
    let (hours, days) = (minutes / 60, minutes / (24 * 60));
    let text = |key: &str, count: i64, rest: i64| {
        let (count, rest) = (count.to_string(), rest.to_string());
        m.fmt(key, &[("count", &count), ("rest", &rest)])
    };
    match (days, hours, minutes) {
        (0, 0, 0) => m.get("remote.lasted.moment"),
        (0, 0, n) => text("remote.lasted.minutes", n, 0),
        (0, n, _) if minutes % 60 == 0 => text("remote.lasted.hours", n, 0),
        (0, n, _) => text("remote.lasted.hours_minutes", n, minutes % 60),
        (n, _, _) => text("remote.lasted.days", n, 0),
    }
}

/// How long ago something was, in words that need no time zone.
pub(crate) fn ago(m: &Messages, ms: i64) -> String {
    match ms.max(0) / 60_000 {
        0 => m.get("remote.ago.moment"),
        minutes => m.fmt("remote.ago.minutes", &[("count", &minutes.to_string())]),
    }
}

/// What came of a live sharing so far, as every list says it (`remote-2` R-7): whether and when
/// its code was used, and what was done there since.
pub(crate) fn came_of(m: &Messages, one: &RemoteShared) -> Vec<String> {
    let since = |key: &str, at: i64| m.fmt(key, &[("ago", &ago(m, now_ms() - at))]);
    let mut said = Vec::new();
    match one.used_at_ms {
        Some(at) => said.push(since("remote.shared.used", at)),
        None => said.push(m.get(match one.code {
            PairState::UsedUp => "remote.shared.mistyped",
            PairState::Expired => "remote.shared.too_old",
            _ => "remote.shared.unused",
        })),
    }
    if one.here {
        said.push(m.get("remote.shared.here"));
    } else if let Some(at) = one.last_here_ms {
        said.push(since("remote.shared.last", at));
    }
    if one.typed {
        said.push(m.get("remote.shared.typed"));
    }
    if one.ended {
        said.push(m.get("remote.shared.over"));
    }
    said
}

/// What a teammate started may outlast the sharing.
pub(crate) fn goes_on(m: &Messages, one: &RemoteShared) -> String {
    let login = format!("@{}", printable(&one.login));
    let named = [
        ("login", login.as_str()),
        ("terminal", &printable(&one.alias)),
    ];
    m.fmt("remote.shared.goes_on", &named)
}

/// What the service knows of the live sharings; nothing from one that does not count them, or
/// that gives no answer: every list says the rest without it.
pub(crate) async fn shared_live(conn: &mut Connection) -> Vec<RemoteShared> {
    if conn.contract < SAYS_WHAT_CAME {
        return Vec::new();
    }
    match conn.call(Request::RemoteStatus {}).await {
        Ok(Response::Remote(status)) => status.shared,
        _ => Vec::new(),
    }
}

/// One terminal that is shared live, in `weavr remote`.
struct Live<'a> {
    login: &'a str,
    terminal: &'a str,
    types: bool,
    until: &'a str,
    came_of: Vec<String>,
}

fn live_line(m: &Messages, one: &Live<'_>) -> String {
    let choice = m.get(match one.types {
        true => "grants.control",
        false => "grants.view",
    });
    let login = format!("@{}", printable(one.login));
    let terminal = printable(one.terminal);
    let until = m.fmt("grant.until", &[("time", &printable(one.until))]);
    let named = [
        ("login", login.as_str()),
        ("terminal", &terminal),
        ("choice", &choice),
        ("until", &until),
        ("came_of", &one.came_of.join(", ")),
    ];
    m.fmt("remote.shared.line", &named)
}

/// Every live sharing; from a service that does not count them, who is there now.
fn live_lines(m: &Messages, status: &RemoteStatus) -> Vec<String> {
    let shared = status.shared.iter().map(|s| Live {
        login: &s.login,
        terminal: &s.alias,
        types: s.types,
        until: &s.expires_at,
        came_of: came_of(m, s),
    });
    let counted = |id: &str| status.shared.iter().any(|s| s.grant_id == id);
    let there = status.watching.iter().filter(|w| !counted(&w.grant_id));
    let there = there.map(|w| Live {
        login: &w.login,
        terminal: &w.alias,
        types: w.types,
        until: &w.expires_at,
        came_of: vec![m.get("remote.shared.here")],
    });
    shared.chain(there).map(|one| live_line(m, &one)).collect()
}

/// Who is there now, and every live sharing, for a program.
fn live_json(status: &RemoteStatus) -> (Vec<serde_json::Value>, Vec<serde_json::Value>) {
    let watching = status.watching.iter().map(|w| {
        serde_json::json!({
            "grant_id": w.grant_id,
            "login": w.login,
            "session_id": w.session_id,
            "terminal": w.alias,
            "may_type": w.types,
            "since": iso8601_utc(w.since_ms),
            "ends_at": w.expires_at,
        })
    });
    let shared = status.shared.iter().map(|s| {
        // Only the name of the state: what else it holds is for the window with the code.
        let code = serde_json::to_value(&s.code).unwrap_or_default();
        serde_json::json!({
            "grant_id": s.grant_id,
            "login": s.login,
            "session_id": s.session_id,
            "terminal": s.alias,
            "may_type": s.types,
            "since": iso8601_utc(s.since_ms),
            "ends_at": s.expires_at,
            "code": code["state"],
            "code_used_at": s.used_at_ms.map(iso8601_utc),
            "visits": s.visits,
            "connected": s.here,
            "last_here_at": s.last_here_ms.map(iso8601_utc),
            "typed": s.typed,
            "ended": s.ended,
        })
    });
    (watching.collect(), shared.collect())
}

/// The service's refusal codes as every surface says them.
pub(crate) fn reply_failure(m: &Messages, paths: &StatePaths, reply: Response) -> Failure {
    let code = match reply {
        Response::NotFound => {
            return failure(EXIT_UNREACHABLE, m.get("error.remote_browser_gone"));
        }
        Response::Error { code } => code,
        other => return unexpected(m, format!("{other:?}")),
    };
    let (exit, key) = match code.as_str() {
        "refused_from_session" => (EXIT_REFUSED, "error.refused_from_session"),
        "caller_unverified" => (EXIT_REFUSED, "error.caller_unverified"),
        "invalid_request" | "unsupported_request" => (EXIT_UNEXPECTED, "error.older_service"),
        "not_logged_in" => (EXIT_USAGE, "error.login_needed"),
        "credential_missing" => (EXIT_USAGE, "error.credential_missing"),
        "remote_off" => (EXIT_USAGE, "error.remote_off"),
        "remote_on_failed" => (EXIT_UNEXPECTED, "error.remote_on_failed"),
        "remote_notices_failed" | "remote_notices_not_saved" => {
            let file = paths.root.join("notices.json").display().to_string();
            let key = format!("error.{code}");
            return failure(EXIT_UNEXPECTED, m.fmt(&key, &[("file", &file)]));
        }
        "remote_messages_failed" => (EXIT_UNEXPECTED, "error.remote_messages_failed"),
        "remote_messages_not_saved" => (EXIT_UNEXPECTED, "error.remote_messages_not_saved"),
        "remote_approval_failed" => (EXIT_UNEXPECTED, "error.remote_approval_failed"),
        "remote_approval_not_saved" => (EXIT_UNEXPECTED, "error.remote_approval_not_saved"),
        "capability_unavailable" => (EXIT_REFUSED, "ask.capability_unavailable"),
        _ => return unexpected(m, code),
    };
    failure(exit, m.fmt(key, &[("file", &settings_file(paths))]))
}

async fn status_now(
    conn: &mut Connection,
    paths: &StatePaths,
    m: &Messages,
) -> Result<RemoteStatus, Failure> {
    // This command goes away again: it is no marker (`remote-1` §3.1).
    let request = Request::RemoteStatus {};
    match call(conn, m, request).await? {
        Response::Remote(status) => Ok(*status),
        other => Err(reply_failure(m, paths, other)),
    }
}

async fn change(
    conn: &mut Connection,
    paths: &StatePaths,
    m: &Messages,
    request: Request,
) -> Outcome {
    match call(conn, m, request).await? {
        Response::Saved => Ok(()),
        other => Err(reply_failure(m, paths, other)),
    }
}

/// What all of these commands need, without asking the secure store.
fn account_needed(paths: &StatePaths, m: &Messages) -> Outcome {
    match account::load(paths) {
        Some(_) => Ok(()),
        None => Err(failure(EXIT_USAGE, m.get("error.login_needed"))),
    }
}

/// `weavr remote`.
pub(crate) async fn status(
    conn: &mut Connection,
    paths: &StatePaths,
    m: &Messages,
    json: bool,
) -> Outcome {
    account_needed(paths, m)?;
    let status = status_now(conn, paths, m).await?;
    if json {
        let connected = status.connected.iter().map(|c| {
            serde_json::json!({
                "browser_id": c.browser_id,
                "label": c.label,
                "since": iso8601_utc(c.since_ms),
            })
        });
        let browsers = status.browsers.iter().map(|b| {
            let mut browser = serde_json::json!({
                "id": b.id,
                "label": b.label,
                "paired_at": iso8601_utc(b.paired_at_ms),
                "last_used_at": iso8601_utc(b.last_used_at_ms),
            });
            // Nothing from a service that does not offer it.
            if let Some(may) = b.remote_approval {
                browser["remote_approval"] = may.into();
            }
            if let Some(may) = b.remote_messages {
                browser["remote_messages"] = may.into();
            }
            browser
        });
        let (watching, shared) = live_json(&status);
        let mut out = serde_json::json!({
            "on": status.on,
            "connected": connected.collect::<Vec<_>>(),
            "browsers": browsers.collect::<Vec<_>>(),
            "watching": watching,
            "shared": shared,
        });
        // Nothing from a service that is from before the switch.
        if let Some(on) = status.notices {
            out["notices"] = on.into();
        }
        return print_json(&out, m);
    }
    println!(
        "{}",
        m.get(if status.on { "remote.on" } else { "remote.off" })
    );
    for c in &status.connected {
        let (name, time) = (
            shown(&c.label, &c.browser_id),
            lasted(m, now_ms() - c.since_ms),
        );
        let args = [("browser", name.as_str()), ("time", &time)];
        println!("{}", m.fmt("remote.connected", &args));
    }
    for line in live_lines(m, &status) {
        println!("{line}");
    }
    if let Some(on) = status.notices {
        println!("{}", notices_line(m, on));
    }
    if status.browsers.is_empty() {
        println!("{}", m.get("remote.none_paired"));
        return Ok(());
    }
    println!("{}", m.get("remote.browsers_header"));
    for b in &status.browsers {
        println!(
            "{}\t{}\t{}",
            shown(&b.label, &b.id),
            printable(&b.id),
            iso8601_utc(b.last_used_at_ms)
        );
    }
    for switch in [DeviceSwitch::Questions, DeviceSwitch::Messages] {
        let may = status.browsers.iter();
        let may = may.filter(|b| switch.of(b) == Some(true));
        let names: Vec<String> = may.map(|b| shown(&b.label, &b.id)).collect();
        if !names.is_empty() {
            let args = [("browsers", names.join(", "))];
            let which = switch.key("which");
            println!("{}", crate::team::fmt_owned(m, &which, &args));
        }
    }
    Ok(())
}

/// How the switch for the owner's phones stands (`notify-1` N-6).
fn notices_line(m: &Messages, on: bool) -> String {
    m.get(match on {
        true => "remote.notices.on",
        false => "remote.notices.off",
    })
}

/// `weavr remote notices on` and `off`.
pub(crate) async fn set_notices(
    conn: &mut Connection,
    paths: &StatePaths,
    m: &Messages,
    on: bool,
) -> Outcome {
    change(conn, paths, m, Request::RemoteNotices { on }).await?;
    println!("{}", notices_line(m, on));
    Ok(())
}

/// What a paired browser or phone may do beside the terminals, each by a switch of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceSwitch {
    /// Decide on questions of teammates (`conversation-6`).
    Questions,
    /// Read and write messages of the team (`conversation-9`).
    Messages,
}

impl DeviceSwitch {
    fn name(self) -> &'static str {
        match self {
            DeviceSwitch::Questions => "approval",
            DeviceSwitch::Messages => "messages",
        }
    }

    fn key(self, what: &str) -> String {
        format!("remote.{}.{what}", self.name())
    }

    /// How it stands; `None`: the service or this build does not offer it.
    pub(crate) fn of(self, browser: &RemoteBrowser) -> Option<bool> {
        match self {
            DeviceSwitch::Questions => browser.remote_approval,
            DeviceSwitch::Messages => browser.remote_messages,
        }
    }

    pub(crate) fn request(self, on: bool, browser: Option<String>) -> Request {
        match self {
            DeviceSwitch::Questions => Request::RemoteApproval { on, browser },
            DeviceSwitch::Messages => Request::RemoteMessages { on, browser },
        }
    }

    /// What a person reads before a yes, on every surface (`conversation-6` S-3, `conversation-9`
    /// S-2).
    pub(crate) fn before(self, m: &Messages, browser: &str) -> [String; 3] {
        ["can", "who", "not_here"].map(|key| m.fmt(&self.key(key), &[("browser", browser)]))
    }
}

/// `weavr remote-approval on`, `weavr remote messages on`.
pub(crate) async fn let_device(
    conn: &mut Connection,
    paths: &StatePaths,
    m: &Messages,
    switch: DeviceSwitch,
    wanted: &str,
) -> Outcome {
    let closed = || match switch {
        DeviceSwitch::Questions => failure(EXIT_REFUSED, m.get("ask.capability_unavailable")),
        DeviceSwitch::Messages => failure(EXIT_UNEXPECTED, m.get("error.older_service")),
    };
    if switch == DeviceSwitch::Questions && !Capability::Ask.may_be_approved_in_browser() {
        return Err(closed());
    }
    let of = |kind: &str, what: &str| format!("{kind}_{}{what}", switch.name());
    account_needed(paths, m)?;
    // Refused from inside a session before anything is asked or shown.
    match call(conn, m, Request::PersonCheck).await? {
        Response::Json { .. } => {}
        other => return Err(reply_failure(m, paths, other)),
    }
    let status = status_now(conn, paths, m).await?;
    if !status.on {
        let key = of("error.remote", "_off");
        return Err(failure(EXIT_USAGE, m.get(&key)));
    }
    let browser = one_browser(m, &status.browsers, wanted)?;
    let Some(is_on) = switch.of(browser) else {
        return Err(closed());
    };
    let name = shown(&browser.label, &browser.id);
    let id = printable(&browser.id);
    let args = [("browser", name.as_str()), ("id", &id)];
    if !is_on {
        // Nobody says yes to this without reading it: there is no option for that.
        let said = switch.before(m, &name).join("\n");
        if !interactive() {
            println!("{said}");
            let key = of("error.confirm_remote", "");
            return Err(failure(EXIT_USAGE, m.get(&key)));
        }
        eprintln!("{said}");
        if !confirmed(&m.fmt(&of("prompt.remote", ""), &args)) {
            return Err(failure(EXIT_USAGE, m.get("error.cancelled")));
        }
        let request = switch.request(true, Some(browser.id.clone()));
        change(conn, paths, m, request).await?;
    }
    println!("{}", m.fmt(&switch.key("on"), &args));
    Ok(())
}

/// The same with `off`: from one browser, or from all. Anybody may, also an agent.
pub(crate) async fn end_device(
    conn: &mut Connection,
    paths: &StatePaths,
    m: &Messages,
    switch: DeviceSwitch,
    wanted: Option<&str>,
) -> Outcome {
    let Some(wanted) = wanted else {
        change(conn, paths, m, switch.request(false, None)).await?;
        println!("{}", m.get(&switch.key("off_all")));
        return Ok(());
    };
    let status = status_now(conn, paths, m).await?;
    let browser = one_browser(m, &status.browsers, wanted)?;
    let request = switch.request(false, Some(browser.id.clone()));
    change(conn, paths, m, request).await?;
    let name = shown(&browser.label, &browser.id);
    println!("{}", m.fmt(&switch.key("off"), &[("browser", &name)]));
    Ok(())
}

/// `weavr remote on` and `off`.
pub(crate) async fn set(
    conn: &mut Connection,
    paths: &StatePaths,
    m: &Messages,
    on: bool,
) -> Outcome {
    account_needed(paths, m)?;
    if on {
        // Without the credential no browser could reach this computer.
        logged_in(conn, paths, m).await?;
    }
    if on {
        change(conn, paths, m, Request::RemoteSet { on }).await?;
        println!("{}\n{}", m.get("remote.on"), m.get("remote.allows"));
        println!("{}", m.get("remote.on_next"));
        return Ok(());
    }
    match call(conn, m, Request::RemoteSet { on }).await? {
        Response::RemoteOff(done) => say_cut(cut(m, paths, &done, usize::MAX), done.saved),
        other => Err(reply_failure(m, paths, other)),
    }
}

/// How many names a text for a small window holds.
pub(crate) const FEW: usize = 6;

/// What turning remote access off did, for the person who did it, with at most `most` names.
pub(crate) fn cut(m: &Messages, paths: &StatePaths, cut: &RemoteCut, most: usize) -> String {
    let done = if cut.saved {
        m.get("remote.turned_off")
    } else {
        let file = settings_file(paths);
        m.fmt("error.remote_off_unsaved", &[("file", &file)])
    };
    with_rest(m, done, cut, most)
}

/// The same for a browser that was forgotten.
pub(crate) fn forgotten(
    m: &Messages,
    paths: &StatePaths,
    browser: &str,
    cut: &RemoteCut,
    most: usize,
) -> String {
    let done = if cut.saved {
        m.fmt("remote.forgotten", &[("browser", browser)])
    } else {
        let file = settings_file(paths);
        m.fmt("error.remote_forget_unsaved", &[("file", &file)])
    };
    // Its last visit may be from before this service started.
    let used = RemoteCut {
        used: true,
        ..cut.clone()
    };
    with_rest(m, done, &used, most)
}

/// What a browser had typed is with the terminals already, so it may go on (`remote-1` §3.1
/// item 7); and who could type could do anything.
fn with_rest(m: &Messages, mut text: String, cut: &RemoteCut, most: usize) -> String {
    let names = cut.typed_in.iter().take(most);
    let mut names = names.map(|n| printable(n)).collect::<Vec<_>>().join(", ");
    if let Some(more) = cut.typed_in.len().checked_sub(most).filter(|n| *n > 0) {
        names += &format!(" … +{more}");
    }
    if !names.is_empty() {
        text.push(' ');
        text += &m.fmt("remote.may_go_on", &[("names", &names)]);
    }
    if cut.used {
        text.push(' ');
        text += &m.get("remote.if_not_you");
    }
    text
}

fn settings_file(paths: &StatePaths) -> String {
    paths.root.join("remote.json").display().to_string()
}

/// What a person reads before a code is shown, on every surface (`remote-1` §8, question 1).
pub(crate) fn before_pairing(m: &Messages) -> [String; 2] {
    ["remote.allows", "remote.page"].map(|key| m.get(key))
}

/// `weavr remote pair`: says what it allows, shows a code and waits for the browser.
pub(crate) async fn pair(conn: &mut Connection, paths: &StatePaths, m: &Messages) -> Outcome {
    let account = logged_in(conn, paths, m).await?;
    // Refused from inside a session before anything is asked or shown.
    match call(conn, m, Request::PersonCheck).await? {
        Response::Json { .. } => {}
        other => return Err(reply_failure(m, paths, other)),
    }
    let on = status_now(conn, paths, m).await?.on;
    if !on && !interactive() {
        return Err(failure(EXIT_USAGE, m.get("error.remote_off")));
    }
    println!("{}", before_pairing(m).join("\n"));
    if !on {
        if !confirmed(&m.get("prompt.remote_on")) {
            return Err(failure(EXIT_USAGE, m.get("error.cancelled")));
        }
        change(conn, paths, m, Request::RemoteSet { on: true }).await?;
    }
    let (code, offer, secs) = match call(conn, m, Request::RemotePair).await? {
        Response::RemoteCode {
            code,
            offer,
            expires_in_secs,
        } => (code, offer, expires_in_secs),
        other => return Err(reply_failure(m, paths, other)),
    };
    let minutes = secs.div_ceil(60).to_string();
    let server = printable(&account.server);
    let args = [("server", server.as_str()), ("name", &account.device_name)];
    println!(
        "\n{}\n\n    {}\n",
        m.fmt("remote.pair_where", &args),
        code.0
    );
    if let Some(picture) = PairPicture::new(&account, &code)
        && let Some(lines) = for_this_terminal(&picture)
    {
        println!("{}\n\n{}\n", m.get("remote.pair_camera"), lines.join("\n"));
    }
    println!("{}", m.fmt("remote.pair_waits", &[("minutes", &minutes)]));
    let _ = std::io::stdout().flush();
    loop {
        tokio::time::sleep(POLL).await;
        let status = status_now(conn, paths, m).await?;
        if status.offer != offer {
            return Err(failure(EXIT_UNEXPECTED, m.get("error.pair_replaced")));
        }
        let (exit, key) = match status.pairing {
            PairState::Waiting { .. } => continue,
            PairState::Paired { browser_id, label } => {
                let name = shown(&label, &browser_id);
                println!("{}", m.fmt("remote.paired", &[("browser", &name)]));
                return Ok(());
            }
            PairState::Expired => (EXIT_TIMED_OUT, "error.pair_expired"),
            PairState::UsedUp => (EXIT_REFUSED, "error.pair_used_up"),
            PairState::NotSaved => (EXIT_UNEXPECTED, "error.pair_not_saved"),
            PairState::None | PairState::Withdrawn => (EXIT_UNEXPECTED, "error.pair_withdrawn"),
        };
        return Err(failure(exit, m.get(key)));
    }
}

/// The picture as this terminal can show it; `None` where it does not fit whole or where nobody
/// looks at it (`remote-4` C-4). The code stands above it in any case.
fn for_this_terminal(picture: &PairPicture) -> Option<Vec<String>> {
    if !std::io::stdout().is_terminal() || !draws_colours() {
        return None;
    }
    let size = crossterm::terminal::size().ok()?;
    picture_lines(picture, size)
}

#[cfg(windows)]
fn draws_colours() -> bool {
    crossterm::ansi_support::supports_ansi()
}

#[cfg(not(windows))]
fn draws_colours() -> bool {
    std::env::var("TERM").is_ok_and(|term| term != "dumb")
}

/// Black on white from the part of the palette that no theme changes: a camera reads nothing else.
fn picture_lines(picture: &PairPicture, (cols, rows): (u16, u16)) -> Option<Vec<String>> {
    let lines = picture.lines();
    // Below it stand an empty line, the one that says it waits (two, when it is long) and the
    // cursor.
    let fits = picture.width() < usize::from(cols) && lines.len() + 4 <= usize::from(rows);
    let drawn = |line: String| format!("\x1b[38;5;16;48;5;231m{line}\x1b[0m");
    fits.then(|| lines.into_iter().map(drawn).collect())
}

/// The paired browser that a person means: `wanted` is an id or a name, whatever its case.
fn one_browser<'a>(
    m: &Messages,
    browsers: &'a [RemoteBrowser],
    wanted: &str,
) -> Result<&'a RemoteBrowser, Failure> {
    let name = wanted.to_lowercase();
    let mut found = browsers
        .iter()
        .filter(|b| b.id == wanted || b.label.to_lowercase() == name);
    match (found.next(), found.next()) {
        (Some(one), None) => Ok(one),
        (None, _) => {
            let args = [("browser", wanted)];
            Err(failure(
                EXIT_UNREACHABLE,
                m.fmt("error.remote_browser_unknown", &args),
            ))
        }
        (Some(first), Some(second)) => {
            let ids = [first, second].into_iter().chain(found);
            let ids: Vec<String> = ids.map(|b| printable(&b.id)).collect();
            let args = [("browser", wanted), ("ids", &ids.join(", "))];
            Err(failure(
                EXIT_USAGE,
                m.fmt("error.remote_browser_ambiguous", &args),
            ))
        }
    }
}

/// `weavr remote forget`.
pub(crate) async fn forget(
    conn: &mut Connection,
    paths: &StatePaths,
    m: &Messages,
    wanted: &str,
) -> Outcome {
    account_needed(paths, m)?;
    let browsers = status_now(conn, paths, m).await?.browsers;
    let browser = one_browser(m, &browsers, wanted)?;
    let request = Request::RemoteForget {
        browser: browser.id.clone(),
    };
    match call(conn, m, request).await? {
        Response::RemoteForgotten(done) => {
            let name = shown(&browser.label, &browser.id);
            let text = forgotten(m, paths, &name, &done, usize::MAX);
            say_cut(text, done.saved)
        }
        other => Err(reply_failure(m, paths, other)),
    }
}

fn say_cut(text: String, saved: bool) -> Outcome {
    if !saved {
        return Err(failure(EXIT_UNEXPECTED, text));
    }
    println!("{text}");
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    #[test]
    fn ac_7_the_picture_is_shown_whole_or_not_at_all() {
        let account = account::Account {
            server: "https://app.weavr.dev".into(),
            account_id: "acc_1".into(),
            login: "elif".into(),
            device_id: "dev_1112131415161718191a1b1c".into(),
            device_name: "desk".into(),
            team: None,
        };
        let code = crate::ipc::PairCode("7K3M-Q2XV-9TBD-H4NE".into());
        let picture = PairPicture::new(&account, &code).unwrap();
        let (wide, high) = (picture.width() as u16, picture.lines().len() as u16);
        let shown = picture_lines(&picture, (wide + 1, high + 4)).unwrap();
        assert_eq!(shown.len(), picture.lines().len());
        // Its own colours on every line, and the terminal's again after it.
        for line in &shown {
            assert!(line.starts_with("\x1b[38;5;16;48;5;231m") && line.ends_with("\x1b[0m"));
        }
        assert_eq!(picture_lines(&picture, (wide, high + 4)), None);
        assert_eq!(picture_lines(&picture, (wide + 1, high + 3)), None);
    }

    #[test]
    fn time_is_said_in_words_of_the_language() {
        const MINUTE: i64 = 60_000;
        let (en, tr) = (Messages::for_language("en"), Messages::for_language("tr"));
        for (ms, english, turkish) in [
            (-5, "for less than a minute", "1 dakikadan kısa süredir"),
            (
                MINUTE - 1,
                "for less than a minute",
                "1 dakikadan kısa süredir",
            ),
            (MINUTE, "for 1 min", "1 dakikadır"),
            (59 * MINUTE, "for 59 min", "59 dakikadır"),
            (60 * MINUTE, "for 1 h", "1 saattir"),
            (65 * MINUTE, "for 1 h 5 min", "1 saat 5 dakikadır"),
            (24 * 60 * MINUTE, "for 1 d", "1 gündür"),
        ] {
            assert_eq!(lasted(&en, ms), english);
            assert_eq!(lasted(&tr, ms), turkish);
        }
    }

    /// Who can type here can do anything here, so nothing else is promised.
    #[test]
    fn a_cut_names_what_goes_on_and_promises_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let paths = StatePaths::at(dir.path());
        let done = RemoteCut {
            saved: true,
            used: true,
            typed_in: (1..=8).map(|n| format!("is-{n}")).collect(),
        };
        for (language, yours, code) in [
            ("en", "treat this computer as compromised", "code"),
            ("tr", "bu bilgisayarı ele geçirilmiş say", "kod"),
        ] {
            let m = Messages::for_language(language);
            let all = [
                cut(&m, &paths, &done, FEW),
                forgotten(&m, &paths, "Chrome", &done, FEW),
                forgotten(&m, &paths, "Chrome", &RemoteCut::default(), FEW),
                m.fmt("tui.browsers.ask", &[("browser", "Chrome")]),
            ];
            for text in &all {
                assert!(text.contains(yours), "{text}");
                assert!(!text.contains(code), "{text}");
            }
            assert!(all[0].contains("is-6 … +2") && !all[0].contains("is-7"));
            assert!(cut(&m, &paths, &done, usize::MAX).contains("is-8"));
            let nobody = RemoteCut {
                saved: true,
                ..RemoteCut::default()
            };
            assert_eq!(cut(&m, &paths, &nobody, FEW), m.get("remote.turned_off"));
        }
    }

    /// `remote-1` §3.11, item 1, is accepted only for somebody who was told.
    #[test]
    fn who_pairs_is_told_where_the_page_comes_from_and_what_follows() {
        for (language, parts) in [
            (
                "en",
                [
                    "can do on this computer what you can do",
                    "comes from Weavr's server",
                    "changed page",
                    "turn remote access off",
                ],
            ),
            (
                "tr",
                [
                    "senin yapabildiğin her şeyi yapabilir",
                    "Weavr'ın sunucusundan gelir",
                    "değiştirilmiş bir sayfa",
                    "uzaktan erişimi kapat",
                ],
            ),
        ] {
            let told = before_pairing(&Messages::for_language(language)).join("\n");
            for part in parts {
                assert!(told.contains(part), "{part}: {told}");
            }
        }
    }

    #[test]
    fn a_browser_without_a_name_is_shown_by_its_id() {
        assert_eq!(shown("Chrome · Android", "rbr_1"), "Chrome · Android");
        assert_eq!(shown("", "rbr_1"), "rbr_1");
        assert_eq!(shown(" \u{7} ", "rbr_1"), "rbr_1");
    }
}
