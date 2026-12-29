//! The messages of the team on the owner's own phone (`conversation-9`), against the real store of
//! messages. The relay is played: what leaves for it is kept, and what comes is given by hand.

use weavr_protocol::{Envelope, Kind};

use super::*;
use crate::talk::Talk;

/// Marked, so that it is found wherever it comes out.
const TEXT: &str = "gizli-mesaj: who looks at the refunds?";
const TEAM: &str = "team_1";
const ID: &str = "msg_0102030405060708090a0b0c0d0e0f10";

struct Team {
    home: Home,
    service: Arc<Service>,
    sent: Arc<Mutex<Vec<Envelope>>>,
}

/// A paired phone; Elif wrote to the team, and to its owner alone.
fn team(switch: Option<bool>) -> Team {
    let home = home();
    let sent = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&sent);
    let carry = move |_: &str, e: &Envelope| {
        kept.lock().unwrap().push(e.clone());
        true
    };
    let talk = Talk::new(home.paths.clone(), Box::new(carry));
    talk.linked(&["talk".to_owned()]);
    let service = Service {
        talk: Some(talk),
        ..Service::default()
    };
    let person = |login: &str| Person {
        account: format!("acc_{login}"),
        login: login.into(),
    };
    *service.teams.lock().unwrap() = Arc::new(Teams {
        teams: vec![(TEAM.into(), "Shop".into())],
        people: vec![person("elif"), person("deniz")],
    });
    let team = Team {
        home,
        service: Arc::new(service),
        sent,
    };
    team.hears("msg_1", TEXT, true);
    team.hears("msg_2", "gizli-iki: only for you", false);
    if let Some(on) = switch {
        team.set(on);
    }
    team
}

impl Team {
    fn talk(&self) -> &Talk {
        self.service.talk.as_ref().unwrap()
    }

    fn set(&self, on: bool) {
        let access = &self.home.access;
        let id = access.browsers()[0].id.clone();
        let known = match on {
            true => access.allow(Switch::Messages, &id),
            false => access.end(Switch::Messages, Some(&id)),
        };
        assert!(known.unwrap());
    }

    fn hears(&self, id: &str, text: &str, to_all: bool) {
        let body = json!({"from": {"login": "elif", "device": "pc"}, "text": text,
            "to_all": to_all});
        let at = "2026-12-25T09:15:00Z".to_owned();
        let mut e = weavr_protocol::from_relay(Kind::Talk, id.into(), at, body);
        weavr_protocol::stamp_sender(&mut e, "acc_elif", "dev_9");
        e.team_id = Some(TEAM.into());
        assert!(self.talk().on_envelope(&e));
    }

    /// Everybody has the message `id`, says the relay.
    fn arrived(&self, id: &str) {
        let body = json!({"message_id": id, "state": "sent", "reached": ["acc_elif"]});
        let at = "2026-12-25T09:15:00Z".to_owned();
        let mut e = weavr_protocol::from_relay(Kind::Receipt, "msg_r".into(), at, body);
        e.in_reply_to = Some(id.into());
        assert!(self.talk().on_envelope(&e));
    }

    async fn page(&self) -> Page {
        join(&self.home, &self.service, known()).connect().await
    }

    /// The phone has the list of rooms, and the newest page of the team's.
    async fn reading(&self) -> (Page, Value) {
        let mut page = self.page().await;
        page.say(&json!({"type": "talk_open", "id": 2}));
        assert_eq!(page.next().await, json!({"type": "ok", "id": 2}));
        assert_eq!(page.next().await["type"], "talk");
        page.say(&newest(3, TEAM));
        let newest = page.next().await;
        assert_eq!(newest["type"], "talk_page", "{newest}");
        (page, newest)
    }
}

fn newest(id: u32, room: &str) -> Value {
    json!({"type": "talk_page", "id": id, "room": room, "before": null})
}

fn write(id: u32, message_id: &str, text: &str) -> Value {
    json!({"type": "talk_write", "id": id, "team": TEAM, "room": TEAM, "message_id": message_id,
        "text": text})
}

fn people(id: u32, team: &str) -> Value {
    json!({"type": "talk_people", "id": id, "team": team})
}

fn error(code: &str, id: u32) -> Value {
    json!({"type": "error", "code": code, "id": id})
}

