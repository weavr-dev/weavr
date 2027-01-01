//! Local IPC between surfaces (CLI, TUI) and the local service.

mod sign;
pub mod transport;

use std::io;
use std::sync::{Arc, Weak};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::Notify;
use tokio::sync::broadcast::error::RecvError;
use weavr_session::{
    Change, IdSource, LastScreen, Owner, ProcessStatus, PtyProcess, RandomIds, TermSize,
};

use crate::paths::StatePaths;
use crate::platform::ClientProcess;
use crate::sizes::{Seat, SizeHub};
pub(crate) use sign::{SignWindow, SignWindows};
pub use weavr_client::{
    AccountView, AgentAnswer, AgentView, Asker, AttachError, AttachEvent, AttachReader,
    AttachWriter, Attached, BUILD, CONTRACT, ChatView, ConnectError, Connection, DaemonFile,
    FeatureView, LinkState, PROTOCOL, PairCode, PairState, RelayError, RemoteBrowser,
    RemoteConnected, RemoteCut, RemoteShared, RemoteStatus, RemoteWatching, Request, Response,
    SessionView, ShareWhat, ToolUsage, UsageLook, WorkspaceView, connect, frame, messages,
    read_control, send_control, shutdown,
};

// What a session shows when a surface attaches always fits one frame.
const _: () = assert!(weavr_session::SNAPSHOT_MAX_BYTES < frame::MAX_PAYLOAD);

/// The answer to a request that is not carried out: a stable reason code.
pub(crate) fn refusal(code: &str) -> Response {
    Response::Error { code: code.into() }
}

/// Who is at the other end of a connection, as the operating system tells it; the default is
/// one that cannot be told.
#[derive(Clone, Default)]
pub struct Caller {
    process: Option<Arc<ClientProcess>>,
    over_ssh: bool,
}

impl Caller {
    /// Looks at the process now; from here on it is that process, not whatever has its id.
    pub(crate) fn of(pid: Option<u32>) -> Caller {
        Caller {
            process: pid.and_then(ClientProcess::open).map(Arc::new),
            over_ssh: false,
        }
    }

    /// It carries what came from another computer, and nobody here knows from whom
    /// (`session-21`, H-7).
    pub(crate) fn is_over_ssh(&self) -> bool {
        self.over_ssh
    }

    pub(crate) fn pid(&self) -> Option<u32> {
        self.process.as_ref().map(|p| p.pid())
    }

    /// Whether it was started from one of the service's sessions; `None` when nobody can tell.
    pub(crate) fn in_session(&self) -> Option<bool> {
        self.process.as_ref()?.in_session()
    }

    /// Waits until the process has ended, or cannot be told to run. The connection does not say
    /// it: another process may have been handed its end.
    async fn ended(&self) {
        while let Some(process) = self.process.clone() {
            if run_blocking(move || process.runs()).await != Some(true) {
                return;
            }
            tokio::time::sleep(CALLER_LOOK).await;
        }
    }

    /// This connection, without keeping hold of it.
    pub(crate) fn to_ref(&self) -> CallerRef {
        CallerRef(
            self.process
                .as_ref()
                .map(Arc::downgrade)
                .unwrap_or_default(),
        )
    }
}

/// How often the program behind a window that shows the sign is looked at.
const CALLER_LOOK: Duration = Duration::from_secs(2);

/// Points to the caller of one connection while that is open.
pub(crate) struct CallerRef(Weak<ClientProcess>);

impl CallerRef {
    pub(crate) fn is_there(&self) -> bool {
        self.0.strong_count() > 0
    }

    pub(crate) fn is(&self, caller: &Caller) -> bool {
        let same = |c: &Arc<ClientProcess>| std::ptr::eq(self.0.as_ptr(), Arc::as_ptr(c));
        caller.process.as_ref().is_some_and(same)
    }
}

