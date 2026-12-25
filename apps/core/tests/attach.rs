//! Attaching to and detaching from sessions over local IPC (AC-1, AC-3, AC-7; Windows).
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::time::Duration;

use support::*;
use weavr_client::{
    self as ipc, AttachError, AttachEvent, Attached, Connection, Request, Response, StatePaths,
};

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap()
}

async fn connect(home: &TestHome) -> Connection {
    ipc::connect(&StatePaths::at(home.path())).await.unwrap()
}

async fn attach(home: &TestHome, target: &str, cols: u16, rows: u16) -> Attached {
    connect(home)
        .await
        .attach(target, cols, rows)
        .await
        .unwrap()
}

/// Reads events until the text seen so far satisfies `done`; returns all bytes seen.
async fn read_until(attached: &mut Attached, secs: u64, done: impl Fn(&str) -> bool) -> Vec<u8> {
    let mut seen = Vec::new();
    let result = tokio::time::timeout(Duration::from_secs(secs), async {
        loop {
            match attached.next_event().await.unwrap() {
                AttachEvent::Snapshot(bytes) | AttachEvent::Output(bytes) => {
                    seen.extend_from_slice(&bytes)
                }
                AttachEvent::Ended { .. } => return,
                AttachEvent::Resized { .. } => {}
            }
            if done(&String::from_utf8_lossy(&seen)) {
                return;
            }
        }
    })
    .await;
    assert!(
        result.is_ok(),
        "timed out; seen:\n{}",
        String::from_utf8_lossy(&seen)
    );
    seen
}

async fn first_event(attached: &mut Attached) -> AttachEvent {
    tokio::time::timeout(Duration::from_secs(10), attached.next_event())
        .await
        .unwrap()
        .unwrap()
}

#[test]
fn ac1_ac3_the_process_goes_on_and_reattaching_shows_its_last_screen() {
    let home = TestHome::new();
    let id = home.start_shell("api", None);
    runtime().block_on(async {
        let mut first = attach(&home, "api", 80, 24).await;
        assert_eq!(first.session.id, id);
        first.send_input(b"echo ilk-baglanti\r").await.unwrap();
        let seen = read_until(&mut first, 10, |t| t.matches("ilk-baglanti").count() >= 2).await;
        for removed in [&b"\x1b[6n"[..], b"\x1b[?9001h"] {
            assert!(
                !seen.windows(removed.len()).any(|w| w == removed),
                "terminal query forwarded"
            );
        }
        drop(first);

        let mut second = attach(&home, &id, 80, 24).await;
        assert_eq!(second.session.id, id);
        let AttachEvent::Snapshot(snapshot) = first_event(&mut second).await else {
            panic!("no snapshot first")
        };
        assert!(String::from_utf8_lossy(&snapshot).contains("ilk-baglanti"));
        second.send_input(b"echo yasi^yor\r").await.unwrap();
        read_until(&mut second, 10, |t| t.contains("yasiyor")).await;
    });
    assert_eq!(state_of(&home, &id).as_deref(), Some("running"));
}

#[test]
fn ac7_reattach_redraws_last_screen() {
    let home = TestHome::new();
    home.start_shell("uzun", None);
    runtime().block_on(async {
        let mut attached = attach(&home, "uzun", 80, 24).await;
        attached
            .send_input(b"for /L %i in (1,1,5000) do @echo satir-%i\r")
            .await
            .unwrap();
        read_until(&mut attached, 60, |t| t.contains("satir-5000")).await;
        drop(attached);
        let mut again = attach(&home, "uzun", 80, 24).await;
        let AttachEvent::Snapshot(snapshot) = first_event(&mut again).await else {
            panic!("no snapshot first")
        };
        let text = String::from_utf8_lossy(&snapshot);
        assert!(
            text.contains("satir-5000") && text.contains("satir-4990"),
            "{text}"
        );
    });
}

#[test]
fn two_clients_see_same_output() {
    let home = TestHome::new();
    home.start_shell("ortak", None);
    runtime().block_on(async {
        let mut a = attach(&home, "ortak", 80, 24).await;
        let mut b = attach(&home, "ortak", 80, 24).await;
        a.send_input(b"echo iki-istemci\r").await.unwrap();
        read_until(&mut a, 10, |t| t.matches("iki-istemci").count() >= 2).await;
        read_until(&mut b, 10, |t| t.matches("iki-istemci").count() >= 2).await;
    });
}

#[test]
fn resize_from_client_reaches_process() {
    let home = TestHome::new();
    let script = "while($true){'w=' + [Console]::WindowWidth + ';'; Start-Sleep -Milliseconds 300}";
    let out = home.weavr(&[
        "session",
        "start",
        "--json",
        "--name",
        "genislik",
        "--",
        "powershell.exe",
        "-NoProfile",
        "-Command",
        script,
    ]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    runtime().block_on(async {
        let mut attached = attach(&home, "genislik", 90, 24).await;
        read_until(&mut attached, 20, |t| t.contains("w=90;")).await;
        attached.resize(110, 30).await.unwrap();
        read_until(&mut attached, 10, |t| t.contains("w=110;")).await;
    });
}

#[test]
fn attached_client_learns_when_the_process_exits() {
    let home = TestHome::new();
    home.start_shell("bitecek", None);
    runtime().block_on(async {
        let mut attached = attach(&home, "bitecek", 80, 24).await;
        attached.send_input(b"exit 5\r").await.unwrap();
        let ended = tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                if let AttachEvent::Ended { exit_code, .. } = attached.next_event().await.unwrap() {
                    return exit_code;
                }
            }
        })
        .await
        .unwrap();
        assert_eq!(ended, Some(5));
    });
}

