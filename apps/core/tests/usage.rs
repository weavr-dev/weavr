//! How much of an account is used (`adapter-16`), with programs that only play the tools.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::time::{Duration, Instant};

use support::*;
use weavr_client::{Connection, Request, Response, StatePaths, ToolUsage, UsageLook};

async fn connected(home: &std::path::Path) -> Connection {
    weavr_client::connect(&StatePaths::at(home)).await.unwrap()
}

struct Tools {
    home: TestHome,
    bin: tempfile::TempDir,
}

impl Tools {
    fn new() -> Tools {
        let (home, bin) = (TestHome::new(), tempfile::tempdir().unwrap());
        let mut command = home.command(&["sessions"]);
        for (name, variable) in [
            ("codex.exe", "WEAVR_PROVIDER_CODEX"),
            ("agy.exe", "WEAVR_PROVIDER_ANTIGRAVITY"),
        ] {
            let path = bin.path().join(name);
            std::fs::copy(fake_provider(), &path).unwrap();
            command.env(variable, path);
        }
        assert!(command.output().unwrap().status.success());
        Tools { home, bin }
    }

    fn sign(&self, name: &str) {
        std::fs::write(self.bin.path().join(name), "").unwrap();
    }

    async fn ask(&self, look: UsageLook) -> Vec<ToolUsage> {
        let mut conn = connected(self.home.path()).await;
        match conn.call(Request::Usage { look }).await.unwrap() {
            Response::Usage { tools } => tools,
            other => panic!("{other:?}"),
        }
    }
}

/// AC-1 end to end, and AC-5.
#[tokio::test]
async fn the_tools_on_this_computer_say_it_and_no_log_does() {
    let tools = Tools::new();
    assert_eq!(tools.ask(UsageLook::Running).await, [], "no agent runs");
    let said = tools.ask(UsageLook::Installed).await;
    let names: Vec<&str> = said.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["Antigravity", "Codex"]);
    assert_eq!(said[0].limits[0].about.as_deref(), Some("MARKED-LIMIT"));
    assert_eq!(said[1].limits[0].used_percent, 86);
    assert!(
        said.iter()
            .all(|t| t.says && t.trouble.is_none() && t.read_at_ms.is_some())
    );
    let log = std::fs::read_to_string(tools.home.path().join("daemon.log")).unwrap();
    assert!(!log.contains("MARKED"), "{log}");
}

/// AC-5: nor does it have what a tool says against it.
#[tokio::test]
async fn a_tool_without_a_login_says_nothing() {
    let tools = Tools::new();
    tools.sign("silent");
    for tool in tools.ask(UsageLook::Installed).await {
        assert_eq!(tool.trouble.as_deref(), Some("refused"), "{tool:?}");
        assert!(tool.limits.is_empty() && tool.read_at_ms.is_none());
    }
    let log = std::fs::read_to_string(tools.home.path().join("daemon.log")).unwrap();
    assert!(!log.contains("MARKED"), "{log}");
}

/// AC-2: other requests are answered meanwhile, and nothing of it is left.
#[tokio::test(flavor = "multi_thread")]
async fn a_tool_that_hangs_disturbs_nobody() {
    let tools = Tools::new();
    tools.sign("hangs");
    let began = Instant::now();
    let other = async {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let mut conn = connected(tools.home.path()).await;
        conn.call(Request::ListSessions).await.unwrap();
        began.elapsed()
    };
    let (said, other) = tokio::join!(tools.ask(UsageLook::Installed), other);
    assert!(other < Duration::from_secs(10), "{other:?}");
    assert!(began.elapsed() < Duration::from_secs(28), "both at once");
    assert!(
        said.iter()
            .all(|t| t.trouble.as_deref() == Some("timed_out")),
        "{said:?}"
    );
    // Windows removes no program that runs.
    let gone = || std::fs::remove_file(tools.bin.path().join("codex.exe")).is_ok();
    assert!(wait_until(Duration::from_secs(5), gone));
}
