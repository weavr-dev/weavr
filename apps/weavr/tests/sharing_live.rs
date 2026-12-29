//! `weavr grant --view` and `--control` (`remote-2` R-1, R-2): the warning comes before the
//! question, and only a person at a terminal answers it. A part of this program plays the
//! service, one that would share whatever it is asked to: what is refused here is refused by the
//! command. What the service itself refuses is in its own tests.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/screen.rs"]
mod screen;
mod support;

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use support::played::{Asked, answer, play, run, with_account};
use support::{TestHome, text, wait_until};

const CODE: &str = "7K3M-Q2XV-9TBD-H4NE";

/// Shares live whatever it is asked to, and says `person` to the question whether one asks.
fn service(contract: u32, person: Value) -> (Arc<TestHome>, Asked) {
    service_that_knows(contract, person, json!({}))
}

/// The same, and `known` is what it says beside the rest of who is connected.
fn service_that_knows(contract: u32, person: Value, known: Value) -> (Arc<TestHome>, Asked) {
    let home = Arc::new(TestHome::new());
    with_account(&home);
    let asked = play(&home, move |request| {
        let listed = |id: &str, capabilities: &[&str]| {
            json!({
                "id": id, "team": "Site", "everyone": false, "grantee": "deniz", "owner": "elif",
                "owner_device": "Masaustu", "session_id": "ses_0a1b2c3d", "session_alias": "api",
                "scope": {"kind": "session", "id": "ses_0a1b2c3d"}, "approval_mode": "manual",
                "capabilities": capabilities, "expires_at": "2027-01-01T10:15:00Z",
            })
        };
        let watch = listed("grt_1", &["discover", "status", "view"]);
        match request["type"].as_str().unwrap() {
            "Hello" => vec![json!({
                "type": "Welcome", "daemon_version": "1.0.3+0000000", "lost": [],
                "contract": contract,
            })],
            "PersonCheck" => vec![person.clone()],
            "RemoteStatus" => {
                let mut status = json!({
                    "type": "Remote", "on": false, "connected": [], "browsers": [], "offer": 0,
                    "pairing": {"state": "none"},
                });
                let fields = known.as_object().unwrap().clone();
                status.as_object_mut().unwrap().extend(fields);
                vec![status]
            }
            "RevokeSession" => vec![json!({"type": "Json", "value": null})],
            "Grant" => vec![json!({
                "type": "SharedLive", "grant": watch, "code": CODE, "expires_in_secs": 300,
            })],
            "Grants" => {
                let types = listed("grt_2", &["discover", "status", "view", "control"]);
                vec![json!({"type": "Json", "value": {"given": [watch], "received": [types]}})]
            }
            _ => answer(request).into_iter().collect(),
        }
    });
    (home, asked)
}

/// Removing somebody names them to the service, which ends what is shared live with them first.
/// An older one takes the request as before.
#[tokio::test(flavor = "multi_thread")]
async fn removing_somebody_says_who_it_is() {
    let home = Arc::new(TestHome::new());
    with_account(&home);
    let asked = play(&home, |request| match request["type"].as_str().unwrap() {
        "TeamFind" => vec![json!({
            "type": "TeamFound", "team": {"id": "team_1", "name": "Site"},
            "member": {"account_id": "acc_2", "login": "deniz"},
        })],
        "TeamRemove" => vec![json!({"type": "Saved"})],
        _ => answer(request).into_iter().collect(),
    });
    let out = run(&home, &["team", "remove", "@deniz", "--yes"]).await;
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let asked = asked.lock().unwrap();
    let removed = asked.iter().find(|r| r["type"] == "TeamRemove");
    let wanted = json!({
        "type": "TeamRemove", "team": "team_1", "member": "acc_2", "login": "deniz",
    });
    assert_eq!(removed, Some(&wanted));
}

/// Taking typing back by sharing to watch can end the one without beginning the other.
#[tokio::test(flavor = "multi_thread")]
async fn that_only_the_earlier_sharing_ended_is_said() {
    let home = Arc::new(TestHome::new());
    with_account(&home);
    play(&home, |request| match request["type"].as_str().unwrap() {
        "Grant" => vec![json!({"type": "Error", "code": "typing_ended_only"})],
        _ => answer(request).into_iter().collect(),
    });
    let out = run(&home, &["grant", "@deniz", "api", "--ask", "--yes"]).await;
    let said = text(&out.stderr);
    assert_eq!(out.status.code(), Some(4), "{said}");
    assert!(
        said.contains("Nobody can type in that terminal any more"),
        "{said}"
    );
}

