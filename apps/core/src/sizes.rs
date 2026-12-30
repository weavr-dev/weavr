//! One size per terminal for everything that shows it (`remote-1` §3.7): panes and attached
//! terminals on this computer, and browsers. The rules are in [`SizeArbiter`]; this gives each
//! view a seat, resizes the process when the outcome changes, and tells the others.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Instant;

use tokio::sync::watch;
use weavr_session::{Change, PtyProcess, SizeArbiter, TermSize};

use crate::presence::Presence;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The terminals that something shows now.
#[derive(Default)]
pub struct SizeHub {
    terminals: Mutex<HashMap<String, Weak<Terminal>>>,
    views: AtomicU64,
    presence: Arc<Presence>,
}

struct Terminal {
    process: Arc<PtyProcess>,
    sizes: Mutex<SizeArbiter>,
    changed: watch::Sender<Change>,
    /// By the number of the view.
    viewers: Mutex<HashMap<u64, Viewer>>,
}

/// Who shows a terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Viewer {
    /// A program on this computer, by its process id, if the system tells it.
    Here(Option<u32>),
    /// A browser or a phone of the owner.
    Browser,
    /// The browser of a teammate with whom it is shared live.
    Teammate,
}

impl Terminal {
    /// Applies what `ask` leads to. Under the lock, so that two changes cannot reach the
    /// process in the wrong order.
    fn settle(&self, ask: impl FnOnce(&mut SizeArbiter) -> Option<Change>) {
        let mut sizes = lock(&self.sizes);
        let (before, _) = sizes.current();
        let Some(change) = ask(&mut sizes) else {
            return;
        };
        if change.size != before {
            // It fails only when the process is gone; its views learn that apart.
            let _ = self.process.resize(change.size);
        }
        self.changed.send_replace(change);
    }
}

/// One view's place at a terminal; dropping it is leaving.
pub struct Seat {
    terminal: Arc<Terminal>,
    view: u64,
    viewer: Viewer,
    presence: Arc<Presence>,
}

impl SizeHub {
    /// Who used the programs here, and when.
    pub fn presence(&self) -> &Presence {
        &self.presence
    }

    /// A view on this computer. It counts from the first [`Seat::resize`] on.
    pub fn local(&self, session: &str, process: &Arc<PtyProcess>) -> Seat {
        self.seat(session, process, Viewer::Here(None))
    }

    /// The same of a program that is known.
    pub fn local_of(&self, session: &str, process: &Arc<PtyProcess>, program: Option<u32>) -> Seat {
        self.seat(session, process, Viewer::Here(program))
    }

    /// A browser's view; it has no say in the size until it asks.
    pub fn remote(&self, session: &str, process: &Arc<PtyProcess>) -> Seat {
        self.seat(session, process, Viewer::Browser)
    }

    /// The same of a teammate's.
    pub fn teammate(&self, session: &str, process: &Arc<PtyProcess>) -> Seat {
        self.seat(session, process, Viewer::Teammate)
    }

    /// Whoever shows this terminal now.
    pub fn viewers(&self, session: &str) -> Vec<Viewer> {
        let terminal = lock(&self.terminals).get(session).and_then(Weak::upgrade);
        terminal.map_or_else(Vec::new, |t| lock(&t.viewers).values().copied().collect())
    }

    /// Whether this program shows any terminal now.
    pub fn shown_by(&self, program: Option<u32>) -> bool {
        let its = Viewer::Here(program);
        let terminals: Vec<_> = lock(&self.terminals).values().cloned().collect();
        let mut terminals = terminals.iter().filter_map(Weak::upgrade);
        terminals.any(|t| lock(&t.viewers).values().any(|viewer| *viewer == its))
    }

    fn seat(&self, session: &str, process: &Arc<PtyProcess>, viewer: Viewer) -> Seat {
        let mut terminals = lock(&self.terminals);
        let terminal = terminals.get(session).and_then(Weak::upgrade);
        let terminal = terminal.unwrap_or_else(|| {
            terminals.retain(|_, t| t.strong_count() > 0);
            let sizes = SizeArbiter::new(process.size());
            let (size, owner) = sizes.current();
            let (changed, _) = watch::channel(Change {
                size,
                owner: *owner,
            });
            let terminal = Arc::new(Terminal {
                process: Arc::clone(process),
                sizes: Mutex::new(sizes),
                changed,
                viewers: Mutex::default(),
            });
            terminals.insert(session.to_owned(), Arc::downgrade(&terminal));
            terminal
        });
        let view = self.views.fetch_add(1, Ordering::Relaxed);
        lock(&terminal.viewers).insert(view, viewer);
        Seat {
            terminal,
            view,
            viewer,
            presence: Arc::clone(&self.presence),
        }
    }
}

