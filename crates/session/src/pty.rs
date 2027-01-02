//! A process running in a pseudo terminal, with its screen kept in memory (§3.4, K-8).

use std::borrow::Cow;
use std::io::{Read, Write};
use std::num::NonZeroU16;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};

use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::said::{OwnWord, Records, understood};
use crate::{OnlyDrawn, SERVICE_MARKER_ENV, SESSION_MARKER_ENV, TermSize};

/// Lines of history kept per session (K-8).
pub const SCROLLBACK_LINES: usize = 10_000;

/// What to run. `program: None` starts the operating system's default shell (K-5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandSpec {
    pub program: Option<String>,
    pub args: Vec<String>,
    pub cwd: PathBuf,
}

/// Variables of the environment for a new process: a value to set, or `None` for one that it must not
/// get from the service. Everything else is as the service has it.
pub type Told = [(String, Option<String>)];

/// Whether the process still runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcessStatus {
    Running,
    Exited { code: Option<i32> },
}

/// The pseudo terminal could not be used.
#[derive(Debug, thiserror::Error)]
pub enum PtyError {
    #[error("could not open a pseudo terminal: {0}")]
    Open(String),
    #[error("could not start the program: {0}")]
    Spawn(String),
    /// The folder to start in is not there. The system would start in another one instead.
    #[error("no such folder")]
    NoFolder,
    #[error("no such program")]
    NoProgram,
    /// See [`SessionRegistry::marking`](crate::SessionRegistry::marking).
    #[error("the session could not be isolated")]
    NotMarked,
    #[error("pseudo terminal input/output failed: {0}")]
    Io(String),
}

/// One process in one pseudo terminal.
///
/// A reader thread feeds every output byte to the in-memory screen first and to live
/// subscribers second, so a slow or absent subscriber never slows the process down.
pub struct PtyProcess {
    inner: Arc<Inner>,
}

struct Inner {
    parser: Mutex<vt100::Parser<TerminalReplies>>,
    writer: Mutex<Box<dyn Write + Send>>,
    /// The console was given keys as records. Changed only while `writer` is held.
    keys_typed: AtomicBool,
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    status: Mutex<ProcessStatus>,
    exited: Condvar,
    output: broadcast::Sender<Arc<[u8]>>,
    /// The operating system's id of the process, for finding what runs inside it.
    pid: Option<u32>,
}

/// Live output chunks buffered per subscriber before it starts lagging.
const OUTPUT_CHANNEL: usize = 1024;
/// How long the exit path waits for the last output after the process ends.
const DRAIN_TIMEOUT: Duration = Duration::from_secs(2);

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn nonzero(n: u16) -> NonZeroU16 {
    NonZeroU16::new(n).unwrap_or(NonZeroU16::MIN)
}

/// Whether the pseudo terminal library says that there is no such program. It only has words
/// for it: the system's number on Windows, its own sentences elsewhere.
fn is_missing(error: &str) -> bool {
    [
        "(os error 2)",
        "(os error 3)",
        "does not exist",
        "doesn't exist",
        "No viable candidates",
    ]
    .iter()
    .any(|words| error.contains(words))
}

/// The file a bare name means, as a shell would find it. Without this a tool that npm installed
/// is not found on Windows: beside its `.cmd` lies a script of the same name for other systems.
fn found(program: &str) -> std::ffi::OsString {
    let path = std::env::var_os("PATH").unwrap_or_default();
    // The new terminal gets the `PATH` that Windows has now, so what was installed since is there.
    let now = || {
        CommandBuilder::new_default_prog()
            .get_env("PATH")
            .map(ToOwned::to_owned)
    };
    let look = || found_on(&path, program).or_else(|| found_on(&now()?, program));
    let found = cfg!(windows).then(look).flatten();
    found.map_or_else(|| program.into(), Into::into)
}

fn found_on(path: &std::ffi::OsStr, program: &str) -> Option<std::path::PathBuf> {
    if program.contains(['/', '\\', ':', '.']) {
        return None;
    }
    let folders = std::env::split_paths(path).filter(|f| f.is_absolute());
    let files = |folder: std::path::PathBuf| {
        ["exe", "com", "cmd", "bat"].map(|end| folder.join(format!("{program}.{end}")))
    };
    folders.flat_map(files).find(|file| file.is_file())
}

