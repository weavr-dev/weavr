//! `weavr remote messages`, and what `weavr remote` says of it (`conversation-9` S-1, S-2). A part
//! of this program plays the service, one that would turn it on for whoever asks: what is refused
//! here is refused by the command. What the service itself refuses is in its own tests.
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
use weavr_types::SESSION_MARKER_ENV;

const PHONE: &str = "rbr_1112131415161718191a1b1c";
const TABLET: &str = "rbr_2122232425262728292a2b2c";

/// S-2, each in its own words.
const TEXT: [&str; 5] = [
    "read the messages of your teams that are kept on this computer",
    "to write in your name",
    "can start work at teammates whose commands run by themselves",
    "So can whoever holds that device",
    "an agent that runs here could use it to write to people",
];

fn a_person() -> Value {
    json!({"type": "Json", "value": null})
}

/// A service with a phone, and a tablet that has the messages already. `knows` leaves the switch
/// out, as an older service does. `person`: its word on whether one asks.
fn service(on: bool, knows: bool, person: Value) -> (Arc<TestHome>, Asked) {
    let home = Arc::new(TestHome::new());
    with_account(&home);
    let device = move |id: &str, label: &str, may: bool| {
        let mut device = json!({"id": id, "label": label, "paired_at_ms": 1,
            "last_used_at_ms": 1_800_000_000_000_i64});
        if knows {
            device["remote_messages"] = may.into();
        }
        device
    };
    let asked = play(&home, move |request| {
        match request["type"].as_str().unwrap() {
            "PersonCheck" => vec![person.clone()],
            "RemoteStatus" => vec![json!({"type": "Remote", "on": on, "connected": [],
            "browsers": [device(PHONE, "Weavr app on Pixel 8", false),
                device(TABLET, "Safari", true)],
            "offer": 0, "pairing": {"state": "none"}})],
            "RemoteMessages" => vec![json!({"type": "Saved"})],
            _ => answer(request).into_iter().collect(),
        }
    });
    (home, asked)
}

fn changes(asked: &Asked) -> Vec<Value> {
    let asked = asked.lock().unwrap();
    let changes = asked.iter().filter(|r| r["type"] == "RemoteMessages");
    changes.cloned().collect()
}

/// AC-1: all of it stands there before the question, and Enter alone is a no.
#[tokio::test(flavor = "multi_thread")]
async fn ac_1_what_it_means_is_said_before_the_question() {
    for (key, agreed) in [("y\r", true), ("\r", false)] {
        let (home, asked) = service(true, true, a_person());
        let heard = Arc::clone(&asked);
        let shown = move || {
            // The mark of a terminal in Weavr stays, if the test runs in one.
            let mark = std::env::var(SESSION_MARKER_ENV).unwrap_or_default();
            let mark = [(SESSION_MARKER_ENV, mark.as_str())];
            let args = ["remote", "messages", "on", PHONE];
            let view = screen::run_in_terminal(&home, home.path(), &args, &mark);
            let sees = |text: &str| {
                let there = || view.screen_text().contains(text);
                let there = wait_until(Duration::from_secs(30), there);
                assert!(there, "never {text}:\n{}", view.screen_text());
            };
            sees("[y/N]");
            let screen = screen::rows(&view.screen_text()).concat();
            let question = screen.find("[y/N]").unwrap();
            for text in TEXT {
                let at = screen.find(text);
                assert!(at.is_some_and(|at| at < question), "{text}:\n{screen}");
            }
            assert!(changes(&heard).is_empty(), "before the answer");
            view.write_input(key.as_bytes()).unwrap();
            sees(if agreed {
                "may read and write messages now"
            } else {
                "Cancelled"
            });
        };
        tokio::task::spawn_blocking(shown).await.unwrap();
        let on = json!({"type": "RemoteMessages", "on": true, "browser": PHONE});
        let wanted = if agreed { vec![on] } else { Vec::new() };
        assert_eq!(changes(&asked), wanted);
    }
}

/// AC-1: a script gets the text and no change; a program in a terminal of Weavr nothing. Both may
/// take it away.
#[tokio::test(flavor = "multi_thread")]
async fn ac_1_only_a_person_at_the_keyboard_turns_it_on() {
    let (home, asked) = service(true, true, a_person());
    let out = run(&home, &["remote", "messages", "on", PHONE]).await;
    assert_eq!(out.status.code(), Some(2));
    for part in TEXT {
        assert!(text(&out.stdout).contains(part), "{part}");
    }
    assert!(text(&out.stderr).contains("a person has to read this first"));
    assert!(changes(&asked).is_empty());

    let refusal = json!({"type": "Error", "code": "refused_from_session"});
    let (home, asked) = service(true, true, refusal);
    let out = run(&home, &["remote", "messages", "on", PHONE]).await;
    assert_eq!((out.status.code(), &*text(&out.stdout)), (Some(3), ""));
    for (args, browser) in [
        (&["remote", "messages", "off"][..], Value::Null),
        (&["remote", "messages", "off", "safari"], json!(TABLET)),
    ] {
        let out = run(&home, args).await;
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        let last = changes(&asked).pop().unwrap();
        assert_eq!((&last["on"], &last["browser"]), (&json!(false), &browser));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_does_not_work_is_said_before_the_question() {
    for (on, knows, device, code, says) in [
        (false, true, PHONE, 2, "weavr remote on"),
        (true, false, PHONE, 1, "older Weavr"),
        (true, true, "Firefox", 4, "Firefox"),
        // It is on already: nothing to read, nothing to change.
        (
            true,
            true,
            TABLET,
            0,
            "Safari may read and write messages now",
        ),
    ] {
        let (home, asked) = service(on, knows, a_person());
        let out = run(&home, &["remote", "messages", "on", device]).await;
        let said = [text(&out.stdout), text(&out.stderr)].concat();
        assert_eq!(out.status.code(), Some(code), "{said}");
        assert!(said.contains(says) && !said.contains(TEXT[0]), "{said}");
        assert!(changes(&asked).is_empty());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn weavr_remote_names_the_devices_that_may() {
    let (home, _) = service(true, true, a_person());
    let said = text(&run(&home, &["remote"]).await.stdout);
    assert!(
        said.contains("May read and write messages: Safari\n"),
        "{said}"
    );
    let said = run(&home, &["remote", "--json"]).await.stdout;
    let said: Value = serde_json::from_slice(&said).unwrap();
    let may = said["browsers"].as_array().unwrap().iter();
    let may: Vec<_> = may.map(|b| b["remote_messages"].clone()).collect();
    assert_eq!(may, [false, true]);
    let (home, _) = service(true, false, a_person());
    for args in [&["remote"][..], &["remote", "--json"]] {
        let said = text(&run(&home, args).await.stdout);
        assert!(!said.contains("messages"), "{said}");
    }
}
