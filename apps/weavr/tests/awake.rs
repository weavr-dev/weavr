//! `weavr awake` (`session-17`, AC-5). A part of this program plays the service where that refuses.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::sync::Arc;

use serde_json::{Value, json};
use support::played::{answer, play, run};
use support::{TestHome, text};

#[test]
fn it_shows_the_switch_and_turns_it() {
    let home = TestHome::new();
    let says = |args: &[&str]| -> Value {
        let out = home.weavr(args);
        assert!(out.status.success(), "{}", text(&out.stderr));
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let off = json!({"on": false, "now": false, "possible": true});
    let on = json!({"on": true, "now": false, "possible": true});
    assert_eq!(says(&["awake", "--json"]), off);
    assert_eq!(says(&["awake", "--on", "--json"]), on);
    assert_eq!(says(&["awake", "--json"]), on);
    assert_eq!(says(&["awake", "--off", "--json"]), off);
    let out = home.weavr(&["awake"]);
    assert!(text(&out.stdout).starts_with("Off. "), "{out:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_refused_is_said() {
    for (code, exit, words) in [
        ("refused_from_session", 3, "person"),
        ("awake_not_saved", 1, "saved"),
    ] {
        let home = Arc::new(TestHome::new());
        let _asked = play(&home, move |request| {
            match request["type"].as_str().unwrap() {
                "Hello" => vec![
                    json!({"type": "Welcome", "daemon_version": weavr_client::BUILD,
                    "lost": [], "contract": weavr_client::CONTRACT}),
                ],
                "AwakeSet" => vec![json!({"type": "Error", "code": code})],
                _ => answer(request).into_iter().collect(),
            }
        });
        let out = run(&home, &["awake", "--off"]).await;
        assert_eq!(out.status.code(), Some(exit), "{out:?}");
        assert!(text(&out.stderr).contains(words), "{out:?}");
    }
}