/// What a line `env NAME=value … program` starts, and what it sets: Windows has no `env`.
struct Behind {
    itself: CommandSpec,
    set: Vec<(String, Option<String>)>,
}

fn without_env(spec: &CommandSpec) -> Option<Behind> {
    let program = spec.program.as_deref()?;
    let at = weavr_types::behind_env(program, &spec.args).filter(|_| cfg!(windows))?;
    let set = spec.args[..at].iter().filter_map(|word| {
        let (name, value) = word.split_once('=')?;
        (!name.is_empty()).then(|| (name.to_owned(), Some(value.to_owned())))
    });
    Some(Behind {
        set: set.collect(),
        itself: CommandSpec {
            program: Some(spec.args[at].clone()),
            args: spec.args[at + 1..].to_vec(),
            cwd: spec.cwd.clone(),
        },
    })
}

fn command(spec: &CommandSpec, told: &Told) -> CommandBuilder {
    if let Some(Behind { itself, set }) = without_env(spec) {
        return command(&itself, &[told, &set].concat());
    }
    let mut command = match &spec.program {
        Some(program) => {
            let mut command = CommandBuilder::new(found(program));
            command.args(&spec.args);
            command
        }
        None => CommandBuilder::new_default_prog(),
    };
    command.cwd(&spec.cwd);
    command.env("PWD", &spec.cwd);
    command.env_remove(SERVICE_MARKER_ENV);
    command.env(SESSION_MARKER_ENV, "1");
    for (name, value) in told {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        }
    }
    #[cfg(unix)]
    describe_terminal(&mut command);
    command
}

/// What a process without a terminal gets of all that [`command`] gives one with a terminal.
pub(crate) fn environment(
    command: &mut std::process::Command,
    cwd: Option<&std::path::Path>,
    told: &Told,
) {
    if cfg!(windows)
        && let Some(path) = CommandBuilder::new_default_prog().get_env("PATH")
    {
        // As in `found`: what was installed since the service began.
        command.env("PATH", path);
    }
    if let Some(cwd) = cwd {
        command.env("PWD", cwd);
    }
    command.env_remove(SERVICE_MARKER_ENV);
    command.env(SESSION_MARKER_ENV, "1");
    for (name, value) in told {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
}

/// Tells a program what it runs in, where the service has nothing to pass on: one that an app
/// started from its icon knows of no terminal and no language. What is set stays.
#[cfg(unix)]
fn describe_terminal(command: &mut CommandBuilder) {
    let missing =
        |command: &CommandBuilder, name| command.get_env(name).is_none_or(|v| v.is_empty());
    if missing(command, "TERM") {
        command.env("TERM", "xterm-256color");
        // Only here: a terminal that is known may show fewer colours, and says so by silence.
        if missing(command, "COLORTERM") {
            command.env("COLORTERM", "truecolor");
        }
    }
    // Names no language, only UTF-8. macOS gives its login shells the same.
    if missing(command, "LANG") {
        command.env("LANG", "C.UTF-8");
    }
}

fn pty_size(size: TermSize) -> PtySize {
    PtySize {
        rows: size.rows.max(1),
        cols: size.cols.max(1),
        pixel_width: 0,
        pixel_height: 0,
    }
}

/// What a session that ended last showed: escape sequences for an empty terminal of `size`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastScreen {
    pub size: TermSize,
    pub bytes: Vec<u8>,
}

impl PtyProcess {
    pub fn spawn(spec: &CommandSpec, size: TermSize) -> Result<PtyProcess, PtyError> {
        PtyProcess::spawn_marked(spec, size, &[], |_| true)
    }

