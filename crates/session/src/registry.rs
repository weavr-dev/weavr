//! The running service's sessions: start, find, rename, terminate, and their events (G-3).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::thread;
use std::time::Duration;

use tokio::sync::broadcast;

use crate::workspace_key;
use crate::{
    Alias, Clock, CommandSpec, Description, IdError, IdSource, LastScreen, Layout, ProcessStatus,
    PtyError, PtyProcess, SessionId, SessionInfo, SessionState, Store, StoreError, TermSize,
};

/// `session.started` and `session.ended` (spec §1.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEvent {
    Started(SessionId),
    Ended { id: SessionId, code: Option<i32> },
}

/// A session operation failed.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("no such session")]
    NotFound,
    #[error("the process did not stop")]
    StillRunning,
    #[error(transparent)]
    Id(#[from] IdError),
    #[error(transparent)]
    Pty(#[from] PtyError),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Sessions owned by one service instance. Cheap to clone; clones share the same sessions.
#[derive(Clone)]
pub struct SessionRegistry {
    inner: Arc<Inner>,
    /// Hears the id of each new process at once.
    mark: fn(u32) -> bool,
}

struct Inner {
    store: Store,
    ids: Arc<dyn IdSource>,
    clock: Arc<dyn Clock>,
    instance: String,
    sessions: Mutex<Vec<Entry>>,
    /// Held from reading a stored layout until its change is written.
    layouts: Mutex<()>,
    events: broadcast::Sender<SessionEvent>,
}

struct Entry {
    info: SessionInfo,
    /// What was started; not written down, as `info` is.
    spec: CommandSpec,
    /// Released when the process ends: its pseudo terminal and screen are no longer needed.
    process: Option<Arc<PtyProcess>>,
    /// Its owner ends it, so nothing of it is kept.
    closing: bool,
    /// Only here, never on the disk: a terminal's output may hold private things.
    last: Option<Arc<LastScreen>>,
}

/// So many ended sessions keep their last screen.
const LAST_SCREENS: usize = 32;

const EVENT_CHANNEL: usize = 256;
const TERMINATE_WAIT: Duration = Duration::from_secs(5);
const EXIT_POLL: Duration = Duration::from_secs(3600);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn command_text(spec: &CommandSpec) -> String {
    let program = spec.program.as_deref().unwrap_or("<default shell>");
    std::iter::once(program)
        .chain(spec.args.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ")
}

impl Inner {
    /// Records the end of a session once; later calls for the same session do nothing.
    fn record_exit(&self, id: &SessionId, code: Option<i32>) {
        let last = self.last_screen(id);
        let mut sessions = lock(&self.sessions);
        let Some(entry) = sessions.iter_mut().find(|e| &e.info.id == id) else {
            return;
        };
        if entry.info.state != SessionState::Running {
            return;
        }
        entry.last = last.filter(|_| !entry.closing).map(Arc::new);
        let now = self.clock.now_ms();
        entry.info.state = SessionState::Exited;
        entry.info.exit_code = code;
        entry.info.ended_at_ms = Some(now);
        entry.process = None;
        let kept = sessions.iter_mut().rev().filter(|e| e.last.is_some());
        let mut kept: Vec<&mut Entry> = kept.collect();
        kept.sort_by_key(|e| std::cmp::Reverse(e.info.ended_at_ms));
        for older in kept.into_iter().skip(LAST_SCREENS) {
            older.last = None;
        }
        // The in-memory record is the truth for this instance; a failed write only means a
        // later instance may report the session as lost instead of exited.
        let _ = self.store.mark_exited(id, code, now);
        let _ = self.events.send(SessionEvent::Ended {
            id: id.clone(),
            code,
        });
    }
}

impl Inner {
    /// Made without holding up the other sessions.
    fn last_screen(&self, id: &SessionId) -> Option<LastScreen> {
        let process = {
            let sessions = lock(&self.sessions);
            let entry = sessions.iter().find(|e| &e.info.id == id)?;
            entry.process.clone().filter(|_| !entry.closing)
        };
        process?.last_screen()
    }
}

impl SessionRegistry {
    pub fn new(
        store: Store,
        ids: Arc<dyn IdSource>,
        clock: Arc<dyn Clock>,
        instance: String,
    ) -> SessionRegistry {
        let (events, _) = broadcast::channel(EVENT_CHANNEL);
        SessionRegistry {
            inner: Arc::new(Inner {
                store,
                ids,
                clock,
                instance,
                sessions: Mutex::new(Vec::new()),
                layouts: Mutex::new(()),
                events,
            }),
            mark: |_| true,
        }
    }

    /// The same sessions, where `mark` marks each new process for the system as a session's.
    /// It is called as part of starting the process, before the session is written down or
    /// known to anyone. A process it answers `false` for is stopped and no session begins.
    #[must_use]
    pub fn marking(self, mark: fn(u32) -> bool) -> SessionRegistry {
        SessionRegistry { mark, ..self }
    }

    pub fn start(
        &self,
        alias: Option<Alias>,
        spec: CommandSpec,
        size: TermSize,
    ) -> Result<SessionInfo, SessionError> {
        let inner = &self.inner;
        let id = inner.ids.session_id()?;
        // What was said about this name in this folder still holds; only a name someone chose
        // says that it is the same terminal again.
        let description = match &alias {
            Some(alias) => inner.store.last_description(alias, &spec.cwd)?,
            None => None,
        };
        let alias = alias.unwrap_or_else(|| {
            let running = self.list();
            let running = running.iter().filter(|s| s.state == SessionState::Running);
            let taken = |name: &str| running.clone().any(|s| s.alias.as_str() == name);
            Alias::of_program(spec.program.as_deref()).free(taken)
        });
        let process = Arc::new(PtyProcess::spawn_marked(&spec, size, self.mark)?);
        let info = SessionInfo {
            id: id.clone(),
            alias,
            workspace: spec.cwd.clone(),
            state: SessionState::Running,
            started_at_ms: inner.clock.now_ms(),
            ended_at_ms: None,
            exit_code: None,
            description,
        };
        if let Err(e) = inner
            .store
            .insert(&info, &command_text(&spec), &inner.instance)
        {
            let _ = process.kill();
            return Err(e.into());
        }
        lock(&inner.sessions).push(Entry {
            info: info.clone(),
            spec,
            process: Some(Arc::clone(&process)),
            closing: false,
            last: None,
        });
        let _ = inner.events.send(SessionEvent::Started(id.clone()));

        let weak: Weak<Inner> = Arc::downgrade(inner);
        thread::Builder::new()
            .name("weavr-session-exit".into())
            .spawn(move || {
                loop {
                    if let Some(ProcessStatus::Exited { code }) = process.wait_exit(EXIT_POLL) {
                        if let Some(inner) = weak.upgrade() {
                            inner.record_exit(&id, code);
                        }
                        return;
                    }
                }
            })
            .map_err(|e| SessionError::Pty(PtyError::Spawn(e.to_string())))?;
        Ok(info)
    }

    /// Running sessions and the ones that ended during this instance, oldest first.
    pub fn list(&self) -> Vec<SessionInfo> {
        lock(&self.inner.sessions)
            .iter()
            .map(|e| e.info.clone())
            .collect()
    }

    pub fn find(&self, id: &SessionId) -> Option<SessionInfo> {
        lock(&self.inner.sessions)
            .iter()
            .find(|e| &e.info.id == id)
            .map(|e| e.info.clone())
    }

    pub fn rename(&self, id: &SessionId, alias: Alias) -> Result<SessionInfo, SessionError> {
        let mut sessions = lock(&self.inner.sessions);
        let entry = sessions
            .iter_mut()
            .find(|e| &e.info.id == id)
            .ok_or(SessionError::NotFound)?;
        self.inner.store.set_alias(id, &alias)?;
        entry.info.alias = alias;
        Ok(entry.info.clone())
    }

    /// Says what a session looks after; `None` takes that back.
    pub fn describe(
        &self,
        id: &SessionId,
        description: Option<Description>,
    ) -> Result<SessionInfo, SessionError> {
        let mut sessions = lock(&self.inner.sessions);
        let entry = sessions
            .iter_mut()
            .find(|e| &e.info.id == id)
            .ok_or(SessionError::NotFound)?;
        self.inner.store.set_description(id, description.as_ref())?;
        entry.info.description = description;
        Ok(entry.info.clone())
    }

    /// Stops the process and waits up to five seconds for it to end. Its last screen is not
    /// kept: who ends it has seen it.
    pub fn terminate(&self, id: &SessionId) -> Result<SessionInfo, SessionError> {
        let process = self.process(id).ok_or(SessionError::NotFound)?;
        self.set_closing(id, true);
        if let Err(e) = process.kill() {
            self.set_closing(id, false);
            return Err(e.into());
        }
        match process.wait_exit(TERMINATE_WAIT) {
            Some(ProcessStatus::Exited { code }) => {
                self.inner.record_exit(id, code);
                self.find(id).ok_or(SessionError::NotFound)
            }
            _ => {
                self.set_closing(id, false);
                Err(SessionError::StillRunning)
            }
        }
    }

    fn set_closing(&self, id: &SessionId, closing: bool) {
        let mut sessions = lock(&self.inner.sessions);
        if let Some(entry) = sessions.iter_mut().find(|e| &e.info.id == id) {
            entry.closing = closing;
        }
    }

    /// The session that `query` names among those that ended and whose last screen is kept: by
    /// its id, or the last one with that alias.
    pub fn ended(&self, query: &str) -> Option<(SessionInfo, Arc<LastScreen>)> {
        let sessions = lock(&self.inner.sessions);
        let kept = || sessions.iter().filter(|e| e.last.is_some());
        let named = || kept().filter(|e| e.info.alias.as_str() == query);
        let found = kept().find(|e| e.info.id.as_str() == query);
        let found = found.or_else(|| named().max_by_key(|e| e.info.ended_at_ms))?;
        Some((found.info.clone(), Arc::clone(found.last.as_ref()?)))
    }

    /// Running sessions; with `ended` also those whose last screen is kept.
    pub fn shown(&self, ended: bool) -> Vec<SessionInfo> {
        let sessions = lock(&self.inner.sessions);
        let shown =
            |e: &&Entry| e.info.state == SessionState::Running || (ended && e.last.is_some());
        let shown = sessions.iter().filter(shown);
        shown.map(|e| e.info.clone()).collect()
    }

    pub fn process(&self, id: &SessionId) -> Option<Arc<PtyProcess>> {
        lock(&self.inner.sessions)
            .iter()
            .find(|e| &e.info.id == id)
            .and_then(|e| e.process.clone())
    }

    /// What was started in a session.
    pub fn spec(&self, id: &SessionId) -> Option<CommandSpec> {
        let sessions = lock(&self.inner.sessions);
        let entry = sessions.iter().find(|e| &e.info.id == id)?;
        Some(entry.spec.clone())
    }

    pub fn events(&self) -> broadcast::Receiver<SessionEvent> {
        self.inner.events.subscribe()
    }

    /// Marks sessions left running by earlier service instances as lost (§3.1 item 4).
    pub fn mark_lost_from_previous_instances(&self) -> Result<Vec<SessionInfo>, SessionError> {
        Ok(self.inner.store.mark_lost_except(&self.inner.instance)?)
    }

    /// Lost sessions not yet reported to the user; each is returned once.
    pub fn take_unreported_lost(&self) -> Result<Vec<SessionInfo>, SessionError> {
        Ok(self.inner.store.take_unreported_lost()?)
    }

    /// Opens the workspace of `path` (`Workspaces.open`): the stored layout with panes of
    /// sessions that no longer run emptied (D-5), or a new layout: with the default shell in
    /// the size of `shell`, or empty. With `ended`, panes also keep sessions whose last screen
    /// is there.
    pub fn open_workspace(
        &self,
        path: &Path,
        shell: Option<TermSize>,
        ended: bool,
    ) -> Result<(PathBuf, Layout), SessionError> {
        let _alone = lock(&self.inner.layouts);
        let key = workspace_key(path);
        let store = &self.inner.store;
        if let Some((stored_path, mut layout)) = store.load_layout(&key)? {
            let shown = self.shown(ended).into_iter().map(|s| s.id);
            layout.clear_sessions_not_in(&shown.collect::<Vec<_>>());
            store.save_layout(&key, &stored_path, &layout, self.inner.clock.now_ms())?;
            return Ok((stored_path, layout));
        }
        let first = match shell {
            Some(size) => {
                let spec = CommandSpec {
                    program: None,
                    args: Vec::new(),
                    cwd: path.to_path_buf(),
                };
                Some(self.start(None, spec, size)?.id)
            }
            None if path.is_dir() => None,
            None => return Err(PtyError::NoFolder.into()),
        };
        let layout = Layout::new(first);
        store.save_layout(&key, path, &layout, self.inner.clock.now_ms())?;
        Ok((path.to_path_buf(), layout))
    }

    /// Stores the layout of the workspace of `path`. With a `revision` only if that is the
    /// stored one: `false` when it is not, or nothing is stored.
    pub fn save_layout(
        &self,
        path: &Path,
        layout: &Layout,
        revision: Option<u64>,
    ) -> Result<bool, SessionError> {
        let _alone = lock(&self.inner.layouts);
        let store = &self.inner.store;
        let key = workspace_key(path);
        if let Some(expected) = revision {
            let stored = store.load_layout(&key)?;
            if stored.is_none_or(|(_, layout)| crate::revision(&layout) != expected) {
                return Ok(false);
            }
        }
        store.save_layout(&key, path, layout, self.inner.clock.now_ms())?;
        Ok(true)
    }

    /// Names a stored workspace; an empty `title` returns it to its folder's name. `false` if
    /// it is not stored.
    pub fn rename_workspace(&self, path: &Path, title: &str) -> Result<bool, SessionError> {
        let _alone = lock(&self.inner.layouts);
        let store = &self.inner.store;
        let key = workspace_key(path);
        let Some((stored_path, mut layout)) = store.load_layout(&key)? else {
            return Ok(false);
        };
        let title = title.trim();
        layout.title = (!title.is_empty()).then(|| title.to_owned());
        store.save_layout(&key, &stored_path, &layout, self.inner.clock.now_ms())?;
        Ok(true)
    }

    /// Takes a workspace off the list and returns how many sessions still run in its folder;
    /// with any running it stays, so none is left out of sight.
    pub fn forget_workspace(&self, path: &Path) -> Result<usize, SessionError> {
        let _alone = lock(&self.inner.layouts);
        let key = workspace_key(path);
        let running = self
            .list()
            .iter()
            .filter(|s| s.state == SessionState::Running && workspace_key(&s.workspace) == key)
            .count();
        if running == 0 {
            self.inner.store.delete_workspace(&key)?;
            for entry in lock(&self.inner.sessions).iter_mut() {
                if workspace_key(&entry.info.workspace) == key {
                    entry.last = None;
                }
            }
        }
        Ok(running)
    }

    /// Stored workspaces and when each last changed, most recent first.
    pub fn workspaces(&self) -> Result<Vec<(PathBuf, i64)>, SessionError> {
        Ok(self.inner.store.list_workspaces()?)
    }

    /// The stored layout of the workspace of `path`, unchanged.
    pub fn layout_of(&self, path: &Path) -> Result<Option<Layout>, SessionError> {
        Ok(self
            .inner
            .store
            .load_layout(&workspace_key(path))?
            .map(|(_, layout)| layout))
    }
}
