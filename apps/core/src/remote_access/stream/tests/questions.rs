//! The questions of teammates in the owner's own browser (`conversation-6`). The build feature
//! `answer-in-browser` opens them, so these tests run with it and without it.

use weavr_client::QuestionView;

use super::super::super::questions::Asked;
use super::*;

/// Marked, so that they are found wherever they come out.
const TEXT: &str = "gizli-soru: which port does the shop use?";
const DRAFT: &str = "gizli-taslak: it runs on port 5173.";
const ASKED: &str = "req_6162636465666768696a6b6c";
const DRAFTED: &str = "req_5152535455565758595a5b5c";

/// One that waits, or whose answer does. Both as this computer's own windows get them.
fn asked(request_id: &str, status: &str) -> Asked {
    let draft = (status == "draft").then_some(DRAFT);
    let view: QuestionView = serde_json::from_value(json!({
        "request_id": request_id, "conversation_id": null, "grant_id": "grt_1",
        "from": "deniz", "from_device": "Laptop", "session_id": SESSION, "alias": "frontend",
        "question": TEXT, "status": status, "draft": draft, "source": draft.map(|_| "live_session"),
        "detail": draft.map(|_| "from_screen"), "created_ms": 1_798_794_000_000_i64,
        "updated_ms": 1_798_794_000_000_i64, "expires_ms": 1_798_880_400_000_i64,
        "automatic": false, "approve_answer": true, "live": draft.is_some(), "queued": false,
        "stage": null, "way": draft.is_none().then_some("live"), "rev": 3,
        "decided": draft.map_or(json!([]), |_| json!([
            {"what": "decline", "at_ms": 1_798_794_000_000_i64, "browser": null},
            {"what": "accept", "at_ms": 1_798_794_060_000_i64, "browser": "Chrome · Android"},
        ])),
    }))
    .unwrap();
    Asked {
        view,
        agent: Some("Example Agent".into()),
        ends_ms: 1_798_797_600_000,
    }
}

/// A computer at which one question waits, and the answer to another.
pub(super) fn asked_service() -> Arc<Service> {
    let service = Service::default();
    *service.questions.lock().unwrap() = vec![asked(DRAFTED, "draft"), asked(ASKED, "delivered")];
    Arc::new(service)
}

/// Sets the switch of the browser of [`known`] in this computer's file, as an earlier build with
/// the feature leaves it.
fn switched_on() -> Home {
    let home = home();
    let id = home.access.browsers()[0].id.clone();
    assert!(home.access.allow(Switch::Questions, &id).unwrap());
    home
}

/// WR-SEC-13: not even that there is such a thing, whatever the file says.
#[cfg(not(feature = "answer-in-browser"))]
#[tokio::test]
async fn a_released_program_speaks_of_no_questions() {
    let home = switched_on();
    let service = asked_service();
    let mut page = join(&home, &service, known()).connect().await;
    assert!(!page.heard.contains("questions"), "{}", page.heard);
    page.say(&json!({"type": "open", "id": 2, "request_id": ASKED}));
    page.say(
        &json!({"type": "decide", "id": 3, "request_id": ASKED, "rev": 3,
        "decision": "accept"}),
    );
    for id in [2, 3] {
        let unknown = json!({"type": "error", "code": "unsupported", "id": id});
        assert_eq!(page.next().await, unknown);
    }
    // Long enough for the state to be looked at anew.
    tokio::time::sleep(LOOK * 2).await;
    page.say(&json!({"type": "bye"}));
    assert_eq!(page.end().await.0, [] as [Value; 0]);
    assert!(!page.heard.contains("questions") && !page.heard.contains("gizli"));
    assert_eq!(service.calls(), [] as [&str; 0], "nor is anything read");
}

#[cfg(feature = "answer-in-browser")]
mod open {
    use weavr_protocol::remote::MAX_QUESTIONS;

    use super::super::super::super::testing::ACCOUNT;
    use super::*;

    fn opens(id: u32, request_id: &str) -> Value {
        json!({"type": "open", "id": id, "request_id": request_id})
    }

