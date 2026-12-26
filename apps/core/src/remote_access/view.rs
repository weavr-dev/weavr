//! One terminal shown in a browser (`remote-1` §3.8, flow control). Output goes out while the
//! browser keeps up; what it cannot take is left out and replaced by the current screen, so a
//! slow telephone fills no memory and slows nobody down.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::sync::broadcast::error::{RecvError, TryRecvError};
use tokio::sync::{Notify, broadcast, mpsc};
use weavr_protocol::remote::{Invalid, MAX_RECORD, Record, VIEW_RESUME, VIEW_WINDOW};
use weavr_session::{OnlyDrawn, ProcessStatus, PtyProcess};

use super::stream::Event;
use crate::filter::Stripper;

/// Most output in one record: the kind and the view take three bytes.
const PIECE: usize = MAX_RECORD - 3;
/// How often a view looks whether the process ended.
const EXIT_CHECK: Duration = Duration::from_millis(200);

/// What one view was sent and what of it the browser has worked through.
#[derive(Debug, Default)]
pub struct Window {
    sent: u64,
    acked: u64,
}

impl Window {
    pub fn may_send(&self, len: usize) -> bool {
        self.unacked().saturating_add(len as u64) <= VIEW_WINDOW as u64
    }

    pub fn sent(&mut self, len: usize) {
        self.sent += len as u64;
    }

    /// The browser's running total. More than was sent breaks the contract; less than last
    /// time says nothing new.
    pub fn ack(&mut self, total: u64) -> Result<(), Invalid> {
        if total > self.sent {
            return Err(Invalid);
        }
        self.acked = self.acked.max(total);
        Ok(())
    }

    /// After output was left out: whether there is room for the screen.
    pub fn may_resume(&self) -> bool {
        self.unacked() < VIEW_RESUME as u64
    }

    fn unacked(&self) -> u64 {
        self.sent - self.acked
    }
}

/// The window as the view's own task and the stream share it.
#[derive(Default)]
pub struct Gauge {
    window: Mutex<Window>,
    freed: Notify,
}

impl Gauge {
    fn window(&self) -> MutexGuard<'_, Window> {
        self.window.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn ack(&self, total: u64) -> Result<(), Invalid> {
        self.window().ack(total)?;
        self.freed.notify_one();
        Ok(())
    }

    /// Counts `len` bytes if they still fit.
    fn take(&self, len: usize) -> bool {
        let mut window = self.window();
        let fits = window.may_send(len);
        if fits {
            window.sent(len);
        }
        fits
    }

    async fn room(&self) {
        while !self.window().may_resume() {
            self.freed.notified().await;
        }
    }
}

type Live = broadcast::Receiver<Arc<[u8]>>;
/// A picture and the output from there on; and what takes out of that output what is not drawn,
/// where the browser is to get no more than can be seen.
type Picture = (Vec<u8>, Live, Option<OnlyDrawn>);

/// A terminal as a view needs it.
pub trait Shown: Send + Sync + 'static {
    /// History, screen and modes for an empty terminal, and the output from there on.
    fn whole(&self) -> Picture;
    /// The screen and modes only, to write over what the view shows.
    fn screen(&self) -> Picture;
    /// The same for somebody who gets nothing that is not drawn.
    fn only_drawn(&self) -> (Vec<u8>, Live, OnlyDrawn);
    /// The exit code, once the process ended and its output is complete.
    fn ended(&self) -> Option<Option<i32>>;
}

impl Shown for PtyProcess {
    fn whole(&self) -> Picture {
        let (image, live) = self.view_snapshot_and_subscribe();
        (image, live, None)
    }

    fn screen(&self) -> Picture {
        let (image, live) = self.view_screen_and_subscribe();
        (image, live, None)
    }

    fn only_drawn(&self) -> (Vec<u8>, Live, OnlyDrawn) {
        self.view_only_drawn()
    }

    fn ended(&self) -> Option<Option<i32>> {
        match self.status() {
            ProcessStatus::Running => None,
            ProcessStatus::Exited { code } => Some(code),
        }
    }
}

/// A terminal for whom it is shared with: what was there before stays here, and so does what a
/// program says without drawing it (`remote-2` R-5, R-6).
pub struct ForTeammate(pub Arc<dyn Shown>);

impl Shown for ForTeammate {
    fn whole(&self) -> Picture {
        self.screen()
    }

    fn screen(&self) -> Picture {
        let (image, live, only) = self.0.only_drawn();
        (image, live, Some(only))
    }

    fn only_drawn(&self) -> (Vec<u8>, Live, OnlyDrawn) {
        self.0.only_drawn()
    }

    fn ended(&self) -> Option<Option<i32>> {
        self.0.ended()
    }
}

