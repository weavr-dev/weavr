//! `weavr count` (`count-1`, section 4). What the service sends is tested there.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};
use support::played::{Asked, play, run};
use support::*;

const LINE: &str = r#"{"format":1,"of":"weavr","version":"1.0.60","system":"windows"}"#;
/// A part of the question that no other text has.
const ASKED: &str = "May Weavr count this computer?";

/// A service that takes every answer and says `off_because` until it hears a yes.
fn service(contract: u32, question: u32, off_because: &'static str) -> (Arc<TestHome>, Asked) {
    let home = Arc::new(TestHome::new());
    let asked = play(&home, move |request| {
        let yes = request["yes"] == true && off_because == "not_answered";
        vec![match request["type"].as_str().unwrap() {
            "Hello" => json!({"type": "Welcome", "daemon_version": "1.0.60+0000000", "lost": [],
                "contract": contract}),
            "CountStatus" | "CountAnswer" => json!({"type": "Count", "on": yes,
                "off_because": (!yes).then_some(off_because), "question": question,
                "ask": false, "messages": [LINE], "last_day": null}),
            _ => json!({"type": "Error", "code": "unsupported_request"}),
        }]
    });
    (home, asked)
}

/// A real service that counts: other tests have it turned off.
fn counting() -> TestHome {
    let home = TestHome::new();
    let mut first = home.command(&["sessions"]);
    let started = first.env_remove("WEAVR_NO_COUNT").output().unwrap();
    assert!(started.status.success(), "{}", text(&started.stderr));
    home
}

fn answers(asked: &Asked) -> Vec<Value> {
    let asked = asked.lock().unwrap();
    let answers = asked.iter().filter(|r| r["type"] == "CountAnswer");
    answers.cloned().collect()
}

#[test]
fn ac_13_the_command_shows_why_it_is_off_and_what_would_be_sent() {
    let home = counting();
    let said = json(&home, &["count", "--json"]);
    let messages = said["messages"].as_array().unwrap();
    let shown = ok(&home, &["count"]);
    assert!(
        shown.contains("Nothing is sent until you say yes"),
        "{shown}"
    );
    assert!(shown.contains(messages[0].as_str().unwrap()), "{shown}");
    assert!(shown.contains("app.weavr.dev"), "{shown}");
    // AC-6: it does not ask.
    assert!(!shown.contains(ASKED), "{shown}");
    let mut fields: Vec<_> = said.as_object().unwrap().keys().collect();
    fields.sort();
    let expected = ["last_day", "messages", "off_because", "on", "question"];
    assert_eq!(fields, expected);
    assert_eq!(
        (&said["on"], &said["off_because"]),
        (&json!(false), &json!("not_answered"))
    );
    // A no is anybody's, and works also where nobody was asked.
    let no = ok(&home, &["count", "--off"]);
    assert!(no.contains("does not ask again"), "{no}");
    assert_eq!(json(&home, &["count", "--json"])["off_because"], "said_no");
}

#[test]
fn ac_9_a_program_in_a_session_cannot_say_yes() {
    let home = counting();
    let exe = env!("CARGO_BIN_EXE_weavr");
    ok(
        &home,
        &[
            "session", "start", "--name", "agent", "--", exe, "count", "--on",
        ],
    );
    let ended = || home.sessions_json()[0]["exit_code"].clone();
    assert!(wait_until(Duration::from_secs(30), || !ended().is_null()));
    assert_eq!(ended(), 3);
    let said = json(&home, &["count", "--json"]);
    assert_eq!(said["off_because"], "not_answered");
}

/// Refused where this test itself runs in a terminal of Weavr.
#[test]
fn ac_10_a_yes_and_a_no_by_command() {
    let home = counting();
    ok(&home, &["count", "--on"]);
    assert_eq!(json(&home, &["count", "--json"])["on"], true);
    ok(&home, &["count", "--off"]);
    assert_eq!(json(&home, &["count", "--json"])["on"], false);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_yes_shows_first_what_it_is_about() {
    let (home, asked) = service(19, 1, "not_answered");
    let out = run(&home, &["count", "--on"]).await;
    let said = text(&out.stdout);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let at = |part: &str| {
        said.find(part)
            .unwrap_or_else(|| panic!("no {part}: {said}"))
    };
    assert!(at(ASKED) < at(LINE) && at(LINE) < at("Thank you"), "{said}");
    assert!(said.contains("in the settings"), "{said}");
    let yes = json!({"type": "CountAnswer", "question": 1, "yes": true});
    assert_eq!(answers(&asked), [yes]);
    // For a script the text stands beside the JSON.
    let out = run(&home, &["count", "--on", "--json"]).await;
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["on"], true);
    assert!(text(&out.stderr).contains(ASKED));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_yes_that_does_not_turn_it_on_says_why() {
    let (home, _) = service(19, 1, "environment");
    let out = run(&home, &["count", "--on"]).await;
    let said = text(&out.stdout);
    assert!(
        said.contains("WEAVR_NO_COUNT") && !said.contains("Thank you"),
        "{said}"
    );
}

/// AC-8: the text here belongs to question 1, and a yes is about what was shown.
#[tokio::test(flavor = "multi_thread")]
async fn a_service_with_another_question_gets_no_yes() {
    let (home, asked) = service(19, 2, "not_answered");
    let out = run(&home, &["count", "--on"]).await;
    assert_eq!(out.status.code(), Some(3));
    assert!(!text(&out.stdout).contains(ASKED));
    assert_eq!(answers(&asked), [Value::Null; 0]);
    assert!(run(&home, &["count", "--off"]).await.status.success());
}

/// AC-14: 16 to 18 are also services that know the requests and take no yes.
#[tokio::test(flavor = "multi_thread")]
async fn ac_14_an_older_service_is_named() {
    for contract in [15, 16, 18] {
        let (home, asked) = service(contract, 1, "not_answered");
        for args in [&["count"][..], &["count", "--on"], &["count", "--off"]] {
            let out = run(&home, args).await;
            assert_eq!(out.status.code(), Some(1), "{contract} {args:?}");
            let said = text(&out.stderr);
            assert!(said.contains("weavr daemon stop"), "{contract} {args:?}");
        }
        assert_eq!(answers(&asked), [Value::Null; 0], "{contract}");
    }
}
