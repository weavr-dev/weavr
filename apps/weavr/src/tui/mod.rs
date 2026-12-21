//! The terminal interface of a workspace (§4, K-9): tabs, panes and a status bar.

pub mod app;
pub mod clipboard;
pub mod hits;
pub mod keys;
pub mod pane_widget;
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
use crate::ipc::{self, AttachEvent, AttachWriter, Connection, Request, Response};
use crate::messages::Messages;
use crate::paths::StatePaths;
use app::{App, Effect};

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

    let mut app = App::new(path.clone(), layout, lost);
    app.labels = hits::Labels::from_messages(m);
    let (events_tx, events) = mpsc::channel(1024);
    let mut writers = HashMap::new();
    // Each view attaches at its pane's size, so the snapshot it gets replays without gaps.
    let whole = Rect::new(0, 0, cols, rows);
    for session in &sessions {
        let size = SessionId::parse(&session.id)
            .ok()
            .and_then(|id| app.view_size(&id, whole))
            .unwrap_or((cols, rows));
        open_view(
            &mut app,
            paths,
            (&session.id, &session.alias),
            size,
            &events_tx,
            &mut writers,
        )
        .await;
    }
    // Sessions started in this folder from another terminal are shown under "Background"
    // (session-3 F-15), so nothing running here is out of sight.
    if let Some(running) = running_here(&mut conn, &path).await {
        app.sync_unattached(running);
    }
    let result = {
        let _raw = RawTerminal::enter().map_err(|e| unexpected(m, e))?;
        let _ = crossterm::execute!(std::io::stdout(), crossterm::terminal::EnterAlternateScreen);
        mouse(MOUSE_ON);
        let result = event_loop(
            &mut app,
            &mut conn,
            paths,
            m,
            events_tx,
            events,
            &mut writers,
        )
        .await;
        mouse(MOUSE_OFF);
        let _ = crossterm::execute!(std::io::stdout(), crossterm::terminal::LeaveAlternateScreen);
        result
    };
    let _ = conn
        .call(Request::SaveLayout {
            path: path.clone(),
            layout: app.layout.clone(),
        })
        .await;
    result.map_err(|e| unexpected(m, e))?;
    println!(
        "{}",
        m.fmt("tui.left", &[("path", &path.display().to_string())])
    );
    Ok(())
}

/// How often the interface asks the service which sessions run in its folder.
const BACKGROUND_REFRESH: Duration = Duration::from_secs(2);

/// Teammates' questions and drafts waiting for the owner.
async fn inbox_waiting(conn: &mut Connection) -> usize {
    match conn.call(Request::Inbox).await {
        Ok(Response::Json { value }) => value.as_array().map_or(0, |items| {
            items
                .iter()
                .filter(|i| matches!(i["status"].as_str(), Some("delivered" | "draft")))
                .count()
        }),
        _ => 0,
    }
}

