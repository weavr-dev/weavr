//! The local service: owns the sessions and answers surfaces over local IPC (D-1, §3.1).

use std::fs::{File, OpenOptions, TryLockError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Context;
use tokio::sync::Notify;
use weavr_session::{
    Alias, CommandSpec, IdSource, RandomIds, Resolution, SessionError, SessionInfo,
    SessionRegistry, SessionState, Store, SystemClock, TermSize, resolve,
};
use weavr_session::{Layout, PaneNode, SessionId};

use crate::ipc::{self, Caller, Handler, Request, Response, SessionView, WorkspaceView};
use crate::paths::StatePaths;

/// Runs the service until `weavr daemon stop`. Returns at once if another instance holds the lock (K-2).
pub fn run(paths: &StatePaths) -> anyhow::Result<()> {
    paths
        .ensure_root()
        .context("creating the state directory")?;
    init_logging(paths)?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&paths.lock)
        .context("opening the lock file")?;
    // A client may hold the lock for a moment to check whether a service runs (K-2).
    let started = std::time::Instant::now();
    loop {
        match lock.try_lock() {
            Ok(()) => break,
            // Another service already won the start (its file names another process): leave.
            Err(TryLockError::WouldBlock) if another_service_published(paths) => {
                tracing::info!("another instance holds the lock; exiting");
                return Ok(());
            }
            Err(TryLockError::WouldBlock) if started.elapsed() < LOCK_WAIT => {
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Err(TryLockError::WouldBlock) => {
                tracing::info!("another instance holds the lock; exiting");
                return Ok(());
            }
            Err(TryLockError::Error(e)) => return Err(e).context("locking the state directory"),
        }
    }
    // A file left by a crashed instance names a pipe nobody owns any more.
    let _ = std::fs::remove_file(&paths.daemon_file);
    let result = serve_locked(paths);
    if let Err(e) = &result {
        tracing::error!(error = %e, "local service failed");
    }
    // The lock is released when the process exits, so "lock free" means "service gone" (I6).
    std::mem::forget(lock);
    result
}

fn serve_locked(paths: &StatePaths) -> anyhow::Result<()> {
    let instance = RandomIds.hex128().context("creating an instance id")?;
    let store = Store::open(&paths.db).context("opening the session database")?;
    let registry = SessionRegistry::new(
        store,
        Arc::new(RandomIds),
        Arc::new(SystemClock),
        instance.clone(),
    );
    let lost = registry.mark_lost_from_previous_instances()?;
    tracing::info!(
        count = lost.len(),
        "sessions of earlier instances marked lost"
    );

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let (listener, daemon) =
            ipc::bind(paths, &instance).context("opening the local endpoint")?;
        tracing::info!(pid = daemon.pid, version = %daemon.daemon_version, "local service started");
        let shutdown = Arc::new(Notify::new());
        let runtime = tokio::runtime::Handle::current();
        let link = Arc::new(crate::link::Link::start(paths.clone(), runtime.clone()));
        let conversations = Arc::new(crate::conversation::Conversations::new(
            paths.clone(),
            runtime.clone(),
            Arc::clone(&link),
        ));
        let handler = Arc::new(DaemonHandler {
            registry,
            shutdown: Arc::clone(&shutdown),
            link: Arc::clone(&link),
            conversations,
            paths: paths.clone(),
            runtime,
        });
        link.begin(Arc::new(Hooks {
            handler: Arc::downgrade(&handler),
        }));
        ipc::serve(listener, daemon, handler, shutdown)
            .await
            .context("serving the local endpoint")
    })?;
    let _ = std::fs::remove_file(&paths.daemon_file);
    tracing::info!("local service stopped");
    Ok(())
}

fn init_logging(paths: &StatePaths) -> anyhow::Result<()> {
    let file: File = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&paths.log)
        .context("opening the log")?;
    // Content (input, output, paths of user files) is never logged (WR-RS-13).
    let _ = tracing_subscriber::fmt()
        .with_writer(Mutex::new(file))
        .with_ansi(false)
        .with_target(false)
        .try_init();
    Ok(())
}

