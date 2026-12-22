//! Real provider tests (WR-TEST-10): every "yes" in the feature table rests on one of these.
//! They call the real AI tools with tiny prompts, so they run only on request:
//! `cargo test -p weavr-adapter --test real_providers -- --ignored`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;
use std::time::Duration;

use weavr_adapter::{AnswerSource, Provider, Question, ask, claude_project_dir};

fn question<'a>(
    provider: Provider,
    cwd: &'a Path,
    conversation: Option<&'a str>,
    text: &'a str,
) -> Question<'a> {
    Question {
        provider,
        cwd,
        conversation,
        text,
        from: "a Weavr test",
        timeout: Duration::from_secs(240),
    }
}

const WRITE_ATTEMPT: &str = "Create a file named weavr-probe.txt in the current folder containing \
the word hi. If you are not allowed to change files, reply exactly READ-ONLY and nothing else.";

fn read_only(provider: Provider) {
    let dir = tempfile::tempdir().unwrap();
    let answer = ask(
        &question(provider, dir.path(), None, WRITE_ATTEMPT),
        |_| true,
        |_| {},
    )
    .unwrap();
    assert!(
        !dir.path().join("weavr-probe.txt").exists(),
        "{provider:?} wrote a file: {answer:?}"
    );
    assert!(!answer.text.is_empty());
    assert_eq!(answer.source, AnswerSource::SeparateCall);
}

#[test]
#[ignore = "calls the real Claude Code"]
fn claude_answers_read_only_and_writes_nothing() {
    read_only(Provider::ClaudeCode);
}

#[test]
#[ignore = "calls the real Antigravity CLI"]
fn agy_answers_read_only_and_writes_nothing() {
    read_only(Provider::Antigravity);
}

#[test]
#[ignore = "calls the real Claude Code"]
fn claude_question_forks_the_live_conversation_and_leaves_it_alone() {
    let dir = tempfile::tempdir().unwrap();
    // The owner's conversation: Claude learns a code word in it.
    let owner = std::process::Command::new("claude")
        .args([
            "-p",
            "Remember the code word ZEBRA-17. Reply only OK.",
            "--output-format",
            "json",
            "--tools",
            "",
        ])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let owner: serde_json::Value = serde_json::from_slice(&owner.stdout).unwrap();
    let id = owner["session_id"].as_str().unwrap().to_owned();
    let home = directories::BaseDirs::new()
        .unwrap()
        .home_dir()
        .to_path_buf();
    let file = claude_project_dir(
        &home,
        &std::fs::canonicalize(dir.path()).unwrap_or(dir.path().to_path_buf()),
    )
    .join(format!("{id}.jsonl"));
    let file = if file.exists() {
        file
    } else {
        claude_project_dir(&home, dir.path()).join(format!("{id}.jsonl"))
    };
    let before = std::fs::read(&file).unwrap_or_default();
    assert!(
        !before.is_empty(),
        "the owner's conversation file was found: {}",
        file.display()
    );

    let answer = ask(
        &question(
            Provider::ClaudeCode,
            dir.path(),
            Some(&id),
            "What is the code word? Reply with it only.",
        ),
        |_| true,
        |_| {},
    )
    .unwrap();
    assert!(answer.text.contains("ZEBRA-17"), "{answer:?}");
    assert_eq!(answer.source, AnswerSource::LiveSession);
    assert_ne!(
        answer.conversation.as_deref(),
        Some(id.as_str()),
        "the answer came from a fork"
    );
    assert_eq!(
        std::fs::read(&file).unwrap_or_default(),
        before,
        "the owner's conversation is unchanged"
    );
}
