//! `weavr agents` and `weavr ask` with a fake provider program (adapter-1). No model runs:
//! the real providers are tested on request in weavr-adapter's `real_providers` tests.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::path::{Path, PathBuf};
use std::time::Duration;

use support::*;

/// The fake provider, built by `cargo test` as an example of this package.
fn fake_provider() -> PathBuf {
    let exe = Path::new(env!("CARGO_BIN_EXE_weavr"))
        .with_file_name("examples")
        .join("fake_provider.exe");
    assert!(
        exe.exists(),
        "build it with `cargo test -p weavr-cli` (examples): {}",
        exe.display()
    );
    exe
}

/// A copy of the fake provider under a provider's program name.
fn provider_named(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::copy(fake_provider(), &path).unwrap();
    path
}

fn agents_json(home: &TestHome) -> Vec<serde_json::Value> {
    let out = home.weavr(&["agents", "--json"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

fn start_agent(home: &TestHome, alias: &str, program: &Path, args: &[&str]) {
    let program = program.display().to_string();
    let mut command = vec!["session", "start", "--name", alias, "--", program.as_str()];
    command.extend_from_slice(args);
    let out = home.weavr(&command);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(
        wait_until(Duration::from_secs(15), || agents_json(home)
            .iter()
            .any(|a| a["alias"] == alias)),
        "agent {alias} never showed up: {:?}",
        agents_json(home)
    );
}

#[test]
fn agents_lists_the_provider_running_in_a_session() {
    let home = TestHome::new();
    let bin = tempfile::tempdir().unwrap();
    start_agent(
        &home,
        "ajan",
        &provider_named(bin.path(), "claude.exe"),
        &["--resume", "conv-42"],
    );
    let agents = agents_json(&home);
    let agent = agents.iter().find(|a| a["alias"] == "ajan").unwrap();
    assert_eq!(agent["provider"], "claude-code");
    assert_eq!(agent["conversation"], "conv-42");
    let human = home.weavr(&["agents"]);
    assert!(
        text(&human.stdout).contains("ajan"),
        "{}",
        text(&human.stdout)
    );
}

#[test]
fn ask_answers_through_the_provider_read_only() {
    let home = TestHome::new();
    let bin = tempfile::tempdir().unwrap();
    let claude = provider_named(bin.path(), "claude.exe");
    start_agent(&home, "ajan", &claude, &["--resume", "conv-42"]);
    let log = bin.path().join("calls.log");
    let out = home
        .command(&["ask", "ajan", "Hangi alanlar zorunlu?"])
        .env("WEAVR_PROVIDER_CLAUDE_CODE", &claude)
        .env("FAKE_PROVIDER_LOG", &log)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).contains("FAKE ANSWER: Hangi alanlar zorunlu?"),
        "{}",
        text(&out.stdout)
    );
    let calls = std::fs::read_to_string(&log).unwrap();
    let asked = calls.split('\u{1e}').find(|l| l.starts_with("-p")).unwrap();
    for expected in [
        "--resume\u{1f}conv-42\u{1f}--fork-session",
        "--permission-mode\u{1f}plan",
        "--tools\u{1f}Read,Grep,Glob",
    ] {
        assert!(
            asked.contains(expected),
            "missing {expected:?} in {asked:?}"
        );
    }
    let json = home
        .command(&["ask", "ajan", "Ikinci soru", "--json"])
        .env("WEAVR_PROVIDER_CLAUDE_CODE", &claude)
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(json["source"], "live_session");
    assert_eq!(json["provider"], "claude-code");
    assert_eq!(json["answer"], "FAKE ANSWER: Ikinci soru");
}

#[test]
fn an_unverified_provider_is_refused_with_its_reason() {
    let home = TestHome::new();
    let bin = tempfile::tempdir().unwrap();
    let opencode = provider_named(bin.path(), "opencode.exe");
    start_agent(&home, "oc", &opencode, &[]);
    let log = bin.path().join("calls.log");
    let out = home
        .command(&["ask", "oc", "Soru?"])
        .env("WEAVR_PROVIDER_OPENCODE", &opencode)
        .env("FAKE_PROVIDER_LOG", &log)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(3), "{}", text(&out.stderr));
    assert!(
        text(&out.stderr).contains("not been verified"),
        "{}",
        text(&out.stderr)
    );
    let asked = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !asked.split('\u{1e}').any(|l| l.starts_with("run")),
        "nothing was sent to the provider"
    );
    let features = home.weavr(&["agents", "features", "oc", "--json"]);
    let features: serde_json::Value = serde_json::from_slice(&features.stdout).unwrap();
    assert_eq!(features["read_only"], "unverified");
}

#[test]
fn a_session_without_an_agent_is_said_so() {
    let home = TestHome::new();
    assert!(
        home.weavr(&["session", "start", "--name", "kabuk"])
            .status
            .success()
    );
    let out = home.weavr(&["ask", "kabuk", "Soru?"]);
    assert_eq!(out.status.code(), Some(4), "{}", text(&out.stderr));
    assert!(
        text(&out.stderr).contains("No supported agent"),
        "{}",
        text(&out.stderr)
    );
}
