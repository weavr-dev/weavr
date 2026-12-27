//! `weavr remote-approval` and what `weavr remote` and `weavr inbox` say of it (`conversation-6`
//! S-1 to S-3, A-3). A part of this program plays the service, one that would turn it on for
//! whoever asks: what is refused here is refused by the command. What the service itself refuses
//! is in its own tests. Only a build with `answer-in-browser` offers any of it (WR-SEC-13).
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/screen.rs"]
mod screen;
mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use support::played::{Asked, answer, play, run, with_account};
use support::{TestHome, text};

const PHONE: &str = "rbr_1112131415161718191a1b1c";
const TABLET: &str = "rbr_2122232425262728292a2b2c";
const OTHER: &str = "rbr_3132333435363738393a3b3c";

fn a_person() -> Value {
    json!({"type": "Json", "value": null})
}

/// A service with three paired browsers, of which the tablet may answer already. `may` leaves
/// out whether they may, as a released service does. `person`: its word on whether one asks.
fn service(on: bool, may: bool, person: Value) -> (Arc<TestHome>, Asked) {
    let home = Arc::new(TestHome::new());
    with_account(&home);
    let asked = play(&home, move |request| {
        let browser = |id: &str, label: &str, answers: bool| {
            let mut one =
                json!({"id": id, "label": label, "paired_at_ms": 0, "last_used_at_ms": 0});
            if may {
                one["remote_approval"] = json!(answers);
            }
            one
        };
        let decided = json!([
            {"what": "accept", "at_ms": 1_800_000_000_000_i64, "browser": null},
            {"what": "send", "at_ms": 1_800_000_060_000_i64, "browser": "Chrome · Android"},
        ]);
        let question = json!({
            "request_id": "req_1", "from": "deniz", "from_device": "Laptop", "alias": "api",
            "question": "Which port?", "status": "answered", "draft": "Port 5173",
            "source": "live_session", "decided": decided,
        });
        match request["type"].as_str().unwrap() {
            "Hello" => vec![json!({
                "type": "Welcome", "daemon_version": "1.0.3+0000000", "lost": [],
                "contract": weavr_client::CONTRACT,
            })],
            "PersonCheck" => vec![person.clone()],
            "RemoteStatus" => vec![json!({
                "type": "Remote", "on": on, "connected": [], "offer": 0,
                "pairing": {"state": "none"},
                "browsers": [browser(PHONE, "Chrome · Android", false),
                    browser(TABLET, "Safari", true), browser(OTHER, "safari", false)],
            })],
            "RemoteApproval" => vec![json!({"type": "Saved"})],
            "Inbox" => vec![json!({"type": "Json", "value": [question]})],
            "InboxShow" => vec![json!({"type": "Json", "value": question})],
            _ => answer(request).into_iter().collect(),
        }
    });
    (home, asked)
}

/// What the service was asked to change.
fn changes(asked: &Asked) -> Vec<Value> {
    let asked = asked.lock().unwrap();
    let changes = asked.iter().filter(|r| r["type"] == "RemoteApproval");
    changes.cloned().collect()
}

/// WR-SEC-13: also when the service would do it.
#[cfg(not(feature = "answer-in-browser"))]
#[tokio::test(flavor = "multi_thread")]
async fn no_release_lets_a_browser_answer() {
    let (home, asked) = service(true, true, a_person());
    let out = run(&home, &["remote-approval", "on", PHONE]).await;
    let said = text(&out.stderr);
    assert_eq!(out.status.code(), Some(3), "{said}");
    assert!(said.contains("not available in this version"), "{said}");
    assert!(changes(&asked).is_empty());
}

/// Nothing of it is said about a service that does not offer it.
#[tokio::test(flavor = "multi_thread")]
async fn a_service_without_it_is_shown_as_before() {
    let (home, _) = service(true, false, a_person());
    let said = text(&run(&home, &["remote"]).await.stdout);
    assert!(
        said.contains("Safari") && !said.contains("answer"),
        "{said}"
    );
    let said = text(&run(&home, &["remote", "--json"]).await.stdout);
    assert!(!said.contains("remote_approval"), "{said}");
}

#[cfg(feature = "answer-in-browser")]
mod open {
    use std::time::Duration;

