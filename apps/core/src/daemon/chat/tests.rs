#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use serde_json::json;

use super::*;

fn chat() -> Chat {
    Chat::new(
        speaks("claude-code").unwrap(),
        ("claude-code", "Claude Code"),
        Open {
            conversation: "c-1".into(),
            folder: "/shop".into(),
            model: None,
        },
        None,
        Vec::new(),
    )
}

fn id() -> SessionId {
    SessionId::parse(&format!("ses_{}", "a".repeat(32))).unwrap()
}

fn asks(id: &str, whole: bool) -> Heard {
    Heard::Asks(Asking {
        id: id.into(),
        step: "Bash".into(),
        fields: Vec::new(),
        whole,
        of: None,
        input: json!({"command": "ls"}),
        personal: false,
    })
}

fn view(chat: &Chat, after: u64) -> ChatView {
    chat.view(&id(), after, Duration::ZERO).unwrap()
}

/// `session-22`, S-3 to S-6: who may do all is told yes, but for what only its person knows; and
/// once it was stopped nobody says yes any more.
#[test]
fn yes_is_said_for_the_person_only_while_they_want_it() {
    let yes = |does: Does| match does {
        Does::Tell(words) => words.contains("\"allow\""),
        other => panic!("{other:?}"),
    };
    let chat = chat();
    chat.hear(asks("q0", true));
    // There is no process to be told.
    assert_eq!(chat.set_mode(ChatMode::All), Err("chat_over"));
    let now = view(&chat, 0);
    assert_eq!((now.mode, now.question), (ChatMode::All, None));
    assert!(yes(chat.hear(asks("q1", false))));
    // What the tool says of itself does not change it.
    chat.hear(Heard::Mode(ChatMode::Ask));
    assert_eq!(view(&chat, 0).mode, ChatMode::All);
    let Heard::Asks(mut which) = asks("q2", true) else {
        unreachable!()
    };
    which.personal = true;
    assert_eq!(chat.hear(Heard::Asks(which)), Does::Nothing);
    assert_eq!(view(&chat, 0).question.unwrap().id, "q2");

    chat.hear(Heard::More("Bir".into()));
    assert_eq!(chat.stop(), Err("chat_over"));
    let now = view(&chat, 0);
    assert!(now.stops && now.question.is_none(), "{now:?}");
    assert!(!yes(chat.hear(asks("q3", true))));
    chat.hear(Heard::Over(Some("error_during_execution".into())));
    let now = view(&chat, 0);
    assert_eq!((now.state, now.stops), (ChatState::Idle, false));
    let last = &now.items.last().unwrap().piece;
    assert!(matches!(last, ChatPiece::Answer { .. }), "{last:?}");
    assert_eq!(chat.stop(), Err("agent_rests"));
    assert_eq!(chat.set_mode(ChatMode::Ask), Err("chat_over"));
    assert_eq!(chat.hear(asks("q4", true)), Does::Nothing, "it asks again");
}

/// AC-2.
#[test]
fn a_terminal_moves_only_at_rest() {
    let idle = Some(Stage::Idle);
    assert_eq!(may_move(idle, Some(0), Input::Empty, false, true), Ok(()));
    let cases = [
        (
            Some(Stage::Working),
            Some(0),
            Input::Empty,
            true,
            "agent_works",
        ),
        (
            Some(Stage::Tool),
            Some(0),
            Input::Unseen,
            true,
            "agent_works",
        ),
        // The question whether the folder is trusted is one of these (C-8).
        (
            Some(Stage::Waiting),
            Some(0),
            Input::Unseen,
            false,
            "agent_asks",
        ),
        (None, Some(0), Input::Empty, true, "agent_unclear"),
        (idle, None, Input::Empty, true, "agent_unclear"),
        (idle, Some(0), Input::Unseen, true, "agent_unclear"),
        (idle, Some(1), Input::Empty, true, "agent_left_work"),
        (idle, Some(0), Input::Empty, false, "nothing_said"),
        (idle, Some(0), Input::Typed, true, "text_typed"),
    ];
    for (stage, left, input, said, why) in cases {
        assert_eq!(may_move(stage, left, input, false, said), Err(why));
    }
    assert_eq!(
        may_move(idle, Some(0), Input::Typed, true, true),
        Ok(()),
        "it may be dropped"
    );
    assert_eq!(
        may_move(idle, Some(0), Input::Typed, true, false),
        Err("nothing_said")
    );
}