/// AC-16: every command says why this terminal does not reach the others, and what to do.
#[tokio::test(flavor = "multi_thread")]
async fn ac_16_a_command_from_a_terminal_that_others_type_in_says_why() {
    let home = Arc::new(TestHome::new());
    with_account(&home);
    play(&home, |request| match request["type"].as_str().unwrap() {
        "Hello" | "Resolve" | "ListSessions" => answer(request).into_iter().collect(),
        _ => vec![json!({"type": "Error", "code": "shared_to_type"})],
    });
    for args in [
        &["ask", "api", "Which port?"][..],
        &["ask", "@elif/api", "Which port?"],
        &["session", "rename", "api", "web"],
        &["session", "start"],
        &["agents", "start", "claude-code"],
        &["inbox"],
    ] {
        let out = run(&home, args).await;
        let said = text(&out.stderr);
        assert_eq!(out.status.code(), Some(3), "{args:?}: {said}");
        assert!(
            said.contains("A teammate may type in this terminal"),
            "{args:?}: {said}"
        );
        assert!(said.contains("Use another terminal"), "{args:?}: {said}");
    }
}

/// R-19: a program in a terminal that renames one that is shared live is told who can.
#[tokio::test(flavor = "multi_thread")]
async fn a_shared_terminal_is_renamed_by_a_person_and_the_command_says_so() {
    for (code, says) in [
        (
            "refused_from_session",
            "is shared live, so a person renames it",
        ),
        ("caller_unverified", "could not tell which program asked"),
    ] {
        let home = Arc::new(TestHome::new());
        with_account(&home);
        play(&home, move |request| {
            match request["type"].as_str().unwrap() {
                "Rename" => vec![json!({"type": "Error", "code": code})],
                _ => answer(request).into_iter().collect(),
            }
        });
        let out = run(&home, &["session", "rename", "api", "web"]).await;
        let said = text(&out.stderr);
        assert_eq!(out.status.code(), Some(3), "{said}");
        assert!(said.contains(says), "{said}");
    }
}

fn a_person() -> Value {
    json!({"type": "Json", "value": null})
}

fn granted(asked: &Asked) -> Option<Value> {
    let asked = asked.lock().unwrap();
    asked.iter().find(|r| r["type"] == "Grant").cloned()
}

/// AC-12: also when the service would do it, and however it is written.
#[cfg(not(feature = "share-to-type"))]
#[tokio::test(flavor = "multi_thread")]
async fn ac_12_a_program_refuses_the_choice_that_it_does_not_open() {
    let (home, asked) = service(weavr_client::CONTRACT, a_person());
    let typing = [
        &["--control"][..],
        &["--capability", "control", "--yes"],
        &["--view", "--capability", "control"],
        &["--ask", "--capability", "control", "--yes"],
    ];
    for choice in typing {
        let out = run(&home, &[&["grant", "@deniz", "api"], choice].concat()).await;
        let said = text(&out.stderr);
        assert_eq!(out.status.code(), Some(3), "{choice:?}: {said}");
        assert!(
            said.contains("cannot be shared with this version"),
            "{said}"
        );
        assert_eq!(text(&out.stdout), "", "{choice:?}");
        assert_eq!(granted(&asked), None, "{choice:?}");
    }
}

/// `api`, shared with deniz, who used the code five minutes ago and has gone since.
fn known(typed: bool, ended: bool) -> Value {
    let now = weavr_client::now_ms();
    json!({
        "grant_id": "grt_1", "login": "deniz", "session_id": "ses_0a1b2c3d", "alias": "api",
        "types": true, "since_ms": now - 600_000, "expires_at": "2027-01-01T10:15:00Z",
        "code": {"state": "paired", "browser_id": "rbr_1", "label": "Firefox"},
        "used_at_ms": now - 300_000, "visits": 1, "here": false,
        "last_here_ms": now - 180_000, "typed": typed, "on_sign": false, "ended": ended,
    })
}

