//! The local contract spoken directly over the pipe, as any program on this computer can: the
//! service decides, whichever surface asks, or none (WR-ARC-02, OQ-19).
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::path::Path;
use std::time::Duration;

use support::*;
use weavr_cli::ipc::{self, Asker, Connection, Request, Response};
use weavr_cli::paths::StatePaths;

async fn connected(home: &Path) -> Connection {
    ipc::connect(&StatePaths::at(home)).await.unwrap()
}

fn code(reply: &Response) -> &str {
    match reply {
        Response::Error { code } => code,
        other => panic!("not refused: {other:?}"),
    }
}

/// Every request that changes the account, a device, a team or a share.
fn changes() -> Vec<Request> {
    let text = |t: &str| t.to_owned();
    let (team, member) = (|| text("team_1"), || text("acc_1"));
    vec![
        Request::LoginStart {
            server: text("http://127.0.0.1:9"),
            name: text("pc"),
            dev: None,
            replace_removed: true,
        },
        Request::LoginWait { login: text("x") },
        Request::Logout,
        Request::DeviceRename {
            device: text("dev_1"),
            name: text("pc"),
        },
        Request::DeviceRemove {
            device: text("dev_1"),
        },
        Request::TeamCreate { name: text("Site") },
        Request::TeamUse { team: team() },
        Request::TeamJoin {
            invite: text("wvi_1"),
        },
        Request::TeamInvite {
            team: team(),
            login: None,
            expires_in_secs: None,
        },
        Request::TeamUninvite {
            team: team(),
            invite: text("inv_1"),
        },
        Request::TeamRole {
            team: team(),
            member: member(),
            role: text("admin"),
        },
        Request::TeamRemove {
            team: team(),
            member: member(),
        },
        Request::TeamLeave { team: team() },
        Request::TeamTransfer {
            team: team(),
            member: member(),
        },
        Request::TeamRename {
            team: team(),
            name: text("Shop"),
        },
        Request::TeamDelete {
            team: team(),
            confirm_name: text("Site"),
        },
        Request::RevokeSession {
            target: text("ses_1"),
        },
    ]
}

fn reads() -> Vec<Request> {
    let team = || "team_1".to_owned();
    vec![
        Request::AccountCheck,
        Request::Devices,
        Request::DeviceFind {
            device: "pc".into(),
        },
        Request::Teams,
        Request::TeamFind {
            team: None,
            member: None,
        },
        Request::TeamMembers { team: team() },
        Request::TeamInvites { team: team() },
        Request::TeamSessions,
        Request::Grants,
    ]
}

/// Not a test of its own: the test below runs it inside a session, where it speaks to the
/// service without any surface and writes down what it was told.
#[tokio::test]
#[ignore = "run inside a session by the test below"]
async fn speaks_from_inside_a_session() {
    let home = std::env::var_os("WEAVR_HOME").unwrap();
    let mut conn = connected(Path::new(&home)).await;
    let mut said = Vec::new();
    for request in changes().into_iter().chain(reads()) {
        said.push(code(&conn.call(request).await.unwrap()).to_owned());
    }
    let file = Path::new(&home).join("said.txt");
    std::fs::write(file.with_extension("part"), said.join("\n")).unwrap();
    std::fs::rename(file.with_extension("part"), file).unwrap();
}

#[test]
fn a_program_in_a_session_changes_nothing_over_the_pipe() {
    let home = TestHome::new();
    let this = std::env::current_exe().unwrap();
    let inside = [
        "session",
        "start",
        "--",
        this.to_str().unwrap(),
        "speaks_from_inside_a_session",
        "--exact",
        "--ignored",
    ];
    ok(&home, &inside);
    let file = home.path().join("said.txt");
    assert!(wait_until(Duration::from_secs(60), || file.exists()));
    let said = std::fs::read_to_string(&file).unwrap();
    let mut said = said.lines();
    for request in changes() {
        assert_eq!(said.next(), Some("refused_from_session"), "{request:?}");
    }
    // Reading stays open; here there is only nothing to read.
    for request in reads() {
        assert_eq!(said.next(), Some("not_logged_in"), "{request:?}");
    }
}

