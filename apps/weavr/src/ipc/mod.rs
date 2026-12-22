//! Local IPC between surfaces (CLI, TUI) and the local service.

pub mod frame;
pub mod messages;
pub mod transport;

use std::io;
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::Notify;
use tokio::sync::broadcast::error::RecvError;
use weavr_session::{Change, IdSource, Owner, ProcessStatus, PtyProcess, RandomIds, TermSize};

use crate::paths::StatePaths;
use crate::sizes::{Seat, SizeHub};
pub use messages::{
    DaemonFile, LinkState, PROTOCOL, PairCode, PairState, RemoteBrowser, RemoteConnected,
    RemoteCut, RemoteStatus, Request, Response, SessionView, ShareWhat, WorkspaceView,
};
pub use transport::ClientStream;

/// Who is at the other end of a connection, as the operating system tells it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Caller {
    pub pid: Option<u32>,
}

/// What the service answers. Calls may block (they run on a blocking thread).
pub trait Handler: Send + Sync + 'static {
    /// Sessions lost in an earlier crash, not yet reported (sent once in `Welcome`).
    fn lost_sessions(&self) -> Vec<SessionView>;
    fn handle(&self, request: Request) -> Response;
    /// A request with its caller, for the commands that must come from a person (OQ-19).
    fn handle_from(&self, request: Request, _caller: Caller) -> Response {
        self.handle(request)
    }
    /// The sizes of the terminals that something shows.
    fn sizes(&self) -> Arc<SizeHub> {
        Arc::default()
    }
    /// The session a view asks to attach to, or the reply that refuses it.
    fn attach_target(&self, target: &str) -> Result<(SessionView, Arc<PtyProcess>), Response>;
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
        daemon_version: BUILD.to_owned(),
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
    serve_with(listener.inner, daemon, handler, shutdown).await
}

/// Where connections come from; a seam so tests can make accepting fail.
pub(crate) trait AcceptConnection: Send {
    fn accept(
        &mut self,
    ) -> impl std::future::Future<Output = io::Result<transport::ServerStream>> + Send;
}

impl AcceptConnection for transport::Listener {
    fn accept(
        &mut self,
    ) -> impl std::future::Future<Output = io::Result<transport::ServerStream>> + Send {
        transport::Listener::accept(self)
    }
}

/// Pause after a failed accept before trying again.
const ACCEPT_RETRY: Duration = Duration::from_millis(100);