/// The stream does not take anything any more.
struct Closed;

struct View {
    number: u16,
    source: Arc<dyn Shown>,
    gauge: Arc<Gauge>,
    out: mpsc::Sender<Event>,
    stripper: Stripper,
    only: Option<OnlyDrawn>,
    live: Live,
}

/// Shows `source` as view `number` until its process ends or the stream closes.
pub async fn show(
    number: u16,
    source: Arc<dyn Shown>,
    gauge: Arc<Gauge>,
    out: mpsc::Sender<Event>,
) {
    let (image, live, only) = source.whole();
    let mut view = View {
        number,
        source,
        gauge,
        out,
        stripper: Stripper::default(),
        only,
        live,
    };
    // The only error is that nobody listens any more.
    let _ = view.run(image).await;
}

impl View {
    async fn run(&mut self, image: Vec<u8>) -> Result<(), Closed> {
        self.image(image).await?;
        let mut check = tokio::time::interval(EXIT_CHECK);
        let code = loop {
            tokio::select! {
                got = self.live.recv() => match got {
                    Ok(bytes) => self.output(&bytes).await?,
                    Err(RecvError::Lagged(_)) => self.catch_up().await?,
                    Err(RecvError::Closed) => break self.source.ended().flatten(),
                },
                _ = check.tick() => if let Some(code) = self.source.ended() {
                    break code;
                },
            }
        };
        loop {
            match self.live.try_recv() {
                Ok(bytes) => self.output(&bytes).await?,
                Err(TryRecvError::Lagged(_)) => self.catch_up().await?,
                Err(TryRecvError::Empty | TryRecvError::Closed) => break,
            }
        }
        self.tell(Event::Ended {
            view: self.number,
            code,
        })
        .await
    }

    async fn output(&mut self, bytes: &[u8]) -> Result<(), Closed> {
        let mut bytes = self.stripper.feed(bytes);
        // Last: whatever is taken out before this could bring two halves of a string together.
        if let Some(only) = &mut self.only {
            bytes = only.feed(&bytes);
        }
        for piece in bytes.chunks(PIECE) {
            if !self.gauge.take(piece.len()) {
                return self.catch_up().await;
            }
            self.tell(Event::Record(Record::Output {
                view: self.number,
                bytes: piece.to_vec(),
            }))
            .await?;
        }
        Ok(())
    }

    /// Output was left out: waits for room and shows the screen as it is then.
    async fn catch_up(&mut self) -> Result<(), Closed> {
        self.gauge.room().await;
        let (image, live, only) = self.source.screen();
        self.live = live;
        self.only = only;
        self.stripper = Stripper::default();
        self.image(image).await
    }

    /// An image goes out whole, also beyond the window: half of one is of no use.
    async fn image(&mut self, image: Vec<u8>) -> Result<(), Closed> {
        let parts = image.len().div_ceil(PIECE).max(1);
        for part in 0..parts {
            let end = image.len().min((part + 1) * PIECE);
            let bytes = image[part * PIECE..end].to_vec();
            self.gauge.window().sent(bytes.len());
            self.tell(Event::Record(Record::Snapshot {
                view: self.number,
                bytes,
                last: part + 1 == parts,
            }))
            .await?;
        }
        Ok(())
    }