impl Seat {
    /// Names this view in [`weavr_session::Owner::Remote`].
    pub fn view(&self) -> u64 {
        self.view
    }

    /// On this computer: the view has this size. In a browser: the person asks for it.
    pub fn resize(&self, size: TermSize) {
        self.terminal.settle(|s| match self.viewer {
            Viewer::Here(_) => s.local_size(self.view, size),
            Viewer::Browser | Viewer::Teammate => s.remote_claim(self.view, size),
        });
    }

    /// Input came from this view. What a terminal sends by itself is not typing.
    pub fn typed(&self, input: &[u8]) {
        if let Viewer::Here(program) = self.viewer
            && is_typing(input)
        {
            self.presence.typed(program, Instant::now());
            self.terminal.settle(|s| s.local_typed(self.view));
        }
    }

    /// A browser gives the size back.
    pub fn release(&self) {
        if !matches!(self.viewer, Viewer::Here(_)) {
            self.terminal.settle(|s| s.remote_release(self.view));
        }
    }

    pub fn current(&self) -> Change {
        *self.terminal.changed.borrow()
    }

    /// Every later change, whoever made it.
    pub fn changes(&self) -> watch::Receiver<Change> {
        self.terminal.changed.subscribe()
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        lock(&self.terminal.viewers).remove(&self.view);
        self.terminal.settle(|s| match self.viewer {
            Viewer::Here(_) => s.local_left(self.view),
            Viewer::Browser | Viewer::Teammate => s.remote_release(self.view),
        });
    }
}

/// Whether a person typed something of this: anything but the reports a terminal sends by
/// itself (where its cursor is, what it can do, its colours, that its window came to the front) and the
/// mouse.
fn is_typing(mut input: &[u8]) -> bool {
    while !input.is_empty() {
        let Some(length) = report(input) else {
            return true;
        };
        input = &input[length..];
    }
    false
}

/// The length of the answer about a colour that `input` starts with: `OSC`, a number, `;`, what it is,
/// and an end. Without the end it may be typed: Alt and `]` begins in the same way.
fn colour(input: &[u8]) -> Option<usize> {
    let rest = input.strip_prefix(b"\x1b]")?;
    let number = rest.iter().take_while(|b| b.is_ascii_digit()).count();
    if number == 0 || rest.get(number) != Some(&b';') {
        return None;
    }
    let end = rest.iter().position(|b| matches!(b, 0x07 | 0x1b))?;
    let ends = match rest[end] {
        0x07 => 1,
        _ if rest.get(end + 1) == Some(&b'\\') => 2,
        _ => return None,
    };
    Some(2 + end + ends)
}