    fn not_allowed(id: u32) -> Value {
        json!({"type": "error", "code": "refused", "reason": "not_allowed", "id": id})
    }

    fn set(home: &Home, on: bool) {
        let id = home.access.browsers()[0].id.clone();
        let access = &home.access;
        let known = match on {
            true => access.allow(Switch::Questions, &id),
            false => access.end(Switch::Questions, Some(&id)),
        };
        assert!(known.unwrap());
    }

    /// AC-3, AC-4: with the switch off nothing of a question, with it on how each one stands, and
    /// a text only of the one that was opened.
    #[tokio::test]
    async fn ac_3_no_text_enters_the_channel_before_a_question_is_opened() {
        let home = home();
        let service = asked_service();
        let mut page = join(&home, &service, known()).connect().await;
        let none = json!({"type": "questions", "allowed": false, "items": []});
        assert_eq!(page.questions, none);
        page.say(&opens(2, ASKED));
        assert_eq!(page.next().await, not_allowed(2));
        for word in ["gizli", "deniz", ASKED, DRAFTED] {
            assert!(!page.heard.contains(word), "{word}: {}", page.heard);
        }

        set(&home, true);
        let all = page.until("questions").await;
        let same = json!({"request_id": DRAFTED, "rev": 3, "session_id": SESSION,
            "name": "frontend", "from": "deniz", "from_device": "Laptop",
            "agent": "Example Agent", "way": null, "approve_answer": true, "status": "draft",
            "created_at": "2027-01-01T09:00:00Z", "expires_at": "2027-01-01T10:00:00Z",
            "decided_by": {"at": "2027-01-01T09:01:00Z", "browser": "Chrome · Android"}});
        assert_eq!((&all["allowed"], &all["items"][0]), (&json!(true), &same));
        let waits = &all["items"][1];
        assert_eq!(
            (&waits["way"], &waits["status"]),
            (&json!("live"), &json!("delivered"))
        );
        assert!(waits.get("decided_by").is_none(), "{waits}");
        assert!(!page.heard.contains("gizli"), "{}", page.heard);

        page.say(&opens(3, ASKED));
        let question = page.until("question").await;
        let expected = json!({"type": "question", "id": 3, "request_id": ASKED, "rev": 3,
            "text": TEXT, "draft": null, "from_screen": false});
        assert_eq!(question, expected);
        assert!(!page.heard.contains("gizli-taslak"), "only the one opened");
        page.say(&opens(4, DRAFTED));
        let question = page.until("question").await;
        assert_eq!(
            (&question["draft"], &question["from_screen"]),
            (&json!(DRAFT), &json!(true))
        );

        page.say(&opens(5, "req_000000000000000000000000"));
        let unknown = json!({"type": "error", "code": "not_found", "id": 5});
        assert_eq!(page.next().await, unknown);

        // S-4: at once for what is asked for, and a moment later in what is listed.
        set(&home, false);
        page.say(&opens(6, ASKED));
        assert_eq!(page.until("error").await, not_allowed(6));
        assert_eq!(page.until("questions").await, none);
    }

    /// AC-3: the switch goes off while a text is being read, or while the list is.
    #[tokio::test]
    async fn ac_3_a_text_that_was_read_stays_here_once_the_switch_is_off() {
        let home = switched_on();
        let service = asked_service();
        let mut page = join(&home, &service, known()).connect().await;
        let (go_on, holds) = std::sync::mpsc::channel();
        *service.holds.lock().unwrap() = Some(holds);
        page.say(&opens(2, ASKED));
        wait_for("it is being read", || {
            service.holds.lock().unwrap().is_none()
        })
        .await;
        set(&home, false);
        go_on.send(()).unwrap();
        assert_eq!(page.until("error").await, not_allowed(2));
        page.say(&json!({"type": "bye"}));
        page.end().await;
        assert!(!page.heard.contains("gizli"), "{}", page.heard);
    }