fn collect_sessions(node: &PaneNode, out: &mut Vec<SessionId>) {
    match node {
        PaneNode::Leaf { session, .. } => out.extend(session.iter().cloned()),
        PaneNode::Split { first, second, .. } => {
            collect_sessions(first, out);
            collect_sessions(second, out);
        }
    }
}

/// Whether `daemon.json` names a live-looking service other than this process. A client
/// checking the lock never writes that file, so waiting continues only in that case.
fn another_service_published(paths: &StatePaths) -> bool {
    std::fs::read(&paths.daemon_file)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<ipc::DaemonFile>(&bytes).ok())
        .is_some_and(|file| file.pid != std::process::id())
}

struct DaemonHandler {
    registry: SessionRegistry,
    shutdown: Arc<Notify>,
    /// The relay link; only active while this computer is logged in (WR-ARC-03).
    link: Arc<crate::link::Link>,
    conversations: Arc<crate::conversation::Conversations>,
    paths: StatePaths,
    /// For relay calls made from request handlers (they run on blocking threads).
    runtime: tokio::runtime::Handle,
}

/// How long a starting service waits for a client that is checking the lock.
const LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// Lets the reply to `StopDaemon` reach the client before the endpoint closes.
const STOP_GRACE: Duration = Duration::from_millis(200);

fn views(sessions: &[SessionInfo]) -> Vec<SessionView> {
    sessions.iter().map(SessionView::from).collect()
}

/// Views of running sessions with their process ids.
fn views_with_pids(registry: &SessionRegistry, sessions: &[SessionInfo]) -> Vec<SessionView> {
    sessions
        .iter()
        .map(|info| {
            let mut view = SessionView::from(info);
            view.pid = registry.process(&info.id).and_then(|p| p.pid());
            view
        })
        .collect()
}

fn session_reply(result: Result<SessionInfo, SessionError>, failure: &str) -> Response {
    match result {
        Ok(info) => Response::Session {
            session: SessionView::from(&info),
        },
        Err(SessionError::NotFound) => Response::NotFound,
        Err(e) => {
            tracing::warn!(code = failure, error = %e, "session operation failed");
            Response::Error {
                code: format!("{failure}: {e}"),
            }
        }
    }
}

impl DaemonHandler {
    /// Running sessions shown in `layout`'s panes.
    fn sessions_in(&self, layout: &Layout) -> Vec<SessionView> {
        let mut ids = Vec::new();
        for tab in &layout.tabs {
            collect_sessions(&tab.root, &mut ids);
        }
        self.registry
            .list()
            .iter()
            .filter(|s| s.state == SessionState::Running && ids.contains(&s.id))
            .map(SessionView::from)
            .collect()
    }

    /// A-1: the stage of each running session whose program has a template.
    fn agent_stages(&self) -> Response {
        let Ok(table) = crate::platform::processes() else {
            return Response::Error {
                code: "processes_unreadable".into(),
            };
        };
        let templates = weavr_adapter::Templates::load(Some(&self.paths.agents_dir()));
        let stages: Vec<serde_json::Value> = self
            .registry
            .list()
            .iter()
            .filter(|s| s.state == SessionState::Running)
            .filter_map(|s| {
                let process = self.registry.process(&s.id)?;
                let known = |name: &str| templates.of_program(name);
                let (template, _) = weavr_adapter::find_program(&table, process.pid()?, known)?;
                Some(serde_json::json!({
                    "session_id": s.id.to_string(),
                    "workspace": SessionView::from(s).workspace,
                    "agent": template.id,
                    "stage": template.stage(&process.screen_rows().join("\n")),
                }))
            })
            .collect();
        Response::Json {
            value: stages.into(),
        }
    }

    fn target(&self, target: &str) -> Result<SessionInfo, Response> {
        let sessions = self.registry.list();
        match resolve(&sessions, target) {
            Resolution::Found(info) => Ok(info.clone()),
            Resolution::Ambiguous(found) => Err(Response::Ambiguous {
                candidates: found.into_iter().map(SessionView::from).collect(),
            }),
            Resolution::NotFound => Err(Response::NotFound),
        }
    }
}

/// What the relay link hands the service.
struct Hooks {
    handler: std::sync::Weak<DaemonHandler>,
}