    async fn tell(&self, event: Event) -> Result<(), Closed> {
        self.out.send(event).await.map_err(|_| Closed)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    #[test]
    fn ac_11_the_window_stops_at_its_limit_and_goes_on_below_the_half() {
        let mut w = Window::default();
        assert!(w.may_send(VIEW_WINDOW) && !w.may_send(VIEW_WINDOW + 1));
        w.sent(VIEW_WINDOW - 10);
        assert!(w.may_send(10) && !w.may_send(11));
        w.sent(10);
        assert!(!w.may_send(1) && !w.may_resume());
        w.ack((VIEW_WINDOW - VIEW_RESUME) as u64).unwrap();
        assert!(!w.may_resume(), "exactly the limit is not below it");
        w.ack((VIEW_WINDOW - VIEW_RESUME) as u64 + 1).unwrap();
        assert!(w.may_resume());
        w.ack(5).unwrap();
        assert!(w.may_resume(), "an older total changes nothing");
        w.ack(VIEW_WINDOW as u64).unwrap();
        assert_eq!(w.ack(VIEW_WINDOW as u64 + 1), Err(Invalid));
        // A screen may go over the limit in one go.
        w.sent(3 * VIEW_WINDOW);
        assert!(!w.may_send(1));
    }

    /// A terminal in memory: a screen, and output from the test.
    struct Memory {
        parser: Mutex<vt100::Parser>,
        drawn: Mutex<OnlyDrawn>,
        output: broadcast::Sender<Arc<[u8]>>,
        ended: Mutex<Option<Option<i32>>>,
    }

    impl Memory {
        fn new() -> Arc<Memory> {
            Arc::new(Memory {
                parser: Mutex::new(screen()),
                drawn: Mutex::default(),
                output: broadcast::channel(1024).0,
                ended: Mutex::default(),
            })
        }

        fn print(&self, bytes: &[u8]) {
            let mut parser = self.parser.lock().unwrap();
            parser.process(bytes);
            self.drawn.lock().unwrap().follow(bytes);
            let _ = self.output.send(Arc::from(bytes));
        }
    }

    fn screen() -> vt100::Parser {
        let size = |n| std::num::NonZeroU16::new(n).unwrap();
        vt100::Parser::new(size(24), size(80), 100)
    }

    impl Shown for Memory {
        fn whole(&self) -> Picture {
            let (mut bytes, live, _) = self.only_drawn();
            bytes.extend_from_slice(b"WHOLE");
            (bytes, live, None)
        }
        fn screen(&self) -> Picture {
            let (bytes, live, _) = self.only_drawn();
            (bytes, live, None)
        }
        fn only_drawn(&self) -> (Vec<u8>, Live, OnlyDrawn) {
            let parser = self.parser.lock().unwrap();
            let live = self.output.subscribe();
            let image = parser.screen().contents_formatted().into_bytes();
            (image, live, *self.drawn.lock().unwrap())
        }
        fn ended(&self) -> Option<Option<i32>> {
            *self.ended.lock().unwrap()
        }
    }

    struct Shown1 {
        gauge: Arc<Gauge>,
        out: mpsc::Receiver<Event>,
        /// What the browser draws, and all it got.
        screen: vt100::Parser,
        got: u64,
        raw: Vec<u8>,
    }

    fn shown(source: &Arc<Memory>) -> Shown1 {
        shown_as(Arc::clone(source) as _)
    }

    fn shown_as(source: Arc<dyn Shown>) -> Shown1 {
        let gauge = Arc::new(Gauge::default());
        let (tx, out) = mpsc::channel(4);
        tokio::spawn(show(7, source, Arc::clone(&gauge), tx));
        Shown1 {
            gauge,
            out,
            screen: screen(),
            got: 0,
            raw: Vec::new(),
        }
    }

    impl Shown1 {
        /// The next piece, drawn as a browser does; what it was, and how long.
        async fn next(&mut self) -> (&'static str, usize) {
            let next = tokio::time::timeout(Duration::from_secs(10), self.out.recv());
            match next.await.expect("the view says something").unwrap() {
                Event::Record(Record::Output { view: 7, bytes }) => {
                    self.draw(&bytes);
                    ("output", bytes.len())
                }
                Event::Record(Record::Snapshot {
                    view: 7,
                    bytes,
                    last,
                }) => {
                    self.draw(&bytes);
                    (if last { "image" } else { "part" }, bytes.len())
                }
                Event::Ended { view: 7, code } => {
                    assert_eq!(code, Some(3));
                    ("ended", 0)
                }
                other => panic!("{other:?}"),
            }
        }

        fn draw(&mut self, bytes: &[u8]) {
            self.screen.process(bytes);
            self.got += bytes.len() as u64;
            self.raw.extend_from_slice(bytes);
        }

        async fn silent(&mut self) -> bool {
            tokio::time::timeout(Duration::from_millis(100), self.out.recv())
                .await
                .is_err()
        }

        fn text(&self) -> String {
            self.screen.screen().contents()
        }
    }

    #[tokio::test]
    async fn a_view_starts_with_the_whole_image_and_ends_after_the_last_output() {
        let source = Memory::new();
        source.print(b"bir\r\n");
        let mut view = shown(&source);
        assert_eq!(view.next().await.0, "image");
        assert!(view.text().contains("WHOLE") && view.text().contains("bir"));
        source.print(b"iki\x1b[6");
        assert_eq!(view.next().await, ("output", 3), "the rest may be a query");
        source.print(b"n");
        source.print("üç".as_bytes());
        *source.ended.lock().unwrap() = Some(Some(3));
        assert_eq!(view.next().await.0, "output");
        assert!(view.text().contains("ikiüç"));
        assert_eq!(view.next().await.0, "ended");
        assert!(view.out.recv().await.is_none(), "nothing follows");
    }

    #[tokio::test]
    async fn a_large_image_comes_in_parts_with_no_output_between() {
        let source = Memory::new();
        for i in 0..1900 {
            // A colour of its own for every character.
            let colour = format!("\x1b[38;2;{};{};222mş", 100 + i % 100, 100 + i / 100);
            source.print(colour.as_bytes());
        }
        let mut view = shown(&source);
        // The first image is what `whole` gives, cut at the record's limit.
        let whole = source.whole().0.len();
        assert_eq!(view.next().await, ("part", PIECE));
        source.print(b"x");
        let mut lengths = vec![PIECE];
        loop {
            let (what, length) = view.next().await;
            lengths.push(length);
            match what {
                "part" => assert_eq!(length, PIECE),
                "image" => break,
                other => panic!("{other} between the parts"),
            }
        }
        assert_eq!(lengths.iter().sum::<usize>(), whole);
    }

    /// 50 MiB while the browser acknowledges nothing: no more goes out than the window and one
    /// image; when it comes back it gets the screen as it is then.
    #[tokio::test]
    async fn ac_11_a_browser_that_does_not_read_gets_the_window_and_then_the_right_screen() {
        const LINE: usize = 8192;
        let source = Memory::new();
        let mut view = shown(&source);
        let (what, image) = view.next().await;
        assert_eq!(what, "image");
        for i in 0..50 * 1024 * 1024 / LINE {
            let mut text = format!("satir {i}\r\n").into_bytes();
            text.resize(LINE, b'.');
            // Not drawn: what follows clears the screen anyway.
            let _ = source.output.send(Arc::from(text.as_slice()));
            // Whatever comes is taken off the queue and counted, never acknowledged.
            while let Ok(next) = view.out.try_recv() {
                let Event::Record(Record::Output { bytes, .. } | Record::Snapshot { bytes, .. }) =
                    next
                else {
                    panic!("not over yet");
                };
                view.draw(&bytes);
            }
            tokio::task::yield_now().await;
        }
        assert!(view.silent().await);
        assert!(view.got <= (VIEW_WINDOW + image) as u64, "{}", view.got);
        assert!(
            view.got > (VIEW_WINDOW - LINE - image) as u64,
            "{}",
            view.got
        );

        source.print(b"\x1b[2J\x1b[Hson ekran");
        assert!(view.silent().await, "still full");
        view.gauge.ack(view.got - VIEW_RESUME as u64).unwrap();
        assert!(view.silent().await, "exactly at the limit");
        view.gauge.ack(view.got).unwrap();
        assert_eq!(view.next().await.0, "image");
        assert_eq!(view.text(), "son ekran");
        source.print(b" ve devam");
        assert_eq!(view.next().await.0, "output");
        assert_eq!(view.text(), "son ekran ve devam");
        assert_eq!(
            view.text(),
            source.parser.lock().unwrap().screen().contents()
        );
    }

    /// Pieces are lost inside the service itself when a view is not scheduled for long.
    #[tokio::test]
    async fn a_view_that_fell_behind_gets_the_screen() {
        let source = Memory::new();
        let mut view = shown(&source);
        assert_eq!(view.next().await.0, "image");
        for i in 0..3000 {
            source.print(format!("{i}\r\n").as_bytes());
        }
        assert_eq!(view.next().await.0, "image");
        assert!(view.text().contains("2999"));
    }

    /// `remote-2` AC-7: also when the view begins, or begins again, in the middle of a string.
    #[tokio::test]
    async fn ac_7_a_teammate_gets_only_what_is_drawn() {
        let source = Memory::new();
        source.print(b"bir\r\n\x1b]7;file:///projeler/");
        let mut view = shown_as(Arc::new(ForTeammate(Arc::clone(&source) as _)));
        assert_eq!(view.next().await.0, "image");
        source.print(b"gizli-magaza\x07iki\x1b");
        assert_eq!(view.next().await, ("output", 3));
        source.print(b"]52;c;gizli\x1b\\\x1b[1muc");
        assert_eq!(view.next().await.0, "output");
        // It falls behind while a string is under way.
        for i in 0..3000 {
            source.print(format!("{i}\r\n").as_bytes());
        }
        source.print(b"\x1b]0;gizli");
        while view.next().await.0 != "image" {}
        source.print(b"gizli\x07son");
        while !view.text().contains("son") {
            view.next().await;
        }
        let raw = String::from_utf8_lossy(&view.raw);
        assert!(!raw.contains("gizli") && !raw.contains("\x1b]"), "{raw:?}");
        assert!(raw.contains("iki") && raw.contains("\x1b[1muc"), "{raw:?}");

        // The owner's own browser goes on getting all of it.
        let mut own = shown(&source);
        assert_eq!(own.next().await.0, "image");
        source.print(b"\x1b]0;baslik\x07");
        own.next().await;
        assert!(String::from_utf8_lossy(&own.raw).contains("baslik"));
    }
}
