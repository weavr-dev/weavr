//! The open interfaces that show who is connected from elsewhere (`remote-2` R-7). Each keeps one
//! connection for it, and its end is the end of the window, however the program went.

use tokio::sync::watch;

/// The windows of this kind. Kept in memory only: a service that starts again knows of none until
/// they say so on a new connection.
#[derive(Clone, Default)]
pub struct SignWindows(watch::Sender<Open>);

#[derive(Default)]
struct Open {
    /// How many there are now.
    windows: usize,
    /// How often the last one closed. A moment without any is found also when it is over.
    gone: u64,
}

impl SignWindows {
    pub(crate) fn count(&self) -> usize {
        self.0.borrow().windows
    }

    /// One more. Whoever asks for it was checked to be a person's.
    pub(crate) fn open(&self) -> SignWindow {
        self.0.send_modify(|open| open.windows += 1);
        SignWindow(self.clone())
    }

    /// Stands for the time since which there was a window without a break; `None` while there is
    /// none.
    pub(crate) fn since(&self) -> Option<u64> {
        let open = self.0.borrow();
        (open.windows > 0).then_some(open.gone)
    }

    /// Waits for the end of the time that `since` stands for.
    pub(crate) async fn all_closed(&self, since: u64) {
        let mut open = self.0.subscribe();
        let _ = open.wait_for(|open| open.gone != since).await;
    }
}

/// One window; it counts until this is dropped.
pub struct SignWindow(SignWindows);

impl SignWindow {
    /// How many count now, this one among them.
    pub(crate) fn among(&self) -> usize {
        self.0.count()
    }
}