    /// AC-4: what goes over the wire beside the channel, which is all that a server gets to see.
    #[tokio::test]
    async fn ac_4_a_draft_leaves_only_inside_the_channel() {
        let home = switched_on();
        let mut page = join(&home, &asked_service(), known()).connect().await;
        page.say(&opens(2, DRAFTED));
        page.until("question").await;
        assert!(page.heard.contains(DRAFT));
        for word in ["gizli", "deniz", "frontend", DRAFTED, "questions"] {
            let found = page.wire.windows(word.len()).any(|w| w == word.as_bytes());
            assert!(!found, "{word}");
        }
    }

    /// Whose questions they are is said with every look: the stream's own account.
    #[tokio::test]
    async fn ac_2_a_stream_asks_for_the_questions_of_its_own_account() {
        let home = switched_on();
        let service = asked_service();
        let mut page = join(&home, &service, known()).connect().await;
        page.say(&opens(2, ASKED));
        page.until("question").await;
        let calls = service.calls();
        let its = format!("questions {ACCOUNT}");
        assert!(
            calls.len() >= 2 && calls.iter().all(|c| *c == its),
            "{calls:?}"
        );
    }

    /// AC-11: whole or not at all, by what the message is, not by what the text is.
    #[tokio::test]
    async fn ac_11_a_text_too_long_for_a_message_is_not_shown_in_part() {
        let home = switched_on();
        let service = asked_service();
        let mut page = join(&home, &service, known()).connect().await;
        let empty = json!({"type": "question", "id": 2, "request_id": ASKED, "rev": 3,
            "text": "", "draft": null, "from_screen": false});
        // Each of these signs takes two bytes in the message.
        let room = MAX_CONTROL_DOWN - empty.to_string().len();
        for (id, length, fits) in [(2, room - 1, true), (3, room, true), (4, room + 1, false)] {
            let text = "\"".repeat(length / 2) + &"x".repeat(length % 2);
            service.questions.lock().unwrap()[1].view.question = text.clone();
            page.say(&opens(id, ASKED));
            let said = page.next_beside("questions").await;
            match fits {
                true => assert_eq!(said["text"], json!(text)),
                false => {
                    let long = json!({"type": "error", "code": "limit_exceeded", "id": id});
                    assert_eq!(said, long);
                }
            }
        }
    }

    /// The oldest first, as this computer lists them, and never more than a message holds.
    #[tokio::test]
    async fn at_most_fifty_questions_are_listed() {
        let home = switched_on();
        let service = Service::default();
        let id = |n: usize| format!("req_{n:024}");
        let many = (0..=MAX_QUESTIONS).map(|n| asked(&id(n), "delivered"));
        *service.questions.lock().unwrap() = many.collect();
        let service = Arc::new(service);
        let mut page = join(&home, &service, known()).connect().await;
        let items = page.questions["items"].as_array().unwrap();
        assert_eq!(items.len(), MAX_QUESTIONS);
        assert_eq!(items[0]["request_id"], json!(id(0)));
        assert_eq!(items[49]["request_id"], json!(id(49)));

        // Names come from others; however long they are, the page can read the message.
        for one in service.questions.lock().unwrap().iter_mut() {
            one.view.from = "ş".repeat(5_000);
        }
        let fewer = page.until("questions").await;
        assert!(fewer.to_string().len() <= MAX_CONTROL_DOWN);
        let fewer = fewer["items"].as_array().unwrap();
        assert!((1..MAX_QUESTIONS).contains(&fewer.len()), "{}", fewer.len());
        assert_eq!(fewer[0]["request_id"], json!(id(0)));
    }

    /// What cannot be seen is not in what an owner reads and approves (WR-SEC-06).
    #[tokio::test]
    async fn a_question_comes_as_its_owner_sees_it_here() {
        let home = switched_on();
        let service = asked_service();
        {
            let mut all = service.questions.lock().unwrap();
            all[0].view.draft = Some("Port\u{202e} 5173".into());
            all[0].view.from = "de\u{200b}niz\u{202e}".into();
            all[0].view.detail = None;
        }
        let mut page = join(&home, &service, known()).connect().await;
        assert_eq!(page.questions["items"][0]["from"], "deniz");
        page.say(&opens(2, DRAFTED));
        let question = page.until("question").await;
        assert_eq!(
            (&question["draft"], &question["from_screen"]),
            (&json!("Port 5173"), &json!(false))
        );
        // One that went already waits for nobody.
        service.questions.lock().unwrap()[0].view.status = "answered".into();
        page.say(&opens(3, DRAFTED));
        assert_eq!(page.until("question").await["draft"], json!(null));
    }
}

