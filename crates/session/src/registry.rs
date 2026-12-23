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
    /// Whether the pane of what was started here stays after the service that ran it is gone.
    keep: fn(&CommandSpec) -> bool,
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
    /// What was started.
    spec: CommandSpec,
    /// Released when the process ends: its pseudo terminal and screen are no longer needed.
    process: Option<Arc<PtyProcess>>,
    /// Its owner ends it, so nothing of it is kept.
    closing: bool,
    /// The service ends it because it stops itself: the exit code says nothing.
    stopping: bool,
    /// Only here, never on the disk: a terminal's output may hold private things.
    last: Option<Arc<LastScreen>>,
    /// A layout has had it: whoever closed its pane does not want it back.
    placed: bool,
}

/// So many ended sessions keep their last screen.
const LAST_SCREENS: usize = 32;

/// So many sessions are looked through for what was started in a folder.
const MOST_COMMANDS: u32 = 1000;

const EVENT_CHANNEL: usize = 256;
const TERMINATE_WAIT: Duration = Duration::from_secs(5);
const EXIT_POLL: Duration = Duration::from_secs(3600);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What was started, as it is written down: the program and its arguments as a JSON list, with
/// `null` for the default shell.
fn command_text(spec: &CommandSpec) -> String {
    let args = spec.args.iter().map(|arg| Some(arg.as_str()));
    let words: Vec<Option<&str>> = std::iter::once(spec.program.as_deref())
        .chain(args)
        .collect();
    serde_json::to_string(&words).unwrap_or_default()
}

/// The other way around; `None` for a text of an earlier version, whose words cannot be told
/// apart, and when it was forgotten.
fn read_command(text: &str, cwd: PathBuf) -> Option<CommandSpec> {
    let mut words = serde_json::from_str::<Vec<Option<String>>>(text)
        .ok()?
        .into_iter();
    Some(CommandSpec {
        program: words.next()?,
        args: words.collect::<Option<_>>()?,
        cwd,
    })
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
        let code = code.filter(|_| !entry.stopping);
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
            keep: |_| false,
        }
    }

    /// The same sessions, where `mark` marks each new process for the system as a session's.
    /// It is called as part of starting the process, before the session is written down or
    /// known to anyone. A process it answers `false` for is stopped and no session begins.
    #[must_use]
    pub fn marking(self, mark: fn(u32) -> bool) -> SessionRegistry {
        SessionRegistry { mark, ..self }
    }

    /// The same sessions, where a pane also keeps one that ended with an earlier service, or
    /// without a last screen, if `keep` says so of what was started in it.
    #[must_use]
    pub fn keeping(self, keep: fn(&CommandSpec) -> bool) -> SessionRegistry {
        SessionRegistry { keep, ..self }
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
            stopping: false,
            last: None,
            placed: false,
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

    /// Stops the process and waits up to five seconds for it to end. Neither its last screen
    /// nor what was started is kept: who ends it has seen it and is done with it.
    pub fn terminate(&self, id: &SessionId) -> Result<SessionInfo, SessionError> {
        let ended = self.end(id)?;
        self.inner.store.forget_command(id)?;
        Ok(ended)
    }

    /// The same because the service stops: its owner did not mean this session.
    pub fn stop(&self, id: &SessionId) -> Result<SessionInfo, SessionError> {
        let mut sessions = lock(&self.inner.sessions);
        if let Some(entry) = sessions.iter_mut().find(|e| &e.info.id == id) {
            entry.stopping = true;
        }
        drop(sessions);
        self.end(id)
    }

    fn end(&self, id: &SessionId) -> Result<SessionInfo, SessionError> {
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

    /// The sessions that ended before any layout had them, and whose last screen is kept.
    pub fn unplaced(&self) -> Vec<SessionId> {
        let sessions = lock(&self.inner.sessions);
        let unseen = sessions.iter().filter(|e| e.last.is_some() && !e.placed);
        unseen.map(|e| e.info.id.clone()).collect()
    }

    /// Writes a layout down; the sessions in it have their place.
    fn store_layout(&self, key: &str, path: &Path, layout: &Layout) -> Result<(), StoreError> {
        let now = self.inner.clock.now_ms();
        self.inner.store.save_layout(key, path, layout, now)?;
        for entry in lock(&self.inner.sessions).iter_mut() {
            entry.placed |= layout.has(&entry.info.id);
        }
        Ok(())
    }

    pub fn process(&self, id: &SessionId) -> Option<Arc<PtyProcess>> {
        lock(&self.inner.sessions)
            .iter()
            .find(|e| &e.info.id == id)
            .and_then(|e| e.process.clone())
    }

    /// What was started in a session of this instance.
    pub fn spec(&self, id: &SessionId) -> Option<CommandSpec> {
        let sessions = lock(&self.inner.sessions);
        let entry = sessions.iter().find(|e| &e.info.id == id)?;
        Some(entry.spec.clone())
    }

    /// A session that ended, in this instance or an earlier one, and what was started in it:
    /// only what a pane keeps ([`SessionRegistry::keeping`]).
    pub fn remembered(&self, id: &SessionId) -> Option<(SessionInfo, CommandSpec)> {
        let (info, command) = self.inner.store.started(id).ok()??;
        // A session of this instance is known better here: what it was called, how it ended.
        let info = self.find(id).unwrap_or(info);
        let spec = read_command(&command, info.workspace.clone())?;
        let ended = info.state != SessionState::Running;
        (ended && (self.keep)(&spec)).then_some((info, spec))
    }

    /// What was started in the last sessions of the folder of `path`, and whether it runs.
    pub fn started_in(&self, path: &Path) -> Vec<(SessionId, CommandSpec, bool)> {
        let key = workspace_key(path);
        let commands = self.inner.store.commands(MOST_COMMANDS).unwrap_or_default();
        let here = commands
            .into_iter()
            .filter(|(_, folder, _)| workspace_key(folder) == key);
        let read = here.filter_map(|(id, folder, text)| {
            let runs = self.process(&id).is_some();
            Some((id, read_command(&text, folder)?, runs))
        });
        read.collect()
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
    /// is there, and those that are [`SessionRegistry::remembered`].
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
            let mut shown: Vec<_> = self.shown(ended).into_iter().map(|s| s.id).collect();
            if ended {
                let mut others = layout.sessions();
                others.retain(|id| !shown.contains(id) && self.remembered(id).is_some());
                shown.extend(others);
            }
            layout.clear_sessions_not_in(&shown);
            self.store_layout(&key, &stored_path, &layout)?;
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
        self.store_layout(&key, path, &layout)?;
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
        self.store_layout(&key, path, layout)?;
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
        self.store_layout(&key, &stored_path, &layout)?;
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
