//! An update leaves the running service, and its sessions, alone: this `weavr` against a service
//! of the released build d8def75, played by a small program part that answers as that one did,
//! or of the contract before this one.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/screen.rs"]
mod screen;
mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use support::played::{Asked, answer, play, run, with_account};
use support::*;
use weavr_client::{CONTRACT, Request, Response, StatePaths, connect};
use weavr_types::{Layout, SessionId};

/// Plays the service of that build in `home`; gives what it was asked.
fn older_service(home: &TestHome) -> Asked {
    play(home, |request| answer(request).into_iter().collect())
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_older_service_knows_goes_on_working() {
    let home = Arc::new(TestHome::new());
    older_service(&home);
    for (args, expected) in [
        (&["sessions"][..], "api"),
        (&["session", "rename", "api", "web"], ""),
        (&["session", "terminate", "api", "--yes"], ""),
        (&["workspace", "list"], ""),
        (&["inbox"], ""),
        (&["status"], ""),
    ] {
        let out = run(&home, args).await;
        let said = text(&out.stderr);
        assert!(out.status.success(), "{args:?}: {said}");
        assert!(text(&out.stdout).contains(expected), "{args:?}");
        assert!(!said.contains("older"), "{args:?}: {said}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_it_does_not_know_names_the_older_service() {
    let home = Arc::new(TestHome::new());
    with_account(&home);
    older_service(&home);
    for args in [
        &["agents"][..],
        &["ask", "api", "Hangi port?"],
        &["teams"],
        &["devices"],
        &["team", "create", "Site"],
        &["logout"],
        &["logout", "--all"],
        &["accounts"],
        &["account", "use", "deniz"],
        &["update"],
    ] {
        let out = run(&home, args).await;
        let said = text(&out.stderr);
        assert!(!out.status.success(), "{args:?}: {said}");
        assert!(said.contains("weavr daemon stop"), "{args:?}: {said}");
    }
    assert!(home.path().join("account.json").exists());
}

/// Taking access away works whatever runs: the grant is found in this computer's own copy.
#[tokio::test(flavor = "multi_thread")]
async fn a_share_is_ended_through_the_older_service() {
    let home = Arc::new(TestHome::new());
    with_account(&home);
    let held = json!([{
        "id": "grt_1", "grantee": "deniz",
        "scope": {"kind": "session", "id": "ses_0a1b2c3d"}, "session_id": "ses_0a1b2c3d",
        "session_alias": "api", "capabilities": ["discover"], "approval_mode": "manual",
        "unlimited": true, "expires_at": null,
    }]);
    std::fs::write(home.path().join("grants.json"), held.to_string()).unwrap();
    let asked = older_service(&home);
    let out = run(&home, &["revoke", "@deniz", "api"]).await;
    assert!(out.status.success(), "{}", text(&out.stderr));
    let asked = asked.lock().unwrap();
    assert!(asked.iter().any(|r| r["type"] == "Revoke"));
}

/// It cannot be asked who is in which team: the relay chooses, or refuses, as it did.
#[tokio::test(flavor = "multi_thread")]
async fn a_share_is_made_through_the_older_service() {
    let home = Arc::new(TestHome::new());
    with_account(&home);
    let asked = older_service(&home);
    let out = run(&home, &["grant", "@deniz", "api", "--ask", "--yes"]).await;
    assert!(out.status.success(), "{}", text(&out.stderr));
    let asked = asked.lock().unwrap();
    let grant = asked.iter().find(|r| r["type"] == "Grant").unwrap();
    assert!(grant["team"].is_null(), "{grant}");
}

/// Told on a terminal, where a person reads it: that the service is older, not merely another
/// build of the same.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_service_that_lacks_something_is_pointed_out() {
    const NOTICE: &str = "Weavr was updated";
    let sees_notice = |home: &Arc<TestHome>| {
        let home = Arc::clone(home);
        tokio::task::spawn_blocking(move || {
            let view = screen::run_in_terminal(&home, home.path(), &["sessions"], &[]);
            let ended = view.wait_exit(Duration::from_secs(30)).is_some();
            assert!(ended, "{}", view.screen_text());
            view.screen_text().replace('\n', " ").contains(NOTICE)
        })
    };
    let home = Arc::new(TestHome::new());
    older_service(&home);
    assert!(sees_notice(&home).await.unwrap());

    let home = Arc::new(TestHome::new());
    assert!(run(&home, &["sessions"]).await.status.success());
    assert!(!sees_notice(&home).await.unwrap());
}

/// `conversation-4` AC-9: a service of contract 9 refuses messages between people by name. That
/// says that it is older; the connection stays, and everything it knows goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_service_without_messages_between_people_goes_on_working() {
    let home = Arc::new(TestHome::new());
    with_account(&home);
    play(&home, |request| match request["type"].as_str().unwrap() {
        "Hello" => vec![json!({
            "type": "Welcome", "daemon_version": "1.0.2+878af2d", "lost": [], "contract": 9,
        })],
        "Talk" | "TalkSend" | "TalkRead" | "TalkCommands" | "Computers" | "CodeShow" => {
            vec![json!({"type": "Error", "code": "unsupported_request"})]
        }
        _ => answer(request).into_iter().collect(),
    });
    let mut service = connect(&StatePaths::at(home.path())).await.unwrap();
    assert_eq!(service.contract, 9);
    assert!(service.is_older(), "it lacks messages between people");
    for request in [
        Request::Talk {
            known: None,
            sealed: true,
        },
        Request::TalkRead {
            room: "team_1".into(),
        },
        Request::TalkSend {
            team: "team_1".into(),
            to: None,
            login: None,
            text: "Good morning".into(),
        },
        Request::TalkCommands {
            names: vec!["review".into()],
            own: vec!["review".into(), "ship".into()],
        },
        Request::Computers { team: None },
        Request::CodeShow { account: None },
    ] {
        let code = "unsupported_request".to_owned();
        assert_eq!(
            service.call(request).await.unwrap(),
            Response::Error { code }
        );
    }
    let listed = service.call(Request::ListSessions).await.unwrap();
    assert!(matches!(listed, Response::Sessions { .. }), "{listed:?}");
    for args in [&["sessions"][..], &["inbox"], &["status"]] {
        let out = run(&home, args).await;
        let said = text(&out.stderr);
        assert!(out.status.success(), "{args:?}: {said}");
        assert!(!said.contains("older"), "{args:?}: {said}");
    }
}

/// A service of contract 3 cannot start again by itself what ended. The interface then starts
/// the same program in the same folder under the same name, and offers nothing it cannot do.
#[tokio::test(flavor = "multi_thread")]
async fn a_program_starts_again_on_a_service_that_has_no_request_for_it() {
    const ID: &str = "ses_0a1b2c3d4e5f60718293a4b5c6d7e8f9";
    let home = Arc::new(TestHome::new());
    let folder = home.path().to_owned();
    let asked = play(&home, move |request| {
        let ended = json!({
            "id": ID, "alias": "deploy", "workspace": folder, "state": "exited",
            "started_at_ms": 0, "exit_code": 3, "program": "deploy.exe", "args": ["--now"],
        });
        let id = SessionId::parse(ID).unwrap();
        match request["type"].as_str().unwrap() {
            "Hello" => vec![json!({
                "type": "Welcome", "daemon_version": "0.1.0+4a37f24", "lost": [], "contract": 3,
            })],
            "OpenWorkspace" => vec![json!({
                "type": "Workspace", "path": folder, "layout": Layout::new(Some(id)),
                "sessions": [ended], "revision": 1,
            })],
            "Attach" => vec![
                json!({"type": "Session", "session": ended}),
                json!({"type": "Ended", "exit_code": 3}),
            ],
            // One that runs elsewhere: the service is not restarted without asking.
            "ListSessions" => vec![json!({"type": "Sessions", "sessions": [ended, {
                "id": "ses_1", "alias": "api", "workspace": "C:\\shop-api",
                "state": "running", "started_at_ms": 0, "exit_code": null,
            }]})],
            _ => answer(request).into_iter().collect(),
        }
    });
    let shown = Arc::clone(&home);
    let view = tokio::task::spawn_blocking(move || {
        let view = screen::run_in_terminal(&shown, shown.path(), &[], &[]);
        let see = |wanted: &str| {
            let shown = || view.screen_text().contains(wanted);
            let seen = wait_until(Duration::from_secs(30), shown);
            assert!(seen, "never {wanted}:\n{}", view.screen_text());
        };
        see("Restart it now? [y/N]");
        view.write_input(b"n\r").unwrap();
        see("[Start again]");
        assert!(!view.screen_text().contains("[Continue"));
        // What is pressed in the moment of the end was meant for the program.
        std::thread::sleep(Duration::from_secs(1));
        screen::click_text(&view, "[Start again]");
        view
    });
    let view = view.await.unwrap();
    let started = || {
        let asked = asked.lock().unwrap();
        asked.iter().find(|r| r["type"] == "StartSession").cloned()
    };
    let seen = wait_until(Duration::from_secs(10), || started().is_some());
    assert!(seen, "{}", view.screen_text());
    let request = started().unwrap();
    assert_eq!(request["alias"], "deploy");
    assert_eq!(request["program"], "deploy.exe");
    assert_eq!(request["args"], json!(["--now"]));
    assert_eq!(request["cwd"], json!(home.path()));
    let asked = asked.lock().unwrap();
    assert!(!asked.iter().any(|r| r["type"] == "StartAgain"));
}

/// `session-8` D-3: a service of the contract before the order keeps running after an update.
/// It is asked once, the list is by name again, and the person is told why.
#[tokio::test(flavor = "multi_thread")]
async fn a_workspace_moved_on_a_service_without_places_goes_back() {
    const ID: &str = "ses_0a1b2c3d4e5f60718293a4b5c6d7e8f9";
    let home = Arc::new(TestHome::new());
    let folder = home.path().join("alt");
    let others = ["alt", "mid", "ust"].map(|name| home.path().join(name));
    std::fs::create_dir_all(&folder).unwrap();
    let open = folder.clone();
    let asked = play(&home, move |request| {
        let running = json!({
            "id": ID, "alias": "deploy", "workspace": open, "state": "running",
            "started_at_ms": 0, "exit_code": null, "program": "deploy.exe", "args": [],
        });
        let id = SessionId::parse(ID).unwrap();
        match request["type"].as_str().unwrap() {
            "Hello" => vec![json!({
                "type": "Welcome", "daemon_version": "0.1.0+4c55bf1", "lost": [], "contract": 4,
            })],
            "OpenWorkspace" => vec![json!({
                "type": "Workspace", "path": open, "layout": Layout::new(Some(id)),
                "sessions": [running], "revision": 1,
            })],
            "ListWorkspaces" => {
                let all = others.iter().map(|path| {
                    json!({"path": path, "tabs": 1, "sessions_running": 1, "updated_at_ms": 0})
                });
                vec![json!({"type": "Workspaces", "workspaces": all.collect::<Vec<_>>()})]
            }
            "ListSessions" => vec![json!({"type": "Sessions", "sessions": [running]})],
            "Attach" => vec![json!({"type": "Session", "session": running})],
            _ => answer(request).into_iter().collect(),
        }
    });
    let shown = Arc::clone(&home);
    let view = tokio::task::spawn_blocking(move || {
        let view = screen::run_in_terminal(&shown, &folder, &[], &[]);
        let row = |name: &str| {
            let screen = view.screen_text();
            screen::rows(&screen).iter().position(|l| l.contains(name))
        };
        let by_name = || {
            let rows = [" alt", " mid", " ust"].map(row);
            rows.iter().all(Option::is_some) && rows.is_sorted()
        };
        let see = |what: &str, seen: &dyn Fn() -> bool| {
            let seen = wait_until(Duration::from_secs(30), seen);
            assert!(seen, "{what}:\n{}", view.screen_text());
        };
        if wait_until(Duration::from_secs(5), || {
            view.screen_text().contains("[y/N]")
        }) {
            view.write_input(b"n\r").unwrap();
        }
        see("by name", &by_name);
        std::thread::sleep(Duration::from_secs(1));
        let (from, to) = (row(" ust").unwrap() + 1, row(" alt").unwrap() + 1);
        let send = |code: u8, x: usize, y: usize, end: char| {
            let event = format!("\x1b[<{code};{x};{y}{end}");
            view.write_input(event.as_bytes()).unwrap();
            std::thread::sleep(Duration::from_millis(150));
        };
        send(0, 5, from, 'M');
        // A hand is not still: the mouse goes on moving over the same name.
        for x in 5..10 {
            send(32, x, to, 'M');
        }
        send(0, 9, to, 'm');
        see("told why", &|| view.screen_text().contains("older Weavr"));
        see("by name again", &by_name);
        view
    });
    let view = view.await.unwrap();
    let asked = asked.lock().unwrap().clone();
    let count = |what: &str| asked.iter().filter(|r| r["type"] == what).count();
    assert_eq!(count("OrderWorkspaces"), 1, "{}", view.screen_text());
    assert_eq!(count("OpenWorkspace"), 1, "moved, not opened");
}

/// `session-11` P-3: another window pinned the tab while this one asked whether to end what is in
/// it. The layout without the tab is refused, and then nothing in it ends.
#[tokio::test(flavor = "multi_thread")]
async fn what_another_window_pinned_is_not_ended_with_its_tab() {
    const ID: &str = "ses_0a1b2c3d4e5f60718293a4b5c6d7e8f9";
    let home = Arc::new(TestHome::new());
    let folder = home.path().to_owned();
    let opened = AtomicBool::new(false);
    let asked = play(&home, move |request| {
        let running = json!({
            "id": ID, "alias": "deploy", "workspace": folder, "state": "running",
            "started_at_ms": 0, "exit_code": null, "program": "deploy.exe", "args": [],
        });
        let mut layout = Layout::new(Some(SessionId::parse(ID).unwrap()));
        match request["type"].as_str().unwrap() {
            "Hello" => vec![json!({
                "type": "Welcome", "daemon_version": "1.0.2+878af2d", "lost": [],
                "contract": CONTRACT,
            })],
            "OpenWorkspace" => {
                let pane = layout.tabs[0].focus;
                layout.pin_tab(pane, opened.swap(true, Ordering::SeqCst));
                vec![json!({
                    "type": "Workspace", "path": folder, "layout": layout,
                    "sessions": [running], "revision": 1,
                })]
            }
            "SaveLayout" => vec![json!({"type": "Error", "code": "layout_changed"})],
            "ListSessions" => vec![json!({"type": "Sessions", "sessions": [running]})],
            "Attach" => vec![json!({"type": "Session", "session": running})],
            _ => answer(request).into_iter().collect(),
        }
    });
    let shown = Arc::clone(&home);
    let view = tokio::task::spawn_blocking(move || {
        let view = screen::run_in_terminal(&shown, shown.path(), &[], &[]);
        let see = |wanted: &str| {
            let shown = || view.screen_text().contains(wanted);
            let seen = wait_until(Duration::from_secs(30), shown);
            assert!(seen, "never {wanted}:\n{}", view.screen_text());
        };
        see("› deploy");
        std::thread::sleep(Duration::from_secs(1));
        view.write_input(b"\x02&").unwrap();
        see("End it");
        // The second of three: keep it running, end it, cancel.
        view.write_input(b"\x1b[B").unwrap();
        std::thread::sleep(Duration::from_secs(1));
        view.write_input(b"\r").unwrap();
        see("changed in another window");
        std::thread::sleep(Duration::from_secs(1));
        view
    });
    let view = view.await.unwrap();
    let asked = asked.lock().unwrap();
    let count = |what: &str| asked.iter().filter(|r| r["type"] == what).count();
    assert_eq!(count("OpenWorkspace"), 2, "{}", view.screen_text());
    assert_eq!(count("Terminate"), 0, "{}", view.screen_text());
}

/// `session-11` AC-10: a service from before pins gets the tabs as before and is asked for no pin.
#[tokio::test(flavor = "multi_thread")]
async fn a_pin_is_offered_only_where_the_service_keeps_it() {
    const ID: &str = "ses_0a1b2c3d4e5f60718293a4b5c6d7e8f9";
    for contract in [CONTRACT, 17] {
        let home = Arc::new(TestHome::new());
        let folder = home.path().to_owned();
        let asked = play(&home, move |request| {
            let running = json!({
                "id": ID, "alias": "deploy", "workspace": folder, "state": "running",
                "started_at_ms": 0, "exit_code": null, "program": "deploy.exe", "args": [],
            });
            let layout = Layout::new(Some(SessionId::parse(ID).unwrap()));
            match request["type"].as_str().unwrap() {
                "Hello" => vec![json!({
                    "type": "Welcome", "daemon_version": "1.0.2+878af2d", "lost": [],
                    "contract": contract,
                })],
                "OpenWorkspace" => vec![json!({
                    "type": "Workspace", "path": folder, "layout": layout,
                    "sessions": [running], "revision": 1,
                })],
                "SaveLayout" => vec![json!({"type": "LayoutSaved", "revision": 2})],
                "ListSessions" => vec![json!({"type": "Sessions", "sessions": [running]})],
                "Attach" => vec![json!({"type": "Session", "session": running})],
                _ => answer(request).into_iter().collect(),
            }
        });
        let shown = Arc::clone(&home);
        let view = tokio::task::spawn_blocking(move || {
            let view = screen::run_in_terminal(&shown, shown.path(), &[], &[]);
            let sees = |wanted: &str, secs| {
                wait_until(Duration::from_secs(secs), || {
                    view.screen_text().contains(wanted)
                })
            };
            if contract < CONTRACT && sees("[y/N]", 10) {
                view.write_input(b"n\r").unwrap();
            }
            assert!(sees("› deploy", 30), "{}", view.screen_text());
            std::thread::sleep(Duration::from_secs(1));
            view.write_input(b"\x02P").unwrap();
            // The sign depends on the colours of the terminal.
            let told: &[&str] = match contract < CONTRACT {
                true => &["older Weavr"],
                false => &["^ deploy", "▲ deploy"],
            };
            let seen = wait_until(Duration::from_secs(30), || {
                told.iter().any(|told| view.screen_text().contains(told))
            });
            assert!(seen, "{contract}:\n{}", view.screen_text());
            std::thread::sleep(Duration::from_secs(1));
            view.write_input(b"\x02,shop\r").unwrap();
            assert!(sees("shop", 30), "{contract}:\n{}", view.screen_text());
            std::thread::sleep(Duration::from_secs(1));
            view
        });
        let _view = view.await.unwrap();
        let asked = asked.lock().unwrap();
        let saved = asked.iter().filter(|r| r["type"] == "SaveLayout");
        let pins: Vec<bool> = saved
            .map(|r| r["layout"]["tabs"][0]["pinned"] == json!(true))
            .collect();
        assert!(!pins.is_empty(), "{contract}: the new name is stored");
        assert!(
            pins.iter().all(|p| *p == (contract == CONTRACT)),
            "{contract}: {pins:?}"
        );
    }
}

/// `adapter-13` AC-9 and AC-6 as the service sees them: first the workspace that is open, then
/// the other stored ones, and those are not opened. A folder where only a helper runs is none.
/// Turned off, or with a service that would open them, nobody asks for the others.
#[tokio::test(flavor = "multi_thread")]
async fn the_other_workspaces_go_on_after_the_open_one() {
    const ID: &str = "ses_0a1b2c3d4e5f60718293a4b5c6d7e8f9";
    const AWAY: &str = "ses_1a1b2c3d4e5f60718293a4b5c6d7e8f9";
    for (contract, off) in [(9, false), (9, true), (8, false)] {
        let home = Arc::new(TestHome::new());
        let settings = json!({"welcomed": true, "stay_stopped": off, "not_continued": [AWAY]});
        std::fs::write(home.path().join("settings.json"), settings.to_string()).unwrap();
        let [work, web, docs] = ["shop-api", "shop-web", "shop-docs"].map(|f| home.path().join(f));
        std::fs::create_dir_all(&work).unwrap();
        let (open, all) = (work.clone(), [docs.clone(), work.clone(), web.clone()]);
        let asked = play(&home, move |request| {
            let id = SessionId::parse(ID).unwrap();
            let running = json!({
                "id": ID, "alias": "api", "workspace": open, "state": "running",
                "started_at_ms": 0, "exit_code": null, "program": "claude.exe", "args": [],
            });
            let went_on = |alias: &str| match request["go_on"].is_null() {
                true => json!([]),
                false => json!([{"old": AWAY, "alias": alias, "new": ID}]),
            };
            match request["type"].as_str().unwrap() {
                "Hello" => vec![json!({
                    "type": "Welcome", "daemon_version": "0.1.0+4c55bf1", "lost": [],
                    "contract": contract,
                })],
                "OpenWorkspace" if request["path"] == json!(open) => vec![json!({
                    "type": "Workspace", "path": open, "layout": Layout::new(Some(id)),
                    "sessions": [running], "revision": 1, "went_on": went_on("api"),
                })],
                "OpenWorkspace" => vec![json!({
                    "type": "Workspace", "path": request["path"], "layout": Layout::new(None),
                    "sessions": [], "revision": 1, "went_on": went_on("other"),
                })],
                "ListWorkspaces" => {
                    let view = |path| json!({"path": path, "tabs": 1, "sessions_running": 1, "updated_at_ms": 0});
                    let all: Vec<Value> = all.iter().map(view).collect();
                    vec![json!({"type": "Workspaces", "workspaces": all})]
                }
                "ListSessions" => vec![json!({"type": "Sessions", "sessions": [running, {
                    "id": "ses_1", "alias": "helper", "workspace": "C:\\shop-lab",
                    "state": "running", "started_at_ms": 0, "exit_code": null,
                }]})],
                "Attach" => vec![json!({"type": "Session", "session": running})],
                _ => answer(request).into_iter().collect(),
            }
        });
        let shown = Arc::clone(&home);
        let folder = work.clone();
        let said = match (contract, off) {
            (_, true) => "› api",
            (9, false) => "3 terminals went on where they were, in 3 workspaces",
            _ => "api went on where it was",
        };
        let view = tokio::task::spawn_blocking(move || {
            let view = screen::run_in_terminal(&shown, &folder, &[], &[]);
            let sees = |text: &str, secs| {
                wait_until(Duration::from_secs(secs), || {
                    view.screen_text().contains(text)
                })
            };
            if contract < CONTRACT && sees("[y/N]", 10) {
                view.write_input(b"n\r").unwrap();
            }
            assert!(sees(said, 20), "{contract} {off}:\n{}", view.screen_text());
            std::thread::sleep(Duration::from_secs(3));
            view
        });
        let _view = view.await.unwrap();
        let asked = asked.lock().unwrap().clone();
        let opened: Vec<_> = asked
            .iter()
            .filter(|r| r["type"] == "OpenWorkspace")
            .map(|r| (r["path"].clone(), r["unseen"] == true, r["go_on"].clone()))
            .collect();
        let away = if off { Value::Null } else { json!([AWAY]) };
        let mut expected = vec![(json!(work), false, away.clone())];
        if contract == 9 && !off {
            expected.push((json!(docs), true, away.clone()));
            expected.push((json!(web), true, away));
        }
        assert_eq!(opened, expected, "{contract} {off}");
    }
}