#[test]
fn an_answer_grows_and_is_replaced_by_the_whole_one() {
    let chat = chat();
    let before = view(&chat, 0).revision;
    chat.hear(Heard::More("Ba".into()));
    chat.hear(Heard::More("kı".into()));
    let grown = view(&chat, before);
    let part = ChatPiece::Answer {
        text: "Bakı".into(),
        whole: false,
    };
    assert_eq!((grown.items.len(), &grown.items[0].piece), (1, &part));
    assert_eq!(grown.state, ChatState::Working);
    chat.hear(Heard::Answer("Bakıyorum.".into()));
    chat.hear(Heard::Step {
        id: "t".into(),
        name: "Read".into(),
        about: "a".into(),
    });
    chat.hear(Heard::StepDone {
        id: "t".into(),
        failed: false,
    });
    chat.hear(Heard::Over(None));
    let after = view(&chat, grown.revision);
    assert_eq!(
        after.items[0].number, grown.items[0].number,
        "the same piece"
    );
    assert_eq!(
        after.items[0].piece,
        ChatPiece::Answer {
            text: "Bakıyorum.".into(),
            whole: true
        }
    );
    assert!(matches!(
        after.items[1].piece,
        ChatPiece::Step {
            state: StepState::Done,
            ..
        }
    ));
    assert_eq!(after.state, ChatState::Idle);
    assert!(view(&chat, after.revision).items.is_empty(), "nothing new");
    assert_eq!(view(&chat, 9999).items.len(), 2, "of another chat: all");
}

/// AC-6: unanswered is a no, and a yes needs the whole question.
#[test]
fn a_question_is_answered_once_and_only_when_it_is_seen_whole() {
    let chat = chat();
    chat.hear(asks("q1", false));
    chat.hear(asks("q2", true));
    let shown = view(&chat, 0);
    assert_eq!(
        (shown.state, shown.question.unwrap().id),
        (ChatState::Asks, "q1".into())
    );
    assert_eq!(chat.answer("q1", true), Err("question_not_whole"));
    assert_eq!(chat.say("go on"), Err("agent_asks"));
    // There is no process to be told.
    assert_eq!(chat.answer("q1", false), Err("chat_over"));
    assert_eq!(chat.answer("q1", false), Err("question_gone"));
    assert_eq!(view(&chat, 0).question.unwrap().id, "q2");
    chat.hear(Heard::Withdrawn("q2".into()));
    assert_eq!(chat.answer("q2", true), Err("question_gone"));
    chat.hear(asks("q3", true));
    chat.hear(Heard::Over(Some("Limit".into())));
    let over = view(&chat, 0);
    assert!(over.question.is_none() && over.state == ChatState::Idle);
    assert_eq!(
        over.items.last().unwrap().piece,
        ChatPiece::Trouble {
            text: "Limit".into()
        }
    );
}

/// C-6.
#[test]
fn a_chat_that_does_not_say_that_it_asks_is_ended() {
    let chat = chat();
    let begins = |mode| Heard::Begins {
        conversation: "c-2".into(),
        mode,
    };
    assert_eq!(chat.hear(begins(Some(ChatMode::Plan))), Does::Nothing);
    assert_eq!(view(&chat, 0).mode, ChatMode::Plan);
    assert_eq!(chat.now().conversation, "c-2");
    assert_eq!(chat.hear(begins(None)), Does::End);
    assert!(
        matches!(chat.hear(Heard::Unknown("h".into())), Does::Tell(words) if words.contains("error"))
    );
}

/// Whatever was said, an answer fits one frame.
#[test]
fn a_long_chat_comes_in_parts() {
    let chat = chat();
    for n in 0..30 {
        chat.hear(Heard::Said(format!("{n}{}", "ş".repeat(MOST_TEXT + 5))));
    }
    let (mut after, mut seen, mut parts) = (0, Vec::new(), 0);
    loop {
        let part = view(&chat, after);
        assert!(serde_json::to_vec(&part).unwrap().len() < weavr_client::frame::MAX_PAYLOAD);
        seen.extend(part.items.iter().map(|i| i.number));
        (after, parts) = (part.revision, parts + 1);
        if !part.more {
            break;
        }
    }
    assert_eq!(seen, (0..30).collect::<Vec<u64>>());
    assert!(parts > 5);
    for _ in 0..MOST_PIECES {
        chat.hear(Heard::Said("x".into()));
    }
    assert_eq!(view(&chat, after).first, 30, "the oldest ones went");
}

