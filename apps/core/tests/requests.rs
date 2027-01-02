//! The local contract spoken directly over the pipe, as any program on this computer can: the
//! service decides, whichever surface asks, or none (WR-ARC-02, OQ-19).
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::path::Path;
use std::time::Duration;

use support::*;
use weavr_client::{
    self as ipc, Asker, Connection, RelayError, Request, Response, StatePaths, UsageLook,
};

async fn connected(home: &Path) -> Connection {
    ipc::connect(&StatePaths::at(home)).await.unwrap()
}

fn code(reply: &Response) -> &str {
    match reply {
        Response::Error { code } => code,
        other => panic!("not refused: {other:?}"),
    }
}

/// Every request that changes the account, a device, a team or a share, or lets a browser do more.
fn changes() -> Vec<Request> {
    let text = |t: &str| t.to_owned();
    let (team, member) = (|| text("team_1"), || text("acc_1"));
    vec![
        Request::LoginStart {
            server: text("http://127.0.0.1:9"),
            name: text("pc"),
            dev: None,
            replace_removed: true,
            change: true,
        },
        Request::LoginWait { login: text("x") },
        Request::Logout,
        // Which other accounts are here is a person's to know as well (`identity-3` AC-11).
        Request::Accounts,
        Request::AccountUse {
            account: text("0a1b2c3d4e5f0a1b2c3d4e5f"),
            end_live: true,
        },
        Request::AccountAdd {
            server: text("http://127.0.0.1:9"),
            name: text("pc"),
            dev: None,
        },
        Request::AccountRemove {
            account: text("0a1b2c3d4e5f0a1b2c3d4e5f"),
        },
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
            login: None,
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
        Request::RemoteApproval {
            on: true,
            browser: Some(text("rbr_1")),
        },
        Request::DecidedInBrowser,
        Request::ReloadAccount,
    ]
}

/// What changes the installed programs (`update-1` D-4), and how terminals start (`session-14` AC-7),
/// and who hears that a message was read (`conversation-12` 4.4), and what of an account is used
/// (`adapter-16` U-7), and everything about a chat (`session-16` C-7).
fn updates() -> Vec<Request> {
    vec![
        Request::UpdateNow,
        Request::UpdateAutomatic { on: false },
        Request::UpdateAutomatic { on: true },
        Request::HistoryBarSet { on: false },
        Request::HistoryBarSet { on: true },
        Request::ReadNotesSet { on: false },
        Request::ReadNotesSet { on: true },
        Request::ChatOpen {
            target: String::from("ses_1"),
            drops_text: true,
            begins: None,
            cols: 80,
            rows: 24,
        },
        Request::ChatClose {
            target: String::from("ses_1"),
            cols: 80,
            rows: 24,
        },
        Request::ChatRead {
            target: String::from("ses_1"),
            after: 0,
            wait_ms: 0,
        },
        Request::ChatSay {
            target: String::from("ses_1"),
            text: String::from("go on"),
        },
        Request::ChatAnswer {
            target: String::from("ses_1"),
            question: String::from("q1"),
            yes: true,
        },
        Request::ChatMode {
            target: String::from("ses_1"),
            mode: weavr_types::ChatMode::Edits,
        },
        Request::ChatStop {
            target: String::from("ses_1"),
        },
        Request::ChatOffers {
            target: String::from("ses_1"),
        },
        Request::ChatModel {
            target: String::from("ses_1"),
            model: String::from("opus"),
        },
        Request::Usage {
            look: UsageLook::Running,
        },
    ]
}

