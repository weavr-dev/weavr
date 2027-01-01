//! `session-21`: another computer's service through `weavr relay-stdio`. Here the program runs on
//! this computer, in the place of `ssh` and of the computer behind it. On Linux: `servers_unix.rs`.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::time::Duration;

use support::*;
use weavr_client::{AttachEvent, Request, Response, Server, ServerTrouble, SessionView};

async fn server(home: &TestHome) -> Server {
    let command = home.command(&["relay-stdio"]);
    Server::with(command.into()).await.expect("the other side")
}

async fn start(server: &Server, home: &TestHome, alias: &str) -> SessionView {
    let shell =
        |windows: &str, other: &str| Some(if cfg!(windows) { windows } else { other }.to_owned());
    let request = Request::StartSession {
        alias: Some(alias.to_owned()),
        program: shell("cmd.exe", "/bin/sh"),
        args: Vec::new(),
        cwd: home.path().to_owned(),
        cols: 80,
        rows: 24,
    };
    match server.connect().await.unwrap().call(request).await.unwrap() {
        Response::Session { session } => *session,
        other => panic!("{other:?}"),
    }
}

/// AC-1, and H-3: nothing ran there before.
#[tokio::test(flavor = "multi_thread")]
async fn two_live_terminals_and_requests_share_one_way() {
    let home = TestHome::new();
    let server = server(&home).await;
    let mut asks = server.connect().await.unwrap();
    assert_eq!(asks.contract, weavr_client::CONTRACT);
    let mut views = Vec::new();
    for alias in ["bir", "iki"] {
        let session = start(&server, &home, alias).await;
        let conn = server.connect().await.unwrap();
        views.push((alias, conn.attach(&session.id, 80, 24).await.unwrap()));
    }
    for (alias, view) in &mut views {
        // The typed line has it in another form than what comes of it.
        let (typed, wanted) = match cfg!(windows) {
            true => (
                format!("set /a 40+2 & echo {alias}\r"),
                format!("42{alias}"),
            ),
            false => (format!("echo $((40+2)){alias}\r"), format!("42{alias}")),
        };
        view.send_input(typed.as_bytes()).await.unwrap();
        let sees = async {
            let mut all = String::new();
            while !all.contains(&wanted) {
                match view.next_event().await.unwrap() {
                    AttachEvent::Snapshot(b) | AttachEvent::Output(b) => {
                        all.push_str(&String::from_utf8_lossy(&b));
                    }
                    _ => {}
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(20), sees)
            .await
            .expect("its answer");
    }
    let Response::Sessions { sessions } = asks.call(Request::ListSessions).await.unwrap() else {
        panic!("no list");
    };
    assert_eq!(sessions.len(), 2);

    // H-6: what runs there does not end with the way to it.
    drop((views, asks, server));
    let running = |home: &TestHome| {
        home.sessions_json()
            .iter()
            .filter(|s| s["state"] == "running")
            .count()
    };
    assert_eq!(running(&home), 2);
    let again = self::server(&home).await;
    let session = again.connect().await.unwrap();
    session.attach(&sessions[0].id, 80, 24).await.unwrap();
}

/// AC-3.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_that_only_a_person_may_do_is_done_over_it() {
    let home = TestHome::new();
    let server = server(&home).await;
    let mut conn = server.connect().await.unwrap();
    for request in [
        Request::AwakeSet { on: true },
        Request::Jobs,
        Request::Artifacts,
        Request::Accounts,
        Request::RemotePair,
        Request::ShowsSign,
        Request::Logout,
    ] {
        let said = format!("{request:?}");
        // One on a connection of its own, for the sign ends it.
        let reply = match &request {
            Request::ShowsSign => server.connect().await.unwrap().call(request).await,
            _ => conn.call(request).await,
        };
        let Response::Error { code } = reply.unwrap() else {
            panic!("{said} was done");
        };
        assert_eq!(code, "refused_over_ssh", "{said}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_is_no_relay_is_told_apart() {
    let home = TestHome::new();
    let older = home.command(&["no-such-command"]);
    let trouble = Server::with(older.into()).await.err();
    assert_eq!(trouble, Some(ServerTrouble::TooOld));
    let nothing = tokio::process::Command::new(home.path().join("yok"));
    assert_eq!(
        Server::with(nothing).await.err(),
        Some(ServerTrouble::NoSsh)
    );
}

/// It is noticed when the way ends.
#[tokio::test(flavor = "multi_thread")]
async fn a_lost_server_is_noticed() {
    let home = TestHome::new();
    let server = server(&home).await;
    drop(server.connect().await.unwrap());
    assert!(!server.is_gone());
    server.cut();
    tokio::time::timeout(Duration::from_secs(10), server.lost())
        .await
        .expect("noticed");
    assert!(server.is_gone() && server.connect().await.is_err());
}

/// What a surface asks: the servers and what runs there, a terminal of one shown here, and a new one.
/// A program of this package stands in for `ssh`.
#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_of_a_server_is_listed_and_shown_here() {
    let (here, there) = (TestHome::new(), TestHome::new());
    let far = there.start_shell("uzak", Some(there.path()));
    let ssh = fake_provider().with_file_name("fake_ssh.exe");
    let mut service = here.command(&["sessions"]);
    service
        .env("WEAVR_SSH", ssh)
        .env("FAKE_SSH_HOME", there.path());
    service.env("FAKE_SSH_WEAVR", cli());
    assert!(service.output().unwrap().status.success());
    let paths = weavr_client::StatePaths::at(here.path());
    let call = async |request| {
        let mut conn = weavr_client::connect(&paths).await.unwrap();
        conn.call(request).await.unwrap()
    };
    let servers = async || match call(Request::Servers).await {
        Response::Servers { servers } => servers,
        other => panic!("{other:?}"),
    };
    for name in ["web", "asks", "away", "bare", "old"] {
        let set = Request::ServerSet {
            name: name.into(),
            on: true,
        };
        assert!(matches!(call(set).await, Response::Servers { .. }));
    }
    let ends = std::time::Instant::now() + Duration::from_secs(40);
    let seen = loop {
        let seen = servers().await;
        if seen.iter().all(|one| one.here || one.trouble.is_some()) {
            break seen;
        }
        assert!(std::time::Instant::now() < ends, "{seen:?}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    let troubles: Vec<_> = seen[1..]
        .iter()
        .map(|one| one.trouble.as_deref().unwrap())
        .collect();
    assert_eq!(
        troubles,
        ["ssh_asks", "ssh_away", "ssh_no_weavr", "ssh_old_weavr"]
    );
    // One that was refused is not tried again and again: some servers lock an address out.
    let calls = |name: &str| {
        let all = std::fs::read_to_string(there.path().join("calls")).unwrap();
        all.lines().filter(|one| *one == name).count()
    };
    let ends = std::time::Instant::now() + Duration::from_secs(20);
    while calls("away") < 3 {
        servers().await;
        assert!(
            std::time::Instant::now() < ends,
            "what is away is tried again"
        );
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    assert_eq!(calls("asks"), 1);
    let again = Request::ServerSet {
        name: "asks".into(),
        on: true,
    };
    call(again).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(calls("asks"), 2, "its person wants it");
    let one = &seen[0].sessions[0];
    assert_eq!(
        (one.id.as_str(), one.alias.as_str(), &one.view),
        (far.as_str(), "uzak", &None)
    );

    let show = |session: Option<String>| Request::ServerShow {
        name: "web".into(),
        session,
        cwd: None,
        cols: 80,
        rows: 24,
    };
    let Response::Session { session } = call(show(Some(far.clone()))).await else {
        panic!("it is not shown");
    };
    assert_eq!(session.alias, "uzak");
    assert_eq!(
        servers().await[0].sessions[0].view.as_ref(),
        Some(&session.id)
    );
    // Asked for twice it is the same one.
    let Response::Session { session: again } = call(show(Some(far.clone()))).await else {
        panic!("it is not shown");
    };
    assert_eq!(again.id, session.id);
    // What is typed here gets there.
    let conn = weavr_client::connect(&paths).await.unwrap();
    let mut view = conn.attach(&session.id, 80, 24).await.unwrap();
    let sees = async {
        let mut all = String::new();
        let mut typed = false;
        while !all.contains("42uzak") {
            match view.next_event().await.unwrap() {
                AttachEvent::Snapshot(b) | AttachEvent::Output(b) => {
                    all.push_str(&String::from_utf8_lossy(&b));
                }
                AttachEvent::Ended { .. } => panic!("it ended: {all}"),
                AttachEvent::Resized { .. } => {}
            }
            if !typed && all.contains('>') {
                typed = true;
                view.send_input(b"set /a 40+2 & echo uzak\r").await.unwrap();
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(20), sees)
        .await
        .expect("its answer");

    let start = Request::ServerStart {
        name: "web".into(),
        workspace: there.path().into(),
        tool: None,
        cwd: None,
        cols: 80,
        rows: 24,
    };
    assert!(matches!(call(start).await, Response::Session { .. }));
    assert_eq!(there.sessions_json().len(), 2);
    assert!(matches!(
        call(show(Some("ses_x".into()))).await,
        Response::NotFound
    ));
    let set = Request::ServerSet {
        name: "web".into(),
        on: false,
    };
    call(set).await;
    assert!(servers().await.iter().all(|one| one.name != "web"));
    assert_eq!(there.sessions_json().len(), 2, "what runs there goes on");
}