    /// Like `spawn`; `mark` hears the process id before anything else is done with the process,
    /// and one it answers `false` for is stopped.
    pub fn spawn_marked(
        spec: &CommandSpec,
        size: TermSize,
        told: &Told,
        mark: impl FnOnce(u32) -> bool,
    ) -> Result<PtyProcess, PtyError> {
        if !spec.cwd.is_dir() {
            return Err(PtyError::NoFolder);
        }
        crate::console::enable_ctrl_c_for_children();
        crate::console::load_only_from_windows().map_err(|e| PtyError::Open(e.to_string()))?;
        let pair = native_pty_system()
            .openpty(pty_size(size))
            .map_err(|e| PtyError::Open(e.to_string()))?;
        let mut child =
            pair.slave.spawn_command(command(spec, told)).map_err(|e| {
                match is_missing(&e.to_string()) {
                    true => PtyError::NoProgram,
                    false => PtyError::Spawn(e.to_string()),
                }
            })?;
        let pid = child.process_id();
        if !pid.is_some_and(mark) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(PtyError::NotMarked);
        }
        drop(pair.slave);
        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| PtyError::Open(e.to_string()))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| PtyError::Open(e.to_string()))?;
        let (output, _) = broadcast::channel(OUTPUT_CHANNEL);
        let inner = Arc::new(Inner {
            parser: Mutex::new(vt100::Parser::new_with_callbacks(
                nonzero(size.rows),
                nonzero(size.cols),
                SCROLLBACK_LINES,
                TerminalReplies::default(),
            )),
            writer: Mutex::new(writer),
            keys_typed: AtomicBool::new(false),
            master: Mutex::new(Some(pair.master)),
            killer: Mutex::new(child.clone_killer()),
            pid,
            status: Mutex::new(ProcessStatus::Running),
            exited: Condvar::new(),
            output,
        });

        let (drained_tx, drained_rx) = mpsc::channel::<()>();
        let reading = Arc::clone(&inner);
        thread::Builder::new()
            .name("weavr-pty-reader".into())
            .spawn(move || {
                read_output(&reading, reader);
                let _ = drained_tx.send(());
            })
            .map_err(|e| PtyError::Spawn(e.to_string()))?;

        let waiting = Arc::clone(&inner);
        thread::Builder::new()
            .name("weavr-pty-waiter".into())
            .spawn(move || {
                let code = child
                    .wait()
                    .ok()
                    .map(|s| i32::from_ne_bytes(s.exit_code().to_ne_bytes()));
                // Closing the pseudo terminal lets the reader see the end of the output
                // (on Windows the output pipe stays open until the console is closed).
                drop(lock(&waiting.master).take());
                let _ = drained_rx.recv_timeout(DRAIN_TIMEOUT);
                *lock(&waiting.status) = ProcessStatus::Exited { code };
                waiting.exited.notify_all();
            })
            .map_err(|e| PtyError::Spawn(e.to_string()))?;

        Ok(PtyProcess { inner })
    }

    pub fn write_input(&self, bytes: &[u8]) -> Result<(), PtyError> {
        self.write_input_if(bytes, || true).map(|_| ())
    }

    /// Writes `bytes` if `may` says so once it is this caller's turn; gives what it said. A
    /// program that does not read its input can make the wait for the turn long, and a
    /// permission from before it may be gone by then.
    pub fn write_input_if(
        &self,
        bytes: &[u8],
        may: impl FnOnce() -> bool,
    ) -> Result<bool, PtyError> {
        let mut writer = lock(&self.inner.writer);
        if !may() {
            return Ok(false);
        }
        let keys_typed = self.inner.keys_typed.load(Ordering::Relaxed);
        writer
            .write_all(&with_esc_typed(bytes, keys_typed))
            .and_then(|()| writer.flush())
            .map(|()| true)
            .map_err(|e| PtyError::Io(e.to_string()))
    }

    pub fn resize(&self, size: TermSize) -> Result<(), PtyError> {
        if let Some(master) = lock(&self.inner.master).as_ref() {
            master
                .resize(pty_size(size))
                .map_err(|e| PtyError::Io(e.to_string()))?;
        }
        lock(&self.inner.parser).set_size(nonzero(size.rows), nonzero(size.cols));
        Ok(())
    }

    /// The size the program draws for.
    pub fn size(&self) -> TermSize {
        let (rows, cols) = lock(&self.inner.parser).screen().size();
        TermSize {
            cols: cols.get(),
            rows: rows.get(),
        }
    }

    /// The operating system's process id, if the platform reports one.
    pub fn pid(&self) -> Option<u32> {
        self.inner.pid
    }

    /// What the programs in this terminal say they do (`adapter-9`).
    pub fn own_word(&self) -> Option<OwnWord> {
        lock(&self.inner.parser).callbacks().records.word()
    }

    /// Whoever said `word` runs no longer.
    pub fn forget_word(&self, word: &OwnWord) {
        let mut parser = lock(&self.inner.parser);
        parser.callbacks_mut().records.forget(word);
    }

    /// Visible screen text, rows separated by newlines.
    pub fn screen_text(&self) -> String {
        lock(&self.inner.parser).screen().contents()
    }

    /// The visible screen's rows. A program that fills whole rows with spaces gives one long
    /// line in `screen_text`; here each row stays apart.
    pub fn screen_rows(&self) -> Vec<String> {
        let parser = lock(&self.inner.parser);
        let (_, cols) = parser.screen().size();
        parser.screen().rows(0, cols.get()).collect()
    }

    /// The history and the screen as rows, oldest first, and the cursor's place among them.
    pub fn rows_and_cursor(&self) -> (Vec<String>, usize) {
        let mut parser = lock(&self.inner.parser);
        let screen = parser.screen_mut();
        let (page, cols) = screen.size();
        let page = usize::from(page.get());
        let history = screen.scrollback_len();
        let mut rows = Vec::with_capacity(history + page);
        let mut offset = history;
        while offset > 0 {
            screen.set_scrollback(offset);
            rows.extend(screen.rows(0, cols.get()).take(offset.min(page)));
            offset = offset.saturating_sub(page);
        }
        screen.set_scrollback(0);
        rows.extend(screen.rows(0, cols.get()));
        let cursor = history + usize::from(screen.cursor_position().0);
        (rows, cursor)
    }

    /// The cursor's row: the text left of it, and each character from it on with its style:
    /// "dim", a colour ("8", "#808080"), or nothing for plain text.
    pub fn cursor_line(&self) -> (String, Vec<(String, String)>) {
        let parser = lock(&self.inner.parser);
        let screen = parser.screen();
        let (row, col) = screen.cursor_position();
        let (_, cols) = screen.size();
        let cell = |col| screen.cell(row, col);
        let text = |c: &vt100::Cell| match c.contents() {
            "" => " ".to_owned(),
            some => some.to_owned(),
        };
        let before = (0..col)
            .filter_map(cell)
            .filter(|c| !c.is_wide_continuation());
        let after = (col..cols.get()).filter_map(cell);
        let style = |c: &vt100::Cell| match c.fgcolor() {
            _ if c.dim() => "dim".to_owned(),
            vt100::Color::Default => String::new(),
            vt100::Color::Idx(i) => i.to_string(),
            vt100::Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        };
        (
            before.map(text).collect(),
            after.map(|c| (text(c), style(c))).collect(),
        )
    }

    /// Number of lines that scrolled off the visible screen and are still kept.
    pub fn scrollback_len(&self) -> usize {
        lock(&self.inner.parser).screen().scrollback_len()
    }

    /// Escape sequences that put the recent history in an empty terminal's scrollback and
    /// redraw the current screen.
    pub fn snapshot(&self) -> Vec<u8> {
        crate::snapshot::snapshot(&mut lock(&self.inner.parser))
    }

    /// What is kept of it once it ended, if that is not too much.
    pub fn last_screen(&self) -> Option<LastScreen> {
        let size = self.size();
        let bytes = crate::snapshot::last(&mut lock(&self.inner.parser))?;
        Some(LastScreen { size, bytes })
    }

    /// The current screen and live output from exactly that point on: nothing in between is
    /// lost and nothing shown in the snapshot arrives again.
    pub fn snapshot_and_subscribe(&self) -> (Vec<u8>, broadcast::Receiver<Arc<[u8]>>) {
        // The reader processes and publishes each chunk under the parser lock, so holding it
        // here puts every chunk either in the snapshot or in the new receiver, never both.
        let mut parser = lock(&self.inner.parser);
        let receiver = self.inner.output.subscribe();
        (crate::snapshot::snapshot(&mut parser), receiver)
    }

    /// What a browser's view of this terminal starts with (`remote-1` §3.8), and live output
    /// from exactly that point on: recent history, the right screen and the input modes, for an
    /// empty terminal.
    pub fn view_snapshot_and_subscribe(&self) -> (Vec<u8>, broadcast::Receiver<Arc<[u8]>>) {
        let mut parser = lock(&self.inner.parser);
        let receiver = self.inner.output.subscribe();
        (crate::snapshot::view_snapshot(&mut parser), receiver)
    }

    /// The screen and the input modes without history, for a view that was left out of some
    /// output, on this computer or in a browser; it is written over what that view shows.
    pub fn view_screen_and_subscribe(&self) -> (Vec<u8>, broadcast::Receiver<Arc<[u8]>>) {
        let parser = lock(&self.inner.parser);
        let receiver = self.inner.output.subscribe();
        (crate::snapshot::view_screen(&parser), receiver)
    }

    /// [`Self::view_screen_and_subscribe`] for somebody who is to get only what can be seen:
    /// what takes the rest out of the output, which may stand in the middle of it.
    pub fn view_only_drawn(&self) -> (Vec<u8>, broadcast::Receiver<Arc<[u8]>>, OnlyDrawn) {
        let parser = lock(&self.inner.parser);
        let receiver = self.inner.output.subscribe();
        let screen = crate::snapshot::view_screen(&parser);
        (screen, receiver, parser.callbacks().drawn)
    }

    /// Live output from now on. Never blocks the process: a slow receiver lags.
    pub fn subscribe(&self) -> broadcast::Receiver<Arc<[u8]>> {
        self.inner.output.subscribe()
    }

    pub fn status(&self) -> ProcessStatus {
        *lock(&self.inner.status)
    }

    /// Waits until the process exits; `None` if it still runs after `timeout`.
    pub fn wait_exit(&self, timeout: Duration) -> Option<ProcessStatus> {
        let guard = lock(&self.inner.status);
        let (status, _) = self
            .inner
            .exited
            .wait_timeout_while(guard, timeout, |s| *s == ProcessStatus::Running)
            .unwrap_or_else(PoisonError::into_inner);
        match *status {
            ProcessStatus::Running => None,
            exited => Some(exited),
        }
    }

    pub fn kill(&self) -> Result<(), PtyError> {
        if self.status() != ProcessStatus::Running {
            return Ok(());
        }
        let result = lock(&self.inner.killer).kill();
        // portable-pty 0.9 on Windows reports success as an error (inverted TerminateProcess
        // check), so the result says nothing there; the waiter thread reports the real exit.
        if cfg!(windows) {
            return Ok(());
        }
        result.map_err(|e| PtyError::Io(e.to_string()))
    }
}

