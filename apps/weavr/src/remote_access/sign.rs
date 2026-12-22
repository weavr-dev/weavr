//! The marker on this computer while a browser is connected (`remote-1` §3.1): which surface
//! shows it, and the window that does when no interface is open.

use std::io;
use std::pin::Pin;
use std::process::Child;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::Duration;

use tokio::sync::Notify;
use tokio::time::Instant;

use super::access::{RemoteAccess, Sign};

/// How long a surface that asked for what to show counts as showing it.
const FRESH: Duration = Duration::from_secs(5);
/// Surfaces ask once a second. After this long without a word the window is opened, early
/// enough to be there before [`FRESH`] is over.
const SILENT: Duration = Duration::from_millis(2500);
/// How long the window has to appear.
const OPENING: Duration = Duration::from_secs(5);

/// How the window ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    /// It was closed, or its process was.
    Closed,
    /// It ended as if nobody needed it, having asked last at this time. Any program of this
    /// user can end it so.
    Unneeded(Instant),
}

/// Starts the window; an error where there is none.
pub type Opener = Box<dyn Fn() -> io::Result<Child> + Send + Sync>;

/// The surfaces that show the marker. A surface is trusted to draw what it asks for; that a
/// person started it, and not a program in a session, is checked before it counts.
pub struct Signs {
    me: Weak<Signs>,
    open: Opener,
    /// What closing the window does.
    closed: OnceLock<Box<dyn Fn(End) + Send + Sync>>,
    inner: Mutex<Inner>,
    news: Notify,
}

#[derive(Default)]
struct Inner {
    /// When an interface last asked, and the window.
    interface: Option<Instant>,
    window: Option<Instant>,
    /// Since when the window this service started is there; it is until its process ends.
    opened: Option<Instant>,
}

impl Inner {
    fn last(&self) -> Option<Instant> {
        self.interface.max(self.window)
    }
}

impl Signs {
    pub fn new(open: Opener) -> std::sync::Arc<Signs> {
        std::sync::Arc::new_cyclic(|me| Signs {
            me: me.clone(),
            open,
            closed: OnceLock::new(),
            inner: Mutex::default(),
            news: Notify::new(),
        })
    }

    /// Closing the window cuts, as the key in it does (`remote-1` §3.1 items 5 and 6). That it
    /// was not needed is believed unless it knew of a browser that is still connected.
    pub fn cut_when_closed(&self, remote: &std::sync::Arc<RemoteAccess>) {
        let remote = std::sync::Arc::downgrade(remote);
        self.on_closed(move |end| {
            let Some(remote) = remote.upgrade() else {
                return;
            };
            if let End::Unneeded(asked) = end
                && !remote.connected_since(asked)
            {
                return;
            }
            tracing::info!("the window with the remote access marker was closed");
            if let Err(e) = remote.set_on(false) {
                tracing::warn!(kind = ?e.kind(), "remote access is off, but that was not saved");
            }
        });
    }

    fn on_closed(&self, then: impl Fn(End) + Send + Sync + 'static) {
        let _ = self.closed.set(Box::new(then));
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A surface asks for what to show, and shows it. To be called before that is looked up,
    /// so that the answer is never older than the asking. Gives whether an interface shows the
    /// marker: the window is not needed then.
    pub fn seen(&self, window: bool) -> bool {
        let now = Instant::now();
        let mut inner = self.inner();
        if window {
            inner.window = Some(now);
        } else {
            inner.interface = Some(now);
        }
        let interface = inner.interface.is_some_and(|at| now - at < SILENT);
        drop(inner);
        self.news.notify_waiters();
        interface
    }

    /// Starts the window unless there is one. `false` if it cannot be.
    fn open_window(&self) -> bool {
        {
            let mut inner = self.inner();
            if inner.opened.is_some() {
                return true;
            }
            inner.opened = Some(Instant::now());
        }
        let mut child = match (self.open)() {
            Ok(child) => child,
            Err(e) => {
                self.inner().opened = None;
                tracing::warn!(kind = ?e.kind(), "no window can show the remote access marker");
                return false;
            }
        };
        let me = self.me.clone();
        std::thread::spawn(move || {
            let as_planned = child.wait().is_ok_and(|status| status.success());
            if let Some(signs) = me.upgrade() {
                signs.ended(as_planned);
            }
        });
        true
    }

    /// The window is gone; `as_planned` is its own word that it is not needed any more.
    fn ended(&self, as_planned: bool) {
        let (asked, interface) = {
            let mut inner = self.inner();
            let opened = inner.opened.take();
            let asked = inner.window.take().filter(|at| Some(*at) >= opened);
            (
                asked,
                inner.interface.is_some_and(|at| at.elapsed() < FRESH),
            )
        };
        // One that never asked showed nothing.
        let (Some(asked), Some(closed)) = (asked, self.closed.get()) else {
            return;
        };
        match as_planned {
            true if interface => {}
            true => closed(End::Unneeded(asked)),
            false => closed(End::Closed),
        }
    }
}

impl Sign for Signs {
    fn shown(&self) -> bool {
        self.inner().last().is_some_and(|at| at.elapsed() < FRESH)
    }