#[tokio::test]
async fn without_an_account_every_request_says_so_and_nothing_is_written() {
    let home = TestHome::new();
    ok(&home, &["sessions"]);
    let mut conn = connected(home.path()).await;
    for request in changes().into_iter().chain(reads()) {
        let expected = match &request {
            // The relay named there does not answer; no login waits.
            Request::LoginStart { .. } => continue,
            Request::LoginWait { .. } => "login_expired",
            _ => "not_logged_in",
        };
        let asked = format!("{request:?}");
        let reply = conn.call(request).await.unwrap();
        assert_eq!(code(&reply), expected, "{asked}");
    }
    assert!(!home.path().join("account.json").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_login_over_the_pipe_never_shows_the_credential() {
    let Some(server) = test_relay().await else {
        return;
    };
    let home = TestHome::new();
    ok(&home, &["sessions"]);
    let mut conn = connected(home.path()).await;
    let start = || Request::LoginStart {
        server: server.clone(),
        name: "Masaustu".into(),
        dev: Some("elif".into()),
        replace_removed: false,
    };
    let mut told = Vec::new();
    let started = conn.call(start()).await.unwrap();
    told.push(format!("{started:?}"));
    let Response::LoginStarted { login, .. } = started else {
        panic!("{started:?}");
    };
    let account = loop {
        let wait = Request::LoginWait {
            login: login.clone(),
        };
        let reply = conn.call(wait).await.unwrap();
        told.push(format!("{reply:?}"));
        match reply {
            Response::LoggedIn { account } => break account,
            Response::LoginWaiting { again_in_ms } => {
                tokio::time::sleep(Duration::from_millis(again_in_ms)).await;
            }
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(
        (account.login.as_str(), account.device_name.as_str()),
        ("elif", "Masaustu")
    );
    let stored = std::fs::read_to_string(home.path().join("credential.test")).unwrap();
    assert!(!stored.is_empty());
    assert!(told.iter().all(|t| !t.contains(&stored)));

    // A login that is over is over, and one that works is not replaced.
    let again = conn.call(Request::LoginWait { login }).await.unwrap();
    assert_eq!(code(&again), "login_expired");
    let again = conn.call(start()).await.unwrap();
    assert_eq!(code(&again), "already_logged_in");

    // Without the credential the account is said to need a new login, and gets one.
    std::fs::remove_file(home.path().join("credential.test")).unwrap();
    let reply = conn.call(Request::Teams).await.unwrap();
    assert_eq!(code(&reply), "credential_missing");
    let started = conn.call(start()).await.unwrap();
    assert!(
        matches!(started, Response::LoginStarted { .. }),
        "{started:?}"
    );
    assert!(!home.path().join("account.json").exists());
}

/// Agents are asked through the service too, by whoever speaks to it.
#[tokio::test]
async fn an_agent_is_listed_and_asked_over_the_pipe() {
    let bin = tempfile::tempdir().unwrap();
    let fake = Path::new(env!("CARGO_BIN_EXE_weavr"))
        .with_file_name("examples")
        .join("fake_provider.exe");
    let claude = bin.path().join("claude.exe");
    std::fs::copy(fake, &claude).unwrap();
    let home = TestHome::new();
    let program = claude.display().to_string();
    let start = ["session", "start", "--name", "ajan", "--", &program];
    let mut command = home.command(&start);
    let started = command.env("WEAVR_PROVIDER_CLAUDE_CODE", &claude).output();
    assert!(started.unwrap().status.success());
    home.start_shell("kabuk", None);
    let mut conn = connected(home.path()).await;

    let mut agents = Vec::new();
    for _ in 0..50 {
        let reply = conn.call(Request::Agents).await.unwrap();
        let Response::Agents { agents: found } = reply else {
            panic!("{reply:?}");
        };
        agents = found;
        if !agents.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(agents.len(), 1, "the shell has none: {agents:?}");
    assert!(!agents[0].current);

    let ask = |target: &str| Request::AskAgent {
        target: target.into(),
        question: "Hangi port?".into(),
        asker: Asker::Owner,
        timeout_secs: 60,
    };
    let reply = conn.call(ask("ajan")).await.unwrap();
    let Response::Answered(answer) = reply else {
        panic!("{reply:?}");
    };
    assert_eq!(answer.text, "FAKE ANSWER: Hangi port?");
    assert_eq!(answer.agent.session.alias, "ajan");
    assert_eq!(code(&conn.call(ask("kabuk")).await.unwrap()), "no_agent");
    assert_eq!(conn.call(ask("yok")).await.unwrap(), Response::NotFound);

    let reply = conn.call(Request::SharesHere).await.unwrap();
    assert_eq!(reply, Response::Shares { shares: Vec::new() });
    let reply = conn.call(Request::AgentTools).await.unwrap();
    let Response::AgentTools { answering, .. } = reply else {
        panic!("{reply:?}");
    };
    let answering: Vec<&str> = answering.iter().map(|p| p.id()).collect();
    assert_eq!(answering, ["claude-code", "antigravity"]);
}
