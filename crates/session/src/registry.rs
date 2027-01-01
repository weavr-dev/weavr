//! The running service's sessions: start, find, rename, terminate, and their events (G-3).

mod started;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::Duration;

use tokio::sync::broadcast;

use self::started::command_text;
pub use self::started::{Conversations, OpenTool};
use crate::pty::lock;
use crate::workspace_key;
use crate::{
    Alias, Clock, CommandSpec, Description, Hear, IdError, IdSource, LastScreen, Layout,
    PipedProcess, ProcessStatus, PtyError, PtyProcess, SessionId, SessionInfo, SessionState, Store,
    StoreError, TermSize,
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
    /// The conversation that a command line names.
    named: fn(&CommandSpec) -> Option<String>,
}

struct Inner {
    store: Store,
    ids: Arc<dyn IdSource>,
    clock: Arc<dyn Clock>,
    instance: String,
    sessions: Mutex<Vec<Entry>>,
    /// Held from reading a stored layout until its change is written.
    layouts: Mutex<()>,
    /// What new processes are told: see [`SessionRegistry::tell_new_ones`].
    told: Mutex<Vec<(String, Option<String>)>>,
    events: broadcast::Sender<SessionEvent>,
}

struct Entry {
    info: SessionInfo,
    /// What was started.
    spec: CommandSpec,
    /// Released when the process ends: its pseudo terminal and screen are no longer needed.
    process: Option<Arc<PtyProcess>>,
    /// The process of one without a terminal, instead of the one above.
    piped: Option<Arc<PipedProcess>>,
    /// Its owner ends it, so nothing of it is kept.
    closing: bool,
    /// The service ends it because it stops itself: the exit code says nothing.
    stopping: bool,
    /// Only here, never on the disk: a terminal's output may hold private things.
    last: Option<Arc<LastScreen>>,
    /// A layout has had it: whoever closed its pane does not want it back.
    placed: bool,
    /// The AI tool that was last seen in it, as it is written down.
    tool: Option<OpenTool>,
    /// Since when it has not been there.
    missed_since: Option<i64>,
}

/// The process of a session that runs.
enum Running {
    Pty(Arc<PtyProcess>),
    Piped(Arc<PipedProcess>),
}

impl Running {
    fn pty(&self) -> Option<Arc<PtyProcess>> {
        match self {
            Running::Pty(process) => Some(Arc::clone(process)),
            Running::Piped(_) => None,
        }
    }

    fn piped(&self) -> Option<Arc<PipedProcess>> {
        match self {
            Running::Piped(process) => Some(Arc::clone(process)),
            Running::Pty(_) => None,
        }
    }

    fn kill(&self) {
        let _ = match self {
            Running::Pty(process) => process.kill(),
            Running::Piped(process) => process.kill().map_err(|e| PtyError::Io(e.to_string())),
        };
    }

    /// One without a terminal may write its record to the end first.
    fn end(&self) -> Result<(), PtyError> {
        match self {
            Running::Pty(process) => process.kill(),
            Running::Piped(process) => process.leave().map_err(|e| PtyError::Io(e.to_string())),
        }
    }

    fn wait_exit(&self, timeout: Duration) -> Option<ProcessStatus> {
        match self {
            Running::Pty(process) => process.wait_exit(timeout),
            Running::Piped(process) => process.wait_exit(timeout),
        }
    }
}

/// So many ended sessions keep their last screen.
const LAST_SCREENS: usize = 32;