    fn keep(&self) {
        if self.inner().last().is_none_or(|at| at.elapsed() >= SILENT) {
            self.open_window();
        }
    }

    fn ensure(&self) -> Pin<Box<dyn Future<Output = bool> + Send + '_>> {
        Box::pin(async {
            // A surface that asks from here on is told of the browser.
            let start = Instant::now();
            let mut until = None;
            loop {
                let mut news = std::pin::pin!(self.news.notified());
                news.as_mut().enable();
                let last = self.inner().last();
                if last.is_some_and(|at| at > start) {
                    return true;
                }
                let now = Instant::now();
                let next = match until {
                    Some(until) if now >= until => return false,
                    Some(until) => until,
                    None => match last.map(|at| at + SILENT).filter(|at| *at > now) {
                        // An interface is there and should ask soon.
                        Some(silent) => silent,
                        None if self.open_window() => *until.insert(now + OPENING),
                        None => return false,
                    },
                };
                let _ = tokio::time::timeout_at(next, news).await;
            }
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::process::{Command, Stdio};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use weavr_protocol::remote::ByeReason;

    use super::super::RemoteLimits;
    use super::super::access::tests::{call, home_with};
    use super::*;

    const INTERFACE: bool = false;
    const WINDOW: bool = true;

    /// A real process without a window; it ends with the code written to it.
    fn stand_in() -> Command {
        let (shell, args): (_, &[&str]) = if cfg!(windows) {
            (
                "cmd.exe",
                &["/d", "/v:on", "/c", "set /p code= & exit !code!"],
            )
        } else {
            ("sh", &["-c", "read code; exit $code"])
        };
        let mut command = Command::new(shell);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        command.args(args).stdin(Stdio::piped());
        command
    }

    struct Computer {
        signs: Arc<Signs>,
        opened: Arc<AtomicUsize>,
        cuts: Arc<AtomicUsize>,
        input: Arc<Mutex<Option<std::process::ChildStdin>>>,
        pid: Arc<AtomicUsize>,
    }

    fn computer(windows: bool) -> Computer {
        let opened = Arc::new(AtomicUsize::new(0));
        let cuts = Arc::new(AtomicUsize::new(0));
        let input = Arc::new(Mutex::new(None));
        let pid = Arc::new(AtomicUsize::new(0));
        let (count, stdin) = (Arc::clone(&opened), Arc::clone(&input));
        let id = Arc::clone(&pid);
        let signs = Signs::new(Box::new(move || {
            if !windows {
                return Err(io::ErrorKind::Unsupported.into());
            }
            count.fetch_add(1, Ordering::SeqCst);
            let mut child = stand_in().spawn()?;
            *stdin.lock().unwrap() = child.stdin.take();
            id.store(child.id() as usize, Ordering::SeqCst);
            Ok(child)
        }));
        Computer {
            signs,
            opened,
            cuts,
            input,
            pid,
        }
    }

    impl Computer {
        fn counting(self) -> Computer {
            let cut = Arc::clone(&self.cuts);
            self.signs.on_closed(move |end| {
                if end == End::Closed {
                    cut.fetch_add(1, Ordering::SeqCst);
                }
            });
            self
        }

        /// The window ends with `code`; waits until that is known.
        fn end(&self, code: i32) {
            use std::io::Write;
            let mut input = self.input.lock().unwrap().take().unwrap();
            writeln!(input, "{code}").unwrap();
            drop(input);
            self.gone();
        }

        fn gone(&self) {
            let start = std::time::Instant::now();
            while self.signs.inner().opened.is_some() {
                assert!(start.elapsed().as_secs() < 20, "the window is still there");
                std::thread::sleep(Duration::from_millis(5));
            }
            // What follows from it comes right after.
            std::thread::sleep(Duration::from_millis(50));
        }

        fn counts(&self) -> (usize, usize) {
            let count = |n: &AtomicUsize| n.load(Ordering::SeqCst);
            (count(&self.opened), count(&self.cuts))
        }
    }

    impl Drop for Computer {
        fn drop(&mut self) {
            self.input.lock().unwrap().take();
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_surface_counts_for_five_seconds() {
        let c = computer(false).counting();
        assert!(!c.signs.shown());
        assert!(c.signs.seen(INTERFACE));
        tokio::time::advance(FRESH - Duration::from_millis(1)).await;
        assert!(c.signs.shown());
        tokio::time::advance(Duration::from_millis(1)).await;
        assert!(!c.signs.shown());
    }

    /// What an interface asked before the browser came says nothing about that browser.
    #[tokio::test(start_paused = true)]
    async fn an_open_interface_must_ask_again_before_the_browser_sees_anything() {
        let c = computer(true).counting();
        c.signs.seen(INTERFACE);
        let signs = Arc::clone(&c.signs);
        let mut ensured = tokio::spawn(async move { signs.ensure().await });
        let early = tokio::time::timeout(Duration::from_secs(1), &mut ensured).await;
        assert!(early.is_err(), "not on an old word");
        c.signs.seen(INTERFACE);
        assert!(ensured.await.unwrap());
        assert_eq!(c.counts(), (0, 0), "no window beside an interface");
    }

    /// AC-10, D-5: where there is no window, a silent interface means no.
    #[tokio::test(start_paused = true)]
    async fn ac_10_without_a_window_nothing_can_show_the_marker() {
        let c = computer(false).counting();
        assert!(!c.signs.ensure().await);
        c.signs.seen(INTERFACE);
        assert!(!c.signs.ensure().await);
    }

    #[tokio::test]
    async fn ac_10_the_window_opens_once_and_counts_when_it_asks() {
        let c = computer(true).counting();
        let (one, two) = (Arc::clone(&c.signs), Arc::clone(&c.signs));
        let both = tokio::spawn(async move { tokio::join!(one.ensure(), two.ensure()) });
        while c.counts().0 == 0 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(!c.signs.shown(), "it is only starting");
        assert!(!c.signs.seen(WINDOW), "no interface");
        assert_eq!(both.await.unwrap(), (true, true));
        assert!(c.signs.shown());
        assert_eq!(c.counts(), (1, 0));
        // An interface opens: the window is told, and leaves by itself. Nothing is cut.
        assert!(c.signs.seen(INTERFACE));
        assert!(c.signs.seen(WINDOW));
        c.end(0);
        assert_eq!(c.counts(), (1, 0));
        assert!(c.signs.shown());
    }

    #[tokio::test(start_paused = true)]
    async fn a_window_that_never_asks_is_not_waited_for() {
        let c = computer(true).counting();
        let start = Instant::now();
        assert!(!c.signs.ensure().await);
        assert_eq!(start.elapsed().as_secs(), OPENING.as_secs());
        // It showed nothing, so that it ends says nothing.
        c.end(1);
        assert_eq!(c.counts(), (1, 0));
    }

    /// §3.1 item 5: closing the window cuts; so does ending its process.
    #[test]
    fn ac_10_closing_or_killing_the_window_cuts() {
        let c = computer(true).counting();
        c.signs.keep();
        c.signs.seen(WINDOW);
        c.end(-1_073_741_510); // what Windows gives a console program whose window is closed
        assert_eq!(c.counts(), (1, 1));

        let c = computer(true);
        let home = home_with(RemoteLimits::default());
        let stream = home.access.admit(&call()).unwrap();
        c.signs.cut_when_closed(&home.access);
        c.signs.keep();
        let pid = c.pid.load(Ordering::SeqCst);
        c.signs.seen(WINDOW);
        let mut kill = if cfg!(windows) {
            let mut kill = Command::new("taskkill");
            kill.args(["/F", "/PID"]);
            kill
        } else {
            let mut kill = Command::new("kill");
            kill.arg("-9");
            kill
        };
        assert!(kill.arg(pid.to_string()).output().unwrap().status.success());
        c.gone();
        assert!(!home.access.is_on(), "off, and it stays off");
        assert_eq!(*stream.cut().borrow(), Some(ByeReason::EndedByOwner));
    }

    /// Whatever ends with success is believed only if nobody needs the window: any program of
    /// this user can end it so.
    #[test]
    fn ac_10_the_window_cannot_leave_a_connected_browser_unshown() {
        for (connected, interface, stays_on) in [
            (true, false, false),
            (false, false, true),
            (true, true, true),
        ] {
            let c = computer(true);
            let home = home_with(RemoteLimits::default());
            let stream = connected.then(|| home.connected());
            c.signs.cut_when_closed(&home.access);
            c.signs.keep();
            c.signs.seen(WINDOW);
            if interface {
                c.signs.seen(INTERFACE);
            }
            c.end(0);
            let case = format!("browser {connected}, interface {interface}");
            assert_eq!(home.access.is_on(), stays_on, "{case}");
            if let Some(stream) = stream {
                assert_eq!(stream.cut().borrow().is_none(), stays_on, "{case}");
            }
        }
        // One that came after the window last asked was never shown to it: it gets a new one.
        let c = computer(true);
        let home = home_with(RemoteLimits::default());
        c.signs.cut_when_closed(&home.access);
        c.signs.keep();
        c.signs.seen(WINDOW);
        std::thread::sleep(Duration::from_millis(20));
        let _late = home.connected();
        c.end(0);
        assert!(home.access.is_on());
        assert!(
            !c.signs
                .inner()
                .last()
                .is_some_and(|at| at.elapsed() < SILENT)
        );
    }

    /// The interface was closed while a browser is connected.
    #[tokio::test(start_paused = true)]
    async fn ac_10_the_window_takes_over_from_a_silent_interface() {
        let c = computer(true).counting();
        c.signs.seen(INTERFACE);
        tokio::time::advance(SILENT - Duration::from_millis(1)).await;
        c.signs.keep();
        assert_eq!(c.counts().0, 0);
        tokio::time::advance(Duration::from_millis(1)).await;
        c.signs.keep();
        c.signs.keep();
        assert_eq!(c.counts().0, 1);
        assert!(c.signs.shown(), "not yet too long");
    }
}
