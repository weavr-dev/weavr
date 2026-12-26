//! The commands about the accounts of this computer (`identity-3`), against a service that the
//! test plays. With a real one and a relay: `apps/core/tests/switching.rs`.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/screen.rs"]
mod screen;
mod support;

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use support::played::{Asked, answer, play, run};
use support::*;
use weavr_types::{Layout, SessionId};

const SERVER: &str = "https://ornek.test";

fn account(id: &str, login: &str, server: &str) -> Value {
    let (active, login_needed) = (id == "1", id == "3");
    json!({"id": id, "login": login, "server": server, "active": active,
           "login_needed": login_needed})
}

/// What it is called in `account.json` and in the answer to a switch.
fn named(login: &str) -> Value {
    json!({"server": SERVER, "account_id": "acc", "login": login, "device_id": "dev",
           "device_name": "Masaustu", "team": null})
}

/// Plays a service with these accounts, the first one active. The account `2` has something live
/// in its way, `3` needs a login, and the relay cannot be told that `2` leaves.
fn with_accounts(home: &TestHome, accounts: Vec<Value>) -> Asked {
    play(home, move |request| {
        let error = |code: &str| vec![json!({"type": "Error", "code": code})];
        match request["type"].as_str().unwrap() {
            "Hello" => vec![
                json!({"type": "Welcome", "daemon_version": weavr_client::BUILD,
                "lost": [], "contract": weavr_client::CONTRACT}),
            ],
            "Accounts" => vec![json!({"type": "Accounts", "accounts": accounts})],
            "AccountUse" => match request["account"].as_str().unwrap() {
                "2" if request["end_live"] != true => error("live_now"),
                "3" => error("login_needed"),
                id => {
                    let its = accounts.iter().find(|a| a["id"] == id).unwrap();
                    let account = named(its["login"].as_str().unwrap());
                    vec![json!({"type": "LoggedIn", "account": account, "same": id == "1"})]
                }
            },
            "RemoteStatus" => vec![json!({"type": "Remote", "on": true, "browsers": [],
                "connected": [{"browser_id": "b", "label": "Firefox", "since_ms": 0}],
                "offer": 0, "pairing": {"state": "none"}})],
            "AccountAdd" => vec![json!({"type": "LoginStarted", "login": "l",
                "user_code": "AB-12", "verification_uri": "kept for no browser"})],
            "LoginWait" => vec![json!({"type": "LoggedIn", "account": named("can"),
                "same": false})],
            "AccountRemove" => {
                let untold = json!({"kind": "unreachable", "detail": "timeout"});
                let relay = (request["account"] == "2").then_some(untold);
                vec![json!({"type": "LoggedOut", "relay": relay})]
            }
            _ => answer(request).into_iter().collect(),
        }
    })
}

fn three() -> Vec<Value> {
    ["elif", "deniz", "can"]
        .iter()
        .zip(["1", "2", "3"])
        .map(|(login, id)| account(id, login, SERVER))
        .collect()
}

