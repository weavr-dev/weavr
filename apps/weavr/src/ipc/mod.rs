//! Local IPC between surfaces (CLI, TUI) and the local service.

pub mod frame;
pub mod messages;
pub mod transport;

use std::io;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::Notify;
use weavr_session::{IdSource, RandomIds};

use crate::paths::StatePaths;
pub use messages::{DaemonFile, PROTOCOL, Request, Response, SessionView};
pub use transport::ClientStream;

/// What the service answers. Calls may block (they run on a blocking thread).
pub trait Handler: Send + Sync + 'static {
    /// Sessions lost in an earlier crash, not yet reported (sent once in `Welcome`).
    fn lost_sessions(&self) -> Vec<SessionView>;
    fn handle(&self, request: Request) -> Response;
}

/// A bound endpoint whose `daemon.json` is written.
pub struct Listener {
    inner: transport::Listener,
}

/// Opens a fresh endpoint and writes `daemon.json` with a fresh cookie (K-1).
pub fn bind(paths: &StatePaths, instance: &str) -> io::Result<(Listener, DaemonFile)> {
    let random = |what: &str| {
        RandomIds
            .hex128()
            .map_err(|e| io::Error::other(format!("{what}: {e}")))
    };
    let endpoint = transport::endpoint_name(paths, &random("endpoint")?);
    let inner = transport::bind(&endpoint)?;
    let daemon = DaemonFile {
        endpoint,
        cookie: random("cookie")?,
        pid: std::process::id(),
        daemon_version: env!("CARGO_PKG_VERSION").to_owned(),
        protocol: PROTOCOL,
        instance: instance.to_owned(),
    };
    let json = serde_json::to_vec_pretty(&daemon).map_err(io::Error::other)?;
    transport::write_private_file(&paths.daemon_file, &json)?;
    Ok((Listener { inner }, daemon))
}

/// Serves connections until `shutdown` is notified.
pub async fn serve(
    listener: Listener,
    daemon: DaemonFile,
    handler: Arc<dyn Handler>,
    shutdown: Arc<Notify>,
) -> io::Result<()> {
    let mut listener = listener.inner;
    let daemon = Arc::new(daemon);
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let stream = accepted?;
                tokio::spawn(handle_connection(stream, Arc::clone(&daemon), Arc::clone(&handler)));
            }
            () = shutdown.notified() => return Ok(()),
        }
    }
}

/// How long a new connection may take to introduce itself.
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);

/// Compares in time independent of where the first difference is.
fn cookie_matches(given: &str, expected: &str) -> bool {
    given.len() == expected.len()
        && given
            .bytes()
            .zip(expected.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

async fn run_blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    tokio::task::spawn_blocking(f).await.ok()
}

async fn handle_connection<S>(mut stream: S, daemon: Arc<DaemonFile>, handler: Arc<dyn Handler>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    // Until the cookie is proven, nothing at all is sent back (AC-6).
    let Ok(Ok(hello)) =
        tokio::time::timeout(HELLO_TIMEOUT, read_control::<_, Request>(&mut stream)).await
    else {
        return;
    };
    let Request::Hello {
        protocol, cookie, ..
    } = hello
    else {
        return;
    };
    if !cookie_matches(&cookie, &daemon.cookie) {
        return;
    }
    if protocol != PROTOCOL {
        let reason = format!("protocol {protocol} is not {PROTOCOL}");
        let _ = send_control(
            &mut stream,
            &Response::Rejected {
                reason,
                daemon_version: daemon.daemon_version.clone(),
            },
        )
        .await;
        return;
    }
    let lost_handler = Arc::clone(&handler);
    let lost = run_blocking(move || lost_handler.lost_sessions())
        .await
        .unwrap_or_default();
    let welcome = Response::Welcome {
        daemon_version: daemon.daemon_version.clone(),
        lost,
    };
    if send_control(&mut stream, &welcome).await.is_err() {
        return;
    }
    loop {
        let request = match read_control::<_, Request>(&mut stream).await {
            Ok(Request::Hello { .. }) => {
                let _ = send_control(
                    &mut stream,
                    &Response::Error {
                        code: "already_connected".into(),
                    },
                )
                .await;
                continue;
            }
            Ok(request) => request,
            Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                let _ = send_control(
                    &mut stream,
                    &Response::Error {
                        code: "invalid_request".into(),
                    },
                )
                .await;
                continue;
            }
            Err(_) => return,
        };
        let request_handler = Arc::clone(&handler);
        let response = run_blocking(move || request_handler.handle(request))
            .await
            .unwrap_or(Response::Error {
                code: "internal".into(),
            });
        if send_control(&mut stream, &response).await.is_err() {
            return;
        }
    }
}

/// Why no connection to the service could be made.
#[derive(Debug, thiserror::Error)]
pub enum ConnectError {
    #[error("the local service is not running")]
    NotRunning,
    #[error("the running local service has an incompatible version ({daemon_version})")]
    Incompatible { daemon_version: String },
    #[error("the local service refused the connection")]
    Rejected,
    #[error("local service connection failed: {0}")]
    Io(#[from] io::Error),
}

/// An authenticated connection to the service.
pub struct Connection {
    stream: ClientStream,
    pub daemon_version: String,
    /// Sessions lost in an earlier crash; shown once (K-13).
    pub lost: Vec<SessionView>,
}

pub async fn connect(paths: &StatePaths) -> Result<Connection, ConnectError> {
    let text = std::fs::read(&paths.daemon_file).map_err(|_| ConnectError::NotRunning)?;
    let daemon: DaemonFile = serde_json::from_slice(&text).map_err(|_| ConnectError::NotRunning)?;
    let mut stream = transport::connect_raw(&daemon.endpoint)
        .await
        .map_err(|_| ConnectError::NotRunning)?;
    let hello = Request::Hello {
        protocol: PROTOCOL,
        client_version: env!("CARGO_PKG_VERSION").to_owned(),
        cookie: daemon.cookie.clone(),
    };
    send_control(&mut stream, &hello)
        .await
        .map_err(|_| ConnectError::NotRunning)?;
    match read_control::<_, Response>(&mut stream).await {
        Ok(Response::Welcome {
            daemon_version,
            lost,
        }) => Ok(Connection {
            stream,
            daemon_version,
            lost,
        }),
        Ok(Response::Rejected { daemon_version, .. }) => {
            Err(ConnectError::Incompatible { daemon_version })
        }
        Ok(other) => Err(ConnectError::Io(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unexpected {other:?}"),
        ))),
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Err(ConnectError::Rejected),
        Err(e) => Err(ConnectError::Io(e)),
    }
}

impl Connection {
    pub async fn call(&mut self, request: Request) -> Result<Response, ConnectError> {
        send_control(&mut self.stream, &request).await?;
        Ok(read_control(&mut self.stream).await?)
    }
}

/// Sends one control message.
pub async fn send_control<S: tokio::io::AsyncWrite + Unpin>(
    stream: &mut S,
    message: &impl serde::Serialize,
) -> io::Result<()> {
    let payload =
        serde_json::to_vec(message).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    frame::write_frame(stream, frame::FrameKind::Control, &payload).await
}

/// Reads one control message.
pub async fn read_control<S: tokio::io::AsyncRead + Unpin, T: serde::de::DeserializeOwned>(
    stream: &mut S,
) -> io::Result<T> {
    match frame::read_frame(stream).await? {
        (frame::FrameKind::Control, payload) => serde_json::from_slice(&payload)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "expected a control frame",
        )),
    }
}