/// `count-1` AC-9: a program cannot allow the daily count, use up its question or name mods.
fn counted() -> Vec<Request> {
    vec![
        Request::CountAnswer {
            question: 1,
            yes: true,
        },
        Request::CountAsk,
        Request::CountApp {
            version: "1.0.24".into(),
            mods: vec!["weavr-dev/mod-to-do".into()],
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
    let refused = changes().into_iter().chain(updates()).chain(counted());
    for request in refused.chain(reads()) {
        said.push(code(&conn.call(request).await.unwrap()).to_owned());
    }
    // A no is anybody's.
    let no = Request::CountAnswer {
        question: 1,
        yes: false,
    };
    match conn.call(no).await.unwrap() {
        Response::Count(view) => said.push(view.off_because.unwrap()),
        other => panic!("{other:?}"),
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
    // Otherwise the daily count is off for all tests, and that is what it would name.
    let mut command = home.command(&inside);
    let out = command.env_remove("WEAVR_NO_COUNT").output().unwrap();
    assert!(out.status.success(), "{}", text(&out.stderr));
    let file = home.path().join("said.txt");
    assert!(wait_until(Duration::from_secs(60), || file.exists()));
    let said = std::fs::read_to_string(&file).unwrap();
    let mut said = said.lines();
    for request in changes().into_iter().chain(updates()).chain(counted()) {
        assert_eq!(said.next(), Some("refused_from_session"), "{request:?}");
    }
    // Reading stays open; here there is only nothing to read.
    for request in reads() {
        assert_eq!(said.next(), Some("not_logged_in"), "{request:?}");
    }
    assert_eq!(said.next(), Some("said_no"));
}

/// Not a test of its own: asks whether it counts as a person and writes down the answer.
#[tokio::test]
#[ignore = "run by the tests below"]
async fn asks_whether_it_is_a_person() {
    let home = std::env::var_os("WEAVR_HOME").unwrap();
    let home = Path::new(&home);
    let reply = connected(home).await.call(Request::PersonCheck).await;
    std::fs::write(home.join("said.part"), format!("{:?}", reply.unwrap())).unwrap();
    std::fs::rename(home.join("said.part"), home.join("said.txt")).unwrap();
}

/// What a session starts carries its mark wherever it ends up: the mark alone is enough.
#[test]
fn the_mark_of_a_session_counts_outside_its_processes_too() {
    let home = TestHome::new();
    ok(&home, &["sessions"]);
    let ran = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["asks_whether_it_is_a_person", "--exact", "--ignored"])
        .env("WEAVR_HOME", home.path())
        .env("WEAVR_IN_SESSION", "1")
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(ran.success());
    let said = std::fs::read_to_string(home.path().join("said.txt")).unwrap();
    assert!(said.contains("refused_from_session"), "{said}");
}

/// The Python of the Microsoft Store, which Windows starts by an alias; not on every computer.
fn python_alias() -> Option<std::path::PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    let alias = Path::new(&local).join(r"Microsoft\WindowsApps\python.exe");
    let mut runs = std::process::Command::new(&alias);
    let runs = runs.args(["-c", ""]).status().ok()?.success();
    runs.then_some(alias)
}

/// Issue 43: Windows does not let such a program into the job of the other sessions.
#[test]
fn an_app_alias_starts_as_a_session_and_is_no_person() {
    let Some(python) = python_alias() else {
        skipped("no Python from the Microsoft Store here");
        return;
    };
    let home = TestHome::new();
    let this = std::env::current_exe().unwrap();
    let run = "import subprocess, sys, time; subprocess.Popen(sys.argv[1:]); time.sleep(60)";
    ok(&home, &["session", "start"]);
    let inside = [
        "session",
        "start",
        "--",
        python.to_str().unwrap(),
        "-c",
        run,
        this.to_str().unwrap(),
        "asks_whether_it_is_a_person",
        "--exact",
        "--ignored",
    ];
    ok(&home, &inside);
    let file = home.path().join("said.txt");
    assert!(wait_until(Duration::from_secs(60), || file.exists()));
    let said = std::fs::read_to_string(&file).unwrap();
    assert!(said.contains("refused_from_session"), "{said}");
}

/// Not a test of its own: opens a connection, hands it to a second program and ends.
#[tokio::test]
#[ignore = "run by the test below"]
#[allow(clippy::zombie_processes)]
async fn hands_its_connection_on() {
    let home = std::env::var_os("WEAVR_HOME").unwrap();
    let text = std::fs::read(Path::new(&home).join("daemon.json")).unwrap();
    let daemon: ipc::DaemonFile = serde_json::from_slice(&text).unwrap();
    let open = || {
        let mut options = std::fs::OpenOptions::new();
        options.read(true).write(true).open(&daemon.endpoint)
    };
    let pipe = open().unwrap();
    let mut mine = tokio::fs::File::from_std(pipe.try_clone().unwrap());
    let hello = Request::Hello {
        protocol: ipc::PROTOCOL,
        client_version: String::new(),
        cookie: daemon.cookie,
        over_ssh: false,
    };
    ipc::send_control(&mut mine, &hello).await.unwrap();
    let welcome: Response = ipc::read_control(&mut mine).await.unwrap();
    assert!(matches!(welcome, Response::Welcome { .. }), "{welcome:?}");
    std::process::Command::new(std::env::current_exe().unwrap())
        .args(["goes_on_with_a_connection", "--exact", "--ignored"])
        .stdin(pipe)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
}

/// Not a test of its own: asks over the connection it was given, once the program that opened
/// it has ended, and writes down the answer.
#[tokio::test]
#[ignore = "run by the test below"]
async fn goes_on_with_a_connection() {
    use std::os::windows::io::AsHandle;
    let home = std::env::var_os("WEAVR_HOME").unwrap();
    let home = Path::new(&home);
    assert!(wait_until(Duration::from_secs(30), || home
        .join("ended")
        .exists()));
    let given = std::io::stdin().as_handle().try_clone_to_owned().unwrap();
    let mut pipe = tokio::fs::File::from_std(given.into());
    ipc::send_control(&mut pipe, &Request::PersonCheck)
        .await
        .unwrap();
    let reply: Response = ipc::read_control(&mut pipe).await.unwrap();
    std::fs::write(home.join("said.part"), format!("{reply:?}")).unwrap();
    std::fs::rename(home.join("said.part"), home.join("said.txt")).unwrap();
}

/// The check is about the program that connected; when it is gone, nobody can be told.
#[test]
fn a_connection_whose_program_ended_is_no_persons() {
    let home = TestHome::new();
    ok(&home, &["sessions"]);
    // Kept until the end of the test: its process id stays its own.
    let mut first = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["hands_its_connection_on", "--exact", "--ignored"])
        .env("WEAVR_HOME", home.path())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    assert!(first.wait().unwrap().success());
    std::fs::write(home.path().join("ended"), "").unwrap();
    let file = home.path().join("said.txt");
    assert!(wait_until(Duration::from_secs(60), || file.exists()));
    let said = std::fs::read_to_string(&file).unwrap();
    assert!(said.contains("caller_unverified"), "{said}");
}

