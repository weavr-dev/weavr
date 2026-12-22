//! The terminal interface (§4, K-9; session-4): workspaces, tabs, panes and a status bar.

pub mod app;
pub mod clipboard;
pub mod hits;
pub mod keys;
pub mod overlay;
pub mod pane_widget;
pub mod theme;
pub mod view;

use std::collections::HashMap;
use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::Rect;
use tokio::sync::mpsc;
use weavr_session::{PaneNode, SessionId, SessionState};

use crate::attach::terminal::{self, RawTerminal};
use crate::commands::{Outcome, interactive, unexpected};
use crate::ipc::{self, AttachEvent, AttachWriter, Connection, Request, Response, SessionView};
use crate::messages::Messages;
use crate::paths::StatePaths;
use app::{App, Effect, Workspace};

/// How often the interface checks the terminal size (K-11).
const TICK: Duration = Duration::from_millis(250);
/// Mouse reports for presses, releases and drags, in the SGR encoding (session-3 F-1).
const MOUSE_ON: &[u8] = b"\x1b[?1002h\x1b[?1006h";
const MOUSE_OFF: &[u8] = b"\x1b[?1006l\x1b[?1002l";

type Events = mpsc::Sender<(SessionId, Option<AttachEvent>)>;

/// `weavr workspace open [path]`.
pub(crate) async fn run(
    mut conn: Connection,
    paths: &StatePaths,
    m: &Messages,
    path: Option<PathBuf>,
) -> Outcome {
    let path = match path {
        Some(p) => std::path::absolute(p),
        None => std::env::current_dir(),
    }
    .map_err(|e| unexpected(m, e))?;
    let (cols, rows) = terminal::size();
    let lost: Vec<String> = conn.lost.iter().map(|s| s.alias.clone()).collect();
    let reply = conn
        .call(Request::OpenWorkspace { path, cols, rows })
        .await
        .map_err(|e| unexpected(m, e))?;
    let Response::Workspace {
        path,
        layout,
        sessions,
    } = reply
    else {
        return Err(unexpected(m, format!("{reply:?}")));
    };
    if !interactive() || !std::io::stdout().is_terminal() {
        let panes: usize = layout.tabs.iter().map(|t| count_panes(&t.root)).sum();
        println!(
            "{}",
            m.fmt(
                "workspace.summary",
                &[
                    ("path", &path.display().to_string()),
                    ("tabs", &layout.tabs.len().to_string()),
                    ("panes", &panes.to_string()),
                    ("running", &sessions.len().to_string()),
                ],
            )
        );
        return Ok(());
    }

    let mut app = App::new(path, layout, lost);
    app.speak(m.clone());
    let (events_tx, events) = mpsc::channel(1024);
    let mut service = Service {
        conn,
        paths,
        events: events_tx,
        views: HashMap::new(),
    };
    service.attach_all(&mut app, &sessions).await;
    service.refresh(&mut app).await;
    let result = {
        let _raw = RawTerminal::enter().map_err(|e| unexpected(m, e))?;
        let _ = crossterm::execute!(std::io::stdout(), crossterm::terminal::EnterAlternateScreen);
        mouse(MOUSE_ON);
        let result = event_loop(&mut app, &mut service, events).await;
        mouse(MOUSE_OFF);
        let _ = crossterm::execute!(std::io::stdout(), crossterm::terminal::LeaveAlternateScreen);
        result
    };
    let _ = service.save(&app).await;
    result.map_err(|e| unexpected(m, e))?;
    println!(
        "{}",
        app.texts.fmt(
            "tui.left",
            &[("path", &app.workspace.display().to_string())]
        )
    );
    Ok(())
}

/// How often the interface asks the service which sessions and workspaces there are.
const BACKGROUND_REFRESH: Duration = Duration::from_secs(2);

/// The folder a person typed: quotes around it are dropped, `~` is their home folder, and a
/// relative one starts from `base`.
fn typed_folder(text: &str, base: &Path, home: Option<&Path>) -> Option<PathBuf> {
    let text = text.trim().trim_matches('"');
    if text.is_empty() {
        return None;
    }
    let path = match (text.strip_prefix('~'), home) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            home.join(rest.trim_start_matches(['/', '\\']))
        }
        _ => base.join(text),
    };
    std::path::absolute(path).ok().filter(|p| p.is_dir())
}

/// Switches mouse reporting in the user's terminal on or off.
fn mouse(sequence: &[u8]) {
    use std::io::Write;
    let mut out = std::io::stdout();
    let _ = out.write_all(sequence);
    let _ = out.flush();
}

