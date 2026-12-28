//! `weavr remote notices` and what `weavr remote` says of it (`notify-1` N-6). A part of this
//! program plays the service; what the switch does there is in its own tests.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use support::played::{Asked, answer, play, run, with_account};
use support::{TestHome, text};

/// A service whose switch stands as given, or that has none, and that answers a change with
/// `reply`.
fn service(notices: Option<bool>, reply: Value) -> (Arc<TestHome>, Asked) {
    let home = Arc::new(TestHome::new());
    with_account(&home);
    let asked = play(&home, move |request| {
        match request["type"].as_str().unwrap() {
            "Hello" => vec![
                json!({"type": "Welcome", "daemon_version": weavr_client::BUILD,
            "lost": [], "contract": weavr_client::CONTRACT}),
            ],
            "RemoteStatus" => {
                let mut status = json!({"type": "Remote", "on": false, "connected": [],
                "browsers": [], "offer": 0, "pairing": {"state": "none"}});
                if let Some(on) = notices {
                    status["notices"] = on.into();
                }
                vec![status]
            }
            "RemoteNotices" => vec![reply.clone()],
            _ => answer(request).into_iter().collect(),
        }
    });
    (home, asked)
}

fn changes(asked: &Asked) -> Vec<Value> {
    let asked = asked.lock().unwrap();
    let changes = asked.iter().filter(|r| r["type"] == "RemoteNotices");
    changes.cloned().collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_switch_is_turned_and_the_command_says_what_holds_now() {
    for (word, on, says) in [
        ("on", true, "Your phones may hear"),
        ("off", false, "Your phones hear nothing"),
    ] {
        let (home, asked) = service(Some(!on), json!({"type": "Saved"}));
        let out = run(&home, &["remote", "notices", word]).await;
        let (said, wrong) = (text(&out.stdout), text(&out.stderr));
        assert!(out.status.success(), "{said}{wrong}");
        assert!(said.contains(says), "{said}");
        assert_eq!(
            changes(&asked),
            [json!({"type": "RemoteNotices", "on": on})]
        );
    }
}

/// It is the computer's, as the service has it: it can be off before anybody logs in.
#[tokio::test(flavor = "multi_thread")]
async fn the_switch_needs_no_account() {
    let (home, asked) = service(Some(true), json!({"type": "Saved"}));
    std::fs::remove_file(home.path().join("account.json")).unwrap();
    let out = run(&home, &["remote", "notices", "off"]).await;
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(changes(&asked).len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_switch_that_was_not_turned_says_why() {
    for (word, code, exit, says) in [
        ("on", "refused_from_session", 3, "person"),
        ("on", "remote_notices_failed", 1, "notices.json"),
        ("off", "remote_notices_not_saved", 1, "notices.json"),
        ("off", "unsupported_request", 1, "older Weavr"),
    ] {
        let (home, _) = service(Some(true), json!({"type": "Error", "code": code}));
        let out = run(&home, &["remote", "notices", word]).await;
        let said = text(&out.stderr);
        assert_eq!(out.status.code(), Some(exit), "{code}: {said}");
        assert!(said.contains(says), "{code}: {said}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn weavr_remote_says_how_the_switch_stands() {
    for (switch, says) in [
        (Some(true), "Your phones may hear"),
        (Some(false), "Your phones hear nothing"),
    ] {
        let (home, _) = service(switch, Value::Null);
        let said = text(&run(&home, &["remote"]).await.stdout);
        assert_eq!(said.matches(says).count(), 1, "{said}");
        let said = run(&home, &["remote", "--json"]).await.stdout;
        let said: Value = serde_json::from_slice(&said).unwrap();
        assert_eq!(said["notices"], json!(switch));
    }
    // A service from before it says nothing, and neither does the command.
    let (home, _) = service(None, Value::Null);
    let said = text(&run(&home, &["remote"]).await.stdout);
    assert!(!said.contains("phones"), "{said}");
    let said = text(&run(&home, &["remote", "--json"]).await.stdout);
    assert!(!said.contains("notices"), "{said}");
}