/// The length of the report `input` starts with, if it does.
fn report(input: &[u8]) -> Option<usize> {
    if let Some(length) = colour(input) {
        return Some(length);
    }
    let rest = input.strip_prefix(b"\x1b[")?;
    // The oldest mouse form: three bytes that may be anything.
    if rest.first() == Some(&b'M') {
        return (rest.len() >= 4).then_some(6);
    }
    let end = rest.iter().position(|b| (0x40..=0x7e).contains(b))?;
    let (inner, last) = (&rest[..end], rest[end]);
    let is_report = match last {
        b'I' | b'O' => inner.is_empty(),
        b'R' => inner.contains(&b';'),
        b'n' | b'c' | b't' | b'M' | b'm' => true,
        b'y' => inner.ends_with(b"$"),
        _ => false,
    };
    is_report.then_some(2 + end + 1)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use weavr_session::{CommandSpec, Owner};

    use super::*;

    const START: TermSize = TermSize { cols: 80, rows: 24 };
    const DESK: TermSize = TermSize {
        cols: 120,
        rows: 40,
    };
    const PHONE: TermSize = TermSize { cols: 45, rows: 30 };

    fn shell() -> Arc<PtyProcess> {
        let spec = CommandSpec {
            program: None,
            args: Vec::new(),
            cwd: std::env::temp_dir(),
        };
        Arc::new(PtyProcess::spawn(&spec, START).unwrap())
    }

    #[test]
    fn ac_12_the_process_follows_whoever_has_the_size() {
        let (hub, process) = (SizeHub::default(), shell());
        let pane = hub.local("ses_1", &process);
        assert_eq!((process.size(), pane.current().owner), (START, Owner::None));
        pane.resize(DESK);
        assert_eq!(process.size(), DESK);

        let phone = hub.remote("ses_1", &process);
        let mut seen = pane.changes();
        assert_eq!(phone.current().size, DESK, "it finds the computer's size");
        phone.resize(PHONE);
        assert_eq!(process.size(), PHONE);
        assert!(seen.has_changed().unwrap());
        let change = *seen.borrow_and_update();
        assert_eq!(change.owner, Owner::Remote(phone.view()));

        pane.typed(b"\x1b[I");
        assert_eq!(process.size(), PHONE, "coming to the front is not typing");
        phone.typed(b"l");
        let used = || hub.presence().is_there(None, Instant::now());
        assert!(!used(), "nobody typed here");
        pane.typed(b"l");
        assert_eq!(process.size(), DESK);
        assert!(used());
        phone.resize(PHONE);
        drop(phone);
        assert_eq!(
            (process.size(), pane.current().owner),
            (DESK, Owner::Computer)
        );
        process.kill().unwrap();
    }

    #[test]
    fn a_terminal_that_nothing_showed_for_a_while_starts_from_its_real_size() {
        let (hub, process) = (SizeHub::default(), shell());
        hub.local("ses_1", &process).resize(DESK);
        let phone = hub.remote("ses_1", &process);
        let now = phone.current();
        assert_eq!((now.size, now.owner), (DESK, Owner::None));
        phone.typed(b"x");
        phone.release();
        assert_eq!(phone.current(), now);
        process.kill().unwrap();
    }

    #[test]
    fn who_shows_a_terminal_is_known_until_they_leave() {
        let (hub, process) = (SizeHub::default(), shell());
        assert_eq!(hub.viewers("ses_1"), []);
        let pane = hub.local_of("ses_1", &process, Some(7));
        let phone = hub.remote("ses_1", &process);
        let teammate = hub.teammate("ses_1", &process);
        let sees = |viewer| hub.viewers("ses_1").contains(&viewer);
        assert!(sees(Viewer::Here(Some(7))) && sees(Viewer::Browser));
        assert!(sees(Viewer::Teammate));
        assert_eq!(hub.viewers("ses_2"), []);
        drop((pane, phone));
        assert_eq!(hub.viewers("ses_1"), [Viewer::Teammate]);
        drop(teammate);
        assert_eq!(hub.viewers("ses_1"), []);
        process.kill().unwrap();
    }

    #[test]
    fn a_terminals_own_reports_are_not_typing() {
        for typed in [
            &b"a"[..],
            "ş".as_bytes(),
            b"\r",
            b"\x03",
            b"\x1b",
            b"\x1b[A",
            b"\x1b[1;5C",
            b"\x1bOP",
            b"\x1b[3~",
            b"\x1b[200~x\x1b[201~",
            b"\x1b[I\x1b[Ix",
            // Alt and a bracket, and text that only begins like an answer.
            b"\x1b]",
            b"\x1b]11;rgb:1e1e/1e1e/1e1e",
            b"\x1b]x;y\x07",
            b"\x1b]11;rgb:1e1e/1e1e/1e1e\x07x",
        ] {
            assert!(is_typing(typed), "{typed:?}");
        }
        for reported in [
            &b""[..],
            b"\x1b[I",
            b"\x1b[O",
            b"\x1b[12;40R",
            b"\x1b[0n",
            b"\x1b[?1;2c",
            b"\x1b[>0;276;0c",
            b"\x1b[?2026;2$y",
            b"\x1b[8;40;120t",
            b"\x1b[<35;10;4M",
            b"\x1b[<0;10;4m",
            b"\x1b[M #!",
            b"\x1b[O\x1b[I\x1b[12;40R",
            // Its colours, and whether they are dark or light.
            b"\x1b]10;rgb:d4d4/d4d4/d4d4\x1b\\",
            b"\x1b]11;rgb:1e1e/1e1e/1e1e\x07",
            b"\x1b]10;rgb:d4d4/d4d4/d4d4\x1b\\\x1b]11;rgb:1e1e/1e1e/1e1e\x1b\\\x1b[?997;1n",
        ] {
            assert!(!is_typing(reported), "{reported:?}");
        }
    }
}
