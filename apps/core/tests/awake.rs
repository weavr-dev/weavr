//! `session-17`: the computer stays awake while an agent works, with a fake one and the real system.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::time::{Duration, Instant};

use support::*;
use weavr_client::{Request, Response, StatePaths};

async fn call(home: &TestHome, request: Request) -> Response {
    let paths = StatePaths::at(home.path());
    let mut conn = weavr_client::connect(&paths).await.unwrap();
    conn.call(request).await.unwrap()
}

async fn until(what: &str, mut is_so: impl AsyncFnMut() -> bool) {
    let ends = Instant::now() + Duration::from_secs(50);
    while !is_so().await {
        assert!(Instant::now() < ends, "{what}");
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

/// AC-3.
#[tokio::test(flavor = "multi_thread")]
async fn it_is_held_awake_while_an_agent_works_and_let_go_afterwards() {
    let home = TestHome::new();
    let tool = home.path().join("claude.exe");
    std::fs::copy(fake_provider(), &tool).unwrap();
    assert!(home.weavr(&["sessions"]).status.success());
    let state = async || match call(&home, Request::Awake).await {
        Response::Awake { on, now, possible } => (on, now, possible),
        other => panic!("{other:?}"),
    };
    assert_eq!(state().await, (false, false, true));
    call(&home, Request::AwakeSet { on: true }).await;
    let start = Request::StartSession {
        alias: Some("api".into()),
        program: Some(tool.display().to_string()),
        args: ["--", "uzun iş [slow]"].map(str::to_owned).into(),
        cwd: home.path().to_owned(),
        cols: 80,
        rows: 24,
    };
    assert!(matches!(call(&home, start).await, Response::Session { .. }));
    until("held", async || state().await.1).await;
    let all = weavr_adapter::process_table().unwrap();
    let own = all.iter().filter(|p| p.parent == home.daemon_pid());
    let helpers = own.filter(|p| p.name.to_lowercase().contains("powershell"));
    assert_eq!(helpers.count(), 0, "no helper program");

    call(&home, Request::AwakeSet { on: false }).await;
    assert_eq!(state().await, (false, false, true));

    call(&home, Request::AwakeSet { on: true }).await;
    until("held again", async || state().await.1).await;
    // Long enough to be told no.
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(state().await, (true, true, true));
    ok(&home, &["daemon", "stop", "--yes"]);
}
