//! Remote access through the real local service (`remote-1`), against a stand-in for the relay
//! that this test plays itself: it calls the service to streams and is the browser at their
//! other end.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/channel.rs"]
mod channel;
#[path = "support/screen.rs"]
mod screen;
mod support;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use channel::*;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use support::*;
use tokio_tungstenite::tungstenite::Message;
use weavr_core::remote_access::noise::psk_from_code;
use weavr_protocol::RELAY_ACCOUNT;
use weavr_protocol::remote::{FrameKind, Purpose, SUBPROTOCOL, parse_pair_code, prologue};

/// The whole way from the relay's call to the computer's answer.
#[tokio::test(flavor = "multi_thread")]
async fn a_called_computer_joins_and_answers_the_paired_browser() {
    let mut relay = Relay::start().await;
    let home = computer(&relay.server, true);
    let (hello, mut link) = relay.link().await;
    let features = hello["body"]["features"].as_array().unwrap();
    assert!(features.contains(&json!("remote.1")), "{hello}");
    assert!(features.contains(&json!("remote.share.1")), "{hello}");
    assert_eq!(connections(&home).len(), 1, "the link and nothing else");

    // Another account cannot call, and what is no stream's id is not made part of an address.
    call(&mut link, "acc_ffffffffffffffffffffffff", STREAM).await;
    call(&mut link, RELAY_ACCOUNT, "rst_../../api/devices").await;
    call(&mut link, RELAY_ACCOUNT, USED).await;
    call(&mut link, RELAY_ACCOUNT, STREAM).await;
    let stream = relay.next().await;
    assert_eq!(stream.path, format!("/link/remote/{STREAM}"));
    assert_eq!(stream.bearer, "Bearer kimlik");
    assert_eq!(stream.subprotocol.as_deref(), Some(SUBPROTOCOL));

    let mut page = Page::open(stream).await;
    assert_eq!(page.next().await["type"], "welcome");
    assert!(relay.joined.try_recv().is_err(), "one call, one stream");
    assert_eq!(relay.refused.load(Ordering::SeqCst), 1, "not tried again");
    let log = std::fs::read_to_string(home.path().join("daemon.log")).unwrap_or_default();
    assert!(!log.contains("kimlik") && !log.contains("0707070707"));
    assert!(
        log.contains(STREAM) && !log.contains("api/devices"),
        "{log}"
    );
}

/// How many bells are in `output` so far; those that end a window's title do not count.
fn bells(output: &mut tokio::sync::broadcast::Receiver<Arc<[u8]>>, seen: &mut Vec<u8>) -> usize {
    while let Ok(bytes) = output.try_recv() {
        seen.extend_from_slice(&bytes);
    }
    let text = String::from_utf8_lossy(seen);
    let mut parts = text.split("\x1b]");
    let first = parts.next().unwrap_or_default().matches('\x07').count();
    let after = |part: &str| part.matches('\x07').count().saturating_sub(1);
    first + parts.map(after).sum::<usize>()
}

/// Until the service knows of no connected browser.
fn nobody_connected(home: &TestHome) {
    let left = || json(home, &["remote", "--json"])["connected"] == json!([]);
    assert!(wait_until(SOON, left));
}