const EVENT_CHANNEL: usize = 256;
const TERMINATE_WAIT: Duration = Duration::from_secs(5);
const EXIT_POLL: Duration = Duration::from_secs(3600);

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
        (entry.process, entry.piped) = (None, None);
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
                told: Mutex::default(),
                events,
            }),
            mark: |_| true,
            named: |_| None,
        }
    }

    /// The same sessions, where `mark` marks each new process for the system as a session's.
    /// It is called as part of starting the process, before the session is written down or
    /// known to anyone. A process it answers `false` for is stopped and no session begins.
    #[must_use]
    pub fn marking(self, mark: fn(u32) -> bool) -> SessionRegistry {
        SessionRegistry { mark, ..self }
    }

    /// The same sessions, where `named` tells which conversation a command line names.
    #[must_use]
    pub fn naming(self, named: fn(&CommandSpec) -> Option<String>) -> SessionRegistry {
        SessionRegistry { named, ..self }
    }

    /// The variables that every session gets from now on, whoever starts it and however: `None` for one
    /// that it must not get. Those that run keep what they have.
    pub fn tell_new_ones(&self, told: Vec<(String, Option<String>)>) {
        *lock(&self.inner.told) = told;
    }

    pub fn told_to_new_ones(&self) -> Vec<(String, Option<String>)> {
        lock(&self.inner.told).clone()
    }

    pub fn start(
        &self,
        alias: Option<Alias>,
        spec: CommandSpec,
        size: TermSize,
    ) -> Result<SessionInfo, SessionError> {
        self.start_as(alias, spec, None, size, None)
    }

    /// Starts a session of `spec` that begins by running `run` instead: a shell with something
    /// in it, perhaps in another folder. Later it is started again as `spec`. `by` is the
    /// session from inside which it is started: its workspace lists the new one too.
    pub fn start_as(
        &self,
        alias: Option<Alias>,
        spec: CommandSpec,
        run: Option<&CommandSpec>,
        size: TermSize,
        by: Option<&SessionId>,
    ) -> Result<SessionInfo, SessionError> {
        let running = || -> Result<Running, PtyError> {
            let run = run.unwrap_or(&spec);
            let told = self.told_to_new_ones();
            PtyProcess::spawn_marked(run, size, &told, self.mark).map(|p| Running::Pty(Arc::new(p)))
        };
        let (info, process) = self.begin(alias, &spec, by, running)?;
        self.follow(&info.id, process)?;
        Ok(info)
    }

    /// Starts a session without a terminal: `run`, whose lines `hear` hears. Later it is started
    /// again as `spec`, in a terminal.
    pub fn start_piped(
        &self,
        alias: Option<Alias>,
        spec: &CommandSpec,
        run: std::process::Command,
        by: Option<&SessionId>,
        hear: Hear,
    ) -> Result<(SessionInfo, Arc<PipedProcess>), SessionError> {
        let told = self.told_to_new_ones();
        let running =
            || PipedProcess::spawn_marked(run, &told, self.mark, hear).map(Running::Piped);
        let (info, process) = self.begin(alias, spec, by, running)?;
        let Running::Piped(piped) = &process else {
            return Err(SessionError::NotFound);
        };
        let piped = Arc::clone(piped);
        self.follow(&info.id, process)?;
        Ok((info, piped))
    }

    fn begin(
        &self,
        alias: Option<Alias>,
        spec: &CommandSpec,
        by: Option<&SessionId>,
        start: impl FnOnce() -> Result<Running, PtyError>,
    ) -> Result<(SessionInfo, Running), SessionError> {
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
        let starter = by.and_then(|id| self.known(id));
        let process = start()?;
        let info = SessionInfo {
            id: id.clone(),
            alias,
            workspace: spec.cwd.clone(),
            state: SessionState::Running,
            started_at_ms: inner.clock.now_ms(),
            ended_at_ms: None,
            exit_code: None,
            description,
            home: starter
                .as_ref()
                .map(|s| s.listed_in().to_path_buf())
                .filter(|home| workspace_key(home) != workspace_key(&spec.cwd)),
            started_by: starter.map(|s| s.id),
        };
        if let Err(e) = inner
            .store
            .insert(&info, &command_text(spec), &inner.instance)
        {
            process.kill();
            return Err(e.into());
        }
        lock(&inner.sessions).push(Entry {
            info: info.clone(),
            spec: spec.clone(),
            process: process.pty(),
            piped: process.piped(),
            closing: false,
            stopping: false,
            last: None,
            placed: false,
            tool: None,
            missed_since: None,
        });
        let _ = inner.events.send(SessionEvent::Started(id));
        Ok((info, process))
    }

    /// Notes the end of a process.
    fn follow(&self, id: &SessionId, process: Running) -> Result<(), SessionError> {
        let (weak, id): (Weak<Inner>, _) = (Arc::downgrade(&self.inner), id.clone());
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
        Ok(())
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

    /// The same, also of an earlier instance.
    fn known(&self, id: &SessionId) -> Option<SessionInfo> {
        let stored = || Some(self.inner.store.started(id).ok()??.0);
        self.find(id).or_else(stored)
    }

    /// `new` goes on for `old`: it stands where that stood, and is the starter of whatever that
    /// had started.
    pub fn goes_on_as(&self, old: &SessionId, new: &SessionId) -> Result<(), SessionError> {
        self.inner.store.set_starter(old, new)?;
        for entry in lock(&self.inner.sessions).iter_mut() {
            if entry.info.started_by.as_ref() == Some(old) {
                entry.info.started_by = Some(new.clone());
            }
        }
        Ok(())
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
    /// nor what was started is kept: who ends it has seen it and is done with it. Nor is its
    /// exit code: how a program ends that somebody closed is no error of its own.
    pub fn terminate(&self, id: &SessionId) -> Result<SessionInfo, SessionError> {
        let ended = self.stop(id)?;
        self.forget(id)?;
        Ok(ended)
    }

    /// Ends it and keeps what was started, as when the service stops: its owner did not mean
    /// this session then.
    pub fn stop(&self, id: &SessionId) -> Result<SessionInfo, SessionError> {
        let mut sessions = lock(&self.inner.sessions);
        if let Some(entry) = sessions.iter_mut().find(|e| &e.info.id == id) {
            entry.stopping = true;
        }
        drop(sessions);
        self.end(id)
    }

    fn end(&self, id: &SessionId) -> Result<SessionInfo, SessionError> {
        let process = self.running(id).ok_or(SessionError::NotFound)?;
        self.set_closing(id, true);
        if let Err(e) = process.end() {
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
    /// its id, or the last one with that alias. Text with the shape of an id is no alias.
    pub fn ended(&self, query: &str) -> Option<(SessionInfo, Arc<LastScreen>)> {
        let sessions = lock(&self.inner.sessions);
        let kept = || sessions.iter().filter(|e| e.last.is_some());
        let named = || kept().filter(|e| e.info.alias.as_str() == query);
        let found = kept().find(|e| e.info.id.as_str() == query);
        let last = || named().max_by_key(|e| e.info.ended_at_ms);
        let is_id = SessionId::parse(query).is_ok();
        let found = found.or_else(|| last().filter(|_| !is_id))?;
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
        self.layout_stored(layout);
        Ok(())
    }

    fn layout_stored(&self, layout: &Layout) {
        for entry in lock(&self.inner.sessions).iter_mut() {
            entry.placed |= layout.has(&entry.info.id);
        }
        // The layout is stored; what could not be forgotten now is tried again with the next.
        let _ = self.forget_unseen();
    }

    pub fn process(&self, id: &SessionId) -> Option<Arc<PtyProcess>> {
        lock(&self.inner.sessions)
            .iter()
            .find(|e| &e.info.id == id)
            .and_then(|e| e.process.clone())
    }

    fn running(&self, id: &SessionId) -> Option<Running> {
        let sessions = lock(&self.inner.sessions);
        let entry = sessions.iter().find(|e| &e.info.id == id)?;
        let pty = entry.process.clone().map(Running::Pty);
        pty.or_else(|| entry.piped.clone().map(Running::Piped))
    }

    /// The process of a session that has no terminal.
    pub fn piped(&self, id: &SessionId) -> Option<Arc<PipedProcess>> {
        self.running(id)?.piped()
    }

    /// The process id of a session that runs, with a terminal or without.
    pub fn pid(&self, id: &SessionId) -> Option<u32> {
        match self.running(id)? {
            Running::Pty(process) => process.pid(),
            Running::Piped(process) => Some(process.pid()),
        }
    }

    /// What was started in a session of this instance.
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
        let lost = self.inner.store.mark_lost_except(&self.inner.instance)?;
        // A layout that cannot be read is no reason not to start.
        let _ = self.forget_unseen();
        Ok(lost)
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
            // Whoever does not ask for ended ones takes an empty pane for one that ended.
            if ended {
                layout.drop_empty_tabs();
            }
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

    /// Stores the layout of the workspace of `path`, and gives it as it was stored. With a
    /// `revision` only if that is the stored one: `None` when it is not, or nothing is stored.
    /// From a program that does not know pins, the pins stay as they are stored.
    pub fn save_layout(
        &self,
        path: &Path,
        mut layout: Layout,
        revision: Option<u64>,
        knows_pins: bool,
    ) -> Result<Option<Layout>, SessionError> {
        let _alone = lock(&self.inner.layouts);
        let key = workspace_key(path);
        if revision.is_some() || !knows_pins {
            let stored = self
                .inner
                .store
                .load_layout(&key)?
                .map(|(_, stored)| stored);
            if revision.is_some() && revision != stored.as_ref().map(crate::revision) {
                return Ok(None);
            }
            if let Some(stored) = stored.filter(|_| !knows_pins) {
                layout.keep_pins_of(&stored);
            }
        }
        self.store_layout(&key, path, &layout)?;
        Ok(Some(layout))
    }

    /// Puts sessions in the panes of others in the stored layout of `path`, each second one in
    /// the place of the first. That is no use of the workspace: when it was used last stays. The
    /// layout as it is now; `None` when none is stored.
    pub fn replace_in_layout(
        &self,
        path: &Path,
        new: &[(SessionId, SessionId)],
    ) -> Result<Option<Layout>, SessionError> {
        let _alone = lock(&self.inner.layouts);
        let key = workspace_key(path);
        let Some((_, mut layout)) = self.inner.store.load_layout(&key)? else {
            return Ok(None);
        };
        for (old, new) in new {
            let pane = layout.tabs.iter().find_map(|tab| tab.root.pane_of(old));
            if let Some(pane) = pane {
                layout.assign(pane, new.clone());
            }
        }
        self.inner.store.change_layout(&key, &layout)?;
        self.layout_stored(&layout);
        Ok(Some(layout))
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

    /// Takes a workspace off the list and returns how many sessions listed in it still run;
    /// with any running it stays, so none is left out of sight.
    pub fn forget_workspace(&self, path: &Path) -> Result<usize, SessionError> {
        let _alone = lock(&self.inner.layouts);
        let key = workspace_key(path);
        let running = self
            .list()
            .iter()
            .filter(|s| s.state == SessionState::Running && workspace_key(s.listed_in()) == key)
            .count();
        if running == 0 {
            self.inner.store.delete_workspace(&key)?;
            for entry in lock(&self.inner.sessions).iter_mut() {
                if workspace_key(entry.info.listed_in()) == key {
                    entry.last = None;
                }
            }
            let _ = self.forget_unseen();
        }
        Ok(running)
    }

    /// Stored workspaces and when each last changed, most recent first.
    pub fn workspaces(&self) -> Result<Vec<(PathBuf, i64)>, SessionError> {
        Ok(self.inner.store.list_workspaces()?)
    }

    /// Gives the workspaces their places in the list, in the order of `paths`.
    pub fn order_workspaces(&self, paths: &[PathBuf]) -> Result<(), SessionError> {
        let keys: Vec<String> = paths.iter().map(|path| workspace_key(path)).collect();
        Ok(self.inner.store.order_workspaces(&keys)?)
    }

    /// The stored workspaces, the latest first, each with the place its owner gave it.
    #[allow(clippy::type_complexity)]
    pub fn workspaces_with_places(&self) -> Result<Vec<(PathBuf, i64, Option<u32>)>, SessionError> {
        let places: HashMap<String, u32> = self.inner.store.places()?;
        let all = self.workspaces()?.into_iter();
        let placed = all.map(|(path, at)| {
            let place = places.get(&workspace_key(&path)).copied();
            (path, at, place)
        });
        Ok(placed.collect())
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