impl Drop for SignWindow {
    fn drop(&mut self) {
        self.0.0.send_modify(|open| {
            open.windows -= 1;
            open.gone += u64::from(open.windows == 0);
        });
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::process::{Command, Stdio};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
    use tokio::sync::Notify;
    use weavr_session::PtyProcess;

    use super::*;
    use crate::ipc::transport::{ClientStream, connect_raw};
    use crate::ipc::{
        Caller, DaemonFile, Handler, PROTOCOL, Request, Response, SessionView, bind,
        handle_connection, read_control, refusal, send_control, serve,
    };
    use crate::paths::StatePaths;

    /// Takes everybody for a person: what is looked at here is the connection.
    struct Anybody(SignWindows);

    impl Handler for Anybody {
        fn lost_sessions(&self) -> Vec<SessionView> {
            Vec::new()
        }
        fn handle(&self, _: Request) -> Response {
            refusal("unsupported_request")
        }
        fn sign_window(&self, _: &Caller) -> Result<SignWindow, Response> {
            Ok(self.0.open())
        }
        fn attach_target(&self, _: &str) -> Result<(SessionView, Arc<PtyProcess>), Response> {
            Err(Response::NotFound)
        }
    }

    /// A service at the real endpoint of this system: a pipe or a socket.
    struct Service {
        windows: SignWindows,
        paths: StatePaths,
        shutdown: Arc<Notify>,
        _dir: tempfile::TempDir,
    }

    impl Drop for Service {
        fn drop(&mut self) {
            self.shutdown.notify_one();
        }
    }

    fn service() -> Service {
        let dir = tempfile::tempdir().unwrap();
        let paths = StatePaths::at(dir.path());
        let (listener, daemon) = bind(&paths, "test").unwrap();
        let (windows, shutdown) = (SignWindows::default(), Arc::new(Notify::new()));
        let handler = Arc::new(Anybody(windows.clone()));
        tokio::spawn(serve(listener, daemon, handler, Arc::clone(&shutdown)));
        Service {
            windows,
            paths,
            shutdown,
            _dir: dir,
        }
    }

    fn daemon(paths: &StatePaths) -> DaemonFile {
        serde_json::from_slice(&std::fs::read(&paths.daemon_file).unwrap()).unwrap()
    }

    /// A connection that has introduced itself.
    async fn greeted(paths: &StatePaths) -> ClientStream {
        let daemon = daemon(paths);
        let stream = connect_raw(&daemon.endpoint).await.unwrap();
        greets(stream, daemon).await
    }

    async fn greets<S: AsyncRead + AsyncWrite + Unpin>(mut stream: S, daemon: DaemonFile) -> S {
        let hello = Request::Hello {
            protocol: PROTOCOL,
            client_version: "test".into(),
            cookie: daemon.cookie,
        };
        send_control(&mut stream, &hello).await.unwrap();
        let welcome: Response = read_control(&mut stream).await.unwrap();
        assert!(matches!(welcome, Response::Welcome { .. }), "{welcome:?}");
        stream
    }

    /// A connection that is a window, and what it was told.
    async fn window(paths: &StatePaths) -> (ClientStream, Response) {
        asks(greeted(paths).await).await
    }

    async fn asks<S: AsyncRead + AsyncWrite + Unpin>(mut stream: S) -> (S, Response) {
        let ask = Request::ShowsSign;
        send_control(&mut stream, &ask).await.unwrap();
        let reply = read_control(&mut stream).await.unwrap();
        (stream, reply)
    }

    impl Service {
        /// Waits until so many windows count.
        async fn settles_at(&self, count: usize) {
            let start = Instant::now();
            while self.windows.count() != count {
                let waits = start.elapsed() < Duration::from_secs(30);
                assert!(waits, "{} and not {count}", self.windows.count());
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn every_open_window_counts_once() {
        let service = service();
        let mut open = Vec::new();
        for windows in 1..=40 {
            let (window, reply) = window(&service.paths).await;
            assert_eq!(reply, Response::Counted { windows });
            open.push(window);
        }
        // Whichever of them closes.
        open.swap(0, 39);
        while open.pop().is_some() {
            service.settles_at(open.len()).await;
        }
    }

    /// Being connected is not enough, however far it got.
    #[tokio::test(flavor = "multi_thread")]
    async fn who_does_not_say_it_is_no_window() {
        let service = service();
        let endpoint = daemon(&service.paths).endpoint;
        let silent = connect_raw(&endpoint).await.unwrap();
        let only_greeted = greeted(&service.paths).await;
        let mut halfway = greeted(&service.paths).await;
        halfway.write_all(&[0, 0, 0, 20, 0, b'{']).await.unwrap();
        // These three were there before this one.
        let (window, reply) = window(&service.paths).await;
        assert_eq!(reply, Response::Counted { windows: 1 });
        drop((silent, only_greeted, halfway));
        drop(window);
        service.settles_at(0).await;
    }

    /// It was gone before it heard the answer.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_window_that_leaves_at_once_does_not_stay_counted() {
        let service = service();
        for _ in 0..20 {
            let mut stream = greeted(&service.paths).await;
            let ask = Request::ShowsSign;
            send_control(&mut stream, &ask).await.unwrap();
        }
        let (window, _) = window(&service.paths).await;
        service.settles_at(1).await;
        drop(window);
        service.settles_at(0).await;
    }

    /// An answer that takes long would hide that the window closed, so none is given there.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_window_that_asks_for_more_on_its_connection_is_none_any_more() {
        let service = service();
        let (mut window, _) = window(&service.paths).await;
        let more = Request::ListSessions;
        send_control(&mut window, &more).await.unwrap();
        let reply = read_control::<_, Response>(&mut window).await;
        assert!(reply.is_err(), "{reply:?}");
        service.settles_at(0).await;
    }

    /// It keeps its end, but said that nothing more comes from it.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn a_half_closed_socket_is_no_window() {
        let service = service();
        let (mut window, _) = window(&service.paths).await;
        window.shutdown().await.unwrap();
        service.settles_at(0).await;
        drop(window);
    }

    /// Its end of the connection lives on, as in another program that was handed it.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_window_whose_program_ended_is_none_though_its_connection_goes_on() {
        let service = service();
        let waits = if cfg!(windows) { "cmd.exe" } else { "cat" };
        let mut program = Command::new(waits)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let (theirs, ours) = tokio::io::duplex(4096);
        let caller = Caller::of(Some(program.id()));
        let handler = Arc::new(Anybody(service.windows.clone()));
        let known = daemon(&service.paths);
        tokio::spawn(handle_connection(ours, caller, Arc::new(known), handler));
        let stream = greets(theirs, daemon(&service.paths)).await;
        let (_stream, reply) = asks(stream).await;
        assert_eq!(reply, Response::Counted { windows: 1 });
        tokio::time::sleep(Duration::from_millis(2500)).await;
        assert_eq!(service.windows.count(), 1, "while it runs");
        program.kill().unwrap();
        program.wait().unwrap();
        service.settles_at(0).await;
    }

    /// Not a test of its own: a window in a program of its own, which the test below ends.
    #[tokio::test]
    #[ignore = "run by the test below"]
    async fn is_a_window_until_it_is_killed() {
        let home = std::env::var_os("WEAVR_HOME").unwrap();
        let _window = window(&StatePaths::at(home.as_ref())).await;
        tokio::time::sleep(Duration::from_secs(60)).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_killed_program_is_no_window_any_more() {
        let service = service();
        let window = "ipc::sign::tests::is_a_window_until_it_is_killed";
        let mut program = Command::new(std::env::current_exe().unwrap())
            .args([window, "--exact", "--ignored"])
            .env("WEAVR_HOME", &service.paths.root)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        service.settles_at(1).await;
        program.kill().unwrap();
        program.wait().unwrap();
        service.settles_at(0).await;
    }
}
