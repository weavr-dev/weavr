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

/// U-3: Claude Code gets the status line, and what it is told there reaches the service. From
/// outside a session nobody can make something up.
#[tokio::test]
async fn what_claude_code_tells_its_status_line_is_known() {
    let tools = Tools::new();
    let claude = tools.bin.path().join("claude.exe");
    std::fs::copy(fake_provider(), &claude).unwrap();
    let told = tools.bin.path().join("told.json");
    std::fs::write(
        &told,
        r#"{"rate_limits":{"five_hour":{"used_percentage":20}}}"#,
    )
    .unwrap();
    let work = tools.bin.path().display().to_string();
    let start = |program: &str, args: &[&str]| Request::StartSession {
        alias: None,
        program: Some(program.to_owned()),
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        cwd: work.clone().into(),
        cols: 80,
        rows: 24,
    };
    let mut conn = connected(tools.home.path()).await;
    conn.call(start(&claude.display().to_string(), &[]))
        .await
        .unwrap();
    let file = tools.home.path().join("claude-status-line.json");
    let settings = std::fs::read_to_string(&file).unwrap();
    assert!(settings.contains("--status-line"), "{settings}");
    let known = tools.ask(UsageLook::Running).await;
    let claude = known.iter().find(|t| t.tool == "claude-code").unwrap();
    assert_eq!(claude.trouble.as_deref(), Some("not_yet"));

    let limits = vec![];
    let outside = conn.call(Request::UsageTold { limits }).await.unwrap();
    assert!(
        matches!(outside, Response::Error { ref code } if code == "not_in_session"),
        "{outside:?}"
    );

    let line = tools.bin.path().join("line.cmd");
    let core = CORE;
    std::fs::write(
        &line,
        format!("@\"{core}\" --status-line < \"{}\"\r\n", told.display()),
    )
    .unwrap();
    conn.call(start(
        "cmd.exe",
        &["/d", "/k", "call", &line.display().to_string()],
    ))
    .await
    .unwrap();
    let ends = Instant::now() + Duration::from_secs(15);
    loop {
        let known = tools.ask(UsageLook::Known).await;
        let claude = known.iter().find(|t| t.tool == "claude-code");
        if claude.is_some_and(|t| t.limits.first().is_some_and(|l| l.used_percent == 20)) {
            break;
        }
        assert!(Instant::now() < ends, "{known:?}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// `adapter-19` AC-3.
#[tokio::test]
async fn the_versions_of_the_tools_on_this_computer() {
    let tools = Tools::new();
    let mut conn = connected(tools.home.path()).await;
    let Response::ToolVersions { tools: all } = conn.call(Request::ToolVersions).await.unwrap()
    else {
        panic!()
    };
    let of = |id: &str| all.iter().find(|t| t.tool == id).unwrap();
    assert_eq!(of("antigravity").version.as_deref(), Some("1.5.30"));
    assert_eq!(of("codex").version, None, "it does not say one in time");
    let [program, word] = &of("codex").update[..] else {
        panic!("{all:?}")
    };
    assert!(program.ends_with("codex.exe") && word == "update");
}
