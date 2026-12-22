//! `weavr remote sign`: the small window that shows a connected browser while no interface is
//! open (`remote-1` §3.1). The local service opens it, and takes any end but a planned one for
//! its owner closing it, which cuts. So only what makes the window unnecessary ends in success.

use std::io::{self, Read, Write};
use std::time::{Duration, Instant};

use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::Rect;
use ratatui::widgets::{Paragraph, Wrap};
use tokio::sync::mpsc;

use crate::attach::terminal::RawTerminal;
use crate::browsers::{self, Arrivals, FEW};
use crate::commands::{Outcome, unexpected};
use crate::conversation::now_ms;
use crate::ipc::{self, Connection, RemoteConnected, RemoteStatus, Request, Response};
use crate::messages::Messages;
use crate::paths::StatePaths;
use crate::settings::Settings;
use crate::tui::keys::{KeyInput, KeyParser, MouseButton, MouseKind, TuiCommand};
use crate::tui::marker::Marker;
use crate::tui::theme::Theme;

/// How often it asks who is connected.
const POLL: Duration = Duration::from_millis(500);
/// How long it stays after the last browser left: one with a bad line soon comes back.
const LINGER: Duration = Duration::from_secs(10);
/// How long it says what cutting did.
const FAREWELL: Duration = Duration::from_secs(30);
/// The window may open under the fingers of somebody who is typing: a key counts only after
/// this long without one.
const QUIET: Duration = Duration::from_secs(1);
const MOUSE_ON: &[u8] = b"\x1b[?1000h\x1b[?1006h";
/// A warning: it rings whatever the settings say about sounds.
const BELL: &[u8] = b"\x07";
const SIZE: (u16, u16) = (80, 12);

/// What it shows.
enum Shown {
    Browsers(Vec<RemoteConnected>),
    /// It was cut; what that did.
    Farewell(String),
}

/// Tells a key meant for this window from one that was on its way to another.
struct Quiet {
    last: Instant,
    parser: KeyParser,
}

impl Quiet {
    /// Whether `bytes`, read at `now`, ask to cut. `button` is where a click does.
    fn asks_to_cut(&mut self, bytes: &[u8], now: Instant, button: Option<Rect>) -> bool {
        let quiet = now.duration_since(self.last) >= QUIET;
        let inputs = self.parser.feed(bytes);
        // The two keys of `Ctrl+B k` belong together.
        if !self.parser.armed() || !quiet {
            self.last = now;
        }
        quiet
            && inputs.iter().any(|input| match input {
                KeyInput::Forward(keys) => matches!(keys.as_slice(), b"k" | b"K" | b"\x03"),
                KeyInput::Command(command) => *command == TuiCommand::CutBrowsers,
                KeyInput::Mouse(event) => {
                    event.kind == MouseKind::Press(MouseButton::Left)
                        && button.is_some_and(|b| b.contains((event.col, event.row).into()))
                }
            })
    }
}

pub(crate) async fn run(paths: &StatePaths, m: &Messages) -> Outcome {
    // Never starts a service: without one no browser is connected.
    let Ok(mut conn) = ipc::connect(paths).await else {
        return Ok(());
    };
    let failed = |e: io::Error| unexpected(m, e);
    let theme = Theme::named(Settings::load(paths).theme.as_deref().unwrap_or_default());
    let _raw = RawTerminal::enter().map_err(failed)?;
    let (keyboard, mut screen) = console::open().map_err(failed)?;
    let _ = crossterm::execute!(
        screen,
        crossterm::terminal::SetTitle("Weavr"),
        crossterm::terminal::SetSize(SIZE.0, SIZE.1),
        crossterm::cursor::Hide,
    );
    screen.write_all(MOUSE_ON).map_err(failed)?;
    screen.write_all(BELL).map_err(failed)?;
    screen.flush().map_err(failed)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(screen)).map_err(failed)?;
    terminal.clear().map_err(failed)?;
    let mut keys = read_keys(keyboard);
    let mut quiet = Quiet {
        last: Instant::now(),
        parser: KeyParser::default(),
    };
    let mut shown = Shown::Browsers(Vec::new());
    let mut left = Instant::now();
    let mut arrivals = Arrivals::default();
    let mut tick = tokio::time::interval(POLL);
    loop {
        let mut button = None;
        let drawn = terminal.draw(|frame| button = draw(frame, &shown, m, &theme));
        drawn.map_err(failed)?;
        tokio::select! {
            _ = tick.tick() => match &shown {
                Shown::Browsers(_) => {
                    let Some(status) = needed(&mut conn).await else {
                        return Ok(());
                    };
                    if arrivals.news(status.last_arrival) {
                        terminal.backend_mut().write_all(BELL).map_err(failed)?;
                    }
                    let connected = status.connected;
                    if !connected.is_empty() {
                        left = Instant::now();
                    } else if left.elapsed() >= LINGER {
                        return Ok(());
                    }
                    shown = Shown::Browsers(connected);
                }
                Shown::Farewell(_) if left.elapsed() >= FAREWELL => return Ok(()),
                // Turned on again meanwhile: closing this window must not turn it off.
                Shown::Farewell(_) if is_on(&mut conn).await => return Ok(()),
                Shown::Farewell(_) => {}
            },
            Some(bytes) = keys.recv() => {
                if let Shown::Farewell(_) = shown {
                    if left.elapsed() >= QUIET {
                        return Ok(());
                    }
                } else if quiet.asks_to_cut(&bytes, Instant::now(), button) {
                    let reply = conn.call(Request::RemoteSet { on: false }).await;
                    let Ok(Response::RemoteOff(done)) = reply else {
                        // Ends as if it was closed: the service cuts then.
                        return Err(unexpected(m, "the service did not answer"));
                    };
                    shown = Shown::Farewell(browsers::cut(m, paths, &done, FEW));
                    left = Instant::now();
                }
            }
        }
    }
}