/// AC-14: who is there and who was, in words and for a program; also from a service that only
/// says who is there now.
#[tokio::test(flavor = "multi_thread")]
async fn ac_14_weavr_remote_says_who_is_there_and_who_was() {
    let watching = json!([{
        "grant_id": "grt_1", "login": "deniz", "session_id": "ses_0a1b2c3d", "alias": "api",
        "types": false, "since_ms": weavr_client::now_ms() - 120_000,
        "expires_at": "2027-01-01T10:15:00Z",
    }]);
    let gone = json!({"shared": [known(true, false)]});
    for (contract, status, words) in [
        (
            12,
            json!({"watching": watching}),
            &["watch live, without typing", "connected now"][..],
        ),
        (
            weavr_client::CONTRACT,
            gone,
            &[
                "watch live and type",
                "code used 5 min ago",
                "last connected 3 min ago",
                "typed there",
            ],
        ),
    ] {
        let (home, _) = service_that_knows(contract, a_person(), status);
        let out = run(&home, &["remote"]).await;
        let said = text(&out.stdout);
        let line = said.lines().find(|l| l.contains("@deniz"));
        let line = line.unwrap_or_else(|| panic!("{said}{}", text(&out.stderr)));
        for word in ["api", "2027-01-01T10:15:00Z"].iter().chain(words) {
            assert!(line.contains(word), "{word}: {said}");
        }
        let out = run(&home, &["remote", "--json"]).await;
        let said: Value = serde_json::from_slice(&out.stdout).unwrap();
        let there = contract == 12;
        assert_eq!(
            said["watching"].as_array().unwrap().len(),
            usize::from(there)
        );
        assert_eq!(
            said["shared"].as_array().unwrap().len(),
            usize::from(!there)
        );
        let one = &said[if there { "watching" } else { "shared" }][0];
        assert_eq!(
            (&one["login"], &one["terminal"]),
            (&json!("deniz"), &json!("api"))
        );
        assert_eq!(one["may_type"], !there);
        if !there {
            assert_eq!(
                (&one["code"], &one["typed"]),
                (&json!("paired"), &json!(true))
            );
            for time in ["code_used_at", "last_here_at", "since"] {
                assert!(one[time].as_str().unwrap().ends_with('Z'), "{one}");
            }
        }
    }
}

/// AC-14: the list of what was given says it too. And whoever ends a sharing in which somebody
/// typed hears that what they started may go on.
#[tokio::test(flavor = "multi_thread")]
async fn ac_14_the_lists_and_the_end_say_what_was_done_there() {
    let shared = |typed, ended| json!({"shared": [known(typed, ended)]});
    let (home, _) = service_that_knows(weavr_client::CONTRACT, a_person(), shared(false, false));
    let listed = text(&run(&home, &["grants"]).await.stdout);
    let row = listed.lines().nth(1).unwrap();
    assert!(row.contains("code used 5 min ago"), "{listed}");
    for args in [
        &["revoke", "@deniz", "api"][..],
        &["revoke", "--all", "api"],
    ] {
        for typed in [true, false] {
            let known = shared(typed, true);
            let (home, _) = service_that_knows(weavr_client::CONTRACT, a_person(), known);
            let out = run(&home, args).await;
            let said = text(&out.stdout);
            assert!(out.status.success(), "{args:?}: {said}");
            let goes_on = said.contains("What @deniz started in api may still run");
            assert_eq!(goes_on, typed, "{args:?}: {said}");
        }
    }
}

/// Every version can end one that is there.
#[tokio::test(flavor = "multi_thread")]
async fn the_lists_name_the_choice_and_taking_one_back_ends_both() {
    let (home, asked) = service(weavr_client::CONTRACT, a_person());
    let out = run(&home, &["grants"]).await;
    let listed = text(&out.stdout);
    let rows: Vec<&str> = listed.lines().collect();
    assert!(
        rows[1].contains("\twatch live, without typing\t"),
        "{listed}"
    );
    assert!(rows[3].contains("\twatch live and type\t"), "{listed}");
    for taken in ["view", "control"] {
        let out = run(&home, &["revoke", "@deniz", "api", "--capability", taken]).await;
        let said = text(&out.stdout);
        assert!(said.contains("neither watch nor type in api"), "{said}");
    }
    // What a live grant holds beside them takes it along; what it never held does not.
    for (taken, ends) in [("discover", true), ("ask", false)] {
        let out = run(&home, &["revoke", "@deniz", "api", "--capability", taken]).await;
        let said = text(&out.stdout);
        assert!(said.contains("@deniz can no longer: "), "{said}");
        assert_eq!(
            said.contains("neither watch nor type in api"),
            ends,
            "{said}"
        );
    }
    let revoked = |r: &&Value| r["type"] == "Revoke";
    assert_eq!(asked.lock().unwrap().iter().filter(revoked).count(), 4);
}

