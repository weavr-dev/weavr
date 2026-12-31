//! `session-16` AC-3 with the real Claude Code, only on request: it says three short things to a small
//! model. `WEAVR_REAL_FOLDER` names an invented project whose person has said there that it is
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
#[ignore = "speaks to the real Claude Code"]
async fn a_real_conversation_goes_to_the_chat_and_back() {
    let folder = std::env::var_os("WEAVR_REAL_FOLDER").expect("an invented, trusted project");
    let home = TestHome::new();
    assert!(home.weavr(&["sessions"]).status.success());
    let start = Request::StartAgent {
        tool: "claude-code".into(),
        model: Some("haiku".into()),
        task: Some("Remember the word çilek-42. Reply only: ok".into()),
        alias: None,
        cwd: folder.into(),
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
