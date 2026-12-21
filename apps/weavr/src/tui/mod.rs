//! The terminal interface of a workspace (§4, K-9): tabs, panes and a status bar.

pub mod app;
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
use weavr_session::{PaneNode, SessionId};

use crate::attach::terminal::{self, RawTerminal};
use crate::commands::{Outcome, interactive, unexpected};
use crate::ipc::{self, AttachEvent, AttachWriter, Connection, Request, Response, SessionView};
use crate::messages::Messages;
use crate::paths::StatePaths;
use app::{App, Effect};

/// How often the interface checks the terminal size (K-11).
const TICK: Duration = Duration::from_millis(250);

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
    let (events_tx, events) = mpsc::channel(1024);
    let mut writers = HashMap::new();
    for session in &sessions {
        open_view(
            &mut app,
            paths,
            session,
            (cols, rows),
            &events_tx,
            &mut writers,
        )
        .await;
    }
    let result = {
        let _raw = RawTerminal::enter().map_err(|e| unexpected(m, e))?;
        let _ = crossterm::execute!(std::io::stdout(), crossterm::terminal::EnterAlternateScreen);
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
    session: &SessionView,
    (cols, rows): (u16, u16),
    events: &Events,
    writers: &mut HashMap<SessionId, AttachWriter>,
) {
    let Ok(id) = SessionId::parse(&session.id) else {
        return;
    };
    if !app.sessions.contains_key(&id) {
        app.add_session(id.clone(), session.alias.clone(), cols, rows);
    }
    let Ok(conn) = ipc::connect(paths).await else {
        return;
    };
    let Ok(attached) = conn.attach(&session.id, cols, rows).await else {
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
    let (keys_tx, mut keys) = mpsc::channel::<Vec<u8>>(256);
    std::thread::spawn(move || {
        let mut stdin = std::io::stdin();
        let mut buf = [0u8; 1024];
        while let Ok(n) = stdin.read(&mut buf) {
            if n == 0 || keys_tx.blocking_send(buf[..n].to_vec()).is_err() {
                return;
            }
        }
    });
    let mut tick = tokio::time::interval(TICK);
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
                let Some(bytes) = pressed else { return Ok(()) };
                let effects = app.on_keys(&bytes, area);
                if apply(app, conn, paths, effects, &events_tx, writers).await? {
                    return Ok(());
                }
            }
            _ = tick.tick() => {}
        }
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
                    open_view(app, paths, &session, (cols, rows), events, writers).await;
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