fn count_panes(node: &PaneNode) -> usize {
    match node {
        PaneNode::Leaf { .. } => 1,
        PaneNode::Split { first, second, .. } => count_panes(first) + count_panes(second),
    }
}

fn whole(terminal: &Terminal<CrosstermBackend<std::io::Stdout>>) -> Rect {
    terminal
        .size()
        .map(|s| Rect::new(0, 0, s.width, s.height))
        .unwrap_or_default()
}

async fn event_loop(
    app: &mut App,
    service: &mut Service<'_>,
    mut events: mpsc::Receiver<(SessionId, Option<AttachEvent>)>,
) -> std::io::Result<()> {
    let mut terminal = Terminal::new(CrosstermBackend::new(std::io::stdout()))?;
    terminal.clear()?;
    // Input is timed when it is read, so clicks keep their spacing even if handling lags.
    let (keys_tx, mut keys) = mpsc::channel::<(std::time::Instant, Vec<u8>)>(256);
    std::thread::spawn(move || {
        let mut stdin = std::io::stdin();
        let mut buf = [0u8; 1024];
        while let Ok(n) = stdin.read(&mut buf) {
            let read = (std::time::Instant::now(), buf[..n].to_vec());
            if n == 0 || keys_tx.blocking_send(read).is_err() {
                return;
            }
        }
    });
    let mut tick = tokio::time::interval(TICK);
    let mut refresh = tokio::time::interval(BACKGROUND_REFRESH);
    refresh.tick().await;
    loop {
        let area = whole(&terminal);
        let fitted = app.fit_sessions(area);
        if service.apply(app, fitted).await? {
            return Ok(());
        }
        terminal.draw(|frame| view::render(app, frame))?;
        let effects = tokio::select! {
            event = events.recv() => {
                match event {
                    Some((id, Some(AttachEvent::Snapshot(bytes)))) => app.on_snapshot(&id, &bytes),
                    Some((id, Some(AttachEvent::Output(bytes)))) => app.on_output(&id, &bytes),
                    Some((id, Some(AttachEvent::Ended { exit_code }))) => {
                        app.on_ended(&id, exit_code);
                    }
                    Some((id, None)) => app.on_ended(&id, None),
                    None => return Ok(()),
                }
                Vec::new()
            }
            pressed = keys.recv() => {
                let Some((at, bytes)) = pressed else { return Ok(()) };
                app.on_keys_at(&bytes, area, at)
            }
            () = escape_due(app), if app.escape_due().is_some() => app.on_idle(area),
            _ = refresh.tick() => {
                service.refresh(app).await;
                Vec::new()
            }
            _ = tick.tick() => Vec::new(),
        };
        if service.apply(app, effects).await? {
            return Ok(());
        }
    }
}

/// Resolves when the waiting escape sequence is due (see `App::escape_due`).
async fn escape_due(app: &App) {
    if let Some(due) = app.escape_due() {
        tokio::time::sleep_until(tokio::time::Instant::from_std(due)).await;
    }
}

/// Why the service did not do what was asked, for the person who asked.
fn refusal(reply: &Response, texts: &Messages) -> Option<String> {
    match reply {
        Response::Error { code } => Some(match code.as_str() {
            // The running service is from before this request existed.
            "invalid_request" => texts.get("error.older_service"),
            "workspace_in_use" => texts.get("tui.workspace_in_use"),
            _ => texts.fmt("error.unexpected", &[("detail", code)]),
        }),
        Response::NotFound => Some(texts.get("tui.not_found")),
        _ => None,
    }
}

/// An open view on a session: where its input goes and the task that reads its output.
struct View {
    writer: AttachWriter,
    reader: tokio::task::JoinHandle<()>,
}

/// The interface's side of the local service.
struct Service<'a> {
    conn: Connection,
    paths: &'a StatePaths,
    events: Events,
    views: HashMap<SessionId, View>,
}

