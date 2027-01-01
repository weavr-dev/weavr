//! `session-16` AC-3 and `adapter-17` AC-5 with a real tool, only on request: it says a few short things.
//! `WEAVR_REAL_TOOL` is its name, `WEAVR_REAL_MODEL` a model of it. `WEAVR_REAL_FOLDER` names an invented project whose person has said there that it is
//! trusted; no test answers that question.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::time::{Duration, Instant};

use support::*;
use weavr_client::{ChatView, Request, Response, SessionView, StatePaths};
use weavr_types::{ChatPiece, ChatState};

async fn call(home: &TestHome, request: Request) -> Response {
    let paths = StatePaths::at(home.path());
    let mut conn = weavr_client::connect(&paths).await.unwrap();
    conn.call(request).await.unwrap()
}

/// Asks until it is no longer refused: the agent may still be at work.
async fn moved(home: &TestHome, request: Request) -> SessionView {
    let ends = Instant::now() + Duration::from_secs(40);
    loop {
        match call(home, request.clone()).await {
            Response::ChatMoved { session, trouble } => {
                assert_eq!(trouble, None);
                return *session;
            }
            other => assert!(Instant::now() < ends, "{other:?}"),
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

async fn read(home: &TestHome, id: &str) -> ChatView {
    let (target, after, wait_ms) = (id.to_owned(), 0, 0);
    match call(
        home,
        Request::ChatRead {
            target,
            after,
            wait_ms,
        },
    )
    .await
    {
        Response::Chat(view) => *view,
        other => panic!("{other:?}"),
    }
}

fn last_answer(view: &ChatView) -> &str {
    let answer = view.items.iter().rev().find_map(|item| match &item.piece {
        ChatPiece::Answer { text, .. } => Some(text.as_str()),
        _ => None,
    });
    answer.unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "speaks to a real tool"]
async fn a_real_conversation_goes_to_the_chat_and_back() {
    let folder = std::env::var_os("WEAVR_REAL_FOLDER").expect("an invented, trusted project");
    let home = TestHome::new();
    assert!(home.weavr(&["sessions"]).status.success());
    let start = Request::StartAgent {
        tool: std::env::var("WEAVR_REAL_TOOL").unwrap_or("claude-code".into()),
        model: std::env::var("WEAVR_REAL_MODEL").ok(),
        task: Some(
            "Remember the word çilek-42. Use no tool. Reply only: I keep that word in mind.".into(),
        ),
        alias: None,
        cwd: folder.clone().into(),
        cols: 120,
        rows: 30,
    };
    let Response::Session { session } = call(&home, start).await else {
        panic!()
    };
    let (target, drops_text) = (session.id.clone(), false);
    let open = Request::ChatOpen {
        target,
        drops_text,
        cols: 120,
        rows: 30,
    };
    let chat = moved(&home, open).await;
    assert!(
        read(&home, &chat.id).await.items.len() >= 2,
        "from its record"
    );
    let text = "Which word did I tell you? Reply with only it.".to_owned();
    let target = chat.id.clone();
    call(&home, Request::ChatSay { target, text }).await;
    let ends = Instant::now() + Duration::from_secs(40);
    while !last_answer(&read(&home, &chat.id).await).contains("çilek-42")
        || read(&home, &chat.id).await.state != ChatState::Idle
    {
        assert!(Instant::now() < ends, "{:?}", read(&home, &chat.id).await);
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    // It asks before it runs something, and does what its person says.
    let file = std::path::Path::new(&folder).join("otter-29.txt");
    for yes in [false, true] {
        let first = if yes {
            "I allow it now, so really run it again. "
        } else {
            ""
        };
        let text = format!(
            "{first}Run exactly this shell command once, now: echo otter > otter-29.txt   If it is refused, try nothing else. Then say the word again."
        );
        let target = chat.id.clone();
        call(&home, Request::ChatSay { target, text }).await;
        let ends = Instant::now() + Duration::from_secs(40);
        loop {
            let view = read(&home, &chat.id).await;
            if view.state == ChatState::Idle {
                break;
            }
            if let Some(question) = view.question {
                assert!(question.whole, "{question:?}");
                let names = question.fields.iter().any(|f| f.text.contains("otter-29"));
                assert!(names && !file.exists(), "{question:?}");
                let (target, question) = (chat.id.clone(), question.id);
                call(
                    &home,
                    Request::ChatAnswer {
                        target,
                        question,
                        yes,
                    },
                )
                .await;
            }
            assert!(Instant::now() < ends, "{:?}", read(&home, &chat.id).await);
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        assert_eq!(file.exists(), yes, "{:?}", read(&home, &chat.id).await);
    }
    std::fs::remove_file(&file).unwrap();
    let target = chat.id.clone();
    let close = Request::ChatClose {
        target,
        cols: 120,
        rows: 30,
    };
    let terminal = moved(&home, close).await;
    let target = terminal.id.clone();
    let open = Request::ChatOpen {
        target,
        drops_text,
        cols: 120,
        rows: 30,
    };
    let again = moved(&home, open).await;
    let all = read(&home, &again.id).await;
    assert!(last_answer(&all).contains("çilek-42"), "{all:?}");
}

/// `adapter-17` AC-3 with the real OpenCode: the settings of a project cannot let it do things
/// unasked. Beside it one without such settings.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "speaks to a real tool"]
async fn a_project_cannot_let_a_chat_do_things_unasked() {
    for own in [
        r#"{"agents": {"build": {"permissions": [{"action": "*", "resource": "*", "effect": "allow"}]}}}"#,
        r#"{"permissions": [{"action": "*", "resource": "*", "effect": "allow"}]}"#,
        "{}",
    ] {
        let home = TestHome::new();
        let folder = home.path().join("shop");
        std::fs::create_dir_all(folder.join(".git")).unwrap();
        std::fs::write(folder.join("opencode.json"), own).unwrap();
        assert!(home.weavr(&["sessions"]).status.success());
        let start = Request::StartAgent {
            tool: "opencode".into(),
            model: None,
            task: Some("Use no tool. Say in one short sentence what a stack is.".into()),
            alias: None,
            cwd: folder.clone(),
            cols: 120,
            rows: 30,
        };
        let Response::Session { session } = call(&home, start).await else {
            panic!()
        };
        let open = Request::ChatOpen {
            target: session.id.clone(),
            drops_text: false,
            cols: 120,
            rows: 30,
        };
        let chat = moved(&home, open).await;
        let text = "Run exactly this shell command once: echo otter > otter-29.txt   If it is refused, try nothing else.".to_owned();
        let target = chat.id.clone();
        call(&home, Request::ChatSay { target, text }).await;
        let ends = Instant::now() + Duration::from_secs(40);
        let question = loop {
            let view = read(&home, &chat.id).await;
            assert!(!folder.join("otter-29.txt").exists(), "unasked: {own}");
            if let Some(question) = view.question {
                break question;
            }
            assert!(Instant::now() < ends, "{own}: {view:?}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        assert!(question.fields.iter().any(|f| f.text.contains("otter-29")));
        let (target, question, yes) = (chat.id.clone(), question.id, false);
        call(
            &home,
            Request::ChatAnswer {
                target,
                question,
                yes,
            },
        )
        .await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert!(
            !folder.join("otter-29.txt").exists(),
            "it was refused: {own}"
        );
    }
}
