//! Local IPC: handshake, cookie, protocol version (K-1, K-4, AC-6).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/cli.rs"]
mod cli;

use std::sync::Arc;
use std::time::Duration;

use cli::cli;
use tokio::sync::Notify;
use weavr_core::ipc::{
    self, ConnectError, DaemonFile, Handler, PROTOCOL, Request, Response, SessionView, frame,
    transport,
};
use weavr_core::paths::StatePaths;

struct Stub;

impl Handler for Stub {
    fn lost_sessions(&self) -> Vec<SessionView> {
        Vec::new()
    }
    fn handle(&self, request: Request) -> Response {
        match request {
            Request::ListSessions => Response::Sessions {
                sessions: Vec::new(),
            },
            // What a service answers to a request that a later `weavr` added.
            Request::ListWorkspaces => Response::Error {
                code: "invalid_request".into(),
            },
            _ => Response::Error {
                code: "unsupported".into(),
            },
        }
    }
    fn attach_target(
        &self,
        _target: &str,
    ) -> Result<(SessionView, Arc<weavr_session::PtyProcess>), Response> {
        Err(Response::NotFound)
    }
}

struct Server {
    /// Held like a real service holds it; clients only trust `daemon.json` while it is held.
    _lock: std::fs::File,
    _dir: tempfile::TempDir,
    paths: StatePaths,
    daemon: DaemonFile,
    shutdown: Arc<Notify>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shutdown.notify_one();
    }
}

async fn start_server() -> Server {
    let dir = tempfile::tempdir().unwrap();
    let paths = StatePaths::at(dir.path());
    paths.ensure_root().unwrap();
    let lock = std::fs::File::create(&paths.lock).unwrap();
    lock.try_lock().unwrap();
    let (listener, daemon) = ipc::bind(&paths, "test-instance").unwrap();
    let shutdown = Arc::new(Notify::new());
    tokio::spawn(ipc::serve(
        listener,
        daemon.clone(),
        Arc::new(Stub),
        Arc::clone(&shutdown),
    ));
    Server {
        _lock: lock,
        _dir: dir,
        paths,
        daemon,
        shutdown,
    }
}

fn hello(protocol: u32, cookie: &str) -> Request {
    Request::Hello {
        protocol,
        client_version: "test".into(),
        cookie: cookie.into(),
        over_ssh: false,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn valid_client_is_welcomed_and_answered() {
    let server = start_server().await;
    let mut conn = ipc::connect(&server.paths).await.unwrap();
    assert!(conn.lost.is_empty());
    assert_eq!(
        conn.call(Request::ListSessions).await.unwrap(),
        Response::Sessions {
            sessions: Vec::new()
        }
    );
    assert_eq!(
        conn.call(Request::ListSessions).await.unwrap(),
        Response::Sessions {
            sessions: Vec::new()
        }
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac6_wrong_cookie_is_rejected_without_data() {
    let server = start_server().await;
    let mut raw = transport::connect_raw(&server.daemon.endpoint)
        .await
        .unwrap();
    ipc::send_control(
        &mut raw,
        &hello(PROTOCOL, "00000000000000000000000000000000"),
    )
    .await
    .unwrap();
    let _ = ipc::send_control(&mut raw, &Request::ListSessions).await;
    let read = tokio::time::timeout(Duration::from_secs(5), frame::read_frame(&mut raw))
        .await
        .unwrap();
    assert!(
        read.is_err(),
        "server sent data to a client without the cookie: {read:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac6_request_before_hello_is_rejected() {
    let server = start_server().await;
    let mut raw = transport::connect_raw(&server.daemon.endpoint)
        .await
        .unwrap();
    ipc::send_control(&mut raw, &Request::ListSessions)
        .await
        .unwrap();
    let read = tokio::time::timeout(Duration::from_secs(5), frame::read_frame(&mut raw))
        .await
        .unwrap();
    assert!(
        read.is_err(),
        "server answered before the handshake: {read:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn incompatible_daemon_protocol_is_reported_not_killed() {
    let server = start_server().await;
    let mut raw = transport::connect_raw(&server.daemon.endpoint)
        .await
        .unwrap();
    ipc::send_control(&mut raw, &hello(999, &server.daemon.cookie))
        .await
        .unwrap();
    let reply: Response = ipc::read_control(&mut raw).await.unwrap();
    assert!(
        matches!(reply, Response::Rejected { ref daemon_version, .. } if !daemon_version.is_empty()),
        "{reply:?}"
    );
    // The service keeps serving after refusing an incompatible client.
    let mut conn = ipc::connect(&server.paths).await.unwrap();
    assert_eq!(
        conn.call(Request::ListSessions).await.unwrap(),
        Response::Sessions {
            sessions: Vec::new()
        }
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_daemon_file_means_not_running() {
    let dir = tempfile::tempdir().unwrap();
    let result = ipc::connect(&StatePaths::at(dir.path())).await;
    assert!(
        matches!(result, Err(ConnectError::NotRunning)),
        "{:?}",
        result.err()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn daemon_file_has_fresh_cookie_and_endpoint() {
    let first = start_server().await;
    let second = start_server().await;
    assert_eq!(first.daemon.cookie.len(), 32);
    assert_ne!(first.daemon.cookie, second.daemon.cookie);
    assert_ne!(first.daemon.endpoint, second.daemon.endpoint);
    let on_disk: DaemonFile =
        serde_json::from_slice(&std::fs::read(&first.paths.daemon_file).unwrap()).unwrap();
    assert_eq!(on_disk, first.daemon);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ac6_state_files_are_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let server = start_server().await;
    let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&server.paths.daemon_file), 0o600);
    assert_eq!(mode(&server.paths.root), 0o700);
}

/// The running service may be older than the command: updating keeps it, and its sessions,
/// alive. The person must hear that, not a guess about who asked.
#[tokio::test(flavor = "multi_thread")]
async fn a_request_an_older_service_does_not_know_names_the_older_service() {
    let server = start_server().await;
    let home = server.paths.root.clone();
    let out = tokio::task::spawn_blocking(move || {
        std::process::Command::new(cli())
            .args(["workspace", "list"])
            .env("WEAVR_HOME", home)
            .env("WEAVR_NO_COUNT", "1")
            .env("WEAVR_LANG", "en")
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{said}");
    assert!(said.contains("older Weavr"), "{said}");
    assert!(said.contains("weavr daemon stop"), "{said}");
}