/// How it is; `None` once this window is not needed.
async fn needed(conn: &mut Connection) -> Option<RemoteStatus> {
    let request = Request::RemoteStatus {
        shows_sign: true,
        window: true,
    };
    match conn.call(request).await {
        Ok(Response::Remote(status)) if status.on && !status.interface => Some(*status),
        _ => None,
    }
}

async fn is_on(conn: &mut Connection) -> bool {
    let request = Request::RemoteStatus {
        shows_sign: false,
        window: true,
    };
    // Without the service nothing is left to say either.
    !matches!(conn.call(request).await, Ok(Response::Remote(status)) if !status.on)
}

/// Gives where a click cuts.
fn draw(
    frame: &mut ratatui::Frame<'_>,
    shown: &Shown,
    m: &Messages,
    theme: &Theme,
) -> Option<Rect> {
    let area = frame.area();
    let row = Rect {
        height: area.height.min(1),
        ..area
    };
    let below = Rect {
        x: area.x + 1,
        y: area.y + 2,
        width: area.width.saturating_sub(2),
        height: area.height.saturating_sub(2),
    };
    let (text, button) = match shown {
        Shown::Browsers(connected) if connected.is_empty() => (m.get("remote.window.left"), None),
        Shown::Browsers(connected) => {
            let marker = Marker::new(m, connected, now_ms(), row);
            marker.draw(frame, theme);
            (m.get("remote.window.about"), Some(marker.button))
        }
        Shown::Farewell(text) => {
            let closes = m.get("remote.window.closes");
            (format!("{text}\n\n{closes}"), None)
        }
    };
    frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: true }), below);
    button
}

fn read_keys(mut keyboard: impl Read + Send + 'static) -> mpsc::Receiver<Vec<u8>> {
    let (tx, keys) = mpsc::channel(64);
    std::thread::spawn(move || {
        let mut buf = [0u8; 256];
        while let Ok(n) = keyboard.read(&mut buf) {
            if n == 0 || tx.blocking_send(buf[..n].to_vec()).is_err() {
                return;
            }
        }
    });
    keys
}

/// The console itself: the service that starts this command has no input and output to pass on.
#[cfg(windows)]
mod console {
    use std::fs::{File, OpenOptions};
    use std::io::{self, Write};

    use crossterm_winapi::{Console, ConsoleMode, Handle};

    /// A click would select text and hold the window still until it ends.
    const ENABLE_QUICK_EDIT_MODE: u32 = 0x0040;
    const ENABLE_EXTENDED_FLAGS: u32 = 0x0080;

    /// Writes text, whatever the console's code page is.
    pub struct Screen {
        console: Console,
        waiting: Vec<u8>,
    }

    impl Write for Screen {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.waiting.extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            if !self.waiting.is_empty() {
                let text = std::mem::take(&mut self.waiting);
                self.console.write_char_buffer(&text)?;
            }
            Ok(())
        }
    }

    pub fn open() -> io::Result<(File, Screen)> {
        let input = ConsoleMode::from(Handle::current_in_handle()?);
        let mode = input.mode()? & !ENABLE_QUICK_EDIT_MODE;
        input.set_mode(mode | ENABLE_EXTENDED_FLAGS)?;
        let keyboard = OpenOptions::new().read(true).write(true).open("CONIN$")?;
        let screen = Screen {
            console: Console::from(Handle::current_out_handle()?),
            waiting: Vec::new(),
        };
        Ok((keyboard, screen))
    }
}

#[cfg(not(windows))]
mod console {
    use std::io;

    pub fn open() -> io::Result<(io::Empty, io::Sink)> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    /// It may open while somebody types elsewhere: a `k` of a word must not cut.
    #[test]
    fn only_a_key_after_a_quiet_second_cuts() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let window = || Quiet {
            last: start,
            parser: KeyParser::default(),
        };
        let button = Some(Rect::new(60, 0, 18, 1));
        let mut quiet = window();
        assert!(!quiet.asks_to_cut(b"k", at(400), button));
        assert!(!quiet.asks_to_cut(b"o", at(1300), button));
        assert!(!quiet.asks_to_cut(b"k", at(1500), button));
        assert!(!quiet.asks_to_cut(b"x", at(2600), button), "another key");
        assert!(quiet.asks_to_cut(b"k", at(3600), button));
        // As in the interface.
        let mut quiet = window();
        assert!(!quiet.asks_to_cut(b"\x02", at(1000), button));
        assert!(quiet.asks_to_cut(b"k", at(1100), button));
        assert!(window().asks_to_cut(b"\x03", at(1000), button));
        let click = |col: u16| format!("\x1b[<0;{};1M", col + 1).into_bytes();
        assert!(!window().asks_to_cut(&click(59), at(1000), button));
        assert!(window().asks_to_cut(&click(60), at(1000), button));
        assert!(!window().asks_to_cut(&click(60), at(1000), None));
    }
}