/// The list of what may go on belongs to the browser and not to its connection.
#[tokio::test(flavor = "multi_thread")]
async fn off_names_the_terminals_the_browser_typed_in() {
    let mut relay = Relay::start().await;
    let home = computer(&relay.server, true);
    let (_, mut link) = relay.link().await;
    let said = ok(&home, &["remote", "off"]);
    assert!(!said.contains("compromised"), "nobody was here: {said}");
    ok(&home, &["remote", "on"]);

    let session = home.start_shell("derleme", None);
    home.start_shell("dokunulmadi", None);
    let mut page = browser(&mut relay, &mut link, 1).await;
    page.until("state").await;
    page.types(&session).await;
    // Requests are answered in order: what was typed was taken by now.
    page.ask(json!({"type": "rename", "session_id": session, "name": "testler"}))
        .await;
    page.until("ok").await;
    drop(page);
    let mut again = browser(&mut relay, &mut link, 2).await;
    again.until("state").await;
    // The second time as after a cut that nobody read.
    for _ in 0..2 {
        let said = ok(&home, &["remote", "off"]);
        assert!(said.contains("may still be running"), "{said}");
        assert!(said.contains("treat this computer as compromised"));
        assert!(
            said.contains("testler") && !said.contains("dokunulmadi"),
            "{said}"
        );
    }
    ok(&home, &["remote", "on"]);
    let said = ok(&home, &["remote", "off"]);
    assert!(!said.contains("running"), "nobody was here since: {said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn forget_names_the_running_terminals_of_a_browser_that_left() {
    let mut relay = Relay::start().await;
    let home = computer(&relay.server, true);
    let (_, mut link) = relay.link().await;
    let running = home.start_shell("derleme", None);
    let ended = home.start_shell("bitti", None);
    for (number, session) in [(1, &running), (2, &ended)] {
        let mut page = browser(&mut relay, &mut link, number).await;
        page.until("state").await;
        page.types(session).await;
        page.ask(json!({"type": "detach", "view": 1})).await;
        let name = json!({"type": "rename", "session_id": session, "name": format!("is-{number}")});
        page.ask(name).await;
        page.until("ok").await;
    }
    ok(&home, &["session", "terminate", &ended, "--yes"]);
    nobody_connected(&home);
    let said = ok(&home, &["remote", "forget", "brw_1"]);
    assert!(said.contains("may still be running"), "{said}");
    assert!(said.contains("is-1") && !said.contains("is-2"), "{said}");
    assert!(said.contains("treat this computer as compromised"));
    assert!(!said.contains("code"), "no promise about coming back");
}

/// A warning, so also with the sounds turned off; a bad line does not ring again.
#[tokio::test(flavor = "multi_thread")]
async fn an_open_interface_rings_once_when_a_browser_comes() {
    let mut relay = Relay::start().await;
    let home = computer(&relay.server, true);
    let (_, mut link) = relay.link().await;
    std::fs::write(home.path().join("settings.json"), r#"{"quiet":true}"#).unwrap();
    let work = home.path().join("proje");
    std::fs::create_dir_all(&work).unwrap();
    let open = ["workspace", "open", &work.display().to_string()];
    let view = screen::run_in_terminal(&home, home.path(), &open, &[]);
    let mut output = view.subscribe();
    let mut seen = Vec::new();
    let shows = |text: &str| {
        let seen = wait_until(SOON, || view.screen_text().contains(text));
        assert!(seen, "{text}:\n{}", view.screen_text());
    };
    shows("› cmd");
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(bells(&mut output, &mut seen), 0);
    for number in 1..=2 {
        let mut page = browser(&mut relay, &mut link, number).await;
        page.until("state").await;
        shows("● REC");
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert_eq!(bells(&mut output, &mut seen), 1, "connection {number}");
        drop(page);
        nobody_connected(&home);
    }
    view.write_input(b"\x02d").unwrap();
    assert!(view.wait_exit(SOON).is_some());
}

/// A browser needs nothing open on the computer: no window, no interface.
#[tokio::test(flavor = "multi_thread")]
async fn a_browser_stays_connected_with_nothing_open_here() {
    let mut relay = Relay::start().await;
    let home = computer(&relay.server, true);
    let (_, mut link) = relay.link().await;
    let mut page = browser(&mut relay, &mut link, 1).await;
    assert_eq!(page.next().await["type"], "welcome");
    page.until("state").await;
    tokio::time::sleep(Duration::from_secs(7)).await;
    let status = json(&home, &["remote", "--json"]);
    assert_eq!(status["connected"][0]["label"], "Chrome");
    assert_eq!(status["on"], true);
}

/// An open interface shows who is connected, and its key cuts.
#[tokio::test(flavor = "multi_thread")]
async fn ac_10_the_open_interface_shows_the_browser_and_its_key_cuts() {
    let mut relay = Relay::start().await;
    let home = computer(&relay.server, true);
    let (_, mut link) = relay.link().await;
    let work = home.path().join("proje");
    std::fs::create_dir_all(&work).unwrap();
    let open = ["workspace", "open", &work.display().to_string()];
    let credential = home.path().join("credential.test").display().to_string();
    let env = [("WEAVR_CREDENTIAL_FILE", credential.as_str())];
    let view = screen::run_in_terminal(&home, home.path(), &open, &env);
    let shows = |text: &str| {
        let seen = wait_until(SOON, || view.screen_text().contains(text));
        assert!(seen, "{text}:\n{}", view.screen_text());
    };
    shows("› cmd");
    // It says so once a second.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let mut page = browser(&mut relay, &mut link, 1).await;
    assert_eq!(page.next().await["type"], "welcome");
    shows("● REC");
    screen::click_text(&view, "● REC");
    shows("Chrome");
    view.write_input(b"\x1b").unwrap();
    let session = home.sessions_json()[0]["id"].as_str().unwrap().to_owned();
    page.types(&session).await;
    page.ask(json!({"type": "resize", "view": 1, "cols": 45, "rows": 20}))
        .await;
    shows("size from the browser");
    view.write_input(b"\x02k").unwrap();
    shows("may still be running");
    loop {
        let message = page.next().await;
        if message["type"] == "bye" {
            assert_eq!(message["reason"], "ended_by_owner");
            break;
        }
    }
    assert!(!view.screen_text().contains("size from the browser"));
    assert_eq!(json(&home, &["remote", "--json"])["on"], false);
    view.write_input(b"\x02d").unwrap();
    assert!(view.wait_exit(SOON).is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_4_a_computer_with_remote_access_off_refuses_every_call() {
    let mut relay = Relay::start().await;
    let _home = computer(&relay.server, false);
    let (_, mut link) = relay.link().await;
    call(&mut link, RELAY_ACCOUNT, STREAM).await;
    let refusal = text_of(&mut link).await;
    assert_eq!(refusal["type"], "remote_refuse");
    let expected = json!({"stream_id": STREAM, "reason": "remote_off"});
    assert_eq!(refusal["body"], expected);
    assert!(relay.joined.try_recv().is_err(), "it joined nothing");
}

/// `remote-5`: the relay hears of the switch when a link stands and at every turn, on that link.
#[tokio::test(flavor = "multi_thread")]
async fn ac_2_the_relay_is_told_whether_remote_access_is_on() {
    let mut relay = Relay::start().await;
    let home = computer(&relay.server, true);
    let on = json!({"on": true});
    let off = json!({"on": false});
    let mut link = relay.link_with(&["remote.switch.1"]).await;
    let word = text_of(&mut link).await;
    assert_eq!(word["type"], "remote_switch", "{word}");
    assert_eq!(word["body"], on);
    ok(&home, &["remote", "off"]);
    let word = text_of(&mut link).await;
    assert_eq!(word["type"], "remote_switch", "{word}");
    assert_eq!(word["body"], off);
    // It still answers for itself, and nothing else was said.
    call(&mut link, RELAY_ACCOUNT, STREAM).await;
    assert_eq!(text_of(&mut link).await["type"], "remote_refuse");
    drop(link);
    let mut link = relay.link_with(&["remote.switch.1"]).await;
    assert_eq!(text_of(&mut link).await["body"], off, "a new link");
    drop(link);

    // A relay from before this word would answer it with an error.
    let mut link = relay.link_with(&["talk"]).await;
    ok(&home, &["remote", "off"]);
    call(&mut link, RELAY_ACCOUNT, STREAM).await;
    assert_eq!(text_of(&mut link).await["type"], "remote_refuse");
}

/// `notify-1`: the whole way from an agent's screen to the relay, with remote access off, which
/// it does not depend on. The word holds nothing but its kind.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_that_waits_is_told_once_a_phone_wants_it() {
    let mut relay = Relay::start().await;
    let home = computer(&relay.server, false);
    let mut link = relay.link_with(&["phone.notice.1"]).await;
    let folder = home.path().join("agents");
    std::fs::create_dir_all(&folder).unwrap();
    let tool = json!({"id": "example-agent", "name": "Example Agent", "programs": ["drawn"],
        "rules": [{"stage": "working", "row_starts": ["Busy"]},
            {"stage": "waiting", "row_starts": ["Yes?"]}]});
    std::fs::write(folder.join("example-agent.json"), tool.to_string()).unwrap();
    let bin = tempfile::tempdir().unwrap();
    let program = bin.path().join("drawn.exe");
    std::fs::copy(fake_provider(), &program).unwrap();
    let program = program.display().to_string();
    let wanted = json!({"wanted": true});
    say(&mut link, "phones", RELAY_ACCOUNT, wanted).await;
    let start = ["session", "start", "--name", "shop", "--", &program];
    // Three seconds each; the last one stays.
    let screens = ["--fake-stages", "Busy", "Busy", "Busy", "Yes?"];
    ok(&home, &[&start[..], &screens].concat());
    let word = tokio::time::timeout(Duration::from_secs(60), async {
        loop {
            if let Some(Ok(Message::Text(text))) = link.next().await {
                let word: Value = serde_json::from_str(text.as_str()).unwrap();
                if word["type"] != "sessions" {
                    return word;
                }
            }
        }
    });
    let mut word = word.await.expect("the relay hears of it");
    let whole = word.as_object_mut().unwrap();
    assert!(whole.remove("message_id").is_some() && whole.remove("sent_at").is_some());
    let kind = json!({"kind": "agent_waiting"});
    assert_eq!(word, json!({"version": 1, "type": "notice", "body": kind}));

    // Less is anybody's to ask for.
    assert_eq!(json(&home, &["remote", "--json"])["notices"], true);
    ok(&home, &["remote", "notices", "off"]);
    assert_eq!(json(&home, &["remote", "--json"])["notices"], false);
}

/// `conversation-9`: the whole way between the phone and the relay, with the teams that the relay
/// knows. The phone's words leave as the computer's own. This relay does not know locked messages, and
/// nobody was ever named: where they are built in, all of it has the sign for that
/// (`conversation-10` 3.4).
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_reads_and_writes_the_teams_messages_through_its_computer() {
    let mut relay = Relay::start().await;
    let home = paired_computer(&relay.server, true);
    let file = home.path().join("remote.json");
    let mut kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    kept["browsers"][0]["remote_messages"] = true.into();
    kept["browsers"][0]["label"] = "Weavr app on Pixel 8".into();
    std::fs::write(&file, kept.to_string()).unwrap();
    // As the app says it, which only a person may.
    let commands = json!({"account": ACCOUNT, "own": ["review"], "hidden": ["diary"]});
    let kept = json!({"messages": [], "commands": commands});
    std::fs::write(home.path().join("talk.json"), kept.to_string()).unwrap();
    // Whatever day the program names: on this one messages still go as they are.
    let mut starts = home.command(&["status"]);
    let started = starts.env("WEAVR_LAST_DAY", "2999-12-31").output();
    assert!(started.unwrap().status.success());
    let seals = cfg!(feature = "lock-messages");
    let signed = |text: &str| match seals {
        true => format!("\u{1F513} {text}"),
        false => text.to_owned(),
    };
    let mut link = relay.link_with(&["talk", "talk.commands"]).await;
    let mut names = text_of(&mut link).await;
    while names["type"] != "talk_commands" {
        names = text_of(&mut link).await;
    }
    assert_eq!(names["body"], json!({"names": ["review"]}), "AC-11");
    let mut page = browser(&mut relay, &mut link, 1).await;
    let welcome = page.until("welcome").await;
    let features = welcome["features"].as_array().unwrap();
    assert!(features.contains(&json!("messages.1")), "{welcome}");
    page.ask(json!({"type": "talk_open"})).await;
    let mut talk = page.until("talk").await;
    while talk["rooms"].as_array().unwrap().len() < 3 {
        talk = page.until("talk").await;
    }
    let rooms = talk["rooms"].as_array().unwrap();
    let names: Vec<&str> = rooms.iter().map(|r| r["name"].as_str().unwrap()).collect();
    let sign = if seals { " \u{1F513}" } else { "" };
    let all = ["Shop", "deniz", "elif"].map(|name| format!("{name}{sign}"));
    assert_eq!(names, all);
    page.ask(json!({"type": "talk_page", "room": "team_1", "before": null}))
        .await;
    assert_eq!(page.until("talk_page").await["messages"], json!([]));
    page.ask(json!({"type": "talk_people", "team": "team_1"}))
        .await;
    let told = page.until("talk_people").await;
    assert_eq!(told["own"], json!(["diary", "review"]), "AC-11");
    let people = told["people"].clone();
    assert_eq!(
        people[1],
        json!({"account": "acc_elif", "login": "elif", "commands": []})
    );

    let id = "msg_0102030405060708090a0b0c0d0e0f10";
    let words = "@elif /review example/shop#12";
    page.ask(
        json!({"type": "talk_write", "team": "team_1", "room": "team_1",
        "message_id": id, "text": words}),
    )
    .await;
    page.until("ok").await;
    let mut sent = text_of(&mut link).await;
    while sent["type"] != "talk" {
        sent = text_of(&mut link).await;
    }
    assert_eq!(
        (&sent["message_id"], &sent["team_id"]),
        (&json!(id), &json!("team_1"))
    );
    assert_eq!(sent["body"], json!({"text": words, "to_all": true}));
    assert!(!sent.to_string().contains("Pixel"), "{sent}");
    let mine = page.until("talk_change").await["messages"][0].clone();
    assert_eq!(
        (&mine["text"], &mine["written_on"]),
        (&json!(signed(words)), &json!("Weavr app on Pixel 8"))
    );

    let body = json!({"from": {"login": "elif", "device": "pc"}, "text": "I look at it.",
        "to_all": true});
    let answer = json!({"version": 1, "type": "talk", "message_id": "msg_2", "team_id": "team_1",
        "sent_at": "2027-01-01T10:00:00Z", "sender_account_id": "acc_elif",
        "sender_device_id": "dev_9", "body": body});
    link.send(Message::text(answer.to_string())).await.unwrap();
    let heard = page.until("talk_change").await["messages"][0].clone();
    assert_eq!(
        (&heard["from"], &heard["text"]),
        (&json!("elif"), &json!(signed("I look at it.")))
    );

    // Taking away is free to everyone, and an open phone gets no more. Letting it is not.
    ok(&home, &["remote", "messages", "off"]);
    let off = page.until("talk").await;
    assert_eq!(
        (&off["allowed"], &off["rooms"]),
        (&json!(false), &json!([]))
    );
    let browser = &json(&home, &["remote", "--json"])["browsers"][0];
    assert_eq!(browser["remote_messages"], false);
    let log = std::fs::read_to_string(home.path().join("daemon.log")).unwrap_or_default();
    assert!(
        !log.contains("review") && !log.contains("I look at it"),
        "{log}"
    );
}

/// `remote-2`, AC-11, AC-12: a call that names a grant never leads to the owner's own access,
/// which is on here. Nothing is shared at this computer, whatever the relay says.
#[tokio::test(flavor = "multi_thread")]
async fn ac_12_a_call_for_a_sharing_is_refused_while_own_access_is_on() {
    let mut relay = Relay::start().await;
    let _home = computer(&relay.server, true);
    let (_, mut link) = relay.link().await;
    for grant in ["grt_4142434445464748494a4b4c", ""] {
        let body = json!({"stream_id": STREAM, "expires_in_secs": 15, "grant_id": grant});
        say(&mut link, "remote_open", RELAY_ACCOUNT, body).await;
        let refusal = text_of(&mut link).await;
        assert_eq!(refusal["type"], "remote_refuse");
        let expected = json!({"stream_id": STREAM, "reason": "ended_by_owner"});
        assert_eq!(refusal["body"], expected);
    }
    assert!(relay.joined.try_recv().is_err(), "it joined nothing");
}

/// The relay no longer accepts this computer: the pairings and the key go, and the service
/// does not write them again from its own copy (AC-22).
#[tokio::test(flavor = "multi_thread")]
async fn ac_22_a_removed_computer_forgets_its_browsers_and_its_key() {
    let mut relay = Relay::start().await;
    let home = computer(&relay.server, true);
    let (_, mut link) = relay.link().await;
    let gone = json!({"code": "unauthenticated"});
    say(&mut link, "error", RELAY_ACCOUNT, gone).await;
    let key = home.path().join("credential.test.remote");
    assert!(wait_until(SOON, || !key.exists()));
    let kept = || std::fs::read_to_string(home.path().join("remote.json")).unwrap_or_default();
    assert!(wait_until(SOON, || !kept().contains("brw_1")));
    let out = weavr(&home, &["logout"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(!kept().contains("brw_1") && !key.exists());
}

/// Every connection of the service's process, as the system lists them.
fn connections(home: &TestHome) -> Vec<String> {
    let pid = home.daemon_pid().to_string();
    let table = std::process::Command::new("netstat").arg("-ano").output();
    let own = |line: &&str| line.split_whitespace().last() == Some(pid.as_str());
    let table = text(&table.unwrap().stdout);
    table.lines().filter(own).map(str::to_owned).collect()
}

/// Without an account the service opens no connection at all, whatever `remote.json` says.
#[tokio::test(flavor = "multi_thread")]
async fn ac_16_without_an_account_nothing_connects_out() {
    let home = TestHome::new();
    let on = json!({"on": true, "browsers": []}).to_string();
    std::fs::write(home.path().join("remote.json"), on).unwrap();
    home.start_shell("yerel", None);
    std::thread::sleep(Duration::from_secs(3));
    let open = connections(&home);
    assert!(open.is_empty(), "{open:?}");
}

/// Runs `weavr` with `args` as a program in a Weavr session would; its exit code.
fn from_a_session(home: &TestHome, args: &[&str]) -> i64 {
    let exe = cli();
    let start = ["session", "start", "--json", "--", exe];
    let id = json(home, &[&start, args].concat())["id"].clone();
    let state = || {
        let sessions = home.sessions_json();
        sessions.into_iter().find(|s| s["id"] == id).unwrap()
    };
    assert!(wait_until(SOON, || state()["state"] != "running"));
    state()["exit_code"].as_i64().unwrap()
}

/// `weavr remote --json` with nobody and nothing: every list is there, also those of teammates,
/// and the switch for phones as it is at first.
fn nothing() -> Value {
    json!({"on": false, "connected": [], "browsers": [], "watching": [], "shared": [],
        "notices": true})
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_4_remote_access_is_off_and_a_session_cannot_turn_it_on() {
    let relay = Relay::start().await;
    let home = new_computer(&relay.server);
    assert_eq!(json(&home, &["remote", "--json"]), nothing());
    assert!(ok(&home, &["remote"]).contains("Remote access is off"));

    assert_eq!(from_a_session(&home, &["remote", "on"]), 3);
    assert_eq!(json(&home, &["remote", "--json"]), nothing());
    // Refused before anything else, also before the question whether to turn it on.
    assert_eq!(from_a_session(&home, &["remote", "pair"]), 3);

    assert!(ok(&home, &["remote", "on"]).contains("can do on this computer what you can do"));
    assert_eq!(json(&home, &["remote", "--json"])["on"], true);
    assert_eq!(from_a_session(&home, &["remote", "pair"]), 3);
    // Taking away is free to everyone (`remote-1` §3.1 item 2); this browser does not exist.
    assert_eq!(from_a_session(&home, &["remote", "forget", "Chrome"]), 4);
    assert_eq!(from_a_session(&home, &["remote", "off"]), 0);
    assert_eq!(json(&home, &["remote", "--json"]), nothing());
}

/// `notify-1` N-6: taking away is free to everyone, and letting the phones hear again is not.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_can_silence_the_phones_and_not_let_them_hear_again() {
    let relay = Relay::start().await;
    let home = new_computer(&relay.server);
    let notices = || json(&home, &["remote", "--json"])["notices"].clone();
    assert_eq!(notices(), true);
    assert_eq!(from_a_session(&home, &["remote", "notices", "off"]), 0);
    assert_eq!(notices(), false);
    assert_eq!(from_a_session(&home, &["remote", "notices", "on"]), 3);
    assert_eq!(notices(), false);
}

#[test]
fn ac_4_without_an_account_every_remote_command_names_the_login() {
    let home = TestHome::new();
    for args in [
        &["remote"][..],
        &["remote", "--json"],
        &["remote", "on"],
        &["remote", "off"],
        &["remote", "pair"],
        &["remote", "forget", "Chrome"],
    ] {
        let out = weavr(&home, args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(text(&out.stderr).contains("weavr login"), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
    }
}

/// Without a terminal nothing is asked, and no code is made.
#[tokio::test(flavor = "multi_thread")]
async fn pairing_while_off_and_without_a_terminal_says_what_to_do() {
    let relay = Relay::start().await;
    let home = new_computer(&relay.server);
    let out = weavr(&home, &["remote", "pair"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("weavr remote on"));
    assert!(out.stdout.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac_4_browsers_are_listed_and_forgotten_by_name_or_id() {
    let relay = Relay::start().await;
    let home = computer(&relay.server, true);
    let file = home.path().join("remote.json");
    let mut kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let now = kept["browsers"][0]["paired_at"].clone();
    let more = |id: &str, label: &str, key: &str| {
        json!({"id": id, "label": label, "public_key": key.repeat(64),
            "paired_at": now, "last_used_at": now})
    };
    ok(&home, &["daemon", "stop", "--yes"]);
    let all = kept["browsers"].as_array_mut().unwrap();
    all.push(more("brw_2", "Firefox · Android", "2"));
    all.push(more("brw_3", "chrome", "3"));
    all.push(more("brw_4", "", "4"));
    std::fs::write(&file, kept.to_string()).unwrap();

    let list = json(&home, &["remote", "--json"]);
    assert_eq!(list["on"], true);
    let first = &list["browsers"][0];
    assert_eq!(first["id"], "brw_1");
    assert_eq!(first["label"], "Chrome");
    assert!(first["paired_at"].as_str().unwrap().ends_with('Z'));
    assert!(first["last_used_at"].as_str().unwrap().ends_with('Z'));
    assert_eq!(first["remote_messages"], false);
    assert_eq!(first.as_object().unwrap().len(), 5, "and no key");
    let shown = ok(&home, &["remote"]);
    assert!(shown.contains("Firefox · Android"), "{shown}");
    // One without a name is shown by its id.
    assert_eq!(shown.matches("brw_4").count(), 2, "{shown}");

    let out = weavr(&home, &["remote", "forget", "CHROME"]);
    assert_eq!(out.status.code(), Some(2), "two have this name");
    let said = text(&out.stderr);
    assert!(said.contains("brw_1") && said.contains("brw_3"), "{said}");
    let out = weavr(&home, &["remote", "forget", "Safari"]);
    assert_eq!(out.status.code(), Some(4));
    let said = ok(&home, &["remote", "forget", "firefox · android"]);
    assert!(said.contains("Firefox · Android"), "{said}");
    ok(&home, &["remote", "forget", "brw_1"]);
    ok(&home, &["remote", "forget", "chrome"]);
    assert!(ok(&home, &["remote", "forget", "brw_4"]).contains("brw_4"));
    assert_eq!(json(&home, &["remote", "--json"])["browsers"], json!([]));
    assert!(ok(&home, &["remote"]).contains("weavr remote pair"));
}

/// WR-SEC-05: the change holds now, and the person hears that it may not last.
#[tokio::test(flavor = "multi_thread")]
async fn off_and_forget_say_when_they_could_not_be_saved() {
    let relay = Relay::start().await;
    let home = computer(&relay.server, true);
    assert_eq!(json(&home, &["remote", "--json"])["on"], true);
    // A folder in the file's place: it cannot be replaced.
    let file = home.path().join("remote.json");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir_all(file.join("x")).unwrap();
    for args in [&["remote", "forget", "brw_1"][..], &["remote", "off"]] {
        let out = weavr(&home, args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        let said = text(&out.stderr);
        for part in ["remote.json", "restart", "cut"] {
            assert!(said.contains(part), "{args:?}: {said}");
        }
    }
    let left = json(&home, &["remote", "--json"]);
    assert_eq!(left, nothing());
    let out = weavr(&home, &["remote", "on"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(json(&home, &["remote", "--json"])["on"], false);
}

/// `weavr remote pair` as a script runs it: the code comes at once, the command waits.
struct Pairing {
    child: std::process::Child,
    lines: std::sync::mpsc::Receiver<String>,
    said: String,
}

impl Pairing {
    fn start(home: &TestHome) -> Pairing {
        let mut command = home.command(&["remote", "pair"]);
        command.env("WEAVR_CREDENTIAL_FILE", home.path().join("credential.test"));
        let mut child = command.spawn().unwrap();
        let out = std::io::BufReader::new(child.stdout.take().unwrap());
        let (tx, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in std::io::BufRead::lines(out).map_while(Result::ok) {
                let _ = tx.send(line);
            }
        });
        Pairing {
            child,
            lines,
            said: String::new(),
        }
    }

    /// The next line that holds a code.
    fn code(&mut self) -> String {
        loop {
            let line = self.lines.recv_timeout(SOON).expect("a code");
            self.said += &line;
            let mut words = line.split_whitespace();
            if let Some(code) = words.find(|w| w.len() == 19 && w.matches('-').count() == 3) {
                return code.to_owned();
            }
        }
    }

    /// Its exit code, everything it wrote and what went wrong.
    fn end(mut self) -> (Option<i32>, String, String) {
        let status = self.child.wait().unwrap();
        self.said.extend(self.lines.iter());
        let mut wrong = String::new();
        let mut stderr = self.child.stderr.take().unwrap();
        std::io::Read::read_to_string(&mut stderr, &mut wrong).unwrap();
        (status.code(), self.said, wrong)
    }
}

/// The browser's side of a pairing with `code`, up to its last word.
async fn pair_with(code: &str, label: &str, stream: &mut Socket) {
    let about = prologue(Purpose::Pair, ACCOUNT, DEVICE);
    let psk = psk_from_code(&parse_pair_code(code).unwrap());
    let mut noise = snow::Builder::new("Noise_XXpsk0_25519_AESGCM_SHA256".parse().unwrap())
        .prologue(&about)
        .unwrap()
        .local_private_key(&BROWSER)
        .unwrap()
        .psk(0, &psk)
        .unwrap()
        .build_initiator()
        .unwrap();
    let mut out = [0u8; 1024];
    let n = noise.write_message(&[], &mut out).unwrap();
    let first = [&[FrameKind::Pair as u8], &out[..n]].concat();
    stream.send(Message::binary(first)).await.unwrap();
    let reply = binary(stream).await;
    noise.read_message(&reply[1..], &mut out).unwrap();
    let label = json!({"label": label}).to_string();
    let n = noise.write_message(label.as_bytes(), &mut out).unwrap();
    let last = [&[FrameKind::Pair as u8], &out[..n]].concat();
    stream.send(Message::binary(last)).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn pairing_shows_what_it_allows_and_a_code_and_waits_for_the_browser() {
    let mut relay = Relay::start().await;
    let home = new_computer(&relay.server);
    ok(&home, &["remote", "on"]);
    let (_, mut link) = relay.link().await;
    let mut pairing = Pairing::start(&home);
    let code = pairing.code();
    for told in [
        "can do on this computer what you can do",
        "comes from Weavr's server",
    ] {
        assert!(pairing.said.contains(told), "before the code");
    }
    assert!(pairing.said.contains(&relay.server), "where to type it");

    call(&mut link, RELAY_ACCOUNT, STREAM).await;
    let mut stream = relay.next().await;
    pair_with(&code, "Chrome · Windows", &mut stream.socket).await;
    let (exit, said, wrong) = pairing.end();
    assert_eq!(exit, Some(0), "{wrong}");
    assert!(said.ends_with("Paired: Chrome · Windows"), "{said}");
    let list = json(&home, &["remote", "--json"]);
    assert_eq!(list["browsers"][0]["label"], "Chrome · Windows");
    let log = std::fs::read_to_string(home.path().join("daemon.log")).unwrap_or_default();
    assert!(!log.contains(&code) && !log.contains(&code.replace('-', "")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pairing_ends_when_its_code_does() {
    let relay = Relay::start().await;
    let home = new_computer(&relay.server);
    ok(&home, &["remote", "on"]);
    let mut first = Pairing::start(&home);
    let old = first.code();
    let mut second = Pairing::start(&home);
    assert_ne!(second.code(), old);
    let (exit, _, wrong) = first.end();
    assert_eq!(exit, Some(1), "{wrong}");
    assert!(wrong.contains("newer code"), "{wrong}");
    ok(&home, &["remote", "off"]);
    let (exit, _, wrong) = second.end();
    assert_eq!(exit, Some(1), "{wrong}");
    assert!(wrong.contains("turned off"), "{wrong}");
}