/// AC-6: a window stands for a sign that somebody sees. So it says that it shows one only to a
/// service that has just told it who is there, and not to one that never does.
#[tokio::test(flavor = "multi_thread")]
async fn ac_6_a_window_counts_only_where_it_is_told_who_is_there() {
    for (contract, says_who) in [(weavr_client::CONTRACT, true), (11, false)] {
        let home = Arc::new(TestHome::new());
        with_account(&home);
        let folder = home.path().to_path_buf();
        let asked = play(&home, move |request| {
            match request["type"].as_str().unwrap() {
                "Hello" => vec![json!({
                    "type": "Welcome", "daemon_version": "1.0.3+0000000", "lost": [],
                    "contract": contract,
                })],
                "OpenWorkspace" => vec![json!({
                    "type": "Workspace", "path": folder, "sessions": [], "revision": 1,
                    "layout": weavr_types::Layout::new(None),
                })],
                "RemoteStatus" => vec![json!({
                    "type": "Remote", "on": false, "connected": [], "browsers": [], "offer": 0,
                    "pairing": {"state": "none"},
                    "watching": [{
                        "grant_id": "grt_1", "login": "deniz", "session_id": "ses_0a1b2c3d",
                        "alias": "api", "types": true, "since_ms": 0,
                        "expires_at": "2027-01-01T10:15:00Z",
                    }],
                })],
                "ShowsSign" => vec![json!({"type": "Counted", "windows": 1})],
                _ => answer(request).into_iter().collect(),
            }
        });
        let heard = Arc::clone(&asked);
        let shown = move || {
            let args = ["workspace", "open"];
            let view = screen::run_in_terminal(&home, home.path(), &args, &[]);
            if !says_who {
                let asks = || view.screen_text().contains("Restart it now?");
                assert!(
                    wait_until(Duration::from_secs(30), asks),
                    "{}",
                    view.screen_text()
                );
                view.write_input(b"n\r").unwrap();
            }
            let nth = |kind: &str| {
                let heard = heard.lock().unwrap();
                heard.iter().position(|r| r["type"] == kind)
            };
            let count = |kind: &str| {
                let heard = heard.lock().unwrap();
                heard.iter().filter(|r| r["type"] == kind).count()
            };
            let looked = wait_until(Duration::from_secs(30), || count("RemoteStatus") >= 3);
            assert!(looked, "{}", view.screen_text());
            let named = || view.screen_text().contains("@deniz can type in api");
            assert!(
                wait_until(Duration::from_secs(10), named),
                "{}",
                view.screen_text()
            );
            assert_eq!(
                count("ShowsSign"),
                usize::from(says_who),
                "contract {contract}"
            );
            assert!(!says_who || nth("RemoteStatus") < nth("ShowsSign"));
        };
        tokio::task::spawn_blocking(shown).await.unwrap();
    }
}

mod trial {
    use super::*;
    use weavr_client::CONTRACT;

    const SEEN: &str = "sees everything that is on this screen from now on, also keys, addresses \
                        and private files";
    const LASTS: &str = "What they have seen cannot be taken back.";
    const CANNOT: &str = "They cannot type.";
    /// Whether this build opens typing too.
    const TYPES: bool = cfg!(feature = "share-to-type");
    const CAN: &str = "They can do everything you can do in this terminal: run commands";

    /// A service of `contract` with one terminal, `api`, and deniz on the team. It would share
    /// that live, whatever its contract.
    fn with_a_window(contract: u32) -> (Arc<TestHome>, Asked) {
        let home = Arc::new(TestHome::new());
        with_account(&home);
        let folder = home.path().to_path_buf();
        let id = "ses_0a1b2c3d4e5f60718293a4b5c6d7e8f9";
        let asked = play(&home, move |request| {
            let session = json!({
                "id": id, "alias": "api", "workspace": folder, "state": "running",
                "started_at_ms": 0, "exit_code": null,
            });
            match request["type"].as_str().unwrap() {
                "Hello" => vec![json!({
                    "type": "Welcome", "daemon_version": "1.0.3+0000000", "lost": [],
                    "contract": contract,
                })],
                "OpenWorkspace" => vec![json!({
                    "type": "Workspace", "path": folder, "sessions": [session], "revision": 1,
                    "layout": weavr_types::Layout::new(weavr_types::SessionId::parse(id).ok()),
                })],
                "Attach" => vec![json!({"type": "Session", "session": session})],
                "ListSessions" => vec![json!({"type": "Sessions", "sessions": [session]})],
                "Teams" => vec![json!({
                    "type": "Teams", "active": "team_1",
                    "teams": [{"id": "team_1", "name": "Site", "role": "member"}],
                })],
                "TeamMembers" => vec![json!({"type": "Json", "value": [
                    {"login": "elif", "role": "owner"}, {"login": "deniz", "role": "member"},
                ]})],
                "Grant" => vec![json!({
                    "type": "SharedLive", "code": CODE, "expires_in_secs": 300,
                    "grant": {
                        "id": "grt_1", "grantee": "deniz", "session_alias": "api",
                        "expires_at": "2027-01-01T10:15:00Z",
                    },
                })],
                _ => answer(request).into_iter().collect(),
            }
        });
        (home, asked)
    }