/// Decisions, against a real inbox (`conversation-6` PR 6).
#[cfg(feature = "answer-in-browser")]
mod decide {
    use super::super::super::super::access::tests::account;
    use super::*;
    use crate::conversation::tests::{Inbox, inbox};

    /// A press on the page: what is decided, and one's own words if there are any.
    fn press(id: u32, rev: &Value, decision: &str, text: Option<&str>) -> Value {
        let mut press = json!({"type": "decide", "id": id, "request_id": ASKED, "rev": rev,
            "decision": decision});
        if let Some(text) = text {
            press["text"] = json!(text);
        }
        press
    }

    fn refused(id: u32, reason: &str) -> Value {
        json!({"type": "error", "code": "refused", "reason": reason, "id": id})
    }

    fn ok(id: u32) -> Value {
        json!({"type": "ok", "id": id})
    }

    struct Computer {
        home: Home,
        service: Arc<Service>,
        inbox: Inbox,
    }

    /// Logged in, linked, with the switch of its browser on, and with one question in `status`.
    fn computer(status: &str) -> Computer {
        let home = switched_on();
        let inbox = inbox(&home.paths, &account());
        inbox.has(ASKED, status, DRAFT);
        let service = Service {
            inbox: Some(Arc::clone(&inbox.c)),
            windows: home.windows.clone(),
            ..Service::default()
        };
        let service = Arc::new(service);
        Computer {
            home,
            service,
            inbox,
        }
    }

    impl Computer {
        async fn page(&self) -> Page {
            join(&self.home, &self.service, known()).connect().await
        }

        /// A page that has the question open; its number there.
        async fn reads(&self) -> (Page, Value) {
            let mut page = self.page().await;
            let rev = opens(&mut page, 2).await;
            (page, rev)
        }
    }

    async fn opens(page: &mut Page, id: u32) -> Value {
        page.say(&json!({"type": "open", "id": id, "request_id": ASKED}));
        page.until("question").await["rev"].clone()
    }

    async fn answer(page: &mut Page, message: &Value) -> Value {
        page.say(message);
        page.next_beside("questions").await
    }

    /// Those that need no answer from the relay. `tests/answer_in_browser.rs` has the others.
    const ALL: [(&str, &str, Option<&str>); 5] = [
        ("delivered", "decline", None),
        ("draft", "send", None),
        ("draft", "send", Some("Port 8080")),
        ("draft", "decline", None),
        ("draft", "discard", None),
    ];

    /// AC-2: a decision reaches the inbox only with remote access on, a paired browser and its
    /// switch on; for each of them that goes after the page was opened too (AC-9).
    #[tokio::test]
    async fn ac_2_a_decision_passes_only_with_everything_in_place() {
        type Ends = fn(&Home);
        let ends: [(&str, Option<Ends>); 5] = [
            ("nothing", None),
            (
                "the switch",
                Some(|h| {
                    let id = h.access.browsers()[0].id.clone();
                    assert!(h.access.end(Switch::Questions, Some(&id)).unwrap());
                }),
            ),
            (
                "every switch",
                Some(|h| assert!(h.access.end(Switch::Questions, None).unwrap())),
            ),
            ("remote access", Some(|h| h.access.set_on(false).unwrap())),
            (
                "the pairing",
                Some(|h| {
                    let id = h.access.browsers()[0].id.clone();
                    assert!(h.access.forget(&id).1.unwrap().is_some());
                }),
            ),
        ];
        for (status, decision, text) in ALL {
            for (what, end) in &ends {
                let at = format!("{status} {decision} {text:?}, without {what}");
                let computer = computer(status);
                let (mut page, rev) = computer.reads().await;
                let before = computer.inbox.item(ASKED);
                if let Some(end) = end {
                    end(&computer.home);
                }
                page.say(&press(3, &rev, decision, text));
                if end.is_none() {
                    assert_eq!(page.next_beside("questions").await, ok(3), "{at}");
                    let decided = computer.inbox.item(ASKED).decided;
                    assert_eq!(decided[0].browser.as_deref(), Some("Chrome"), "{at}");
                    assert_eq!((decided.len(), &*decided[0].what), (1, decision), "{at}");
                    assert_eq!(computer.inbox.left().len(), 1, "{at}");
                    continue;
                }
                if what.ends_with("switch") {
                    assert_eq!(
                        page.next_beside("questions").await,
                        refused(3, "not_allowed")
                    );
                } else {
                    page.end().await;
                }
                assert_eq!(computer.inbox.item(ASKED), before, "{at}");
                assert!(computer.inbox.left().is_empty(), "{at}");
            }
        }
    }

