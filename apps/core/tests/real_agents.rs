//! B2 acceptance with real tools (adapter-1 AC-5): one provider asks another through Weavr,
//! on one computer, without an account. Calls real models, so it runs only on request:
//! `cargo test -p weavr-core --test real_agents -- --ignored`.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::time::Duration;

use support::*;

#[test]
#[ignore = "calls real Claude Code and Antigravity"]
fn claude_asks_antigravity_through_weavr_mcp() {
    let home = TestHome::new();
    let out = home.weavr(&["session", "start", "--name", "agy-oturum", "--", "agy"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(
        wait_until(Duration::from_secs(20), || {
            let agents = home.weavr(&["agents", "--json"]);
            text(&agents.stdout).contains("antigravity")
        }),
        "the Antigravity session was never recognised"
    );

    let config = home.path().join("mcp.json");
    let server = serde_json::json!({"mcpServers": {"weavr": {
        "command": cli(),
        "args": ["mcp"],
        "env": {"WEAVR_HOME": home.path(), "WEAVR_LANG": "en"}
    }}});
    std::fs::write(&config, server.to_string()).unwrap();
    let asker = tempfile::tempdir().unwrap();
    let out = std::process::Command::new("claude")
        .args([
            "-p",
            "Use the ask_agent tool of the weavr MCP server to ask the session named agy-oturum this \
             question: What is 17 + 25? Reply with the number only. Then reply with exactly the answer \
             you received and nothing else.",
            "--mcp-config",
            &config.display().to_string(),
            "--strict-mcp-config",
            "--allowedTools",
            "mcp__weavr__ask_agent",
            "--output-format",
            "json",
            "--no-session-persistence",
        ])
        .current_dir(asker.path())
        .output()
        .unwrap();
    let result: serde_json::Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {} {}", text(&out.stdout), text(&out.stderr)));
    assert_eq!(result["is_error"], false, "{result}");
    assert!(
        result["result"].as_str().unwrap().contains("42"),
        "{result}"
    );
}

/// `adapter-14`: what Codex left running is listed until it ends, and a question could be typed in.
/// Codex asks whether it may trust a folder it does not know, which only its owner answers: name
/// one that it trusts already in `WEAVR_TRUSTED_FOLDER`. Nothing in it is changed.
#[test]
#[ignore = "calls the real Codex, in a folder it trusts"]
fn codexs_subagent_and_command_are_listed_until_they_end() {
    let folder = std::env::var("WEAVR_TRUSTED_FOLDER").unwrap();
    let codex = std::env::var("WEAVR_PROVIDER_CODEX").unwrap_or("codex".into());
    let home = TestHome::new();
    let task = "Start a sub-agent named one that runs the shell command `python -c \"import time; \
        time.sleep(30)\"` and then says done. Do not wait for it. Also start the shell command \
        `python -c \"import time; time.sleep(50)\"` so that it goes on in the background \
        (yield_time_ms 1). Then end your turn at once with the word OK. Change no file.";
    let start = ["session", "start", "--name", "cx", "--cwd", &folder, "--"];
    let out = home.weavr(&[&start[..], &[&codex, task]].concat());
    assert!(out.status.success(), "{}", text(&out.stderr));
    let seen = || {
        let agents = home.weavr(&["agents", "--json"]);
        let agents: serde_json::Value = serde_json::from_slice(&agents.stdout).unwrap();
        let agent = &agents[0];
        let work = agent["background"].as_array().cloned().unwrap_or_default();
        let work = work.iter().map(|w| format!("{} {}", w["kind"], w["name"]));
        let seen = (agent["state"].clone(), work.collect::<Vec<_>>());
        println!("{seen:?}");
        seen
    };
    let (one, shell) = (r#""subagent" "one""#, r#""shell" null"#);
    let until = |state: &str, work: &[&str]| {
        let reached = wait_until(Duration::from_secs(90), || {
            let (now, runs) = seen();
            now == state && runs == work
        });
        assert!(reached, "{state} {work:?}");
    };
    until("idle", &[one, shell]);
    let told = home.weavr(&["agents", "explain", "cx", "--json"]);
    let told: serde_json::Value = serde_json::from_slice(&told.stdout).unwrap();
    assert_eq!(told["input"], "empty", "{told}");
    until("idle", &[shell]);
    until("idle", &[]);
}