impl Service<'_> {
    /// Sends a request a person asked for. A refusal is shown in a window and gives `None`:
    /// the interface stays open (W-13).
    async fn ask(&mut self, app: &mut App, request: Request) -> std::io::Result<Option<Response>> {
        let reply = self.conn.call(request).await;
        let reply = reply.map_err(|e| std::io::Error::other(e.to_string()))?;
        if let Some(reason) = refusal(&reply, &app.texts) {
            app.tell(reason);
            return Ok(None);
        }
        Ok(Some(reply))
    }

    async fn save(&mut self, app: &App) -> std::io::Result<()> {
        let request = Request::SaveLayout {
            path: app.workspace.clone(),
            layout: app.layout.clone(),
        };
        let reply = self.conn.call(request).await;
        reply
            .map(|_| ())
            .map_err(|e| std::io::Error::other(e.to_string()))
    }

    /// Attaches a view to a session and feeds its events into the interface.
    async fn open_view(
        &mut self,
        app: &mut App,
        (session, alias): (&str, &str),
        (cols, rows): (u16, u16),
    ) {
        let Ok(id) = SessionId::parse(session) else {
            return;
        };
        if !app.sessions.contains_key(&id) {
            app.add_session(id.clone(), alias.to_owned(), cols, rows);
        }
        let Ok(conn) = ipc::connect(self.paths).await else {
            return;
        };
        let Ok(attached) = conn.attach(session, cols, rows).await else {
            return;
        };
        let (_, mut reader, writer) = attached.into_split();
        let events = self.events.clone();
        let from = id.clone();
        let reader = tokio::spawn(async move {
            loop {
                match reader.next_event().await {
                    Ok(event) => {
                        let last = matches!(event, AttachEvent::Ended { .. });
                        if events.send((from.clone(), Some(event))).await.is_err() || last {
                            return;
                        }
                    }
                    Err(_) => {
                        let _ = events.send((from, None)).await;
                        return;
                    }
                }
            }
        });
        self.views.insert(id, View { writer, reader });
    }

    /// Opens a view on each session at the size of its pane, so the snapshot it gets replays
    /// without gaps.
    async fn attach_all(&mut self, app: &mut App, sessions: &[SessionView]) {
        let (cols, rows) = terminal::size();
        let whole = Rect::new(0, 0, cols, rows);
        for session in sessions {
            let size = SessionId::parse(&session.id)
                .ok()
                .and_then(|id| app.view_size(&id, whole))
                .unwrap_or((cols, rows));
            self.open_view(app, (&session.id, &session.alias), size)
                .await;
        }
    }

    /// Leaves the open workspace without saving it and shows the one at `path`.
    async fn show(&mut self, app: &mut App, path: PathBuf) -> std::io::Result<()> {
        let (cols, rows) = terminal::size();
        let request = Request::OpenWorkspace { path, cols, rows };
        let Some(Response::Workspace {
            path,
            layout,
            sessions,
        }) = self.ask(app, request).await?
        else {
            return Ok(());
        };
        for (_, view) in self.views.drain() {
            view.reader.abort();
            // Waited for, so nothing of the old view arrives after the new one opens.
            let _ = view.reader.await;
        }
        app.switch(path, layout);
        self.attach_all(app, &sessions).await;
        self.refresh(app).await;
        // Makes it the most recent one, which a plain `weavr` opens (W-1).
        self.save(app).await
    }

    /// Brings the lists up to date: workspaces, sessions started or ended elsewhere (listed as
    /// background, so nothing running is out of sight) and the inbox.
    async fn refresh(&mut self, app: &mut App) {
        let mut counts: HashMap<String, usize> = HashMap::new();
        if let Ok(Response::Sessions { sessions }) = self.conn.call(Request::ListSessions).await {
            let here = weavr_session::workspace_key(&app.workspace);
            let mut running = Vec::new();
            for session in sessions {
                if session.state != SessionState::Running {
                    continue;
                }
                let key = weavr_session::workspace_key(&session.workspace);
                if key == here
                    && let Ok(id) = SessionId::parse(&session.id)
                {
                    running.push((id, session.alias));
                }
                *counts.entry(key).or_default() += 1;
            }
            app.sync_unattached(running);
        }
        let reply = self.conn.call(Request::ListWorkspaces).await;
        if let Ok(Response::Workspaces { workspaces }) = reply {
            app.set_workspaces(
                workspaces
                    .into_iter()
                    .map(|w| Workspace {
                        running: counts
                            .get(&weavr_session::workspace_key(&w.path))
                            .copied()
                            .unwrap_or(0),
                        path: w.path,
                        title: w.title,
                    })
                    .collect(),
            );
        }
        // Teammates' questions and drafts waiting for the owner.
        if let Ok(Response::Json { value }) = self.conn.call(Request::Inbox).await {
            app.inbox_waiting = value.as_array().map_or(0, |items| {
                items
                    .iter()
                    .filter(|i| matches!(i["status"].as_str(), Some("delivered" | "draft")))
                    .count()
            });
        }
    }

    async fn send(&mut self, session: &SessionId, bytes: &[u8]) {
        if let Some(view) = self.views.get_mut(session) {
            let _ = view.writer.send_input(bytes).await;
        }
    }

    /// Carries out the interface's effects; returns `true` when it should close.
    async fn apply(&mut self, app: &mut App, effects: Vec<Effect>) -> std::io::Result<bool> {
        for effect in effects {
            match effect {
                Effect::Input { session, bytes } => self.send(&session, &bytes).await,
                Effect::Resize {
                    session,
                    cols,
                    rows,
                } => {
                    if let Some(view) = self.views.get_mut(&session) {
                        let _ = view.writer.resize(cols, rows).await;
                    }
                }
                Effect::StartShell { pane } => {
                    let (cols, rows) = terminal::size();
                    let request = Request::StartSession {
                        alias: None,
                        program: None,
                        args: Vec::new(),
                        cwd: app.workspace.clone(),
                        cols,
                        rows,
                    };
                    if let Some(Response::Session { session }) = self.ask(app, request).await?
                        && let Ok(id) = SessionId::parse(&session.id)
                    {
                        app.assign(pane, id, session.alias.clone(), cols, rows);
                        self.open_view(app, (&session.id, &session.alias), (cols, rows))
                            .await;
                        self.save(app).await?;
                    }
                }
                Effect::Terminate { session } => {
                    let target = session.to_string();
                    self.ask(app, Request::Terminate { target }).await?;
                }
                Effect::RenameSession { session, alias } => {
                    let target = session.to_string();
                    let request = Request::Rename { target, alias };
                    if self.ask(app, request).await?.is_some() {
                        self.refresh(app).await;
                    }
                }
                Effect::SaveLayout => self.save(app).await?,
                Effect::Attach { session, alias } => {
                    let (cols, rows) = terminal::size();
                    let size = app
                        .view_size(&session, Rect::new(0, 0, cols, rows))
                        .unwrap_or((cols, rows));
                    self.open_view(app, (&session.to_string(), &alias), size)
                        .await;
                }
                Effect::OpenWorkspace { path } => {
                    self.save(app).await?;
                    self.show(app, path).await?;
                }
                Effect::OpenFolder { text } => {
                    let home = crate::agents::home();
                    match typed_folder(&text, &app.workspace, home.as_deref()) {
                        None => app.input_error(app.texts.get("tui.folder_missing")),
                        Some(path) => {
                            app.overlay = None;
                            if !app.is_open(&path) {
                                self.save(app).await?;
                                self.show(app, path).await?;
                            }
                        }
                    }
                }
                Effect::RenameWorkspace { path, title } => {
                    let open = app.is_open(&path);
                    let request = Request::RenameWorkspace {
                        path,
                        title: title.clone(),
                    };
                    if self.ask(app, request).await?.is_some() {
                        if open {
                            app.layout.title = (!title.is_empty()).then_some(title);
                        }
                        self.refresh(app).await;
                    }
                }
                Effect::ForgetWorkspace { path } => {
                    let open = app.is_open(&path);
                    if self
                        .ask(app, Request::ForgetWorkspace { path })
                        .await?
                        .is_none()
                    {
                        continue;
                    }
                    let next = app.workspaces().iter().find(|w| !app.is_open(&w.path));
                    match next.map(|w| w.path.clone()).filter(|_| open) {
                        Some(next) => self.show(app, next).await?,
                        None => self.refresh(app).await,
                    }
                }
                Effect::Paste { session } => {
                    let text = tokio::task::spawn_blocking(clipboard::paste).await;
                    if let Ok(Ok(text)) = text
                        && !text.is_empty()
                    {
                        let bytes = app.paste(&session, &text);
                        self.send(&session, &bytes).await;
                    }
                }
                Effect::Copy { text } => {
                    // Not awaited: starting the copier takes a moment, and the interface keeps
                    // drawing and reading clicks meanwhile. A failed copy only loses that copy.
                    drop(tokio::task::spawn_blocking(move || clipboard::copy(&text)));
                }
                Effect::Quit => return Ok(true),
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    #[test]
    fn a_service_too_old_for_a_request_is_named_as_the_reason() {
        let texts = Messages::for_language("en");
        let code = "invalid_request".to_owned();
        let said = refusal(&Response::Error { code }, &texts).unwrap();
        assert!(said.contains("weavr daemon stop"), "{said}");
        assert_eq!(refusal(&Response::Saved, &texts), None);
    }

    #[test]
    fn a_typed_folder_may_be_quoted_relative_or_under_home() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("bir iki");
        std::fs::create_dir_all(base.join("alt")).unwrap();
        let typed = |text: &str| typed_folder(text, &base, Some(dir.path()));
        assert_eq!(typed("alt"), Some(base.join("alt")));
        assert_eq!(typed("~/bir iki"), Some(base.clone()));
        assert_eq!(
            typed(&format!(" \"{}\" ", base.display())),
            Some(base.clone())
        );
        assert_eq!(typed("yok"), None);
        assert_eq!(typed(" "), None);
    }
}