    /// AC-9: the switch goes off while the decision is on its way through the computer: after it
    /// was taken from the queue, and before it is written down.
    #[tokio::test]
    async fn ac_9_a_decision_under_way_ends_with_the_switch() {
        for goes in ["switch", "stream"] {
            let computer = computer("draft");
            let (mut page, rev) = computer.reads().await;
            let before = computer.inbox.item(ASKED);
            let (go_on, holds) = std::sync::mpsc::channel();
            *computer.service.decides.lock().unwrap() = Some(holds);
            page.say(&press(3, &rev, "send", None));
            wait_for("it is being decided", || {
                computer.service.decides.lock().unwrap().is_none()
            })
            .await;
            if goes == "switch" {
                computer.home.access.end(Switch::Questions, None).unwrap();
                go_on.send(()).unwrap();
                assert_eq!(page.until("error").await, refused(3, "not_allowed"));
            } else {
                // AC-8: the connection breaks before anything was written down.
                drop(page.tx.take());
                page.end().await;
                go_on.send(()).unwrap();
                wait_for("it was asked", || {
                    computer
                        .service
                        .calls()
                        .iter()
                        .any(|c| c.starts_with("decided"))
                })
                .await;
            }
            assert_eq!(computer.inbox.item(ASKED), before, "{goes}");
            assert!(computer.inbox.left().is_empty(), "{goes}");
        }
    }

    /// AC-8: a cut right after a press leads to one decision or none, and one after it was
    /// carried out does not undo it. A page that comes back sees how it stands.
    #[tokio::test]
    async fn ac_8_a_cut_leads_to_one_decision_or_none() {
        for hears in [false, true] {
            let computer = computer("draft");
            let (mut page, rev) = computer.reads().await;
            page.say(&press(3, &rev, "send", None));
            if hears {
                assert_eq!(page.until("ok").await, ok(3));
            }
            drop(page.tx.take());
            page.end().await;
            wait_for("what was under way is over", || {
                let calls = computer.service.calls();
                let count = |word: &str| calls.iter().filter(|c| c.starts_with(word)).count();
                count("decides") == count("decided")
            })
            .await;
            let (mut back, rev) = computer.reads().await;
            let item = computer.inbox.item(ASKED);
            let left = computer.inbox.left().len();
            assert_eq!((item.decided.len(), left), (left, left), "{item:?}");
            assert!(left <= 1 && (left == 1 || !hears), "{item:?}");
            assert_eq!(rev, json!(item.rev));
            let again = answer(&mut back, &press(3, &rev, "send", None)).await;
            let after = computer.inbox.left().len();
            assert_eq!(left + after, 1, "{again}");
        }
    }

    /// AC-7: the first one counts; the other hears that it came too late, and reads who decided.
    #[tokio::test]
    async fn ac_7_two_browsers_decide_and_the_second_reads_who_was_first() {
        let computer = computer("draft");
        let (mut one, rev) = computer.reads().await;
        let (mut other, same) = computer.reads().await;
        assert_eq!(rev, same);
        assert_eq!(answer(&mut one, &press(3, &rev, "send", None)).await, ok(3));
        let late = answer(&mut other, &press(3, &rev, "discard", None)).await;
        assert_eq!(late["reason"], "changed", "{late}");
        let seen = loop {
            let seen = other.until("questions").await["items"][0].clone();
            if seen["status"] != "draft" {
                break seen;
            }
        };
        assert_eq!(seen["decided_by"]["browser"], "Chrome", "{seen}");
        assert_eq!(computer.inbox.left().len(), 1);
    }

