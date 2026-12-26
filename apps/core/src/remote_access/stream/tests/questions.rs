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
    assert!(home.access.allow_approval(&id).unwrap());
    home
}

/// WR-SEC-13: not even that there is such a thing, whatever the file says.
#[cfg(not(feature = "answer-in-browser"))]
#[tokio::test]
async fn a_released_program_speaks_of_no_questions() {
    let home = switched_on();
    let service = asked_service();
    let mut page = join(&home, &service, known()).connect().await;
    assert!(!page.heard.contains("features"), "{}", page.heard);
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
            true => access.allow_approval(&id),
            false => access.end_approval(Some(&id)),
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