fn read_output(inner: &Inner, mut reader: Box<dyn Read + Send>) {
    let mut buf = [0u8; 8192];
    loop {
        match reader.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                let chunk: Arc<[u8]> = Arc::from(&buf[..n]);
                let (replies, typed) = {
                    let mut parser = lock(&inner.parser);
                    parser.process(&chunk);
                    parser.callbacks_mut().drawn.follow(&chunk);
                    // Published under the parser lock (see `snapshot_and_subscribe`). No
                    // subscriber is not an error: the screen above already has the output.
                    let _ = inner.output.send(chunk);
                    let replies = parser.callbacks_mut();
                    (replies.take(), std::mem::take(&mut replies.typed))
                };
                if !replies.is_empty() {
                    let mut writer = lock(&inner.writer);
                    inner.keys_typed.fetch_or(typed, Ordering::Relaxed);
                    // A failed reply means the process is gone; the waiter reports that.
                    let _ = writer.write_all(&replies).and_then(|()| writer.flush());
                }
            }
        }
    }
}

/// What goes to the program for `bytes`. Once the console of Windows was given keys as records
/// (`understood`), it takes a bare ESC for the beginning of one and never passes it on. So the
/// Esc keys at the end of `bytes` are records too, pressed and let go.
fn with_esc_typed(bytes: &[u8], keys_typed: bool) -> Cow<'_, [u8]> {
    let others = bytes.iter().rposition(|b| *b != 0x1b).map_or(0, |i| i + 1);
    if !keys_typed || others == bytes.len() {
        return Cow::Borrowed(bytes);
    }
    let mut all = bytes[..others].to_vec();
    for _ in others..bytes.len() {
        all.extend_from_slice(b"\x1b[27;1;27;1;0;1_\x1b[27;1;27;0;0;1_");
    }
    Cow::Owned(all)
}