pub(crate) async fn serve_with<A: AcceptConnection>(
    mut acceptor: A,
    daemon: DaemonFile,
    handler: Arc<dyn Handler>,
    shutdown: Arc<Notify>,
) -> io::Result<()> {
    let daemon = Arc::new(daemon);
    loop {
        tokio::select! {
            accepted = acceptor.accept() => match accepted {
                Ok(stream) => {
                    let caller = Caller { pid: transport::client_pid(&stream) };
                    tokio::spawn(handle_connection(stream, caller, Arc::clone(&daemon), Arc::clone(&handler)));
                }
                // One bad connection must never end the service and its sessions (I3).
                Err(e) => {
                    tracing::warn!(error = %e, "accepting a connection failed");
                    tokio::time::sleep(ACCEPT_RETRY).await;
                }
            },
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

async fn handle_connection<S>(
    mut stream: S,
    caller: Caller,
    daemon: Arc<DaemonFile>,
    handler: Arc<dyn Handler>,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    // Until the cookie is proven, nothing at all is sent back (AC-6).
    let Ok(Ok(hello)) =
        tokio::time::timeout(HELLO_TIMEOUT, read_control::<_, Request>(&mut stream)).await
    else {
        return;
    };
    if let Request::Shutdown { cookie } = &hello {
        if cookie_matches(cookie, &daemon.cookie) {
            let stopper = Arc::clone(&handler);
            let reply = run_blocking(move || stopper.handle(Request::StopDaemon)).await;
            let _ = send_control(
                &mut stream,
                &reply.unwrap_or(Response::Error {
                    code: "internal".into(),
                }),
            )
            .await;
        }
        return;
    }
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
            Ok(Request::Attach { target, cols, rows }) => {
                let lookup = Arc::clone(&handler);
                match run_blocking(move || lookup.attach_target(&target)).await {
                    Some(Ok((session, process))) => {
                        let seat = handler.sizes().local(&session.id, &process);
                        stream_session(stream, session, process, seat, cols, rows).await;
                        return;
                    }
                    Some(Err(reply)) => {
                        let _ = send_control(&mut stream, &reply).await;
                        continue;
                    }
                    None => return,
                }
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
        let response = run_blocking(move || request_handler.handle_from(request, caller))
            .await
            .unwrap_or(Response::Error {
                code: "internal".into(),
            });
        if send_control(&mut stream, &response).await.is_err() {
            return;
        }
    }
}

/// How often an attached view checks whether the process ended.
const EXIT_CHECK: Duration = Duration::from_millis(200);

async fn write_output<W: AsyncWrite + Unpin>(w: &mut W, chunk: &[u8]) -> io::Result<()> {
    frame::write_frame(
        w,
        frame::FrameKind::Output,
        &crate::attach::filter::strip_for_terminal(chunk),
    )
    .await
}

/// Whether a browser decides the size.
fn by_browser(change: &Change) -> bool {
    matches!(change.owner, Owner::Remote(_))
}

fn resized(change: &Change) -> Response {
    Response::Resized {
        cols: change.size.cols,
        rows: change.size.rows,
        by_browser: by_browser(change),
    }
}

/// Streams one session to an attached view until it detaches or the process ends (K-10).
async fn stream_session<S>(
    stream: S,
    session: SessionView,
    process: Arc<PtyProcess>,
    seat: Seat,
    cols: u16,
    rows: u16,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (mut read_half, mut write_half) = tokio::io::split(stream);
    if send_control(
        &mut write_half,
        &Response::Session {
            session: Box::new(session),
        },
    )
    .await
    .is_err()
    {
        return;
    }
    if cols > 0 && rows > 0 {
        seat.resize(TermSize { cols, rows });
    }
    let mut changes = seat.changes();
    let mut told = *changes.borrow_and_update();
    if by_browser(&told)
        && send_control(&mut write_half, &resized(&told))
            .await
            .is_err()
    {
        return;
    }
    let (snapshot, mut output) = process.snapshot_and_subscribe();
    if frame::write_frame(&mut write_half, frame::FrameKind::Snapshot, &snapshot)
        .await
        .is_err()
    {
        return;
    }
    // Reading frames is not cancel-safe, so it gets its own task.
    let (frames_tx, mut frames) = tokio::sync::mpsc::channel(64);
    let reader = tokio::spawn(async move {
        while let Ok(frame) = frame::read_frame(&mut read_half).await {
            if frames_tx.send(frame).await.is_err() {
                return;
            }
        }
    });
    let mut tick = tokio::time::interval(EXIT_CHECK);
    loop {
        tokio::select! {
            received = output.recv() => match received {
                Ok(chunk) => {
                    if write_output(&mut write_half, &chunk).await.is_err() {
                        break;
                    }
                }
                Err(RecvError::Lagged(_)) => {
                    // The view has the history already; catching up needs the screen only.
                    let (snapshot, fresh) = process.screen_snapshot_and_subscribe();
                    output = fresh;
                    if frame::write_frame(&mut write_half, frame::FrameKind::Snapshot, &snapshot).await.is_err() {
                        break;
                    }
                }
                Err(RecvError::Closed) => break,
            },
            Ok(()) = changes.changed() => {
                let change = *changes.borrow_and_update();
                let before = std::mem::replace(&mut told, change);
                // What the computer's own windows do to the size is no news to them.
                let news = by_browser(&change) || by_browser(&before);
                if !news || resized(&change) == resized(&before) {
                    continue;
                }
                let (snapshot, fresh) = process.screen_snapshot_and_subscribe();
                output = fresh;
                if send_control(&mut write_half, &resized(&change)).await.is_err()
                    || frame::write_frame(&mut write_half, frame::FrameKind::Snapshot, &snapshot).await.is_err()
                {
                    break;
                }
            }
            frame = frames.recv() => match frame {
                Some((frame::FrameKind::Input, bytes)) => {
                    seat.typed(&bytes);
                    let target = Arc::clone(&process);
                    let _ = run_blocking(move || target.write_input(&bytes)).await;
                }
                Some((frame::FrameKind::Control, payload)) => {
                    if let Ok(Request::Resize { cols, rows }) = serde_json::from_slice(&payload) {
                        seat.resize(TermSize { cols, rows });
                    }
                }
                Some(_) => {}
                // The view detached.
                None => break,
            },
            _ = tick.tick() => {
                if let ProcessStatus::Exited { code } = process.status() {
                    while let Ok(chunk) = output.try_recv() {
                        let _ = write_output(&mut write_half, &chunk).await;
                    }
                    let _ = send_control(&mut write_half, &Response::Ended { exit_code: code }).await;
                    break;
                }
            }
        }
    }
    reader.abort();
}

/// This build: the version, and in a release also the commit it was made from.
pub const BUILD: &str = env!("WEAVR_BUILD");

/// Whether the service runs another build than the release `ours`: an update replaces the
/// program and leaves the running service, and its sessions, alone. A build made by hand does
/// not know its commit and never says so.
pub fn other_build(ours: &str, service: &str) -> bool {
    ours.contains('+') && ours != service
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
    if !paths.daemon_file.exists() || !paths.service_alive() {
        return Err(ConnectError::NotRunning);
    }
    let text = std::fs::read(&paths.daemon_file).map_err(|_| ConnectError::NotRunning)?;
    let daemon: DaemonFile = serde_json::from_slice(&text).map_err(|_| ConnectError::NotRunning)?;
    let mut stream = transport::connect_raw(&daemon.endpoint)
        .await
        .map_err(|_| ConnectError::NotRunning)?;
    let hello = Request::Hello {
        protocol: PROTOCOL,
        client_version: BUILD.to_owned(),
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

/// What an attached view receives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttachEvent {
    /// Redraws the whole screen; comes first, and again after the view fell behind.
    Snapshot(Vec<u8>),
    Output(Vec<u8>),
    /// The terminal has another size than this view asked for, or this view's again. The
    /// screen in the new size follows.
    Resized {
        cols: u16,
        rows: u16,
        by_browser: bool,
    },
    Ended {
        exit_code: Option<i32>,
    },
}

/// The service did not attach the view.
#[derive(Debug, thiserror::Error)]
pub enum AttachError {
    #[error("the service refused to attach: {0:?}")]
    Refused(Response),
    #[error("attach failed: {0}")]
    Io(#[from] io::Error),
}

/// A view attached to one session.
pub struct Attached {
    pub session: SessionView,
    reader: AttachReader,
    writer: AttachWriter,
}

pub struct AttachReader {
    inner: tokio::io::ReadHalf<ClientStream>,
}

pub struct AttachWriter {
    inner: tokio::io::WriteHalf<ClientStream>,
}

impl Attached {
    pub fn into_split(self) -> (SessionView, AttachReader, AttachWriter) {
        (self.session, self.reader, self.writer)
    }

    pub async fn next_event(&mut self) -> io::Result<AttachEvent> {
        self.reader.next_event().await
    }

    pub async fn send_input(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.writer.send_input(bytes).await
    }

    pub async fn resize(&mut self, cols: u16, rows: u16) -> io::Result<()> {
        self.writer.resize(cols, rows).await
    }
}

impl AttachReader {
    /// Not cancel-safe: run it in its own task rather than in a `select!` branch.
    pub async fn next_event(&mut self) -> io::Result<AttachEvent> {
        loop {
            match frame::read_frame(&mut self.inner).await? {
                (frame::FrameKind::Snapshot, bytes) => return Ok(AttachEvent::Snapshot(bytes)),
                (frame::FrameKind::Output, bytes) => return Ok(AttachEvent::Output(bytes)),
                (frame::FrameKind::Control, payload) => match serde_json::from_slice(&payload) {
                    Ok(Response::Ended { exit_code }) => {
                        return Ok(AttachEvent::Ended { exit_code });
                    }
                    Ok(Response::Resized {
                        cols,
                        rows,
                        by_browser,
                    }) => {
                        return Ok(AttachEvent::Resized {
                            cols,
                            rows,
                            by_browser,
                        });
                    }
                    _ => {}
                },
                (frame::FrameKind::Input, _) => {}
            }
        }
    }
}

impl AttachWriter {
    pub async fn send_input(&mut self, bytes: &[u8]) -> io::Result<()> {
        for piece in bytes.chunks(frame::MAX_PAYLOAD) {
            frame::write_frame(&mut self.inner, frame::FrameKind::Input, piece).await?;
        }
        Ok(())
    }

    pub async fn resize(&mut self, cols: u16, rows: u16) -> io::Result<()> {
        send_control(&mut self.inner, &Request::Resize { cols, rows }).await
    }
}

/// Stops the running service with the version-independent `Shutdown` message.
pub async fn shutdown(paths: &StatePaths) -> Result<(), ConnectError> {
    if !paths.daemon_file.exists() || !paths.service_alive() {
        return Ok(());
    }
    let text = std::fs::read(&paths.daemon_file).map_err(|_| ConnectError::NotRunning)?;
    let daemon: DaemonFile = serde_json::from_slice(&text).map_err(|_| ConnectError::NotRunning)?;
    let mut stream = transport::connect_raw(&daemon.endpoint).await?;
    send_control(
        &mut stream,
        &Request::Shutdown {
            cookie: daemon.cookie,
        },
    )
    .await?;
    // The service may close the connection right after replying.
    match read_control::<_, Response>(&mut stream).await {
        Ok(Response::Stopped) | Err(_) => Ok(()),
        Ok(other) => Err(ConnectError::Io(io::Error::other(format!(
            "unexpected {other:?}"
        )))),
    }
}

impl Connection {
    /// Turns this connection into a view of `target`; size of the view in cells.
    pub async fn attach(
        mut self,
        target: &str,
        cols: u16,
        rows: u16,
    ) -> Result<Attached, AttachError> {
        send_control(
            &mut self.stream,
            &Request::Attach {
                target: target.to_owned(),
                cols,
                rows,
            },
        )
        .await?;
        match read_control::<_, Response>(&mut self.stream).await? {
            Response::Session { session } => {
                let (reader, writer) = tokio::io::split(self.stream);
                Ok(Attached {
                    session: *session,
                    reader: AttachReader { inner: reader },
                    writer: AttachWriter { inner: writer },
                })
            }
            other => Err(AttachError::Refused(other)),
        }
    }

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

#[cfg(all(test, windows))]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    struct Stub;

    impl Handler for Stub {
        fn lost_sessions(&self) -> Vec<SessionView> {
            Vec::new()
        }
        fn handle(&self, _request: Request) -> Response {
            Response::Sessions {
                sessions: Vec::new(),
            }
        }
        fn attach_target(&self, _target: &str) -> Result<(SessionView, Arc<PtyProcess>), Response> {
            Err(Response::NotFound)
        }
    }

    /// Fails its first accept, then accepts normally.
    struct FailsOnce {
        failed: bool,
        inner: transport::Listener,
    }

    impl AcceptConnection for FailsOnce {
        fn accept(
            &mut self,
        ) -> impl std::future::Future<Output = io::Result<transport::ServerStream>> + Send {
            let fail = !self.failed;
            self.failed = true;
            let inner = &mut self.inner;
            async move {
                if fail {
                    Err(io::Error::other("injected"))
                } else {
                    inner.accept().await
                }
            }
        }
    }

    /// AC-12: what a view on this computer hears about the size, and in which order.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_12_a_local_view_learns_when_a_browser_has_the_size() {
        use frame::FrameKind;
        const DESK: TermSize = TermSize {
            cols: 100,
            rows: 30,
        };
        const PHONE: TermSize = TermSize { cols: 45, rows: 20 };
        /// The next message about the size; it is followed at once by the screen in that size.
        async fn told(view: &mut tokio::io::DuplexStream) -> (u16, u16, bool) {
            loop {
                let next = frame::read_frame(&mut *view);
                let next = tokio::time::timeout(Duration::from_secs(20), next).await;
                let (kind, payload) = next.expect("a frame").unwrap();
                assert_ne!(kind, FrameKind::Snapshot, "only after its size");
                if kind != FrameKind::Control {
                    continue;
                }
                if let Response::Resized {
                    cols,
                    rows,
                    by_browser,
                } = serde_json::from_slice(&payload).unwrap()
                {
                    let (next, _) = frame::read_frame(view).await.unwrap();
                    assert_eq!(next, FrameKind::Snapshot);
                    return (cols, rows, by_browser);
                }
            }
        }
        let spec = weavr_session::CommandSpec {
            program: None,
            args: Vec::new(),
            cwd: std::env::temp_dir(),
        };
        let process = Arc::new(PtyProcess::spawn(&spec, DESK).unwrap());
        let hub = SizeHub::default();
        let session: SessionView = serde_json::from_value(serde_json::json!({
            "id": "ses_1", "alias": "api", "workspace": ".", "state": "running",
            "started_at_ms": 0, "exit_code": null,
        }))
        .unwrap();
        let phone = hub.remote("ses_1", &process);
        phone.resize(PHONE);

        // Opened while a browser has the size already.
        let (service, mut view) = tokio::io::duplex(1 << 20);
        let seat = hub.local("ses_1", &process);
        let (p, cols, rows) = (Arc::clone(&process), DESK.cols, DESK.rows);
        tokio::spawn(stream_session(service, session, p, seat, cols, rows));
        let phones = (PHONE.cols, PHONE.rows, true);
        assert_eq!(told(&mut view).await, phones);
        phone.release();
        assert_eq!(told(&mut view).await, (DESK.cols, DESK.rows, false));
        phone.resize(PHONE);
        assert_eq!(told(&mut view).await, phones);
        frame::write_frame(&mut view, FrameKind::Input, b"x")
            .await
            .unwrap();
        assert_eq!(told(&mut view).await, (DESK.cols, DESK.rows, false));
        assert_eq!(process.size(), DESK);

        // Its own resizes are no news to it: the next word is about the phone again.
        let own = Request::Resize { cols: 90, rows: 28 };
        send_control(&mut view, &own).await.unwrap();
        let start = std::time::Instant::now();
        while process.size().cols != 90 && start.elapsed() < Duration::from_secs(20) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        phone.resize(PHONE);
        assert_eq!(told(&mut view).await, phones);
        process.kill().unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn serve_survives_an_accept_error() {
        let dir = tempfile::tempdir().unwrap();
        let paths = StatePaths::at(dir.path());
        paths.ensure_root().unwrap();
        let lock = std::fs::File::create(&paths.lock).unwrap();
        lock.try_lock().unwrap();
        let (listener, daemon) = bind(&paths, "test").unwrap();
        let shutdown = Arc::new(Notify::new());
        let acceptor = FailsOnce {
            failed: false,
            inner: listener.inner,
        };
        tokio::spawn(serve_with(
            acceptor,
            daemon,
            Arc::new(Stub),
            Arc::clone(&shutdown),
        ));
        let answered = tokio::time::timeout(Duration::from_secs(10), async {
            let mut conn = connect(&paths).await.unwrap();
            conn.call(Request::ListSessions).await.unwrap()
        })
        .await;
        assert!(
            answered.is_ok(),
            "the service stopped serving after one failed accept"
        );
        shutdown.notify_one();
    }

    #[test]
    fn a_release_notices_a_service_of_another_build() {
        assert!(super::other_build("0.1.0+7c1b31b", "0.1.0+9c7c432"));
        assert!(
            other_build("0.1.0+7c1b31b", "0.1.0"),
            "from before builds were noted"
        );
        assert!(!super::other_build("0.1.0+7c1b31b", "0.1.0+7c1b31b"));
        assert!(
            !other_build("0.1.0", "0.1.0+7c1b31b"),
            "a build made by hand"
        );
    }
}