impl crate::link::LinkHooks for Hooks {
    fn envelope(&self, envelope: weavr_protocol::Envelope) {
        if let Some(h) = self.handler.upgrade() {
            let running = h.running_views();
            h.conversations.on_envelope(envelope, &running);
        }
    }

    fn linked(&self) {
        let Some(h) = self.handler.upgrade() else {
            return;
        };
        h.conversations.retry_ready();
        let paths = h.paths.clone();
        let link = Arc::clone(&h.link);
        let running = h.running_views();
        h.runtime
            .spawn(async move { publish_directory(&paths, &link, running).await });
    }
}

/// R-7: the shared sessions this device runs (those with a grant it made), with their agent's
/// provider and state; and the shared ones that ended, whose grants are then void.
async fn publish_directory(
    paths: &StatePaths,
    link: &crate::link::Link,
    running: Vec<SessionView>,
) {
    let copy = crate::grants::local_copy(paths);
    let shared: Vec<String> = copy
        .iter()
        .filter_map(|g| g["session_id"].as_str().map(str::to_owned))
        .collect();
    let agents = match ipc::connect(paths).await {
        Ok(mut conn) => crate::agents::list(&mut conn).await.unwrap_or_default(),
        Err(_) => Vec::new(),
    };
    let sessions: Vec<weavr_protocol::PublishedSession> = running
        .iter()
        .filter(|s| shared.contains(&s.id))
        .map(|s| {
            let agent = agents.iter().find(|a| a.session.id == s.id);
            weavr_protocol::PublishedSession {
                session_id: s.id.clone(),
                alias: s.alias.clone(),
                provider: agent.and_then(|a| {
                    serde_json::to_value(a.provider)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_owned))
                }),
                state: agent
                    .and_then(|a| {
                        serde_json::to_value(a.state)
                            .ok()
                            .and_then(|v| v.as_str().map(str::to_owned))
                    })
                    .unwrap_or_else(|| "unknown".into()),
                workspace_id: None,
            }
        })
        .collect();
    let mut ended: Vec<String> = shared
        .into_iter()
        .filter(|id| !running.iter().any(|s| s.id == *id))
        .collect();
    ended.sort();
    ended.dedup();
    let body = weavr_protocol::SessionsBody {
        sessions,
        ended: ended.clone(),
    };
    let envelope = weavr_protocol::Envelope {
        version: weavr_protocol::VERSION,
        kind: weavr_protocol::Kind::Sessions,
        message_id: format!("msg_dir_{}", std::process::id()),
        conversation_id: None,
        request_id: None,
        grant_id: None,
        in_reply_to: None,
        team_id: None,
        sender_device_id: None,
        sender_account_id: None,
        target_session_id: None,
        sent_at: crate::output::iso8601_utc(crate::conversation::now_ms()),
        body: serde_json::to_value(body).unwrap_or_default(),
    };
    if link.send(&envelope) {
        crate::grants::forget_sessions(paths, &ended);
    }
}

impl DaemonHandler {
    /// Running sessions as surfaces see them.
    fn running_views(&self) -> Vec<SessionView> {
        self.registry
            .list()
            .iter()
            .filter(|s| s.state == SessionState::Running)
            .map(SessionView::from)
            .collect()
    }

    /// Process ids of the sessions this service runs.
    fn session_pids(&self) -> Vec<u32> {
        self.registry
            .list()
            .iter()
            .filter(|s| s.state == SessionState::Running)
            .filter_map(|s| self.registry.process(&s.id).and_then(|p| p.pid()))
            .collect()
    }