    /// AC-4, AC-9: the same in the window of the real program, from the key that opens it to the
    /// code. A service that does not say who is there is not asked: this window could not show
    /// the sign.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_4_the_window_warns_before_it_shares_and_then_shows_the_code() {
        for (contract, shares) in [(CONTRACT, true), (11, false)] {
            let (home, asked) = with_a_window(contract);
            let heard = Arc::clone(&asked);
            let shown = move || {
                let args = ["workspace", "open"];
                let view = screen::run_in_terminal(&home, home.path(), &args, &[]);
                let sees = |text: &str| {
                    let there = || view.screen_text().contains(text);
                    let there = wait_until(Duration::from_secs(30), there);
                    assert!(there, "never {text}:\n{}", view.screen_text());
                };
                let types = |keys: &[u8]| {
                    // A window that has just changed takes no key yet.
                    std::thread::sleep(Duration::from_millis(600));
                    view.write_input(keys).unwrap();
                };
                if !shares {
                    sees("Restart it now?");
                    view.write_input(b"n\r").unwrap();
                }
                sees("api");
                types(b"\x02S");
                sees("With");
                sees("@deniz");
                // Down to what they may do, and on to watching.
                types(b"\x1b[B\x1b[B\x1b[B\x1b[C");
                sees("watch the whole terminal live, without typing");
                sees("They cannot type.");
                sees("15 minutes");
                assert_eq!(granted(&heard), None, "before it was chosen");
                types(b"\x1b[B\x1b[C\r");
                if !shares {
                    sees("started by an older Weavr");
                    assert_eq!(granted(&heard), None);
                    return;
                }
                sees(CODE);
                sees("Time left: 4:");
                let request = granted(&heard).unwrap();
                assert_eq!(request["duration_secs"], 900);
                let holds = json!(["discover", "status", "view"]);
                assert_eq!(request["capabilities"], holds);
            };
            tokio::task::spawn_blocking(shown).await.unwrap();
        }
    }

    /// AC-4: the whole warning of this choice is there when the question comes, and nothing was
    /// asked of the service before the answer.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_4_the_warning_comes_before_a_terminal_is_shared() {
        let watch = json!(["discover", "status", "view"]);
        let types = json!(["discover", "status", "view", "control"]);
        for (choice, answer, warns, other, holds) in [
            ("--view", "y\r", CANNOT, CAN, &watch),
            ("--control", "y\r", CAN, CANNOT, &types),
            ("--view", "\r", CANNOT, CAN, &watch),
            ("--control", "\r", CAN, CANNOT, &types),
        ] {
            if choice == "--control" && !TYPES {
                continue;
            }
            let (home, asked) = service(CONTRACT, a_person());
            let heard = Arc::clone(&asked);
            let shown = move || {
                let args = ["grant", "@deniz", "api", choice];
                let view = screen::run_in_terminal(&home, home.path(), &args, &[]);
                let sees = |text: &str| {
                    let seen = || view.screen_text().contains(text);
                    let seen = wait_until(Duration::from_secs(30), seen);
                    assert!(seen, "{choice}, never {text}:\n{}", view.screen_text());
                };
                sees("[y/N]");
                let screen = view.screen_text();
                let question = screen.find("[y/N]").unwrap();
                for text in [SEEN, LASTS, warns, "Ends in 15m"] {
                    let at = screen.find(text);
                    assert!(at.is_some_and(|at| at < question), "{text}:\n{screen}");
                }
                assert!(!screen.contains(other), "{screen}");
                // What they cannot do is said in a few words, not with how it would be approved.
                assert!(screen.contains("✗ Ask its agent questions\n"), "{screen}");
                assert_eq!(granted(&heard), None, "before the answer");
                view.write_input(answer.as_bytes()).unwrap();
                if answer == "y\r" {
                    sees(CODE);
                    sees("works once and for 5 minutes");
                    sees("weavr revoke @deniz api");
                }
                let ended = view.wait_exit(Duration::from_secs(30));
                assert!(ended.is_some(), "{}", view.screen_text());
                view.screen_text()
            };
            let screen = tokio::task::spawn_blocking(shown).await.unwrap();
            let Some(request) = granted(&asked) else {
                assert_eq!(answer, "\r", "{screen}");
                assert!(!screen.contains(CODE), "{screen}");
                continue;
            };
            assert_eq!(answer, "y\r", "{screen}");
            assert_eq!(request["capabilities"], *holds);
            assert_eq!(request["duration_secs"], 900);
            assert_eq!(request["grantee"], "deniz");
        }
    }

    /// AC-4: nobody says yes to it beforehand, on a terminal either.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_4_without_a_person_who_reads_the_warning_nothing_is_shared() {
        let (home, asked) = service(CONTRACT, a_person());
        for choice in [
            &["--view"][..],
            &["--view", "--yes"],
            &["--view", "--yes", "--json"],
            &["--capability", "view", "--yes"],
            &["--control", "--yes", "--json"],
        ] {
            if choice.contains(&"--control") && !TYPES {
                continue;
            }
            let args = [&["grant", "@deniz", "api"], choice].concat();
            let out = run(&home, &args).await;
            let said = text(&out.stderr);
            assert_eq!(out.status.code(), Some(2), "{choice:?}: {said}");
            assert!(text(&out.stdout).contains(LASTS), "{choice:?}");
            assert!(said.contains("without --yes"), "{choice:?}: {said}");
            let shown = Arc::clone(&home);
            let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
            if choice.contains(&"--yes") {
                let ended = move || {
                    let args: Vec<&str> = args.iter().map(String::as_str).collect();
                    let view = screen::run_in_terminal(&shown, shown.path(), &args, &[]);
                    view.wait_exit(Duration::from_secs(30)).is_some()
                };
                let ended = tokio::task::spawn_blocking(ended).await.unwrap();
                assert!(ended, "{choice:?} asked something");
            }
        }
        assert_eq!(granted(&asked), None);
    }

    /// AC-8, R-13: said before anybody reads a warning.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_8_only_one_terminal_for_one_person_and_an_hour_is_shared_live() {
        let (home, asked) = service(CONTRACT, a_person());
        let (alone, hour) = ("one terminal with one person", "an hour at most");
        for (args, says) in [
            (&["everyone", "api", "--view"][..], alone),
            (&["@deniz", "--workspace", "--view"], alone),
            (&["@deniz", "--everything", "--view"], alone),
            (&["@deniz", "api", "--view", "--ask"], alone),
            (&["@deniz", "api", "--view", "--capability", "task"], alone),
            (&["@deniz", "api", "--view", "--approve", "nothing"], alone),
            (&["@deniz", "api", "--view", "--duration", "61m"], hour),
            (
                &["@deniz", "api", "--view", "--duration", "unlimited"],
                hour,
            ),
        ] {
            let out = run(&home, &[&["grant"], args].concat()).await;
            let said = text(&out.stderr);
            assert_eq!(out.status.code(), Some(2), "{args:?}: {said}");
            assert!(said.contains(says), "{args:?}: {said}");
            assert_eq!(text(&out.stdout), "", "{args:?}");
        }
        assert_eq!(granted(&asked), None);
    }

    /// OQ-19 and the contract: before the warning, so that nobody says yes for nothing.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_program_and_an_older_service_are_told_so_before_the_warning() {
        let program = json!({"type": "Error", "code": "refused_from_session"});
        for (contract, person, says) in [
            (CONTRACT, program, "person"),
            (10, a_person(), "weavr daemon stop"),
        ] {
            let (home, asked) = service(contract, person);
            let out = run(&home, &["grant", "@deniz", "api", "--view"]).await;
            let said = text(&out.stderr);
            assert!(!out.status.success() && said.contains(says), "{said}");
            assert_eq!(text(&out.stdout), "");
            assert_eq!(granted(&asked), None);
        }
    }
}