    /// AC-7: nobody says yes to a text that their page did not get: neither one that changed
    /// since, nor one that was never opened, whatever number the page names.
    #[tokio::test]
    async fn ac_7_only_a_text_that_was_opened_is_approved() {
        let computer = computer("draft");
        let mut page = computer.page().await;
        let listed = page.questions["items"][0]["rev"].clone();
        for text in [None, Some("Port 8080")] {
            let id = if text.is_none() { 2 } else { 3 };
            let said = answer(&mut page, &press(id, &listed, "send", text)).await;
            assert_eq!(said, refused(id, "changed"));
        }
        let rev = opens(&mut page, 4).await;
        computer.inbox.drafts(ASKED, "gizli-taslak: port 5174");
        let newer = loop {
            let newer = page.until("questions").await["items"][0]["rev"].clone();
            if newer != rev {
                break newer;
            }
        };
        for (id, named) in [(5, &rev), (6, &newer)] {
            let said = answer(&mut page, &press(id, named, "send", None)).await;
            assert_eq!(said, refused(id, "changed"), "{named}");
        }
        assert!(computer.inbox.left().is_empty());
        assert_eq!(opens(&mut page, 7).await, newer);
        assert_eq!(
            answer(&mut page, &press(8, &newer, "send", None)).await,
            ok(8)
        );
        assert_eq!(computer.inbox.left(), ["gizli-taslak: port 5174"]);
    }

    /// AC-9, and "The share ended" of section 4.4: with the word that this computer's own
    /// surfaces get, also where those read it from the question.
    #[tokio::test]
    async fn ac_9_a_share_that_ended_stops_the_next_decision() {
        for (status, decision, reason) in [
            ("draft", "send", "revoked"),
            ("delivered", "accept", "revoked"),
        ] {
            let computer = computer(status);
            let (mut page, rev) = computer.reads().await;
            computer.inbox.loses_its_share();
            let said = answer(&mut page, &press(3, &rev, decision, None)).await;
            assert_eq!(said, refused(3, reason), "{status}");
            let item = computer.inbox.item(ASKED);
            assert_eq!((&*item.status, item.decided.len()), ("revoked", 0));
            // The page still shows it as it was; the word stays the same.
            let said = answer(&mut page, &press(4, &rev, decision, None)).await;
            assert_eq!(said, refused(4, reason), "{status}, once more");
            assert_eq!(computer.inbox.left(), ["revoked"], "only its end is told");
        }
        // And one that its asker took back.
        let computer = computer("delivered");
        let (mut page, rev) = computer.reads().await;
        computer.inbox.becomes(ASKED, "cancelled");
        let said = answer(&mut page, &press(3, &rev, "decline", None)).await;
        assert_eq!(said, refused(3, "already_ended"));
    }

    /// AC-6: with something missing that an owner must see, nobody says yes; no is always there.
    #[tokio::test]
    async fn ac_6_an_incomplete_question_is_neither_accepted_nor_sent() {
        for missing in ["from", "from_device", "alias", "expires_ms"] {
            for (decision, text) in [("accept", None), ("send", Some("Port 8080"))] {
                let computer = computer("delivered");
                computer.inbox.lacks(ASKED, missing);
                let (mut page, rev) = computer.reads().await;
                let said = answer(&mut page, &press(3, &rev, decision, text)).await;
                assert_eq!(said, refused(3, "not_allowed"), "{missing}, {decision}");
                assert!(computer.inbox.left().is_empty());
                let said = answer(&mut page, &press(4, &rev, "decline", None)).await;
                assert_eq!(said, ok(4), "{missing}");
            }
        }
    }