/// Nobody looked when it ended: what it said last is still there, with its exit code.
#[test]
fn a_session_that_ended_shows_its_last_screen() {
    let home = TestHome::new();
    home.start_shell("derleme", None);
    let id = home.sessions_json()[0]["id"].as_str().unwrap().to_owned();
    runtime().block_on(async {
        let mut attached = attach(&home, "derleme", 90, 20).await;
        attached
            .send_input(b"echo son-soz& exit 7\r")
            .await
            .unwrap();
        // It arrived, and then nobody looks any more.
        read_until(&mut attached, 10, |t| t.contains("exit 7")).await;
        let (running, ..) = attached.into_split();
        assert_eq!(running.ended_at_ms, None);
        assert!(wait_until(Duration::from_secs(15), || {
            home.sessions_json()[0]["state"] == "exited"
        }));
        // `session-10`, H-9: the list and the view say when that was.
        let list = connect(&home).await.call(Request::ListSessions).await;
        let Response::Sessions { sessions } = list.unwrap() else {
            panic!("no list")
        };
        let ended = sessions[0].ended_at_ms;
        assert!(ended.is_some_and(|at| (running.started_at_ms..=ipc::now_ms()).contains(&at)));
        for target in ["derleme", id.as_str()] {
            let attached = attach(&home, target, 80, 24).await;
            let (session, mut events, _writer) = attached.into_split();
            assert_eq!((session.id.as_str(), session.exit_code), (&*id, Some(7)));
            assert_eq!(session.ended_at_ms, ended);
            // It is drawn for the size it had.
            let size = events.next_event().await.unwrap();
            let AttachEvent::Resized { cols, rows, .. } = size else {
                panic!("{size:?}")
            };
            assert_eq!((cols, rows), (90, 20));
            let screen = events.next_event().await.unwrap();
            let AttachEvent::Snapshot(bytes) = screen else {
                panic!("{screen:?}")
            };
            assert!(text(&bytes).contains("son-soz"), "{}", text(&bytes));
            let end = events.next_event().await.unwrap();
            assert!(matches!(
                end,
                AttachEvent::Ended {
                    exit_code: Some(7),
                    ..
                }
            ));
        }
    });
    // A running one with the same name comes first.
    home.start_shell("derleme", None);
    runtime().block_on(async {
        let (session, ..) = attach(&home, "derleme", 80, 24).await.into_split();
        assert_ne!(session.id, id);
    });
}

/// Who closes a terminal has seen the last of it.
#[test]
fn a_session_its_owner_closed_leaves_no_screen() {
    let home = TestHome::new();
    home.start_shell("kapanan", None);
    ok(&home, &["session", "terminate", "kapanan", "--yes"]);
    runtime().block_on(async {
        let result = connect(&home).await.attach("kapanan", 80, 24).await;
        assert!(
            matches!(result, Err(AttachError::Refused(Response::NotFound))),
            "{:?}",
            result.err()
        );
    });
}

#[test]
fn attach_to_unknown_target_is_refused() {
    let home = TestHome::new();
    home.start_shell("var", None);
    runtime().block_on(async {
        let result = connect(&home).await.attach("yok", 80, 24).await;
        assert!(
            matches!(result, Err(AttachError::Refused(Response::NotFound))),
            "{:?}",
            result.err()
        );
    });
}

#[test]
fn attach_without_terminal_is_a_usage_error() {
    let home = TestHome::new();
    home.start_shell("api", None);
    let out = home.weavr(&["session", "attach", "api"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
    assert!(
        text(&out.stderr).contains("terminal"),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn heavy_output_does_not_block_input() {
    // The view does not read output while it sends a lot of input; the service must keep
    // taking input anyway (otherwise attach and the TUI deadlock).
    let home = TestHome::new();
    home.start_shell("sel", None);
    runtime().block_on(async {
        let mut attached = attach(&home, "sel", 80, 24).await;
        attached
            .send_input(b"for /L %i in (1,0,2) do @echo flood-line\r")
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_secs(2)).await;
        let chunk = vec![b'a'; 64 * 1024];
        let sent = tokio::time::timeout(Duration::from_secs(20), async {
            for _ in 0..32 {
                attached.send_input(&chunk).await.unwrap();
            }
        })
        .await;
        assert!(sent.is_ok(), "input stalled behind unread output");
    });
    let _ = home.weavr(&["session", "terminate", "sel", "--yes"]);
}

#[test]
fn ctrl_c_reaches_a_session_of_the_real_service() {
    // ADR-0007 in the detached service, end to end (AC-7).
    let home = TestHome::new();
    home.start_shell("ping", None);
    runtime().block_on(async {
        let mut attached = attach(&home, "ping", 80, 24).await;
        attached
            .send_input(b"ping -n 60 127.0.0.1\r")
            .await
            .unwrap();
        read_until(&mut attached, 20, |t| t.matches("127.0.0.1").count() >= 3).await;
        attached.send_input(&[0x03]).await.unwrap();
        tokio::time::sleep(Duration::from_secs(1)).await;
        attached.send_input(b"echo ctrl-c-sonrasi\r").await.unwrap();
        read_until(&mut attached, 15, |t| {
            t.matches("ctrl-c-sonrasi").count() >= 2
        })
        .await;
    });
}