/// `remote-7` AC-1: the newest come first, older ones page by page, and nothing is missed or told
/// twice. Each part fits what a stream takes.
#[test]
fn a_phone_gets_a_chat_page_by_page() {
    let chat = chat();
    for n in 0..120 {
        chat.hear(Heard::Said(format!(
            "{n}{}",
            "ş\n".repeat(weavr_protocol::remote::MAX_PIECE / 2)
        )));
    }
    let part = |look| {
        let (part, revision) = chat.part(&id(), look).unwrap();
        let long = serde_json::to_vec(&part).unwrap().len();
        assert!(long < weavr_protocol::remote::MAX_CONTROL_DOWN, "{long}");
        let numbers: Vec<_> = part.items.iter().map(|i| i.number).collect();
        (numbers, part.more, revision)
    };
    let (mut seen, mut more, revision) = part(ChatLook::Newest);
    assert_eq!(seen.last(), Some(&119));
    while more {
        let (mut older, goes_on, _) = part(ChatLook::Before(seen[0]));
        older.append(&mut seen);
        (seen, more) = (older, goes_on);
    }
    assert_eq!(seen, (0..120).collect::<Vec<u64>>());
    for n in 0..60 {
        chat.hear(Heard::Said(n.to_string()));
    }
    let (mut after, mut news) = (revision, Vec::new());
    while news.len() < 60 {
        let (numbers, _, now) = part(ChatLook::After(after, Duration::ZERO));
        assert!(now > after && numbers.len() <= MAX_PIECES);
        news.extend(numbers);
        after = now;
    }
    assert_eq!(news, (120..180).collect::<Vec<u64>>());
}

#[test]
fn news_wakes_whoever_waits() {
    let chat = Arc::new(chat());
    let after = view(&chat, 0).revision;
    let waits = Arc::clone(&chat);
    let began = Instant::now();
    let waiting = std::thread::spawn(move || waits.view(&id(), after, Duration::from_secs(10)));
    std::thread::sleep(Duration::from_millis(100));
    chat.hear(Heard::Said("merhaba".into()));
    assert_eq!(waiting.join().unwrap().unwrap().items.len(), 1);
    assert!(began.elapsed() < Duration::from_secs(5));
    chat.hears(None, |_| ());
    assert!(
        chat.view(&id(), 0, Duration::from_secs(10)).is_none(),
        "over"
    );
}

/// `adapter-17`: what a tool repeats of a conversation, and what it says later of a step.
#[test]
fn what_is_repeated_at_the_beginning_is_there_once_and_closed() {
    let chat = chat();
    for heard in [
        Heard::Said("one".into()),
        Heard::More("first".into()),
        Heard::Said("two".into()),
        Heard::More("second".into()),
        Heard::Over(None),
        Heard::Ready,
        Heard::Said("two".into()),
    ] {
        assert_eq!(chat.hear(heard), Does::Nothing);
    }
    let seen = view(&chat, 0);
    assert_eq!((seen.items.len(), seen.state), (4, ChatState::Idle));
    let open = |i: &ChatItem| matches!(i.piece, ChatPiece::Answer { whole: false, .. });
    assert!(!seen.items.iter().any(open), "{seen:?}");
    let step = |about: &str| Heard::Step {
        id: "s".into(),
        name: "shell".into(),
        about: about.into(),
    };
    chat.hear(step("shell"));
    chat.hear(step("ls"));
    let last = view(&chat, 0).items.pop().unwrap().piece;
    let state = StepState::Runs;
    let (name, about) = ("shell".into(), "ls".into());
    assert_eq!(last, ChatPiece::Step { name, about, state });
}

/// `adapter-17`, AC-4: the question only names the change.
#[test]
fn a_question_about_a_change_has_the_change_in_it() {
    let chat = chat();
    let asks = |id: &str| {
        Heard::Asks(Asking {
            id: id.into(),
            step: "fileChange".into(),
            fields: Vec::new(),
            whole: true,
            of: Some("f".into()),
            input: json!({}),
            personal: false,
        })
    };
    chat.hear(asks("q1"));
    let question = view(&chat, 0).question.unwrap();
    assert!(!question.whole, "nobody knows what it changes");
    chat.hear(Heard::Withdrawn("q1".into()));
    let fields = vec![weavr_types::ChatField {
        name: "diff".into(),
        text: "+x".into(),
    }];
    let (id, seen) = (
        "f".into(),
        Seen {
            fields,
            whole: true,
        },
    );
    chat.hear(Heard::Will { id, seen });
    chat.hear(asks("q2"));
    let question = view(&chat, 0).question.unwrap();
    assert!(question.whole && question.fields[0].text == "+x");
}