    /// Requests only a person may make (OQ-19): grants now, gates later.
    fn person_request(&self, request: Request) -> Response {
        match request {
            Request::Grant {
                grantee,
                target,
                capabilities,
                duration_secs,
                team,
            } => {
                let info = match self.target(&target) {
                    Ok(info) if info.state == SessionState::Running => info,
                    Ok(_) => return Response::NotFound,
                    Err(reply) => return reply,
                };
                let (id, alias) = (info.id.to_string(), info.alias.to_string());
                crate::grants::create(
                    &self.paths,
                    &self.runtime,
                    &crate::grants::NewGrant {
                        grantee: &grantee,
                        session_id: &id,
                        session_alias: &alias,
                        capabilities: &capabilities,
                        duration_secs,
                        team: team.as_deref(),
                    },
                )
            }
            Request::Revoke {
                grant_id,
                capability,
            } => {
                crate::grants::revoke(&self.paths, &self.runtime, &grant_id, capability.as_deref())
            }
            Request::RevokeSession { target } => {
                // A session that already ended can still have its grants taken back by id.
                let id = match self.target(&target) {
                    Ok(info) => info.id.to_string(),
                    Err(_) if target.starts_with("ses_") => target,
                    Err(reply) => return reply,
                };
                crate::grants::revoke_session(&self.paths, &self.runtime, &id)
            }
            Request::PersonCheck => Response::Json {
                value: serde_json::Value::Null,
            },
            Request::InboxAccept { request_id } => self.conversations.accept(&request_id),
            Request::InboxDecline { request_id } => self.conversations.decline(&request_id, false),
            Request::InboxDiscard { request_id } => self.conversations.decline(&request_id, true),
            Request::InboxRelease { request_id, text } => {
                self.conversations.release(&request_id, text)
            }
            other => self.handle(other),
        }
    }
}

impl Handler for DaemonHandler {
    fn handle_from(&self, request: Request, caller: Caller) -> Response {
        match request {
            Request::Grant { .. }
            | Request::Revoke { .. }
            | Request::RevokeSession { .. }
            | Request::PersonCheck
            | Request::InboxAccept { .. }
            | Request::InboxDecline { .. }
            | Request::InboxRelease { .. }
            | Request::InboxDiscard { .. } => {
                if let Err(code) = crate::grants::person_check(caller, &self.session_pids()) {
                    tracing::warn!(code, "grant change refused: not from a person");
                    return Response::Error { code: code.into() };
                }
                self.person_request(request)
            }
            other => self.handle(other),
        }
    }

    fn lost_sessions(&self) -> Vec<SessionView> {
        self.registry
            .take_unreported_lost()
            .map(|lost| views(&lost))
            .unwrap_or_default()
    }

    fn attach_target(
        &self,
        target: &str,
    ) -> Result<(SessionView, Arc<weavr_session::PtyProcess>), Response> {
        let info = self.target(target)?;
        let process = self.registry.process(&info.id).ok_or(Response::NotFound)?;
        Ok((SessionView::from(&info), process))
    }

