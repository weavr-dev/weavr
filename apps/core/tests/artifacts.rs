//! `session-19`: what an agent published is copied before its file is gone, with a fake one and the
//! shapes of real records.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::io::Write;
use std::time::{Duration, Instant};

use serde_json::json;
use support::*;
use weavr_client::{ArtifactSettings, ArtifactView, Request, Response, StatePaths};

const ID: &str = "11111111-2222-4333-8444-555555555555";

async fn call(home: &TestHome, request: Request) -> Response {
    let paths = StatePaths::at(home.path());
    let mut conn = weavr_client::connect(&paths).await.unwrap();
    conn.call(request).await.unwrap()
}

async fn items(home: &TestHome, request: Request) -> Vec<ArtifactView> {
    match call(home, request).await {
        Response::Artifacts { items, .. } => items,
        other => panic!("{other:?}"),
    }
}

/// AC-6.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_can_still_be_read_when_the_agent_s_file_is_gone() {
    let claude = tempfile::tempdir().unwrap();
    let home = TestHome::new();
    let tool = home.path().join("claude.exe");
    std::fs::copy(fake_provider(), &tool).unwrap();
    let mut service = home.command(&["sessions"]);
    service.env("CLAUDE_CONFIG_DIR", claude.path());
    assert!(service.output().unwrap().status.success());
    let settings = ArtifactSettings {
        on: Some(true),
        ..ArtifactSettings::default()
    };
    assert_eq!(items(&home, Request::ArtifactsSet { settings }).await, []);

    let start = Request::StartSession {
        alias: Some("satış".into()),
        program: Some(tool.display().to_string()),
        args: Vec::new(),
        cwd: home.path().to_owned(),
        cols: 80,
        rows: 24,
    };
    let Response::Session { session } = call(&home, start).await else {
        panic!("no session");
    };
    let all = weavr_adapter::process_table().unwrap();
    let pid = all
        .iter()
        .find(|p| p.name == "claude.exe" && p.parent == home.daemon_pid());
    let pid = pid.expect("the tool runs").pid;
    let (sessions, folder) = (
        claude.path().join("sessions"),
        claude.path().join("projects/x"),
    );
    std::fs::create_dir_all(&sessions).unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    let note = json!({"pid": pid, "sessionId": ID, "startedAt": 1});
    std::fs::write(sessions.join(format!("{pid}.json")), note.to_string()).unwrap();
    let record = folder.join(format!("{ID}.jsonl"));
    std::fs::write(&record, "{}\n").unwrap();
    // The first look only notes how far the record is.
    tokio::time::sleep(Duration::from_secs(11)).await;

    let page = home.path().join("rapor.html");
    std::fs::write(&page, "<h1>Satış</h1>").unwrap();
    let call_line = json!({"message": {"content": [{"type": "tool_use", "id": "t1",
        "name": "Artifact", "input": {"file_path": page, "title": "Satış raporu"}}]}});
    let result = json!({"toolUseResult": {"url": "https://example.test/a1", "title": "Satış raporu"},
        "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "content": "ok"}]}});
    let mut record = std::fs::OpenOptions::new()
        .append(true)
        .open(record)
        .unwrap();
    writeln!(record, "{call_line}\n{result}").unwrap();

    let ends = Instant::now() + Duration::from_secs(30);
    let found = loop {
        let mut found = items(&home, Request::Artifacts).await;
        if let Some(found) = found.pop() {
            break found;
        }
        assert!(Instant::now() < ends, "nothing was kept");
        tokio::time::sleep(Duration::from_millis(300)).await;
    };
    std::fs::remove_file(page).unwrap();
    assert_eq!(
        (found.title.as_str(), found.alias.as_str()),
        ("Satış raporu", "satış")
    );
    assert_eq!(found.tool, "claude-code");
    let copy = std::fs::read_to_string(found.file.unwrap()).unwrap();
    assert_eq!(copy, "<h1>Satış</h1>");
    let shown = std::fs::read_to_string(found.page.unwrap()).unwrap();
    assert!(shown.contains("&lt;h1&gt;Satış"), "{shown}");

    let pin = |id: &str| Request::ArtifactPin {
        id: id.to_owned(),
        on: true,
    };
    assert!(items(&home, pin(&found.id)).await[0].pinned);
    let Response::Error { code } = call(&home, pin("0")).await else {
        panic!("it pinned nothing");
    };
    assert_eq!(code, "artifact_not_found");
    assert_eq!(items(&home, Request::ArtifactDelete { id: None }).await, []);
    drop(session);
    ok(&home, &["daemon", "stop", "--yes"]);
}