/// The requests of one kind, by the account they name.
fn asked_for(asked: &Asked, kind: &str) -> Vec<String> {
    let asked = asked.lock().unwrap();
    let of_kind = asked.iter().filter(|r| r["type"] == kind);
    of_kind
        .map(|r| r["account"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// AC-16.
#[tokio::test(flavor = "multi_thread")]
async fn ac_16_the_accounts_are_listed_and_the_active_one_is_named() {
    let home = Arc::new(TestHome::new());
    with_accounts(&home, three());
    let out = run(&home, &["accounts"]).await;
    let said = text(&out.stdout);
    let row = |login: &str| {
        let mut rows = said.lines().filter(|l| l.contains(login));
        rows.next().unwrap_or_else(|| panic!("{said}")).to_owned()
    };
    assert!(row("@elif").starts_with('*') && row("@elif").contains("active"));
    assert!(!row("@deniz").contains('*') && row("@deniz").contains(SERVER));
    assert!(row("@can").contains("needs a login"), "{said}");
    let out = run(&home, &["accounts", "--json"]).await;
    let listed: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(listed, json!(three()));
}

/// AC-5: nobody can be asked here, so the command names the switch that says yes.
#[tokio::test(flavor = "multi_thread")]
async fn ac_5_a_switch_that_would_end_something_live_asks() {
    let home = Arc::new(TestHome::new());
    let asked = with_accounts(&home, three());
    let out = run(&home, &["account", "use", "@Deniz"]).await;
    let said = text(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(said.contains("--yes") && said.contains("Firefox"), "{said}");
    let out = run(&home, &["account", "use", "deniz", "--yes"]).await;
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("@deniz"));
    let asked = asked.lock().unwrap();
    let mut uses = asked.iter().filter(|r| r["type"] == "AccountUse");
    assert_ne!(uses.next().unwrap()["end_live"], true, "it was asked first");
}

/// A-4: nothing but the login by code helps, so it follows.
#[tokio::test(flavor = "multi_thread")]
async fn ac_4_an_account_that_needs_a_login_gets_one() {
    let home = Arc::new(TestHome::new());
    let asked = with_accounts(&home, three());
    let out = run(&home, &["account", "use", "can"]).await;
    let said = text(&out.stdout);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(said.contains("AB-12") && said.contains("@can"), "{said}");
    let asked = asked.lock().unwrap();
    let add = asked.iter().find(|r| r["type"] == "AccountAdd").unwrap();
    assert_eq!(add["server"], SERVER);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_16_one_login_at_two_servers_is_not_guessed() {
    let home = Arc::new(TestHome::new());
    let other = "https://baska.test";
    let both = vec![account("1", "elif", SERVER), account("4", "elif", other)];
    let asked = with_accounts(&home, both);
    let out = run(&home, &["account", "use", "elif"]).await;
    let said = text(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(said.contains(SERVER) && said.contains(other), "{said}");
    assert!(asked_for(&asked, "AccountUse").is_empty());
    // The id that it showed is enough.
    let out = run(&home, &["account", "use", "4"]).await;
    assert!(out.status.success(), "{}", text(&out.stderr));
    let out = run(&home, &["account", "use", "nobody"]).await;
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("nobody"));
    assert_eq!(asked_for(&asked, "AccountUse"), ["4"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_16_logging_out_of_all_names_who_could_not_be_told() {
    let home = Arc::new(TestHome::new());
    let asked = with_accounts(&home, three());
    let out = run(&home, &["logout", "--all"]).await;
    let (said, wrong) = (text(&out.stdout), text(&out.stderr));
    assert!(out.status.success(), "{wrong}");
    assert_eq!(asked_for(&asked, "AccountRemove"), ["1", "2", "3"]);
    assert!(wrong.contains("@deniz"), "{wrong}");
    assert!(
        !wrong.contains("@elif") && !wrong.contains("@can"),
        "{wrong}"
    );
    for login in ["@elif", "@deniz", "@can"] {
        assert!(said.contains(login), "{said}");
    }
}

/// A-8: who logs out hears that others are still here, and how they go too.
#[tokio::test(flavor = "multi_thread")]
async fn ac_9_a_logout_names_the_accounts_that_are_kept() {
    let home = Arc::new(TestHome::new());
    std::fs::write(home.path().join("account.json"), named("elif").to_string()).unwrap();
    let kept = vec![{
        let mut deniz = account("2", "deniz", SERVER);
        deniz["active"] = json!(false);
        deniz
    }];
    let accounts = kept.clone();
    play(&home, move |request| {
        match request["type"].as_str().unwrap() {
            "Logout" => vec![json!({"type": "LoggedOut"})],
            "Accounts" => vec![json!({"type": "Accounts", "accounts": accounts})],
            _ => answer(request).into_iter().collect(),
        }
    });
    let out = run(&home, &["logout"]).await;
    let said = text(&out.stdout);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(
        said.contains("@deniz") && said.contains("weavr logout --all"),
        "{said}"
    );
}

/// AC-5, AC-16, as a person sees it: one choice from the list, the question because a browser is
/// connected, and the other account.
#[tokio::test(flavor = "multi_thread")]
async fn ac_16_the_team_window_switches_and_asks_before_something_live_ends() {
    const ID: &str = "ses_0a1b2c3d4e5f60718293a4b5c6d7e8f9";
    let home = Arc::new(TestHome::new());
    let record = home.path().join("account.json");
    let write = move |login: &str| std::fs::write(&record, named(login).to_string()).unwrap();
    write("elif");
    let folder = home.path().to_owned();
    let active = std::sync::Mutex::new("1");
    let asked = play(&home, move |request| {
        let running = json!({
            "id": ID, "alias": "api", "workspace": folder, "state": "running",
            "started_at_ms": 0, "exit_code": null, "program": "cmd.exe", "args": [],
        });
        let browser = json!({"browser_id": "b", "label": "Firefox", "since_ms": 0});
        match request["type"].as_str().unwrap() {
            "Hello" => vec![
                json!({"type": "Welcome", "daemon_version": weavr_client::BUILD,
                "lost": [], "contract": weavr_client::CONTRACT}),
            ],
            "OpenWorkspace" => vec![json!({
                "type": "Workspace", "path": folder,
                "layout": Layout::new(Some(SessionId::parse(ID).unwrap())),
                "sessions": [running], "revision": 1,
            })],
            "ListSessions" => vec![json!({"type": "Sessions", "sessions": [running]})],
            "Attach" => vec![json!({"type": "Session", "session": running})],
            "LinkStatus" => vec![json!({"type": "Link",
                "state": {"state": "connected", "since_ms": 0}})],
            "Teams" => vec![json!({"type": "Teams", "teams": [], "active": null})],
            "RemoteStatus" => vec![json!({"type": "Remote", "on": true, "browsers": [],
                "connected": [browser], "offer": 0, "pairing": {"state": "none"}})],
            "Accounts" => {
                let mut accounts = three();
                accounts.truncate(2);
                let active = *active.lock().unwrap();
                accounts
                    .iter_mut()
                    .for_each(|a| a["active"] = json!(a["id"] == active));
                accounts.sort_by_key(|a| a["active"] != true);
                vec![json!({"type": "Accounts", "accounts": accounts})]
            }
            "AccountUse" if request["end_live"] != true => {
                vec![json!({"type": "Error", "code": "live_now"})]
            }
            "AccountUse" => {
                *active.lock().unwrap() = "2";
                write("deniz");
                vec![json!({"type": "LoggedIn", "account": named("deniz"), "same": false})]
            }
            _ => answer(request).into_iter().collect(),
        }
    });
    let shown = Arc::clone(&home);
    let steps = move || {
        let view = screen::run_in_terminal(&shown, shown.path(), &[], &[]);
        let see = |wanted: &str| {
            let there = || view.screen_text().contains(wanted);
            let seen = wait_until(Duration::from_secs(30), there);
            assert!(seen, "never {wanted}:\n{}", view.screen_text());
            std::thread::sleep(Duration::from_secs(1));
        };
        see("api");
        view.write_input(b"\x02t").unwrap();
        see("@elif · https://ornek.test · active");
        see("Add another account");
        screen::click_text(&view, "Go on as @deniz");
        see("Firefox");
        screen::click_text(&view, "End it and switch");
        see("You are @deniz now.");
        see("Go on as @elif");
    };
    tokio::task::spawn_blocking(steps).await.unwrap();
    assert_eq!(asked_for(&asked, "AccountUse"), ["2", "2"]);
}