fn refused(reason: &str, id: u32) -> Value {
    json!({"type": "error", "code": "refused", "reason": reason, "id": id})
}

fn nothing() -> Value {
    json!({"type": "talk", "allowed": false, "carried": "unknown", "rooms": [], "truncated": false})
}

/// AC-1, AC-2: with the switch off the phone hears that it is off and nothing else, and the
/// messages are not even looked at. Turned on it hears by itself, and turned off nothing more.
#[tokio::test]
async fn ac_1_the_switch_opens_and_closes_an_open_phone() {
    for switch in [None, Some(false)] {
        let team = team(switch);
        let mut page = team.page().await;
        assert!(page.heard.contains(r#""features":["messages.1"]"#) || !page.questions.is_null());
        // Long enough for the state to be looked at anew.
        tokio::time::sleep(LOOK * 2).await;
        page.say(&json!({"type": "talk_open", "id": 2}));
        assert_eq!(page.next().await, json!({"type": "ok", "id": 2}));
        assert_eq!(page.next().await, nothing());
        for (id, message) in [
            (3, newest(3, TEAM)),
            (4, people(4, TEAM)),
            (5, write(5, ID, "hello")),
        ] {
            page.say(&message);
            assert_eq!(page.next().await, refused("not_allowed", id));
        }
        page.say(&json!({"type": "talk_read", "room": TEAM, "up_to": 1}));
        for word in ["gizli", "elif", "Shop"] {
            assert!(!page.heard.contains(word), "{word}: {}", page.heard);
        }
        let asked = |calls: &[String]| calls.iter().any(|c| !c.starts_with("questions"));
        assert!(!asked(&team.service.calls()), "{:?}", team.service.calls());

        team.set(true);
        let talk = page.until("talk").await;
        assert_eq!(
            (&talk["allowed"], &talk["carried"]),
            (&json!(true), &json!("yes"))
        );
        page.say(&newest(6, TEAM));
        assert_eq!(page.until("talk_page").await["messages"][0]["text"], TEXT);

        team.set(false);
        page.heard.clear();
        // At once for what is asked for, and for what comes.
        team.hears("msg_3", "gizli-uc", true);
        page.say(&newest(7, TEAM));
        assert_eq!(page.until("error").await, refused("not_allowed", 7));
        assert_eq!(page.until("talk").await, nothing());
        tokio::time::sleep(LOOK * 2).await;
        page.say(&json!({"type": "bye"}));
        page.end().await;
        assert!(!page.heard.contains("gizli"), "{}", page.heard);
        assert_eq!(
            team.talk()
                .list_of(&account(), None)
                .unwrap()
                .messages
                .unwrap()
                .len(),
            3
        );
    }
}

fn account() -> String {
    super::super::super::testing::ACCOUNT.to_owned()
}

/// S-3, AC-7: many changes go in pieces, one a second. Turned off between two of them, the rest
/// stays here.
#[tokio::test]
async fn ac_1_what_was_left_to_tell_stays_here_once_the_switch_is_off() {
    let team = team(Some(true));
    let (mut page, _) = team.reading().await;
    for n in 0..120 {
        team.hears(&format!("msg_many{n}"), &format!("gizli {n}"), true);
    }
    let mut told = 0;
    while told < 50 {
        let change = page.until("talk_change").await;
        told += change["messages"].as_array().unwrap().len();
    }
    assert!(told < 120, "{told}");
    team.set(false);
    page.heard.clear();
    assert_eq!(page.until("talk").await, nothing());
    assert!(!page.heard.contains("gizli"), "{}", page.heard);
}

/// Off and on again between two looks: the phone is not left with what it had.
#[tokio::test]
async fn ac_1_off_and_on_again_begins_anew() {
    let team = team(Some(true));
    let (mut page, _) = team.reading().await;
    team.set(false);
    team.hears("msg_3", "gizli-uc", true);
    tokio::time::sleep(LOOK * 2).await;
    team.set(true);
    let mut talk = page.until("talk").await;
    while talk["allowed"] == false {
        talk = page.until("talk").await;
    }
    page.say(&newest(4, TEAM));
    let messages = page.until("talk_page").await["messages"].clone();
    assert_eq!(messages.as_array().unwrap().len(), 2);
}

/// The other way round of `questions`: what the phone does not ask for does not come.
#[tokio::test]
async fn nothing_of_the_messages_comes_before_they_are_opened_or_after_they_are_closed() {
    let team = team(Some(true));
    let mut page = team.page().await;
    page.say(&newest(2, TEAM));
    assert_eq!(page.until("error").await, error("invalid_request", 2));
    tokio::time::sleep(LOOK * 2).await;
    page.say(&json!({"type": "talk_open", "id": 3}));
    page.until("ok").await;
    assert!(!page.heard.contains("gizli") && !page.heard.contains("Shop"));
    page.until("talk").await;
    page.say(&json!({"type": "talk_close"}));
    page.say(&newest(4, TEAM));
    assert_eq!(page.until("error").await, error("invalid_request", 4));
    page.heard.clear();
    team.hears("msg_3", "gizli-uc", true);
    tokio::time::sleep(LOOK * 2).await;
    page.say(&json!({"type": "bye"}));
    page.end().await;
    assert!(!page.heard.contains("talk"), "{}", page.heard);
    let its = format!("messages {}", account());
    let calls = team.service.calls();
    let asked = calls.iter().filter(|c| c.starts_with("messages"));
    assert!(
        asked.clone().count() >= 1 && asked.clone().all(|c| *c == its),
        "{calls:?}"
    );
}

/// M-2, M-3, M-7: what comes, what is written on the phone, and how it gets on.
#[tokio::test]
async fn a_phone_reads_writes_and_hears_how_it_goes() {
    let team = team(Some(true));
    let (mut page, first) = team.reading().await;
    let one = json!({"n": 1, "from": "elif", "mine": false, "text": TEXT,
        "at": "2026-12-25T09:15:00Z", "unread": true});
    assert_eq!(
        (&first["messages"], &first["more"]),
        (&json!([one]), &json!(false))
    );

    page.say(&write(4, ID, " @elif /review example/shop#12 "));
    assert_eq!(page.until("ok").await["id"], 4);
    let change = page.until("talk_change").await;
    let mine = &change["messages"][0];
    assert_eq!(
        (&mine["message_id"], &mine["state"]),
        (&json!(ID), &json!("sending"))
    );
    assert_eq!(mine["written_on"], "Chrome", "the label of the pairing");
    team.arrived(ID);
    let change = page.until("talk_change").await;
    let same = &change["messages"][0];
    assert_eq!(
        (&same["n"], &same["state"]),
        (&mine["n"], &json!("arrived"))
    );

    // AC-6: the words are those that were written, and nobody hears of a phone.
    let sent = team.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    let body = json!({"text": "@elif /review example/shop#12", "to_all": true});
    assert_eq!(sent[0].body, body);
    let whole = serde_json::to_string(&sent[0]).unwrap();
    assert!(
        !whole.contains("Chrome") && !whole.contains("written_on"),
        "{whole}"
    );

    // AC-4: one that comes while the phone reads stays unread.
    team.hears("msg_4", "a moment later", true);
    page.say(&json!({"type": "talk_read", "room": TEAM, "up_to": mine["n"]}));
    wait_for("it is read here too", || {
        let views = team.talk().list_of(&account(), None).unwrap().messages;
        let unread = views.unwrap().into_iter().filter(|v| v.unread);
        unread.map(|v| v.id).collect::<Vec<_>>() == ["msg_2", "msg_4"]
    })
    .await;
    let mut unread = std::collections::HashMap::from([(TEXT.to_owned(), true)]);
    while unread != [(TEXT.into(), false), ("a moment later".into(), true)].into() {
        let change = page.until("talk_change").await;
        for one in change["messages"].as_array().unwrap() {
            let text = one["text"].as_str().unwrap().to_owned();
            unread.insert(text, one["unread"] == true);
        }
    }
}

/// AC-4: more is unread than the phone was sent.
#[tokio::test]
async fn ac_4_what_the_phone_never_had_stays_unread_here() {
    let team = team(Some(true));
    for n in 0..60 {
        team.hears(&format!("msg_many{n}"), &format!("gizli {n}"), true);
    }
    let (mut page, newest) = team.reading().await;
    let shown = newest["messages"].as_array().unwrap();
    assert_eq!((shown.len(), &newest["more"]), (50, &json!(true)));
    let highest = shown.iter().map(|m| m["n"].as_u64().unwrap()).max();
    page.say(&json!({"type": "talk_read", "room": TEAM, "up_to": highest}));
    let unread = || {
        let views = team.talk().list_of(&account(), None).unwrap().messages;
        let of_team = views.unwrap().into_iter().filter(|v| v.room == TEAM);
        of_team.filter(|v| v.unread).count()
    };
    // One of the first message and sixty: eleven were not sent.
    wait_for("the page was read", || unread() < 61).await;
    assert_eq!(unread(), 11);
}

/// AC-5: the connection breaks after the press, and the phone sends the same again.
#[tokio::test]
async fn ac_5_a_break_leads_to_one_message_or_none() {
    let team = team(Some(true));
    let mut page = team.page().await;
    page.say(&write(2, ID, "I look at it."));
    page.until("ok").await;
    page.tx = None;
    page.end().await;
    for _ in 0..2 {
        let mut page = team.page().await;
        page.say(&write(2, ID, "I look at it."));
        assert_eq!(page.until("ok").await["id"], 2);
        page.say(&write(3, ID, "Something else."));
        assert_eq!(page.until("error").await, error("invalid_request", 3));
    }
    assert_eq!(team.sent.lock().unwrap().len(), 1);
}

/// S-4: turned off while a message waits for its turn, it is not written.
#[tokio::test]
async fn ac_1_a_message_on_its_way_stops_with_the_switch() {
    let team = team(Some(true));
    let mut page = team.page().await;
    let (go_on, holds) = std::sync::mpsc::channel();
    // Beside the questions, which a build may look at.
    team.service.questions.lock().unwrap().clear();
    page.say(&json!({"type": "talk_open", "id": 2}));
    page.until("talk").await;
    let waits = Arc::clone(&team.service);
    page.say(&people(3, TEAM));
    page.until("talk_people").await;
    *waits.holds.lock().unwrap() = Some(holds);
    page.say(&write(4, ID, "gizli"));
    wait_for("it waits", || waits.holds.lock().unwrap().is_none()).await;
    team.set(false);
    go_on.send(()).unwrap();
    wait_for("it was tried", || {
        let calls = team.service.calls();
        calls.iter().any(|c| *c == format!("write {ID}"))
    })
    .await;
    if cfg!(not(feature = "answer-in-browser")) {
        assert_eq!(page.until("error").await, refused("not_allowed", 4));
    }
    assert!(team.sent.lock().unwrap().is_empty());
}

/// What cannot be a message never reaches the messages, and a number is used once.
#[tokio::test]
async fn only_what_can_be_a_message_is_written() {
    let team = team(Some(true));
    let mut page = team.page().await;
    let with = |id: u32, name: &str, value: &str| {
        let mut message = write(id, ID, "hello");
        message[name] = value.into();
        message
    };
    for (id, name, value) in [
        (2, "message_id", "msg_1"),
        (3, "message_id", "req_0102030405060708090a0b0c0d0e0f10"),
        (4, "room", "team_2"),
        (5, "room", "acc_../x"),
        (6, "team", ""),
    ] {
        page.say(&with(id, name, value));
        assert_eq!(page.until("error").await, error("invalid_request", id));
    }
    page.say(&with(7, "text", " \u{200b}\n"));
    assert_eq!(page.until("error").await, refused("empty_message", 7));
    // Oneself is nobody to write to.
    page.say(&with(8, "room", &account()));
    assert_eq!(page.until("error").await, refused("member_not_found", 8));
    page.say(&write(8, ID, "hello"));
    assert_eq!(page.until("error").await, error("invalid_request", 8));
    assert!(team.sent.lock().unwrap().is_empty());
}

/// AC-7: ten messages a minute, on however many streams.
#[tokio::test]
async fn ac_7_the_eleventh_message_within_a_minute_is_refused() {
    let team = team(Some(true));
    let (mut one, mut two) = (team.page().await, team.page().await);
    for n in 0..11_u32 {
        let page = if n % 2 == 0 { &mut one } else { &mut two };
        page.say(&write(n + 2, &format!("msg_{n:032x}"), "hello"));
        match n {
            10 => assert_eq!(page.until("error").await, error("limit_exceeded", 12)),
            _ => assert_eq!(page.until("ok").await["id"], n + 2),
        }
    }
    assert_eq!(team.sent.lock().unwrap().len(), 10);
}

/// AC-7: sixty pages and lists of people together, and closing gives none back.
#[tokio::test]
async fn ac_7_the_sixty_first_page_within_a_minute_is_refused() {
    let team = team(Some(true));
    let (mut page, _) = team.reading().await;
    page.say(&people(4, TEAM));
    let told = page.until("talk_people").await;
    let logins: Vec<&str> = told["people"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["login"].as_str().unwrap())
        .collect();
    assert_eq!(logins, ["deniz", "elif"]);
    for id in 5..63 {
        page.say(&newest(id, TEAM));
        assert_eq!(page.until("talk_page").await["id"], id);
    }
    page.say(&newest(63, TEAM));
    assert_eq!(page.until("error").await, error("limit_exceeded", 63));
    page.say(&json!({"type": "talk_close"}));
    page.say(&json!({"type": "talk_open", "id": 64}));
    page.until("talk").await;
    page.say(&people(65, TEAM));
    assert_eq!(page.until("error").await, error("limit_exceeded", 65));
}

/// AC-11: the owner's own phone gets all of its owner's, fresh with each answer, and only while its
/// switch is on.
#[tokio::test]
async fn ac_11_a_phone_hears_of_its_owners_own_commands() {
    let team = team(Some(true));
    let (mut page, _) = team.reading().await;
    let has = |names: &[&str], all: &[&str]| {
        let [names, all] = [names, all].map(|l| l.iter().map(|&n| n.to_owned()).collect());
        team.talk().show_commands(names, all);
    };
    page.say(&people(4, TEAM));
    let none = page.until("talk_people").await;
    assert_eq!(none.get("own"), None, "{none}");
    has(&["review"], &["review", "gizli-diary"]);
    page.say(&people(5, TEAM));
    let told = page.until("talk_people").await;
    assert_eq!(told["own"], json!(["gizli-diary", "review"]));
    has(&[], &["gizli-other"]);
    page.say(&people(6, TEAM));
    assert_eq!(
        page.until("talk_people").await["own"],
        json!(["gizli-other"])
    );
    let its = format!("own commands {}", account());
    let calls = team.service.calls();
    let asked = calls.iter().filter(|c| c.starts_with("own"));
    assert!(asked.clone().count() == 3 && asked.clone().all(|c| *c == its));

    team.set(false);
    page.heard.clear();
    page.say(&people(7, TEAM));
    assert_eq!(page.until("error").await, refused("not_allowed", 7));
    assert!(!page.heard.contains("gizli"), "{}", page.heard);
}

/// The relay may take its time over people; pages do not wait for it, and there is one list at a
/// time.
#[tokio::test]
async fn people_that_take_long_hold_nothing_up() {
    let team = team(Some(true));
    team.service.questions.lock().unwrap().clear();
    let (mut page, _) = team.reading().await;
    page.say(&people(4, "team_9"));
    assert_eq!(page.until("error").await, refused("server_unreachable", 4));
    if cfg!(feature = "answer-in-browser") {
        // The questions would take the place of what is held here.
        return;
    }
    let (go_on, holds) = std::sync::mpsc::channel();
    *team.service.holds.lock().unwrap() = Some(holds);
    page.say(&people(5, TEAM));
    page.say(&people(6, TEAM));
    assert_eq!(page.until("error").await, error("limit_exceeded", 6));
    page.say(&newest(7, "acc_elif"));
    assert_eq!(page.until("talk_page").await["id"], 7);
    team.set(false);
    go_on.send(()).unwrap();
    assert_eq!(page.until("error").await, refused("not_allowed", 5));
}

/// What goes over the wire beside the channel, which is all that a server gets to see.
#[tokio::test]
async fn messages_reach_the_phone_only_inside_the_channel() {
    let team = team(Some(true));
    let (page, _) = team.reading().await;
    assert!(page.heard.contains(TEXT));
    for word in ["gizli", "elif", "Shop", "talk"] {
        let found = page.wire.windows(word.len()).any(|w| w == word.as_bytes());
        assert!(!found, "{word}");
    }
}