/// A session as surfaces see it, without its process id.
pub(crate) fn view(info: &weavr_session::SessionInfo) -> SessionView {
    SessionView {
        id: info.id.to_string(),
        alias: info.alias.to_string(),
        workspace: info.workspace.clone(),
        state: info.state,
        started_at_ms: info.started_at_ms,
        exit_code: info.exit_code,
        ended_at_ms: info.ended_at_ms,
        pid: None,
        unplaced: false,
        chat: false,
        description: info.description.clone().map(String::from),
        program: None,
        args: Vec::new(),
        continues: None,
        left: false,
        started_by: info.started_by.as_ref().map(ToString::to_string),
        home: info.home.clone(),
    }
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
    /// One more view on this computer, of this program.
    fn seat(&self, session: &str, process: &Arc<PtyProcess>, program: Option<u32>) -> Seat {
        self.sizes().local_of(session, process, program)
    }
    /// Why `caller` may not make this request now, if it may not.
    fn refuses(&self, _request: &Request, _caller: &Caller) -> Option<Response> {
        None
    }
    /// Counts a window that shows the sign, for as long as what this returns is kept; or the
    /// reply that refuses it.
    fn sign_window(&self, _caller: &Caller) -> Result<SignWindow, Response> {
        Err(refusal("unsupported_request"))
    }
    /// The session a view asks to attach to, or the reply that refuses it.
    fn attach_target(&self, target: &str) -> Result<(SessionView, Arc<PtyProcess>), Response>;
    /// What a session that ended last showed, if that is kept.
    fn ended_target(&self, _target: &str) -> Option<(SessionView, Arc<LastScreen>)> {
        None
    }
    /// Whether the conversation of an AI tool that has just ended in a session can go on.
    fn continues(&self, _session: &str) -> Option<weavr_types::Continues> {
        None
    }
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
                    let caller = Caller::of(transport::client_pid(&stream));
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
    mut caller: Caller,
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
            // It ends every session, so whoever may not end one may not ask for this either.
            let stop = move || {
                let refused = stopper.refuses(&Request::StopDaemon, &caller);
                refused.unwrap_or_else(|| stopper.handle(Request::StopDaemon))
            };
            let reply = run_blocking(stop).await;
            let _ = send_control(&mut stream, &reply.unwrap_or(refusal("internal"))).await;
        }
        return;
    }
    let Request::Hello {
        protocol,
        cookie,
        over_ssh,
        ..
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
    caller.over_ssh = over_ssh;
    let lost_handler = Arc::clone(&handler);
    // They are told once, and to somebody at this computer.
    let lost = match over_ssh {
        true => Vec::new(),
        false => run_blocking(move || lost_handler.lost_sessions())
            .await
            .unwrap_or_default(),
    };
    let welcome = Response::Welcome {
        daemon_version: daemon.daemon_version.clone(),
        lost,
        contract: CONTRACT,
    };
    if send_control(&mut stream, &welcome).await.is_err() {
        return;
    }
    loop {
        let request = match read_control::<_, Request>(&mut stream).await {
            Ok(Request::Hello { .. }) => {
                let _ = send_control(&mut stream, &refusal("already_connected")).await;
                continue;
            }
            Ok(Request::Attach { target, cols, rows }) => {
                let (lookup, from) = (Arc::clone(&handler), caller.clone());
                let found = run_blocking(move || {
                    let request = Request::Attach {
                        target: target.clone(),
                        cols,
                        rows,
                    };
                    if let Some(refusal) = lookup.refuses(&request, &from) {
                        return (Err(refusal), None);
                    }
                    let found = lookup.attach_target(&target);
                    let missing = matches!(found, Err(Response::NotFound));
                    let ended = missing.then(|| lookup.ended_target(&target)).flatten();
                    (found, ended)
                });
                let found = match found.await {
                    Some((_, Some((session, last)))) => {
                        let _ = send_ended(&mut stream, session, &last).await;
                        return;
                    }
                    Some((found, None)) => Some(found),
                    None => None,
                };
                match found {
                    Some(Ok((session, process))) => {
                        let seat = handler.seat(&session.id, &process, caller.pid());
                        let (asked, id) = (Arc::clone(&handler), session.id.clone());
                        let view = View {
                            process,
                            continues: Box::new(move || asked.continues(&id)),
                        };
                        stream_session(stream, session, view, seat, cols, rows).await;
                        return;
                    }
                    Some(Err(reply)) => {
                        let _ = send_control(&mut stream, &reply).await;
                        continue;
                    }
                    None => return,
                }
            }
            Ok(Request::ShowsSign) => {
                let (asked, from) = (Arc::clone(&handler), caller.clone());
                match run_blocking(move || asked.sign_window(&from)).await {
                    Some(Ok(mut window)) => {
                        let windows = window.among();
                        let counted = Response::Counted { windows };
                        if send_control(&mut stream, &counted).await.is_ok() {
                            // Nothing is answered from here on, so the end is seen at once.
                            tokio::select! {
                                _ = frame::read_frame(&mut stream) => {}
                                () = caller.ended() => {}
                                () = window.follow() => {}
                            }
                        }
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
                let _ = send_control(&mut stream, &refusal("invalid_request")).await;
                continue;
            }
            Err(_) => return,
        };
        let request_handler = Arc::clone(&handler);
        let caller = caller.clone();
        let response = run_blocking(move || request_handler.handle_from(request, caller))
            .await
            .unwrap_or(refusal("internal"));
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
        &crate::filter::strip_for_terminal(chunk),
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

/// All there is to say about a session that ended: its last screen, for the size it had.
async fn send_ended<W: AsyncWrite + Unpin>(
    w: &mut W,
    session: SessionView,
    last: &LastScreen,
) -> io::Result<()> {
    let ended = Response::Ended {
        exit_code: session.exit_code,
        continues: session.continues,
    };
    let session = Box::new(session);
    send_control(w, &Response::Session { session }).await?;
    let size = Response::Resized {
        cols: last.size.cols,
        rows: last.size.rows,
        by_browser: false,
    };
    send_control(w, &size).await?;
    frame::write_frame(w, frame::FrameKind::Snapshot, &last.bytes).await?;
    send_control(w, &ended).await
}

/// The session that a view shows.
struct View {
    process: Arc<PtyProcess>,
    /// Asked when the process has ended: whether its conversation can go on.
    continues: Box<dyn FnOnce() -> Option<weavr_types::Continues> + Send>,
}

/// Streams one session to an attached view until it detaches or the process ends (K-10).
async fn stream_session<S>(
    stream: S,
    session: SessionView,
    view: View,
    seat: Seat,
    cols: u16,
    rows: u16,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let process = view.process;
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
                    let (snapshot, fresh) = process.view_screen_and_subscribe();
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
                let (snapshot, fresh) = process.view_screen_and_subscribe();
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
                    let told = run_blocking(view.continues).await;
                    let ended = Response::Ended {
                        exit_code: code,
                        continues: told.flatten(),
                    };
                    let _ = send_control(&mut write_half, &ended).await;
                    break;
                }
            }
        }
    }
    reader.abort();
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
        let p = View {
            process: p,
            continues: Box::new(|| None),
        };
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

    /// Attaching gives the keys of a session, so it is refused like any other request.
    #[tokio::test]
    async fn who_may_not_attach_does_not_reach_the_session() {
        struct Refuses;
        impl Handler for Refuses {
            fn lost_sessions(&self) -> Vec<SessionView> {
                Vec::new()
            }
            fn handle(&self, _: Request) -> Response {
                Response::NotFound
            }
            fn refuses(&self, request: &Request, _: &Caller) -> Option<Response> {
                let code = "answering_question".to_owned();
                matches!(request, Request::Attach { .. }).then_some(Response::Error { code })
            }
            fn attach_target(&self, _: &str) -> Result<(SessionView, Arc<PtyProcess>), Response> {
                panic!("looked up although refused")
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let (_listener, daemon) = bind(&StatePaths::at(dir.path()), "i").unwrap();
        let (mut client, service) = tokio::io::duplex(64 * 1024);
        let hello = Request::Hello {
            protocol: PROTOCOL,
            cookie: daemon.cookie.clone(),
            over_ssh: false,
            client_version: "test".into(),
        };
        let caller = Caller::default();
        tokio::spawn(handle_connection(
            service,
            caller,
            Arc::new(daemon),
            Arc::new(Refuses),
        ));
        send_control(&mut client, &hello).await.unwrap();
        let _: Response = read_control(&mut client).await.unwrap();
        let attach = Request::Attach {
            target: "api".into(),
            cols: 80,
            rows: 24,
        };
        send_control(&mut client, &attach).await.unwrap();
        let reply: Response = read_control(&mut client).await.unwrap();
        assert!(
            matches!(&reply, Response::Error { code } if code == "answering_question"),
            "{reply:?}"
        );
    }
}