#[tokio::test]
async fn without_an_account_every_request_says_so_and_nothing_is_written() {
    let home = TestHome::new();
    ok(&home, &["sessions"]);
    let mut conn = connected(home.path()).await;
    for request in changes().into_iter().chain(reads()) {
        let expected = match &request {
            // The relay named there does not answer; no login waits.
            Request::LoginStart { .. } | Request::AccountAdd { .. } => continue,
            // It has no answer of its own: the link is as it was.
            Request::ReloadAccount => continue,
            Request::LoginWait { .. } => "login_expired",
            Request::AccountUse { .. } | Request::AccountRemove { .. } => "account_not_found",
            // There may be some that wait to be used.
            Request::Accounts => {
                let reply = conn.call(request).await.unwrap();
                assert_eq!(reply, Response::Accounts { accounts: vec![] });
                continue;
            }
            // Nobody decided on anything.
            Request::DecidedInBrowser => {
                let request_ids = Vec::new();
                let reply = conn.call(request).await.unwrap();
                assert_eq!(reply, Response::DecidedInBrowser { request_ids });
                continue;
            }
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
        change: false,
    };
    // Two surfaces start one at the same time; the first to be confirmed counts.
    let Response::LoginStarted { login: second, .. } = conn.call(start()).await.unwrap() else {
        panic!("a second login may wait");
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
            Response::LoggedIn { account, .. } => break account,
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

    let late = conn.call(Request::LoginWait { login: second }).await;
    assert_eq!(code(&late.unwrap()), "already_logged_in");
    let kept = std::fs::read_to_string(home.path().join("credential.test")).unwrap();
    assert!(kept == stored, "the account that works stays");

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

/// A device that is logged in at the server that listens as `server`.
fn logged_in_at(server: &tokio::net::TcpListener) -> TestHome {
    let port = server.local_addr().unwrap().port();
    let home = TestHome::new();
    std::fs::write(home.path().join("credential.test"), "synthetic").unwrap();
    let account = serde_json::json!({
        "server": format!("http://127.0.0.1:{port}"), "account_id": "acc_1", "login": "elif",
        "device_id": "dev_1", "device_name": "Masaustu", "team": null,
    });
    std::fs::write(home.path().join("account.json"), account.to_string()).unwrap();
    ok(&home, &["sessions"]);
    home
}

/// The interface asks every two seconds: a new connection each time costs both sides more than
/// the answer.
#[tokio::test]
async fn calls_one_after_the_other_share_a_connection() {
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    static ASKED: AtomicUsize = AtomicUsize::new(0);
    static CONNECTIONS: AtomicUsize = AtomicUsize::new(0);
    let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let home = logged_in_at(&server);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = server.accept().await {
            tokio::spawn(async move {
                let mut request = [0; 4096];
                let mut asked = 0;
                while let Ok(n @ 1..) = stream.read(&mut request).await {
                    if request[..n].starts_with(b"GET /api/teams ") {
                        ASKED.fetch_add(1, SeqCst);
                        CONNECTIONS.fetch_add(usize::from(asked == 0), SeqCst);
                        asked += 1;
                    }
                    let answer = b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n{}";
                    if stream.write_all(answer).await.is_err() {
                        break;
                    }
                }
            });
        }
    });
    let mut conn = connected(home.path()).await;
    for _ in 0..3 {
        conn.call(Request::Teams).await.unwrap();
    }
    assert!(ASKED.load(SeqCst) >= 3, "{ASKED:?}");
    assert_eq!(CONNECTIONS.load(SeqCst), 1);
}

/// "Could not reach the server" would be wrong about a change that may have been made there.
#[tokio::test]
async fn a_change_the_relay_does_not_answer_may_have_been_made() {
    // Takes the request and says nothing.
    let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let home = logged_in_at(&silent);
    let (mut one, mut two) = (connected(home.path()).await, connected(home.path()).await);
    let invite = || Request::TeamInvite {
        team: "team_1".into(),
        login: None,
        expires_in_secs: None,
    };
    let (change, look) = tokio::join!(one.call(invite()), two.call(Request::Teams));
    let refused = |error| Response::RelayRefused { error };
    let unanswered = RelayError::Failed(504, "unanswered".into());
    assert_eq!(change.unwrap(), refused(unanswered));
    let never_left = |reply: Response| {
        let there = matches!(
            &reply,
            Response::RelayRefused {
                error: RelayError::Unreachable(_)
            }
        );
        assert!(there, "{reply:?}");
    };
    never_left(look.unwrap());
    // Nobody listens there any more.
    drop(silent);
    never_left(one.call(invite()).await.unwrap());
}

/// Every request of the released build d8def75, as that one wrote it down: a `weavr` that was
/// not updated yet speaks to this service.
fn earlier_requests() -> Vec<serde_json::Value> {
    use serde_json::json;
    let dir = std::env::temp_dir();
    let layout = weavr_session::Layout::new(None);
    vec![
        json!({"type": "LinkStatus"}),
        json!({"type": "ReloadAccount"}),
        json!({"type": "ListSessions"}),
        json!({"type": "Resolve", "target": "yok"}),
        json!({"type": "StartSession", "alias": "bir", "program": null, "args": [],
               "cwd": dir, "cols": 80, "rows": 24}),
        json!({"type": "Terminate", "target": "yok"}),
        json!({"type": "Rename", "target": "yok", "alias": "iki"}),
        json!({"type": "Describe", "target": "yok", "description": "x"}),
        json!({"type": "Attach", "target": "yok", "cols": 80, "rows": 24}),
        json!({"type": "Resize", "cols": 80, "rows": 24}),
        json!({"type": "OpenWorkspace", "path": dir, "cols": 80, "rows": 24}),
        json!({"type": "ListWorkspaces"}),
        json!({"type": "RenameWorkspace", "path": dir, "title": "Shop"}),
        json!({"type": "SaveLayout", "path": dir, "layout": layout}),
        json!({"type": "ForgetWorkspace", "path": dir}),
        json!({"type": "Grant", "grantee": "deniz", "what": {"session": "yok"},
               "capabilities": ["discover"], "duration_secs": 60, "mode": "manual",
               "team": null}),
        json!({"type": "Revoke", "grant_id": "grt_1", "capability": null}),
        json!({"type": "RevokeSession", "target": "yok"}),
        json!({"type": "PersonCheck"}),
        json!({"type": "MayAsk"}),
        json!({"type": "AgentStages"}),
        json!({"type": "OpenQuestions"}),
        json!({"type": "AskRemote", "owner": "deniz", "alias": "api", "session_id": "ses_1",
               "text": "x"}),
        json!({"type": "Conversation", "request_id": "req_1"}),
        json!({"type": "Conversations"}),
        json!({"type": "CancelRequest", "request_id": "req_1"}),
        json!({"type": "Inbox"}),
        json!({"type": "InboxShow", "request_id": "req_1"}),
        json!({"type": "InboxAccept", "request_id": "req_1"}),
        json!({"type": "InboxDecline", "request_id": "req_1"}),
        json!({"type": "InboxRelease", "request_id": "req_1", "text": null}),
        json!({"type": "InboxDiscard", "request_id": "req_1"}),
        json!({"type": "RemoteStatus", "shows_sign": false, "window": false}),
        json!({"type": "RemoteSet", "on": false}),
        json!({"type": "RemotePair"}),
        json!({"type": "RemoteForget", "browser": "rbr_1"}),
        json!({"type": "RemoteRename", "browser": "rbr_1", "name": "Telefonum"}),
    ]
}

/// What surfaces look at every second has types; one from before them gets the same as JSON.
#[tokio::test]
async fn stages_and_questions_have_types_and_the_same_json_as_before() {
    let home = TestHome::new();
    let question = serde_json::json!({
        "request_id": "req_1", "conversation_id": null, "grant_id": "grt_1", "from": "elif",
        "from_device": "pc", "session_id": "ses_1", "alias": "api", "question": "Hangi port?",
        "status": "draft", "draft": "5173", "source": "live_session", "detail": null,
        "created_ms": 1, "updated_ms": 2,
    });
    let grants = serde_json::json!([{
        "id": "grt_1", "session_id": "ses_1", "capabilities": ["ask"], "unlimited": true,
    }]);
    let kept = serde_json::json!({"sent": [], "inbox": [question]});
    std::fs::write(home.path().join("grants.json"), grants.to_string()).unwrap();
    std::fs::write(home.path().join("conversations.json"), kept.to_string()).unwrap();
    ok(&home, &["sessions"]);
    let mut conn = ipc::connect(&StatePaths::at(home.path())).await.unwrap();
    let Response::Questions { questions } = conn.call(Request::Questions).await.unwrap() else {
        panic!("no questions")
    };
    assert_eq!(questions.len(), 1);
    assert_eq!(questions[0].draft.as_deref(), Some("5173"));
    let same = Response::Json {
        value: serde_json::json!(questions),
    };
    assert_eq!(conn.call(Request::OpenQuestions).await.unwrap(), same);

    let stages = conn.call(Request::Stages).await.unwrap();
    assert_eq!(stages, Response::Stages { stages: Vec::new() });
    let empty = Response::Json {
        value: serde_json::json!([]),
    };
    assert_eq!(conn.call(Request::AgentStages).await.unwrap(), empty);
}

/// A surface can start the same program again after it ended.
#[tokio::test]
async fn a_session_says_what_it_was_started_with() {
    let home = TestHome::new();
    ok(&home, &["session", "start", "--name", "kabuk"]);
    let hello = [
        "session",
        "start",
        "--name",
        "selam",
        "--",
        "cmd.exe",
        "/d",
        "/c",
        "echo merhaba",
    ];
    ok(&home, &hello);
    let mut conn = connected(home.path()).await;
    let Response::Sessions { sessions } = conn.call(Request::ListSessions).await.unwrap() else {
        panic!("no sessions")
    };
    let of = |alias: &str| sessions.iter().find(|s| s.alias == alias).unwrap();
    assert_eq!((&of("kabuk").program, of("kabuk").args.len()), (&None, 0));
    assert_eq!(of("selam").program.as_deref(), Some("cmd.exe"));
    assert_eq!(of("selam").args, ["/d", "/c", "echo merhaba"]);
    // Arguments can hold private things: lists do not print them unasked.
    for list in [&["sessions"][..], &["sessions", "--json"]] {
        assert!(!ok(&home, list).contains("merhaba"), "{list:?}");
    }
}

#[tokio::test]
async fn requests_of_the_released_build_are_still_understood() {
    let home = TestHome::new();
    ok(&home, &["sessions"]);
    let (mut pipe, welcome) = plain_connection(home.path()).await;
    assert_eq!(welcome["type"], "Welcome");
    assert!(welcome["daemon_version"].is_string() && welcome["lost"].is_array());
    for request in earlier_requests() {
        let reply = said(&mut pipe, &request).await;
        let code = reply["code"].as_str().unwrap_or_default();
        let unread = ["invalid_request", "unsupported_request"].contains(&code);
        assert!(!unread, "{request}: {reply}");
    }
}

/// `session-11` AC-6 and AC-8. A program from before pins reads the layout, leaves out what it does
/// not know, and saves the whole of it.
#[tokio::test]
async fn ac_8_an_older_program_does_not_lose_a_pin() {
    let home = TestHome::new();
    let work = home.path().join("shop");
    std::fs::create_dir_all(&work).unwrap();
    ok(&home, &["sessions"]);
    let (mut pipe, _) = plain_connection(home.path()).await;
    let open = serde_json::json!({"type": "OpenWorkspace", "path": work, "cols": 80, "rows": 24,
                                  "empty": true});
    let save = |layout: &serde_json::Value, revision: &serde_json::Value| {
        serde_json::json!({
            "type": "SaveLayout", "path": work, "layout": layout, "revision": revision,
        })
    };
    let knowing = |layout: &serde_json::Value, revision: &serde_json::Value| {
        let mut request = save(layout, revision);
        request["knows_pins"] = true.into();
        request
    };

    let opened = said(&mut pipe, &open).await;
    let mut layout = weavr_types::Layout::new(None);
    layout.new_tab("2");
    layout.new_tab("3");
    let mut mine = serde_json::to_value(&layout).unwrap();
    mine["tabs"][0]["pinned"] = true.into();
    let pinned = said(&mut pipe, &knowing(&mine, &opened["revision"])).await;
    assert_eq!(pinned["type"], "LayoutSaved", "{pinned}");
    let stored = said(&mut pipe, &open).await;
    assert_eq!(stored["layout"], mine);

    // The older program puts that tab last and gives it a name.
    let mut theirs = mine.clone();
    let tabs = theirs["tabs"].as_array_mut().unwrap();
    let mut first = tabs.remove(0);
    first.as_object_mut().unwrap().remove("pinned");
    first["title"] = "server".into();
    tabs.push(first);
    theirs["active_tab"] = 1.into();
    let reply = said(&mut pipe, &save(&theirs, &pinned["revision"])).await;
    assert_eq!(reply["type"], "LayoutSaved", "{reply}");
    let kept = said(&mut pipe, &open).await;
    let shown = |opened: &serde_json::Value| -> Vec<(u64, bool)> {
        let tabs = opened["layout"]["tabs"].as_array().unwrap().iter();
        tabs.map(|tab| (tab["focus"].as_u64().unwrap(), tab["pinned"] == true))
            .collect()
    };
    assert_eq!(shown(&kept), [(0, true), (1, false), (2, false)]);
    assert_eq!(kept["layout"]["tabs"][0]["title"], "server");
    assert_eq!(kept["layout"]["active_tab"], 2, "the tab it had in front");
    // The revision is that of what is stored: with it the next change is taken.
    assert_eq!(kept["revision"], reply["revision"]);
    let again = said(&mut pipe, &save(&theirs, &reply["revision"])).await;
    assert_eq!(again, reply);

    ok(&home, &["daemon", "stop", "--yes"]);
    ok(&home, &["sessions"]);
    let (mut pipe, _) = plain_connection(home.path()).await;
    let after = said(&mut pipe, &open).await;
    assert_eq!(after["layout"], kept["layout"]);

    // Who knows pins can take one away.
    let mut unpinned = kept["layout"].clone();
    unpinned["tabs"][0]
        .as_object_mut()
        .unwrap()
        .remove("pinned");
    let reply = said(&mut pipe, &knowing(&unpinned, &after["revision"])).await;
    assert_eq!(reply["type"], "LayoutSaved", "{reply}");
    assert_eq!(said(&mut pipe, &open).await["layout"], unpinned);
}

/// A surface may be newer than the service: it is told so, and goes on.
#[tokio::test]
async fn an_unknown_request_is_refused_by_name_and_the_connection_stays() {
    let home = TestHome::new();
    ok(&home, &["sessions"]);
    let (mut pipe, welcome) = plain_connection(home.path()).await;
    assert_eq!(welcome["contract"], ipc::CONTRACT);
    let later = serde_json::json!({"type": "FoldTheMap", "size": 3, "how": {"x": []}});
    let reply = said(&mut pipe, &later).await;
    assert_eq!(reply["code"], "unsupported_request", "{reply}");
    // One it knows with a field missing is a mistake, not a newer request.
    let broken = serde_json::json!({"type": "Resolve"});
    assert_eq!(said(&mut pipe, &broken).await["code"], "invalid_request");
    let more = serde_json::json!({"type": "ListSessions", "later": true});
    assert_eq!(said(&mut pipe, &more).await["type"], "Sessions");
}

/// `conversation-10`: a service that locks nothing does not know what only one that does can, and
/// says nothing of it; a surface from before is told the same as ever (AC-22).
#[tokio::test]
async fn ac_22_a_service_that_locks_nothing_says_so_and_no_more() {
    let home = TestHome::new();
    ok(&home, &["sessions"]);
    let (mut pipe, _) = plain_connection(home.path()).await;
    let before = said(&mut pipe, &serde_json::json!({"type": "Talk"})).await;
    let knowing = serde_json::json!({"type": "Talk", "known": null, "sealed": true});
    assert_eq!(said(&mut pipe, &knowing).await, before);
    assert_eq!(before["type"], "Talk");
    assert!(before.get("lines").is_none(), "{before}");
    let computers = serde_json::json!({"type": "Computers"});
    let reply = said(&mut pipe, &computers).await;
    // A build with the feature does know it, and nobody is logged in here.
    let locks = cfg!(feature = "lock-messages");
    let code = if locks {
        "not_logged_in"
    } else {
        "unsupported_request"
    };
    assert_eq!(reply["code"], code, "{reply}");
}

/// Agents are asked through the service too, by whoever speaks to it.
#[tokio::test]
async fn an_agent_is_listed_and_asked_over_the_pipe() {
    let bin = tempfile::tempdir().unwrap();
    let fake = fake_provider();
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
    let Response::AgentTools {
        answering,
        starting,
        ..
    } = reply
    else {
        panic!("{reply:?}");
    };
    assert_eq!(starting[..4], weavr_types::Provider::ALL.map(|p| p.id()));
    let answering: Vec<&str> = answering.iter().map(|p| p.id()).collect();
    assert_eq!(answering, ["claude-code", "antigravity", "opencode"]);
}