    use super::support::wait_until;
    use super::*;
    use weavr_types::SESSION_MARKER_ENV;

    /// S-3, each in its own words.
    const TEXT: [&str; 6] = [
        "read what teammates ask, and answers before they leave",
        "to accept and to decline",
        "write and send answers in your name",
        "Sharing, giving work and changing settings are not part of this",
        "So can whoever holds that browser while you are logged in there",
        "Do not turn this on for a browser on this computer: an agent that runs here could use it",
    ];

    /// AC-1: all of it stands there before the question, and nothing was asked of the service
    /// before a yes.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_1_what_a_browser_may_do_is_said_before_it_may() {
        for (key, agreed) in [("y\r", true), ("\r", false)] {
            let (home, asked) = service(true, true, a_person());
            let heard = Arc::clone(&asked);
            let shown = move || {
                // The mark of a terminal in Weavr stays, if the test runs in one.
                let mark = std::env::var(SESSION_MARKER_ENV).unwrap_or_default();
                let mark = [(SESSION_MARKER_ENV, mark.as_str())];
                let args = ["remote-approval", "on", PHONE];
                let view = screen::run_in_terminal(&home, home.path(), &args, &mark);
                let sees = |text: &str| {
                    let there = || view.screen_text().contains(text);
                    let there = wait_until(Duration::from_secs(30), there);
                    assert!(there, "never {text}:\n{}", view.screen_text());
                };
                sees("[y/N]");
                let screen = screen::rows(&view.screen_text()).concat();
                let question = screen.find("[y/N]").unwrap();
                for text in TEXT.iter().chain(&["In Chrome · Android you"]) {
                    let at = screen.find(text);
                    assert!(at.is_some_and(|at| at < question), "{text}:\n{screen}");
                }
                assert!(changes(&heard).is_empty(), "before the answer");
                view.write_input(key.as_bytes()).unwrap();
                sees(if agreed {
                    "may answer questions now"
                } else {
                    "Cancelled"
                });
            };
            tokio::task::spawn_blocking(shown).await.unwrap();
            let on = json!({"type": "RemoteApproval", "on": true, "browser": PHONE});
            let wanted = if agreed { vec![on] } else { Vec::new() };
            assert_eq!(changes(&asked), wanted);
        }
    }

    /// AC-1: a script gets the text and no change; a program in a terminal of Weavr nothing.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_1_only_a_person_at_the_keyboard_turns_it_on() {
        let (home, asked) = service(true, true, a_person());
        let out = run(&home, &["remote-approval", "on", PHONE]).await;
        assert_eq!(out.status.code(), Some(2));
        for part in TEXT {
            assert!(text(&out.stdout).contains(part), "{part}");
        }
        assert!(text(&out.stderr).contains("a person has to read this first"));
        assert!(changes(&asked).is_empty());

        let refusal = json!({"type": "Error", "code": "refused_from_session"});
        let (home, asked) = service(true, true, refusal);
        let out = run(&home, &["remote-approval", "on", PHONE]).await;
        assert_eq!((out.status.code(), &*text(&out.stdout)), (Some(3), ""));
        // It may take it away.
        for (args, browser) in [
            (&["remote-approval", "off"][..], Value::Null),
            (&["remote-approval", "off", TABLET], json!(TABLET)),
        ] {
            let out = run(&home, args).await;
            assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
            let last = changes(&asked).pop().unwrap();
            assert_eq!((&last["on"], &last["browser"]), (&json!(false), &browser));
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_browser_is_named_by_its_id_or_by_a_label_that_only_it_has() {
        let (home, asked) = service(true, true, a_person());
        for (named, code, says) in [
            ("chrome · android", 0, "Chrome · Android may not"),
            (OTHER, 0, "safari may not"),
            ("Safari", 2, OTHER),
            ("Firefox", 4, "Firefox"),
        ] {
            let before = changes(&asked).len();
            let out = run(&home, &["remote-approval", "off", named]).await;
            let said = [text(&out.stdout), text(&out.stderr)].concat();
            assert_eq!(out.status.code(), Some(code), "{named}: {said}");
            assert!(said.contains(says), "{named}: {said}");
            let changed = usize::from(code == 0);
            assert_eq!(changes(&asked).len() - before, changed, "{named}");
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn what_does_not_work_is_said_before_the_question() {
        for (on, may, browser, code, says) in [
            (false, true, PHONE, 2, "weavr remote on"),
            (true, false, PHONE, 3, "not available in this version"),
            (true, true, "Safari", 2, TABLET),
            // It is on already: nothing to read, nothing to change.
            (true, true, TABLET, 0, "Safari may answer questions now"),
        ] {
            let (home, asked) = service(on, may, a_person());
            let out = run(&home, &["remote-approval", "on", browser]).await;
            let said = [text(&out.stdout), text(&out.stderr)].concat();
            assert_eq!(out.status.code(), Some(code), "{said}");
            assert!(said.contains(says) && !said.contains(TEXT[0]), "{said}");
            assert!(changes(&asked).is_empty());
        }
    }

    /// A-2: the window of the real program asks only once it counts, so that nothing is told twice
    /// or lost in between; and it says how many.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_10_a_window_asks_for_the_news_once_it_counts() {
        let home = Arc::new(TestHome::new());
        with_account(&home);
        let folder = home.path().to_path_buf();
        let asked = play(&home, move |request| {
            match request["type"].as_str().unwrap() {
                "Hello" => vec![json!({
                    "type": "Welcome", "daemon_version": "1.0.3+0000000", "lost": [],
                    "contract": weavr_client::CONTRACT,
                })],
                "OpenWorkspace" => vec![json!({
                    "type": "Workspace", "path": folder, "sessions": [], "revision": 1,
                    "layout": weavr_types::Layout::new(None),
                })],
                "RemoteStatus" => vec![json!({
                    "type": "Remote", "on": true, "connected": [], "browsers": [], "offer": 0,
                    "pairing": {"state": "none"},
                })],
                "ShowsSign" => vec![json!({"type": "Counted", "windows": 1})],
                "DecidedInBrowser" => {
                    vec![json!({"type": "DecidedInBrowser", "request_ids": ["req_1", "req_2"]})]
                }
                _ => answer(request).into_iter().collect(),
            }
        });
        let shown = move || {
            let mark = std::env::var(SESSION_MARKER_ENV).unwrap_or_default();
            let mark = [(SESSION_MARKER_ENV, mark.as_str())];
            let args = ["workspace", "open"];
            let view = screen::run_in_terminal(&home, home.path(), &args, &mark);
            let told = || {
                view.screen_text()
                    .contains("Decided in a browser: 2 (no window was open)")
            };
            let told = wait_until(Duration::from_secs(30), told);
            assert!(told, "{}", view.screen_text());
        };
        tokio::task::spawn_blocking(shown).await.unwrap();
        let asked = asked.lock().unwrap();
        let of = |kind: &str| asked.iter().filter(|r| r["type"] == kind).count();
        assert_eq!((of("ShowsSign"), of("DecidedInBrowser")), (1, 1));
        let at = |kind: &str| asked.iter().position(|r| r["type"] == kind);
        assert!(at("ShowsSign") < at("DecidedInBrowser"));
    }

    /// `weavr remote` names those that may, and `weavr inbox` who decided, and when (A-3).
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_10_the_lists_say_who_may_answer_and_who_did() {
        let (home, _) = service(true, true, a_person());
        let said = text(&run(&home, &["remote"]).await.stdout);
        assert!(said.contains("May answer questions: Safari\n"), "{said}");
        let said = run(&home, &["remote", "--json"]).await.stdout;
        let said: Value = serde_json::from_slice(&said).unwrap();
        let may = said["browsers"].as_array().unwrap().iter();
        let may: Vec<_> = may.map(|b| b["remote_approval"].clone()).collect();
        assert_eq!(may, [false, true, false]);

        let here = "Accepted at this computer (2027-01-15T08:00:00Z)";
        let there = "Sent from Chrome · Android (2027-01-15T08:01:00Z)";
        let said = text(&run(&home, &["inbox"]).await.stdout);
        assert!(
            said.contains(&format!("sent · {there}")),
            "the last one: {said}"
        );
        let said = text(&run(&home, &["inbox", "show", "req_1"]).await.stdout);
        let at = |part: &str| said.find(part).unwrap_or_else(|| panic!("{part}: {said}"));
        assert!(at(here) < at(there), "{said}");
    }
}