    /// What makes no sense is refused and not read as something else.
    #[tokio::test]
    async fn an_odd_press_decides_nothing() {
        let computer = computer("draft");
        let (mut page, rev) = computer.reads().await;
        for (id, decision, text) in [
            (3, "send", Some("")),
            (4, "send", Some(" \n\u{200b}")),
            (5, "accept", Some("yes")),
            (6, "discard", Some("no")),
        ] {
            let said = answer(&mut page, &press(id, &rev, decision, text)).await;
            let odd = json!({"type": "error", "code": "invalid_request", "id": id});
            assert_eq!(said, odd);
        }
        let mut unknown = press(7, &rev, "decline", None);
        unknown["request_id"] = json!("req_000000000000000000000000");
        let said = answer(&mut page, &unknown).await;
        assert_eq!(said, json!({"type": "error", "code": "not_found", "id": 7}));
        assert_eq!(computer.inbox.item(ASKED).decided, []);
        assert!(computer.inbox.left().is_empty());
    }

    /// AC-11, B-5: the longest text that still fits in a message leaves whole.
    #[tokio::test]
    async fn ac_11_a_text_as_long_as_a_message_allows_is_sent_whole() {
        for over in [0, 1] {
            let computer = computer("draft");
            let (mut page, rev) = computer.reads().await;
            let room = MAX_CONTROL_UP - press(3, &rev, "send", Some("")).to_string().len();
            let text = "x".repeat(room + over);
            page.say(&press(3, &rev, "send", Some(&text)));
            if over == 0 {
                assert_eq!(page.next_beside("questions").await, ok(3));
                assert_eq!(computer.inbox.left(), [text]);
            } else {
                assert_eq!(page.end().await.1, Some(CloseCode::Invalid));
                assert!(computer.inbox.left().is_empty());
            }
        }
    }

    /// A-2: only what was decided while no window of this computer was open.
    #[tokio::test]
    async fn ac_10_news_of_a_browsers_decisions_is_told_once() {
        let computer = computer("draft");
        let (mut page, rev) = computer.reads().await;
        let window = computer.home.windows.open();
        assert_eq!(
            answer(&mut page, &press(3, &rev, "send", None)).await,
            ok(3)
        );
        assert_eq!(computer.inbox.c.browser_news(), [""; 0]);
        drop(window);

        computer.inbox.has(ASKED, "draft", DRAFT);
        let rev = opens(&mut page, 4).await;
        assert_eq!(
            answer(&mut page, &press(5, &rev, "discard", None)).await,
            ok(5)
        );
        // Neither the next start of the service nor another account loses or gets it.
        assert_eq!(computer.inbox.restarted().browser_news(), [ASKED]);
        computer.inbox.turns_to("deniz");
        assert_eq!(computer.inbox.c.browser_news(), [""; 0]);
        computer.inbox.turns_back();
        assert_eq!(computer.inbox.c.browser_news(), [ASKED]);
        assert_eq!(computer.inbox.c.browser_news(), [""; 0]);
        assert_eq!(computer.inbox.restarted().browser_news(), [""; 0]);
    }

    /// WR-SEC-07, with everything logged that can be: neither a question nor an answer.
    #[tokio::test]
    async fn wr_sec_07_no_log_has_the_text() {
        let lines = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&lines);
        let logger = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(move || Lines(Arc::clone(&sink)))
            .finish();
        // For every thread: a decision is carried out on one of its own.
        let _ = tracing::subscriber::set_global_default(logger);
        let computer = computer("draft");
        let (mut page, rev) = computer.reads().await;
        let own = "gizli-yanit: port 8080";
        answer(&mut page, &press(3, &json!(99), "send", Some(own))).await;
        assert_eq!(
            answer(&mut page, &press(4, &rev, "send", Some(own))).await,
            ok(4)
        );
        page.say(&json!({"type": "bye"}));
        page.end().await;
        assert_eq!(computer.inbox.left(), [own]);
        let log = String::from_utf8(lines.lock().unwrap().clone()).unwrap();
        assert!(log.contains("remote stream closed"), "the log works: {log}");
        assert!(!log.contains("gizli"), "{log}");
        let op = Op::Decide(Press {
            account: "acc_1".into(),
            request_id: ASKED.into(),
            rev: 1,
            choice: Choice::Send(Some(own.into())),
        });
        assert!(!format!("{op:?}").contains("gizli"), "{op:?}");
    }
}