    fn handle(&self, request: Request) -> Response {
        match request {
            Request::LinkStatus => Response::Link {
                state: self.link.state(),
            },
            Request::ReloadAccount => {
                self.link.reload();
                Response::Link {
                    state: self.link.state(),
                }
            }
            Request::Shutdown { .. } => Response::Error {
                code: "not_first_message".into(),
            },
            // Only reached through `handle_from`, which checks the caller first.
            Request::Grant { .. }
            | Request::Revoke { .. }
            | Request::RevokeSession { .. }
            | Request::PersonCheck
            | Request::InboxAccept { .. }
            | Request::InboxDecline { .. }
            | Request::InboxRelease { .. }
            | Request::InboxDiscard { .. } => Response::Error {
                code: "caller_unverified".into(),
            },
            Request::AskRemote {
                owner,
                alias,
                session_id,
                text,
            } => self.conversations.ask(&owner, &alias, &session_id, &text),
            Request::Conversation { request_id } => self.conversations.show_sent(&request_id),
            Request::AgentStages => self.agent_stages(),
            Request::OpenQuestions => self.conversations.open_questions(),
            Request::Conversations => self.conversations.list_sent(),
            Request::CancelRequest { request_id } => self.conversations.cancel(&request_id),
            Request::Inbox => self.conversations.list_inbox(),
            Request::InboxShow { request_id } => self.conversations.show_incoming(&request_id),
            Request::Hello { .. } => Response::Error {
                code: "already_connected".into(),
            },
            // The IPC layer turns an attach into a stream; a resize only means something there.
            Request::Attach { .. } | Request::Resize { .. } => Response::Error {
                code: "not_attached".into(),
            },
            Request::ListSessions => Response::Sessions {
                sessions: views_with_pids(&self.registry, &self.registry.list()),
            },
            Request::Resolve { target } => match self.target(&target) {
                Ok(info) => Response::Session {
                    session: SessionView::from(&info),
                },
                Err(reply) => reply,
            },
            Request::StartSession {
                alias,
                program,
                args,
                cwd,
                cols,
                rows,
            } => {
                let alias = match alias.as_deref().map(Alias::new).transpose() {
                    Ok(alias) => alias,
                    Err(_) => {
                        return Response::Error {
                            code: "invalid_alias".into(),
                        };
                    }
                };
                let spec = CommandSpec { program, args, cwd };
                let started = self.registry.start(alias, spec, TermSize { cols, rows });
                if let Ok(info) = &started {
                    // Everything the session ever starts stays marked as coming from a session,
                    // even if its parent exits (review I-1, OQ-19). A session that cannot be
                    // marked does not run: unmarked, it could pass the gates (fails closed).
                    let marked = self
                        .registry
                        .process(&info.id)
                        .and_then(|p| p.pid())
                        .is_some_and(crate::platform::mark_session_process);
                    if !marked {
                        tracing::warn!("a new session could not be marked; it is stopped");
                        let _ = self.registry.terminate(&info.id);
                        return Response::Error {
                            code: "start_failed: the session could not be isolated".into(),
                        };
                    }
                }
                session_reply(started, "start_failed")
            }
            Request::Terminate { target } => match self.target(&target) {
                Ok(info) => session_reply(self.registry.terminate(&info.id), "terminate_failed"),
                Err(reply) => reply,
            },
            Request::Rename { target, alias } => {
                let Ok(alias) = Alias::new(&alias) else {
                    return Response::Error {
                        code: "invalid_alias".into(),
                    };
                };
                match self.target(&target) {
                    Ok(info) => {
                        session_reply(self.registry.rename(&info.id, alias), "rename_failed")
                    }
                    Err(reply) => reply,
                }
            }
            Request::OpenWorkspace { path, cols, rows } => {
                match self.registry.open_workspace(&path, TermSize { cols, rows }) {
                    Ok((path, layout)) => {
                        let sessions = self.sessions_in(&layout);
                        Response::Workspace {
                            path,
                            layout,
                            sessions,
                        }
                    }
                    Err(e) => Response::Error {
                        code: format!("open_workspace_failed: {e}"),
                    },
                }
            }
            Request::ListWorkspaces => match self.registry.workspaces() {
                Ok(list) => Response::Workspaces {
                    workspaces: list
                        .into_iter()
                        .map(|(path, updated_at_ms)| {
                            let layout = self.registry.layout_of(&path).ok().flatten();
                            let tabs = layout.as_ref().map_or(0, |l| l.tabs.len());
                            let sessions_running =
                                layout.as_ref().map_or(0, |l| self.sessions_in(l).len());
                            WorkspaceView {
                                path,
                                title: layout.and_then(|l| l.title),
                                tabs,
                                sessions_running,
                                updated_at_ms,
                            }
                        })
                        .collect(),
                },
                Err(e) => Response::Error {
                    code: format!("list_workspaces_failed: {e}"),
                },
            },
            Request::RenameWorkspace { path, title } => {
                match self.registry.rename_workspace(&path, &title) {
                    Ok(true) => Response::Saved,
                    Ok(false) => Response::NotFound,
                    Err(e) => Response::Error {
                        code: format!("rename_workspace_failed: {e}"),
                    },
                }
            }
            Request::ForgetWorkspace { path } => match self.registry.forget_workspace(&path) {
                Ok(0) => Response::Saved,
                Ok(_) => Response::Error {
                    code: "workspace_in_use".into(),
                },
                Err(e) => Response::Error {
                    code: format!("forget_workspace_failed: {e}"),
                },
            },
            Request::SaveLayout { path, layout } => match self.registry.save_layout(&path, &layout)
            {
                Ok(()) => Response::Saved,
                Err(e) => Response::Error {
                    code: format!("save_layout_failed: {e}"),
                },
            },
            Request::StopDaemon => {
                for session in self
                    .registry
                    .list()
                    .into_iter()
                    .filter(|s| s.state == SessionState::Running)
                {
                    let _ = self.registry.terminate(&session.id);
                }
                let shutdown = Arc::clone(&self.shutdown);
                std::thread::spawn(move || {
                    std::thread::sleep(STOP_GRACE);
                    shutdown.notify_one();
                });
                Response::Stopped
            }
        }
    }
}
