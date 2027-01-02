//! `adapter-21`: the records of a tool are counted once somebody turns it on, and only numbers of
//! them are seen anywhere.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::path::Path;
use std::time::Duration;

use serde_json::json;
use support::*;
use weavr_client::{Request, Response, StatePaths, TokenCounts};
use weavr_types::iso8601_utc;

async fn counts(home: &TestHome, request: Request) -> TokenCounts {
    let paths = StatePaths::at(home.path());
    let mut conn = weavr_client::connect(&paths).await.unwrap();
    match conn.call(request).await.unwrap() {
        Response::TokenCounts { all } => *all,
        other => panic!("{other:?}"),
    }
}

fn answer(id: &str) -> String {
    let usage = json!({"input_tokens": 2, "output_tokens": 10, "cache_read_input_tokens": 500});
    let message = json!({"id": id, "model": "opus", "usage": usage, "content": "MARKED"});
    let at = iso8601_utc(weavr_client::now_ms());
    format!(
        "{}\n",
        json!({"type": "assistant", "timestamp": at, "requestId": id, "message": message})
    )
}

fn has_mark(folder: &Path) -> bool {
    let files = std::fs::read_dir(folder).unwrap().flatten();
    files.filter(|f| f.path().is_file()).any(|f| {
        let text = std::fs::read(f.path()).unwrap_or_default();
        String::from_utf8_lossy(&text).contains("MARKED")
    })
}

/// AC-3, AC-4.
#[tokio::test(flavor = "multi_thread")]
async fn records_are_counted_once_they_may_be() {
    let claude = tempfile::tempdir().unwrap();
    let folder = claude.path().join("projects/MARKED-project");
    std::fs::create_dir_all(&folder).unwrap();
    let lines = [answer("m1"), answer("m1"), answer("m2")].concat();
    std::fs::write(folder.join("a.jsonl"), lines).unwrap();
    let home = TestHome::new();
    let tool = home.path().join("claude.exe");
    std::fs::copy(fake_provider(), &tool).unwrap();
    let mut service = home.command(&["sessions"]);
    service.env("CLAUDE_CONFIG_DIR", claude.path());
    service.env("WEAVR_PROVIDER_CLAUDE_CODE", &tool);
    assert!(service.output().unwrap().status.success());

    let before = counts(&home, Request::TokenCounts { days: 7 }).await;
    let row = |all: &TokenCounts| {
        let mut rows = all.entries.iter();
        rows.find(|one| one.id == "claude-code").unwrap().clone()
    };
    assert!(row(&before).tells && !row(&before).on && row(&before).days.is_empty());
    assert!(before.reading.is_none() && before.worked.is_none());

    let turn = |on| Request::CountTokens {
        entry: "claude-code".into(),
        on,
    };
    let mut all = counts(&home, turn(true)).await;
    for _ in 0..100 {
        if all.reading.is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        all = counts(&home, Request::TokenCounts { days: 7 }).await;
    }
    let one = row(&all);
    assert!(one.on && one.days.len() == 1, "{one:?}");
    let model = &one.days[0].models[0];
    assert_eq!((model.model.as_str(), model.tokens.output), ("opus", 20));
    assert_eq!((model.tokens.input, model.tokens.cache_read), (4, 1000));
    assert!(all.worked.is_some());
    assert!(!has_mark(home.path()), "only numbers are kept");

    let off = row(&counts(&home, turn(false)).await);
    assert!(!off.on && off.days.is_empty());
}