/// Running sessions of the workspace at `path`, by id and name; `None` if the service did
/// not answer.
async fn running_here(conn: &mut Connection, path: &Path) -> Option<Vec<(SessionId, String)>> {
    let Ok(Response::Sessions { sessions }) = conn.call(Request::ListSessions).await else {
        return None;
    };
    let here = weavr_session::workspace_key(path);
    Some(
        sessions
            .into_iter()
            .filter(|s| {
                s.state == SessionState::Running
                    && weavr_session::workspace_key(&s.workspace) == here
            })
            .filter_map(|s| SessionId::parse(&s.id).ok().map(|id| (id, s.alias)))
            .collect(),
    )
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

/// Attaches a view to `session` and feeds its events into the interface.
async fn open_view(
    app: &mut App,
    paths: &StatePaths,
    session: (&str, &str),
    (cols, rows): (u16, u16),
    events: &Events,
    writers: &mut HashMap<SessionId, AttachWriter>,
) {
    let (session_id, alias) = session;
    let Ok(id) = SessionId::parse(session_id) else {
        return;
    };
    if !app.sessions.contains_key(&id) {
        app.add_session(id.clone(), alias.to_owned(), cols, rows);
    }
    let Ok(conn) = ipc::connect(paths).await else {
        return;
    };
    let Ok(attached) = conn.attach(session_id, cols, rows).await else {
        return;
    };
    let (_, mut reader, writer) = attached.into_split();
    writers.insert(id.clone(), writer);
    let events = events.clone();
    tokio::spawn(async move {
        loop {
            match reader.next_event().await {
                Ok(event) => {
                    let last = matches!(event, AttachEvent::Ended { .. });
                    if events.send((id.clone(), Some(event))).await.is_err() || last {
                        return;
                    }
                }
                Err(_) => {
                    let _ = events.send((id, None)).await;
                    return;
                }
            }
        }
    });
}

fn whole(terminal: &Terminal<CrosstermBackend<std::io::Stdout>>) -> Rect {
    terminal
        .size()
        .map(|s| Rect::new(0, 0, s.width, s.height))
        .unwrap_or_default()
}

#[allow(clippy::too_many_arguments)]
async fn event_loop(
    app: &mut App,
    conn: &mut Connection,
    paths: &StatePaths,
    m: &Messages,
    events_tx: Events,
    mut events: mpsc::Receiver<(SessionId, Option<AttachEvent>)>,
    writers: &mut HashMap<SessionId, AttachWriter>,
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
        if apply(app, conn, paths, fitted, &events_tx, writers).await? {
            return Ok(());
        }
        terminal.draw(|frame| view::render(app, frame, m))?;
        tokio::select! {
            event = events.recv() => match event {
                Some((id, Some(AttachEvent::Snapshot(bytes)))) => app.on_snapshot(&id, &bytes),
                Some((id, Some(AttachEvent::Output(bytes)))) => app.on_output(&id, &bytes),
                Some((id, Some(AttachEvent::Ended { exit_code }))) => app.on_ended(&id, exit_code),
                Some((id, None)) => app.on_ended(&id, None),
                None => return Ok(()),
            },
            pressed = keys.recv() => {
                let Some((at, bytes)) = pressed else { return Ok(()) };
                let effects = app.on_keys_at(&bytes, area, at);
                if apply(app, conn, paths, effects, &events_tx, writers).await? {
                    return Ok(());
                }
            }
            () = escape_due(app), if app.escape_due().is_some() => {
                let effects = app.on_idle(area);
                if apply(app, conn, paths, effects, &events_tx, writers).await? {
                    return Ok(());
                }
            }
            _ = refresh.tick() => {
                // Sessions started or ended elsewhere show up in the background list.
                let path = app.workspace.clone();
                if let Some(running) = running_here(conn, &path).await {
                    app.sync_unattached(running);
                }
                app.inbox_waiting = inbox_waiting(conn).await;
            }
            _ = tick.tick() => {}
        }
    }
}

/// Resolves when the waiting escape sequence is due (see `App::escape_due`).
async fn escape_due(app: &App) {
    if let Some(due) = app.escape_due() {
        tokio::time::sleep_until(tokio::time::Instant::from_std(due)).await;
    }
}

/// Carries out the interface's effects; returns `true` when it should close.
async fn apply(
    app: &mut App,
    conn: &mut Connection,
    paths: &StatePaths,
    effects: Vec<Effect>,
    events: &Events,
    writers: &mut HashMap<SessionId, AttachWriter>,
) -> std::io::Result<bool> {
    let io = |e: ipc::ConnectError| std::io::Error::other(e.to_string());
    for effect in effects {
        match effect {
            Effect::Input { session, bytes } => {
                if let Some(writer) = writers.get_mut(&session) {
                    let _ = writer.send_input(&bytes).await;
                }
            }
            Effect::Resize {
                session,
                cols,
                rows,
            } => {
                if let Some(writer) = writers.get_mut(&session) {
                    let _ = writer.resize(cols, rows).await;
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
                if let Response::Session { session } = conn.call(request).await.map_err(io)?
                    && let Ok(id) = SessionId::parse(&session.id)
                {
                    app.assign(pane, id, session.alias.clone(), cols, rows);
                    open_view(
                        app,
                        paths,
                        (&session.id, &session.alias),
                        (cols, rows),
                        events,
                        writers,
                    )
                    .await;
                    save(app, conn).await.map_err(io)?;
                }
            }
            Effect::Terminate { session } => {
                conn.call(Request::Terminate {
                    target: session.to_string(),
                })
                .await
                .map_err(io)?;
            }
            Effect::SaveLayout => save(app, conn).await.map_err(io)?,
            Effect::Attach { session, alias } => {
                let (cols, rows) = terminal::size();
                let size = app
                    .view_size(&session, Rect::new(0, 0, cols, rows))
                    .unwrap_or((cols, rows));
                let id = session.to_string();
                open_view(app, paths, (&id, &alias), size, events, writers).await;
            }
            Effect::Paste { session } => {
                let text = tokio::task::spawn_blocking(clipboard::paste).await;
                if let Ok(Ok(text)) = text
                    && !text.is_empty()
                {
                    let bytes = app.paste(&session, &text);
                    if let Some(writer) = writers.get_mut(&session) {
                        let _ = writer.send_input(&bytes).await;
                    }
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

async fn save(app: &App, conn: &mut Connection) -> Result<(), ipc::ConnectError> {
    let path: &Path = &app.workspace;
    conn.call(Request::SaveLayout {
        path: path.to_path_buf(),
        layout: app.layout.clone(),
    })
    .await
    .map(|_| ())
}