/// Answers the status queries a real terminal would answer. Without this the Windows
/// pseudo console waits forever for the cursor position it asks for at start-up.
#[derive(Debug, Default)]
struct TerminalReplies {
    pending: Vec<u8>,
    /// Something in `pending` is written as typed keys (see `understood`).
    typed: bool,
    records: Records,
    /// Whether the output stands inside a string that is not drawn.
    drawn: OnlyDrawn,
}

impl TerminalReplies {
    fn take(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.pending)
    }
}

impl vt100::Callbacks for TerminalReplies {
    fn unhandled_osc(&mut self, _: &mut vt100::Screen, params: &[&[u8]]) {
        match params {
            [b"7501", b"?"] => {
                self.pending.extend(understood());
                self.typed = cfg!(windows);
            }
            [b"7501", report] => self.records.hear(report),
            // The shell's own mark for the row where it asks for a command.
            [b"133", b"A", ..] => self.records.at_prompt(),
            _ => {}
        }
    }

    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        i1: Option<u8>,
        i2: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        if i1.is_some() || i2.is_some() || c != 'n' {
            return;
        }
        match params.first().and_then(|p| p.first()) {
            Some(6) => {
                let (row, col) = screen.cursor_position();
                let reply = format!("\x1b[{};{}R", u32::from(row) + 1, u32::from(col) + 1);
                self.pending.extend_from_slice(reply.as_bytes());
            }
            Some(5) => self.pending.extend_from_slice(b"\x1b[0n"),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn parser() -> vt100::Parser<TerminalReplies> {
        vt100::Parser::new_with_callbacks(nonzero(24), nonzero(80), 0, TerminalReplies::default())
    }

    /// `adapter-8` S-6: npm puts a script for other systems beside the `.cmd` file.
    #[test]
    fn a_bare_name_means_a_file_windows_can_start() {
        let dir = tempfile::tempdir().unwrap();
        let (first, second) = (dir.path().join("a"), dir.path().join("b"));
        for folder in [&first, &second] {
            std::fs::create_dir(folder).unwrap();
        }
        let path = std::env::join_paths([&first, &second]).unwrap();
        std::fs::write(first.join("tool"), "").unwrap();
        assert_eq!(found_on(&path, "tool"), None);
        std::fs::write(second.join("tool.exe"), "").unwrap();
        assert_eq!(found_on(&path, "tool"), Some(second.join("tool.exe")));
        std::fs::write(first.join("tool.cmd"), "").unwrap();
        assert_eq!(found_on(&path, "tool"), Some(first.join("tool.cmd")));
        // A path or a name with its ending is what was meant.
        for exact in ["tool.cmd", r"a\tool", "./tool"] {
            assert_eq!(found_on(&path, exact), None, "{exact}");
        }
    }

    /// `adapter-20` E-17.
    #[cfg(windows)]
    #[test]
    fn a_line_with_variables_sets_them_where_there_is_no_env() {
        let words = ["CLAUDE_CONFIG_DIR=C:\\a b", "TOLD=own", "tool", "--x=1"];
        let spec = CommandSpec {
            program: Some("env".into()),
            args: words.map(String::from).to_vec(),
            cwd: std::env::temp_dir(),
        };
        let told = [("TOLD".to_owned(), Some("all".to_owned()))];
        let command = command(&spec, &told);
        assert_eq!(command.get_argv(), &["tool", "--x=1"]);
        let set = |name| command.get_env(name).unwrap().to_str().unwrap().to_owned();
        assert_eq!(
            (set("CLAUDE_CONFIG_DIR").as_str(), set("TOLD").as_str()),
            (r"C:\a b", "own")
        );
    }

    /// Some tools open the project that `PWD` names, and the service has its own.
    #[test]
    fn a_program_is_told_the_folder_it_starts_in() {
        let dir = tempfile::tempdir().unwrap();
        let spec = CommandSpec {
            program: Some("tool".into()),
            args: Vec::new(),
            cwd: dir.path().to_owned(),
        };
        assert_eq!(
            command(&spec, &[]).get_env("PWD"),
            Some(dir.path().as_os_str())
        );
    }

    /// `session-14`, AC-2, AC-5: what it is told, and nothing else is changed by it.
    #[test]
    fn a_program_gets_the_variables_it_is_told_and_loses_those_it_must_not_have() {
        let spec = CommandSpec {
            program: Some("tool".into()),
            args: Vec::new(),
            cwd: std::env::temp_dir(),
        };
        let one = |name: &str, value: Option<&str>| (name.to_owned(), value.map(str::to_owned));
        let plain = command(&spec, &[]);
        assert!(plain.get_env("PATH").is_some() && plain.get_env("WEAVR_TOLD").is_none());
        let told = command(&spec, &[one("WEAVR_TOLD", Some("1")), one("PATH", None)]);
        assert_eq!(told.get_env("WEAVR_TOLD"), Some("1".as_ref()));
        assert_eq!(told.get_env("PATH"), None);
    }

    /// A service that an app started from its icon has nothing of a terminal in its environment.
    #[cfg(unix)]
    #[test]
    fn a_program_is_told_what_terminal_it_runs_in_unless_that_is_known() {
        let described = |given: &[(&str, &str)]| {
            let mut command = CommandBuilder::new("tool");
            command.env_clear();
            for (name, value) in given {
                command.env(name, value);
            }
            describe_terminal(&mut command);
            ["TERM", "COLORTERM", "LANG"].map(|name| {
                let value = command.get_env(name).map(|v| v.to_string_lossy());
                value.unwrap_or_default().into_owned()
            })
        };
        let ours = ["xterm-256color", "truecolor", "C.UTF-8"];
        assert_eq!(described(&[]), ours);
        assert_eq!(
            described(&[("TERM", ""), ("COLORTERM", ""), ("LANG", "")]),
            ours
        );
        // What the person has set stays. A terminal that is known says itself what it can show.
        assert_eq!(
            described(&[("TERM", "screen"), ("LANG", "tr_TR.UTF-8")]),
            ["screen", "", "tr_TR.UTF-8"]
        );
        assert_eq!(
            described(&[("COLORTERM", "24bit")]),
            ["xterm-256color", "24bit", "C.UTF-8"]
        );
    }

    #[test]
    fn cursor_position_query_is_answered_one_based() {
        let mut p = parser();
        p.process(b"ab\x1b[6n");
        assert_eq!(p.callbacks_mut().take(), b"\x1b[1;3R".to_vec());
        p.process(b"\r\nxyz\x1b[6n");
        assert_eq!(p.callbacks_mut().take(), b"\x1b[2;4R".to_vec());
    }

    #[test]
    fn only_esc_at_the_end_is_typed_and_only_once_keys_were() {
        const ESC: &[u8] = b"\x1b[27;1;27;1;0;1_\x1b[27;1;27;0;0;1_";
        let typed = |bytes| with_esc_typed(bytes, true).into_owned();
        assert_eq!(typed(b"\x1b"), ESC);
        assert_eq!(typed(b"\x1b\x1b"), [ESC, ESC].concat());
        assert_eq!(typed(b"ab\x1b"), [b"ab", ESC].concat());
        for whole in [&b""[..], b"a", b"\x1b[A", b"\x1ba", b"\x1b[200~a\x1b[201~"] {
            assert_eq!(typed(whole), whole);
        }
        assert_eq!(*with_esc_typed(b"\x1b", false), *b"\x1b");
    }

    #[test]
    fn device_status_query_is_answered_ok() {
        let mut p = parser();
        p.process(b"\x1b[5n");
        assert_eq!(p.callbacks_mut().take(), b"\x1b[0n".to_vec());
    }

    /// `adapter-9` AC-2.
    #[test]
    fn a_program_is_told_that_its_status_messages_are_understood() {
        let mut p = parser();
        p.process(b"\x1b]7501;?\x1b\\");
        let reply = p.callbacks_mut().take();
        let typed: Vec<u8> = match cfg!(windows) {
            false => reply,
            true => String::from_utf8(reply)
                .unwrap()
                .split_terminator('_')
                .map(|key| key.split(';').nth(2).unwrap().parse().unwrap())
                .collect(),
        };
        assert_eq!(typed, b"\x1b]7501;?\x1b\\");
        p.process(b"\x1b]7501;state=blocked:app=tool\x07\x1b]133;D\x07");
        assert!(p.callbacks_mut().take().is_empty());
        let word = p.callbacks().records.word().unwrap();
        assert_eq!(word.said, weavr_types::Said::Blocked);
        p.process(b"\x1b]133;A\x07");
        assert_eq!(p.callbacks().records.word(), None);
    }

    #[test]
    fn other_sequences_produce_no_reply() {
        let mut p = parser();
        p.process(b"\x1b[?9001h\x1b[2J hello");
        assert!(p.callbacks_mut().take().is_empty());
    }
}
