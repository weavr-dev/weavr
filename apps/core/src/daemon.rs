//! The local service: owns the sessions and answers surfaces over local IPC (D-1, §3.1).

mod account;
mod agents;
mod asking;
mod awake;
mod background;
mod chat;
#[cfg(feature = "lock-messages")]
mod computers;
mod continuing;
mod entries;
mod followed;
mod helpers;
mod history_bar;
mod idle;
mod notices;
#[cfg(target_os = "linux")]
mod orphans;
mod person;
mod publishing;
mod rooms;
mod scheduled;
pub(crate) mod servers;
mod sharing;
mod starting;
pub(crate) mod streams;
mod tokens;
mod typed;
mod usage;

pub use usage::hand_on_limits;

use std::fs::{File, OpenOptions, TryLockError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Context;
use tokio::sync::Notify;
use weavr_protocol::SessionsBody;
use weavr_protocol::remote::StateBody;
use weavr_session::{
    Alias, CommandSpec, IdSource, PtyError, RandomIds, Resolution, SessionError, SessionInfo,
    SessionRegistry, SessionState, Store, SystemClock, TermSize, resolve,
};
use weavr_session::{Layout, SessionId};

use crate::ipc::{
    self, Caller, Handler, Request, Response, SessionView, ShareWhat, SignWindow, SignWindows,
    WorkspaceView, refusal,
};
use crate::paths::StatePaths;
use crate::remote_access::RemoteLimits;
use crate::remote_access::access::RemoteAccess;
use crate::sizes::SizeHub;
use weavr_client::StageView;

/// Runs the service until it is told to stop (`weavr daemon stop`). Returns at once if another instance holds the lock (K-2).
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
    // A tool may be installed while the service runs, and is found without a restart.
    weavr_adapter::look_on(weavr_client::search_path);
    let instance = RandomIds.hex128().context("creating an instance id")?;
    let store = Store::open(&paths.db).context("opening the session database")?;
    // Before the first session: what one starts can then not get away from the service.
    #[cfg(target_os = "linux")]
    if let Err(e) = crate::platform::adopt_orphans() {
        tracing::warn!(error = %e, "programs that leave a session cannot be followed");
    }
    let registry = SessionRegistry::new(
        store,
        Arc::new(RandomIds),
        Arc::new(SystemClock),
        instance.clone(),
    )
    .naming(continuing::name_in);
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
        let handler = DaemonHandler::new(paths, registry, Arc::clone(&shutdown), &link, runtime);
        background::start(&handler);
        ipc::serve(listener, daemon, handler, shutdown)
            .await
            .context("serving the local endpoint")
    })?;
    let _ = std::fs::remove_file(&paths.daemon_file);
    // An agent may still be working on a question; its run ends with this process.
    runtime.shutdown_timeout(LEAVE_WITHIN);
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

/// Whether `daemon.json` names a live-looking service other than this process. A client
/// checking the lock never writes that file, so waiting continues only in that case.
fn another_service_published(paths: &StatePaths) -> bool {
    std::fs::read(&paths.daemon_file)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<ipc::DaemonFile>(&bytes).ok())
        .is_some_and(|file| file.pid != std::process::id())
}

/// One listing of the shared sessions goes to the relay at a time. Looking at the agents can
/// take longer than a beat of the link; side by side an older look would overwrite a newer
/// one. What is asked for meanwhile is one more look at the end.
#[derive(Debug, Default)]
struct Telling {
    busy: bool,
    asked: bool,
}

impl Telling {
    /// Whether the caller is to start; otherwise the one at work looks again.
    fn begin(&mut self) -> bool {
        self.asked = self.busy;
        !std::mem::replace(&mut self.busy, true)
    }

    /// Whether the one at work has another round to do.
    fn again(&mut self) -> bool {
        self.busy = std::mem::take(&mut self.asked);
        self.busy
    }
}

struct DaemonHandler {
    registry: SessionRegistry,
    shutdown: Arc<Notify>,
    /// The relay link; only active while this computer is logged in (WR-ARC-03).
    link: Arc<crate::link::Link>,
    conversations: Arc<crate::conversation::Conversations>,
    talk: crate::talk::Talk,
    #[cfg(feature = "lock-messages")]
    team_keys: Arc<crate::team_keys::Keys>,
    /// Until when messages that are not locked are taken (`conversation-10` 3.5).
    #[cfg(feature = "lock-messages")]
    last_day: Arc<crate::talk::last_day::LastDay>,
    paths: StatePaths,
    /// Itself, for work that goes on after a request.
    me: std::sync::Weak<DaemonHandler>,
    telling: Mutex<Telling>,
    /// The agents whose records are read, by their process.
    tasks: Mutex<std::collections::HashMap<u32, followed::Followed>>,
    speakers: Mutex<Speakers>,
    /// The conversations of the tools that do not say themselves which one they have open.
    compared: Mutex<typed::Compared>,
    /// Who asked the questions whose answers are waited for.
    askers: asking::Askers,
    /// Which sessions were started from inside one.
    starts: starting::Starts,
    /// Held while a workspace goes on, so that nothing is started twice: see `Self::going`.
    going: Mutex<std::collections::HashSet<SessionId>>,
    /// Held while a terminal is shared live.
    sharing_one: Mutex<()>,
    /// What the relay was last told about the shared sessions.
    told: Mutex<Option<SessionsBody>>,
    sizes: Arc<SizeHub>,
    remote: Arc<RemoteAccess>,
    /// The open interfaces that show who is connected.
    windows: SignWindows,
    notices: notices::Switch,
    history_bar: history_bar::Switch,
    awake: awake::Awake,
    artifacts: publishing::Publishing,
    scheduled: scheduled::Scheduled,
    entries: entries::KeptEntries,
    tokens: tokens::Counting,
    servers: servers::Servers,
    usage: usage::Usage,
    chats: chat::Chats,
    rooms: rooms::Rooms,
    logins: crate::logins::Logins,
    updates: Arc<crate::updates::Updates>,
    count: Arc<crate::count::Count>,
    /// What browsers were last shown, and when it was put together.
    listed: Mutex<Option<(std::time::Instant, StateBody)>>,
    icons: crate::remote_access::icons::Icons,
    /// For relay calls made from request handlers (they run on blocking threads).
    runtime: tokio::runtime::Handle,
}

impl DaemonHandler {
    fn new(
        paths: &StatePaths,
        registry: SessionRegistry,
        shutdown: Arc<Notify>,
        link: &Arc<crate::link::Link>,
        runtime: tokio::runtime::Handle,
    ) -> Arc<DaemonHandler> {
        // Before anything reads a file that belongs to an account.
        account::put_in_order(paths, &runtime);
        // Everything a session ever starts stays marked as coming from a session, even if its
        // parent exits (OQ-19). A session that cannot be marked does not run:
        // unmarked, it could pass the gates (fails closed).
        let registry = registry.marking(crate::platform::mark_session_process);
        let carry = Arc::clone(link);
        let talk = crate::talk::Talk::new(paths.clone(), Box::new(move |of, e| carry.send(of, e)));
        #[cfg(feature = "lock-messages")]
        let last_day = Arc::new(crate::talk::last_day::LastDay::of_this_program(paths));
        #[cfg(feature = "lock-messages")]
        let team_keys = {
            let day = Arc::clone(&last_day);
            let keys = crate::team_keys::Keys::new(paths, Box::new(move || day.is_over()));
            Arc::new(keys)
        };
        #[cfg(feature = "lock-messages")]
        let talk = talk.sealing(Arc::clone(&team_keys), Arc::clone(&last_day));
        let conversations = Arc::new(crate::conversation::Conversations::new(
            paths.clone(),
            runtime.clone(),
            Arc::clone(link),
            registry.clone(),
        ));
        let sizes = Arc::new(SizeHub::default());
        let windows = SignWindows::default();
        let remote = RemoteAccess::new(
            paths.clone(),
            RemoteLimits::default(),
            Arc::clone(&sizes),
            windows.clone(),
        );
        // Before the first terminal goes on.
        let history_bar = history_bar::Switch::load(paths, &registry);
        Arc::new_cyclic(|me| DaemonHandler {
            registry,
            shutdown,
            link: Arc::clone(link),
            conversations,
            talk,
            #[cfg(feature = "lock-messages")]
            team_keys,
            #[cfg(feature = "lock-messages")]
            last_day,
            paths: paths.clone(),
            me: me.clone(),
            telling: Mutex::default(),
            tasks: Mutex::default(),
            speakers: Mutex::default(),
            compared: Mutex::default(),
            askers: asking::Askers::default(),
            starts: starting::Starts::default(),
            going: Mutex::default(),
            sharing_one: Mutex::default(),
            told: Mutex::default(),
            sizes,
            remote,
            windows,
            notices: notices::Switch::load(paths),
            history_bar,
            awake: awake::Awake::load(paths),
            artifacts: publishing::Publishing::load(paths),
            scheduled: scheduled::Scheduled::load(paths),
            entries: entries::KeptEntries::load(paths),
            tokens: tokens::Counting::load(paths),
            servers: servers::Servers::load(paths),
            usage: usage::Usage::default(),
            chats: chat::Chats::default(),
            rooms: rooms::Rooms::default(),
            logins: crate::logins::Logins::default(),
            updates: Arc::new(crate::updates::Updates::new(paths)),
            count: Arc::new(crate::count::Count::new(paths)),
            listed: Mutex::default(),
            icons: crate::remote_access::icons::Icons::default(),
            runtime,
        })
    }
}

/// How long a starting service waits for a client that is checking the lock.
const LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// How long one look at the shared sessions may take.
const TELLING_WAIT: Duration = Duration::from_secs(30);

/// How long work that is not done yet may hold up the end of the service.
const LEAVE_WITHIN: Duration = Duration::from_secs(2);

/// Lets the reply to `StopDaemon` reach the client before the endpoint closes.
const STOP_GRACE: Duration = Duration::from_millis(200);

fn views(sessions: &[SessionInfo]) -> Vec<SessionView> {
    sessions.iter().map(ipc::view).collect()
}

/// Views of sessions with what only the list tells: process ids, and which ended unseen.
fn views_with_pids(registry: &SessionRegistry, sessions: &[SessionInfo]) -> Vec<SessionView> {
    let unplaced = registry.unplaced();
    sessions
        .iter()
        .map(|info| {
            let mut view = view_with_program(registry, info);
            view.unplaced = unplaced.contains(&info.id);
            view.pid = registry.pid(&info.id);
            view
        })
        .collect()
}

/// With what was started in it.
fn view_with_program(registry: &SessionRegistry, info: &SessionInfo) -> SessionView {
    let mut view = ipc::view(info);
    if let Some(spec) = registry.spec(&info.id) {
        (view.program, view.args) = (spec.program, spec.args);
    }
    view.chat = registry.piped(&info.id).is_some();
    view
}

fn session_reply(result: Result<SessionInfo, SessionError>, failure: &str) -> Response {
    match result {
        Ok(info) => Response::Session {
            session: Box::new(ipc::view(&info)),
        },
        Err(SessionError::NotFound) => Response::NotFound,
        Err(SessionError::Pty(PtyError::NoFolder)) => refusal("folder_missing"),
        Err(SessionError::Pty(PtyError::NoProgram)) => refusal("program_missing"),
        Err(e) => {
            tracing::warn!(code = failure, error = %e, "session operation failed");
            refusal(&format!("{failure}: {e}"))
        }
    }
}

/// A known agent in a running session.
struct SeenAgent {
    session: SessionView,
    /// The tool's stable name, and the one for people.
    agent: String,
    name: String,
    /// Weavr has a template for it.
    known: bool,
    /// The tool's own process.
    pid: u32,
    stage: Option<weavr_adapter::Stage>,
    /// `None` while the screen does not tell.
    background: Option<weavr_adapter::Background>,
    /// A view that its owner opened hides both. The stage is then what the tool says of itself.
    covered: bool,
}

/// Who was in front when a terminal's word was first looked at, by the session's id.
type Speakers = std::collections::HashMap<String, (weavr_session::OwnWord, u32)>;

/// Whose word `word` is in the terminal `root`: that of `front`, unless it was there already while
/// another program was in front, or that one started `front`, still runs and no other name comes
/// with the word. `None`: who said it runs no longer (`adapter-9` P-5).
fn speaker(
    speakers: &mut Speakers,
    session: &str,
    word: &weavr_session::OwnWord,
    front: &weavr_adapter::ProcInfo,
    (table, root): (&[weavr_adapter::ProcInfo], u32),
) -> Option<weavr_adapter::ProcInfo> {
    let mut now = front;
    if let Some((before, first)) = speakers.get(session) {
        // An id can be another program's by now, somewhere else.
        let first = table.iter().find(|p| p.pid == *first);
        let first = first.filter(|p| crate::grants::descends_from(table, p.pid, &[root]));
        if before.is_same_message(word) {
            return first.cloned();
        }
        let started_it =
            |p: &&weavr_adapter::ProcInfo| crate::grants::descends_from(table, front.pid, &[p.pid]);
        now = first
            .filter(|_| word.app.is_none() || before.app == word.app)
            .filter(started_it)
            .unwrap_or(front);
    }
    speakers.insert(session.to_owned(), (word.clone(), now.pid));
    Some(now.clone())
}

impl SeenAgent {
    /// A program without a template, of which only its own word is known (`adapter-9` P-3).
    fn unknown(
        session: SessionView,
        program: &weavr_adapter::ProcInfo,
        word: weavr_session::OwnWord,
    ) -> SeenAgent {
        let file = program.name.strip_suffix(".exe").unwrap_or(&program.name);
        let file = || weavr_types::shown_text(file).chars().take(32).collect();
        let name = word.app.unwrap_or_else(file);
        SeenAgent {
            session,
            agent: name.to_lowercase(),
            name,
            known: false,
            pid: program.pid,
            stage: Some(word.said.into()),
            background: Some(weavr_adapter::Background::default()),
            covered: false,
        }
    }

    /// The tool, when a template says that it is one. A name that a program gives itself does
    /// not count.
    fn provider(&self) -> Option<weavr_types::Provider> {
        let all = weavr_types::Provider::ALL.into_iter();
        all.filter(|_| self.known).find(|p| p.id() == self.agent)
    }

    /// Its state as teammates see it.
    fn state(&self) -> weavr_types::AgentState {
        self.stage
            .map_or(weavr_types::AgentState::Unknown, Into::into)
    }
}

impl DaemonHandler {
    /// Running sessions shown in `layout`'s panes.
    fn sessions_in(&self, layout: &Layout, ended: bool) -> Vec<SessionView> {
        let mut ids = layout.sessions();
        let shown = self.registry.shown(ended);
        let here = shown.iter().filter(|s| ids.contains(&s.id));
        let mut views: Vec<SessionView> = here.map(|s| self.whole_view(s)).collect();
        if ended {
            ids.retain(|id| shown.iter().all(|s| s.id != *id));
            views.extend(self.left_in(&ids));
        }
        views
    }

    /// How many sessions run in a workspace: also those that none of its panes shows.
    fn running_in(&self, path: &std::path::Path, layout: Option<&Layout>) -> usize {
        let shown = layout.map(Layout::sessions).unwrap_or_default();
        let folder = weavr_session::workspace_key(path);
        let here = |s: &SessionInfo| {
            shown.contains(&s.id) || weavr_session::workspace_key(s.listed_in()) == folder
        };
        let sessions = self.registry.list();
        let running = sessions.iter().filter(|s| s.state == SessionState::Running);
        running.filter(|s| here(s)).count()
    }

    /// What the interface asks for every second; that is when the tools are noted, too.
    fn stages(&self, caller: &Caller) -> Result<Vec<StageView>, Response> {
        let seen = self
            .agents_seen()
            .map_err(|_| refusal("processes_unreadable"))?;
        self.note_tools(&seen, false);
        Ok(self.told_to(caller, self.staged(seen)))
    }

    /// `stages` for whoever asks here. One that answers a teammate's question, or that a teammate
    /// types in, learns that something runs in the background, but not what (`adapter-11` K-6).
    fn told_to(&self, caller: &Caller, mut stages: Vec<StageView>) -> Vec<StageView> {
        let work = stages.iter_mut().filter_map(|s| s.background.as_mut());
        let mut work = work.flatten().peekable();
        let held_back = || {
            let found = [Self::answers, Self::others_type_in];
            found.iter().any(|f| f(self, caller) == Answers::Yes)
        };
        if work.peek().is_some() && held_back() {
            work.for_each(|child| *child = weavr_types::Child::new(child.kind, None));
        }
        stages
    }

    /// A-1: the stage of each running session whose program has a template, and its work in the
    /// background. That goes to the owner's own surfaces; teammates get [`SeenAgent::state`].
    fn staged(&self, seen: Vec<SeenAgent>) -> Vec<StageView> {
        let mut tasks = self
            .tasks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        tasks.retain(|pid, _| seen.iter().any(|a| a.pid == *pid));
        let home = weavr_client::user_home().unwrap_or_default();
        let mut running = self.registry.list();
        running.retain(|s| s.state == SessionState::Running);
        let stages = seen.into_iter().map(|a| {
            // A record is read once there was something in it to name, or the screen told
            // nothing; from then on also to learn that this ended.
            let needs = weavr_adapter::Background::needs_record;
            let mut agent = match a.covered || a.background.as_ref().is_some_and(needs) {
                true => Some(tasks.entry(a.pid).or_insert_with(|| {
                    let id = SessionId::parse(&a.session.id).ok();
                    let spec = id.and_then(|id| self.registry.spec(&id));
                    followed::Followed::in_session(&a.agent, &home, spec.as_ref())
                })),
                false => tasks.get_mut(&a.pid),
            };
            let (stage, mut background) = match (&mut agent, a.background) {
                (Some(agent), Some(shown)) => (a.stage, Some(agent.named(shown, &home, a.pid))),
                (Some(agent), None) if a.covered => {
                    let (stage, work) = agent.recorded(&home, a.pid);
                    (stage.or(a.stage), work)
                }
                (_, shown) => (a.stage, shown.map(|shown| shown.children)),
            };
            let record = agent.and_then(|agent| agent.record.as_deref());
            if let (Some(work), Some(record)) = (&mut background, record) {
                helpers::note_waiting(work, &a.session.id, &running, record);
            }
            StageView {
                session_id: a.session.id,
                workspace: a.session.workspace,
                alias: a.session.alias,
                agent: a.agent,
                name: a.name,
                stage,
                background,
            }
        });
        stages.collect()
    }

    /// What the piece of background work `id` of an agent here did so far.
    fn work(&self, id: &str) -> Option<weavr_adapter::Work> {
        let tasks = self.tasks.lock();
        let tasks = tasks.unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut records = tasks.values().filter_map(|agent| agent.record.as_ref());
        records.find_map(|record| record.look(id))
    }

    /// The running sessions with a known agent in them, and what its screen says.
    fn agents_seen(&self) -> std::io::Result<Vec<SeenAgent>> {
        let sessions = self.registry.list();
        let running = sessions.iter().filter(|s| s.state == SessionState::Running);
        let chats = self.chats_seen(running.clone());
        // First what they say: who said it and is not among the processes afterwards is gone.
        let words: Vec<_> = running
            .filter_map(|s| {
                let process = self.registry.process(&s.id)?;
                let word = process.own_word();
                Some((s, process, word))
            })
            .collect();
        let table = crate::platform::processes()?;
        let templates = weavr_adapter::Templates::load(Some(&self.paths.agents_dir()));
        let speakers = self.speakers.lock();
        let mut speakers = speakers.unwrap_or_else(std::sync::PoisonError::into_inner);
        speakers.retain(|id, _| words.iter().any(|(s, ..)| s.id.as_str() == id));
        let seen = words
            .into_iter()
            .filter_map(|(s, process, word)| {
                let known = |p: &_| templates.of_process(p, crate::platform::command_line);
                let root = process.pid()?;
                let Some((template, program)) = weavr_adapter::find_program(&table, root, known)
                else {
                    let word = word?;
                    let Some(program) = weavr_adapter::front_program(&table, root) else {
                        process.forget_word(&word);
                        return None;
                    };
                    let id = s.id.as_str();
                    let Some(program) = speaker(&mut speakers, id, &word, program, (&table, root))
                    else {
                        process.forget_word(&word);
                        return None;
                    };
                    return Some(SeenAgent::unknown(ipc::view(s), &program, word));
                };
                let mut own = None;
                if let Some(word) = word {
                    match speaker(
                        &mut speakers,
                        s.id.as_str(),
                        &word,
                        &program,
                        (&table, root),
                    ) {
                        None => process.forget_word(&word),
                        Some(p) if p.pid == program.pid => own = Some(word),
                        // The word of who started this tool says nothing about the tool.
                        Some(_) => {}
                    }
                }
                let said = own.map(|word| word.said);
                let screen = process.screen_rows().join("\n");
                let shown = template.stage(&screen);
                let stage = said.map_or(shown, |said| said.with(shown));
                let background = template.background(&screen);
                // A tool may call itself working while only its background work runs.
                let asks = said == Some(weavr_types::Said::Blocked);
                let untold = shown.is_none() && background.is_none() && !asks;
                Some(SeenAgent {
                    session: ipc::view(s),
                    agent: template.id.clone(),
                    name: template.name.clone(),
                    known: true,
                    pid: program.pid,
                    stage,
                    covered: untold && template.tells_nothing(&screen),
                    background,
                })
            })
            .chain(chats)
            .collect();
        Ok(seen)
    }

    fn target(&self, target: &str) -> Result<SessionInfo, Response> {
        let sessions = self.registry.list();
        match resolve(&sessions, target) {
            Resolution::Found(info) => Ok(info.clone()),
            Resolution::Ambiguous(found) => Err(Response::Ambiguous {
                candidates: found.into_iter().map(ipc::view).collect(),
            }),
            Resolution::NotFound => Err(Response::NotFound),
        }
    }
}

/// R-7: the shared sessions this device runs (those with a grant it made), with their agent's
/// provider and state; and the shared ones that ended, whose grants are then void.
fn directory(paths: &StatePaths, running: &[SessionView], agents: &[SeenAgent]) -> SessionsBody {
    let now = crate::grants::now();
    let mut copy = crate::grants::local_copy(paths);
    copy.retain(|g| g.holds(&now));
    // A session that ended takes only the grants for itself along, never a wider one.
    let shared: Vec<String> = copy
        .iter()
        .filter_map(|g| match g.scope() {
            Some(weavr_policy::Scope::Session(id)) => Some(id),
            _ => None,
        })
        .collect();
    let reaching = |s: &SessionView| {
        let key = weavr_session::workspace_key(&s.workspace);
        let reach: Vec<_> = copy.iter().filter(|g| g.reaches_view(s, &key)).collect();
        // The shared workspace's id goes along only where a workspace is shared (P-6).
        let workspace = reach.iter().find_map(|g| match g.scope() {
            Some(weavr_policy::Scope::Workspace(id)) => Some(id),
            _ => None,
        });
        // Whoever only watches does not learn what the terminal is for (`remote-2` R-5).
        let described = reach.iter().any(|g| !crate::grants::live(&g.capabilities));
        (!reach.is_empty()).then_some((workspace, described))
    };
    let sessions: Vec<weavr_protocol::PublishedSession> = running
        .iter()
        .filter_map(|s| Some((s, reaching(s)?)))
        .map(|(s, (workspace_id, described))| {
            let agent = agents.iter().find(|a| a.session.id == s.id);
            weavr_protocol::PublishedSession {
                session_id: s.id.clone(),
                alias: s.alias.clone(),
                description: s.description.clone().filter(|_| described),
                provider: agent.filter(|a| a.known).map(|a| a.agent.clone()),
                state: agent
                    .and_then(|a| serde_json::to_value(a.state()).ok())
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_else(|| "unknown".into()),
                workspace_id,
            }
        })
        .collect();
    let mut ended: Vec<String> = shared
        .into_iter()
        .filter(|id| !running.iter().any(|s| s.id == *id))
        .collect();
    ended.sort();
    ended.dedup();
    SessionsBody { sessions, ended }
}

/// This computer's own word to the relay.
fn to_relay(
    kind: weavr_protocol::Kind,
    message: &str,
    body: &impl serde::Serialize,
) -> weavr_protocol::Envelope {
    weavr_protocol::Envelope {
        version: weavr_protocol::VERSION,
        kind,
        message_id: format!("{message}_{}", std::process::id()),
        conversation_id: None,
        request_id: None,
        grant_id: None,
        in_reply_to: None,
        team_id: None,
        sender_device_id: None,
        sender_account_id: None,
        target_session_id: None,
        sent_at: weavr_types::iso8601_utc(weavr_client::now_ms()),
        body: serde_json::to_value(body).unwrap_or_default(),
    }
}

/// A name fit to show to others: no control characters, at most 64, never empty.
fn short_name(text: &str) -> String {
    let name: String = text.chars().filter(|c| !c.is_control()).take(64).collect();
    if name.trim().is_empty() {
        "weavr".into()
    } else {
        name
    }
}

impl DaemonHandler {
    /// Running sessions as surfaces see them.
    fn running_views(&self) -> Vec<SessionView> {
        self.registry
            .list()
            .iter()
            .filter(|s| s.state == SessionState::Running)
            .map(|s| view_with_program(&self.registry, s))
            .collect()
    }

    /// What was read is gathered for a moment and then told to those who wrote it; what could not go
    /// goes at the link's next beat.
    fn tell_what_was_read(&self) {
        #[cfg(feature = "lock-messages")]
        if self.talk.gathers_read() {
            let me = self.me.clone();
            self.runtime.spawn(async move {
                tokio::time::sleep(crate::talk::GATHERS).await;
                let Some(h) = me.upgrade() else { return };
                // It writes a file.
                drop(tokio::task::spawn_blocking(move || h.talk.tell_read()).await);
            });
        }
    }

    /// Tells the relay which sessions are shared, now instead of at the link's next beat.
    fn publish(&self) {
        if !self.telling().begin() {
            return;
        }
        let me = self.me.clone();
        self.runtime.spawn(async move {
            while let Some(h) = me.upgrade() {
                let this = Arc::clone(&h);
                // On its own and for a limited time: one that hangs or panics must not end
                // all later ones.
                let mut round = tokio::task::spawn_blocking(move || this.tell_shares(true));
                if tokio::time::timeout(TELLING_WAIT, &mut round)
                    .await
                    .is_err()
                {
                    tracing::warn!("listing the shared sessions took too long");
                    round.abort();
                }
                if !h.telling().again() {
                    break;
                }
            }
        });
    }

    /// A person gave or took back a share: questions that came by one that is gone end now.
    fn shares_changed(&self) {
        self.end_unshared();
        self.conversations.end_ungranted();
        self.publish();
    }

    /// Tells the relay about the shared sessions; unless `always`, only when that changed.
    fn tell_shares(&self, always: bool) {
        // Before what it shares is read: should another account come meanwhile, nothing leaves.
        let Some(account) = crate::account::load(&self.paths) else {
            return;
        };
        let running = self.running_views();
        let agents = self.agents_seen().unwrap_or_default();
        let body = directory(&self.paths, &running, &agents);
        let mut told = self
            .told
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let news = to_relay(weavr_protocol::Kind::Sessions, "msg_dir", &body);
        if (always || told.as_ref() != Some(&body)) && self.link.send(&account.account_id, &news) {
            crate::grants::forget_sessions(&self.paths, &account, &body.ended);
            *told = Some(body);
        }
    }

    fn sharing(&self) -> bool {
        !crate::grants::local_copy(&self.paths).is_empty()
    }

    /// Starts a session, for this computer's surfaces and for its owner's browsers alike.
    fn start_session(&self, alias: Option<Alias>, spec: CommandSpec, size: TermSize) -> Response {
        self.start_session_as(alias, spec, None, size, None)
    }

    /// As [`SessionRegistry::start_as`].
    fn start_session_as(
        &self,
        alias: Option<Alias>,
        spec: CommandSpec,
        run: Option<&CommandSpec>,
        size: TermSize,
        by: Option<&SessionId>,
    ) -> Response {
        // What a shell runs first tells its limits like what is started without one.
        let run = run.map(|run| CommandSpec {
            args: self.telling_limits(run),
            ..run.clone()
        });
        let spec = self.named(spec);
        let started = self.registry.start_as(alias, spec, run.as_ref(), size, by);
        // A shared workspace or computer has it at once, not at the link's next beat.
        if started.is_ok() && self.sharing() {
            self.publish();
        }
        session_reply(started, "start_failed")
    }

    fn rename_session(&self, id: &SessionId, alias: Alias) -> Result<SessionInfo, SessionError> {
        let renamed = self.registry.rename(id, alias)?;
        if self.sharing() {
            self.publish();
        }
        Ok(renamed)
    }

    fn describe_session(&self, target: &str, text: &str) -> Response {
        let description = match weavr_session::Description::new(text) {
            Ok(description) => Some(description),
            Err(weavr_session::DescriptionError::Empty) => None,
            Err(_) => {
                return refusal("invalid_description");
            }
        };
        let info = match self.target(target) {
            Ok(info) => info,
            Err(reply) => return reply,
        };
        let described = self.registry.describe(&info.id, description);
        if described.is_ok() && self.sharing() {
            self.publish();
        }
        session_reply(described, "describe_failed")
    }

    fn telling(&self) -> std::sync::MutexGuard<'_, Telling> {
        self.telling
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// What a share request names: its scope, the workspace's key, and the name people see.
    fn share_scope(
        &self,
        what: &ShareWhat,
    ) -> Result<(weavr_policy::Scope, Option<String>, String), Response> {
        use weavr_policy::Scope;
        match what {
            ShareWhat::Session(target) => match self.target(target)? {
                info if info.state == SessionState::Running => Ok((
                    Scope::Session(info.id.to_string()),
                    None,
                    info.alias.to_string(),
                )),
                _ => Err(Response::NotFound),
            },
            ShareWhat::Workspace(path) => {
                let key = weavr_session::workspace_key(path);
                let same = |p: &std::path::Path| weavr_session::workspace_key(p) == key;
                let stored = self.registry.workspaces().unwrap_or_default();
                let stored = stored.into_iter().map(|(p, _)| p).find(|p| same(p));
                let running = || self.running_views().into_iter().map(|s| s.workspace);
                let Some(found) = stored.or_else(|| running().find(|p| same(p))) else {
                    return Err(Response::NotFound);
                };
                let title = self.registry.layout_of(&found).ok().flatten();
                let folder = found.file_name().map(|n| n.to_string_lossy().into_owned());
                let name = title.and_then(|l| l.title).or(folder);
                // The name goes out; the path it comes from does not (P-6).
                let name = short_name(&name.unwrap_or_default());
                let scope = crate::grants::workspace_scope(&self.paths, &key);
                Ok((scope, Some(key), name))
            }
            ShareWhat::Device => {
                let name = crate::account::load(&self.paths).map(|a| a.device_name);
                Ok((Scope::Device, None, short_name(&name.unwrap_or_default())))
            }
        }
    }

    /// Starts a session or an agent; `by` is the session it is asked from.
    fn start_request(&self, request: Request, by: Option<&SessionId>) -> Response {
        match request {
            Request::StartSession {
                alias,
                program,
                args,
                cwd,
                cols,
                rows,
            } => {
                let Ok(alias) = alias.as_deref().map(Alias::given).transpose() else {
                    return refusal("invalid_alias");
                };
                let on = self.history_bar.is_on();
                let args = weavr_adapter::from_a_list(program.as_deref(), &args, on);
                let spec = CommandSpec { program, args, cwd };
                self.start_session_as(alias, spec, None, TermSize { cols, rows }, by)
            }
            Request::StartAgent {
                tool,
                model,
                task,
                alias,
                cwd,
                cols,
                rows,
            } => {
                let wanted = starting::Wanted {
                    tool,
                    model,
                    task,
                    alias,
                    cwd,
                };
                self.start_agent(&wanted, TermSize { cols, rows }, by)
            }
            _ => refusal("unsupported_request"),
        }
    }

    /// The session from inside which `caller` runs, if that can be told (`session-10`, D-5).
    fn session_of(&self, caller: &Caller) -> Option<SessionId> {
        let pid = caller
            .pid()
            .filter(|_| caller.in_session() != Some(false))?;
        let table = crate::platform::processes().ok()?;
        let sessions = self.registry.list();
        let running = sessions.iter().filter(|s| s.state == SessionState::Running);
        let roots: Vec<(u32, &SessionId)> = running
            .filter_map(|s| Some((self.registry.pid(&s.id)?, &s.id)))
            .collect();
        let pids: Vec<u32> = roots.iter().map(|(pid, _)| *pid).collect();
        let root = crate::grants::nearest_root(&table, pid, &pids)?;
        roots
            .into_iter()
            .find_map(|(pid, id)| (pid == root).then(|| id.clone()))
    }

    /// Process ids of the sessions this service runs.
    fn session_pids(&self) -> Vec<u32> {
        self.registry
            .list()
            .iter()
            .filter(|s| s.state == SessionState::Running)
            .filter_map(|s| self.registry.pid(&s.id))
            .collect()
    }

    /// Whether `caller` answers a teammate's question now: in the session that has it, or in the
    /// separate run this service started for it. That teammate is not to reach further with the
    /// owner's rights (`adapter-3` K-8).
    fn answers(&self, caller: &Caller) -> Answers {
        let (Some(pid), Ok(table)) = (caller.pid(), crate::platform::processes()) else {
            // Not to be told who asks: it counts only while there is an answer it could be part of.
            return match self.conversations.working() {
                true => Answers::Perhaps,
                false => Answers::No,
            };
        };
        let sessions = self.session_pids();
        let below = |roots: &[u32]| crate::grants::descends_from(&table, pid, roots);
        let left = crate::grants::left_a_session(&table, pid);
        if !left && !below(&sessions) && below(&[std::process::id()]) {
            return Answers::Yes;
        }
        let answering = self.conversations.answering();
        if answering.is_empty() {
            return Answers::No;
        }
        let answering = self.pids_of(&answering);
        let marked = marked(&table, pid, caller);
        within(&table, pid, marked, &sessions, &answering)
    }

    /// The processes of those of these sessions that run.
    fn pids_of<'a>(&self, sessions: impl IntoIterator<Item = &'a String>) -> Vec<u32> {
        let pid_of = |id: &String| {
            let id = weavr_session::SessionId::parse(id).ok()?;
            self.registry.pid(&id)
        };
        sessions.into_iter().filter_map(pid_of).collect()
    }

    /// Whether `caller` runs in a terminal that a teammate may type in, or in which one typed:
    /// what they start there is not to reach further than that terminal (`remote-2` R-17). After
    /// its end what came from some terminal and is below none any more still counts.
    fn others_type_in(&self, caller: &Caller) -> Answers {
        let sessions = self.remote.others_type_in();
        if sessions.is_empty() {
            return Answers::No;
        }
        let process = caller.pid().zip(crate::platform::processes().ok());
        let process = process.as_ref().map(|(pid, table)| (*pid, &table[..]));
        let marked = match process {
            Some((pid, table)) => marked(table, pid, caller),
            None => caller.in_session(),
        };
        let held = self.pids_of(&sessions);
        typed_in(process, marked, &self.session_pids(), &held)
    }

    /// As [`refused_from`]; what a caller asked itself on this connection it may follow.
    fn refused_from(&self, request: &Request, caller: &Caller) -> Option<Answers> {
        match request {
            Request::Conversation { request_id } if self.askers.asked(request_id, caller) => None,
            _ => refused_from(request),
        }
    }

    /// Refuses a caller that is no person, or cannot be told to be one (OQ-19).
    fn person_check(&self, caller: &Caller) -> Result<(), Response> {
        crate::grants::person_check(caller, &self.session_pids()).map_err(|code| {
            tracing::warn!(code, "a person's request refused: not from a person");
            refusal(code)
        })
    }

    /// The requests only a person may make ([`person::only`]); the caller was checked.
    fn person_request(&self, request: Request) -> Response {
        match request {
            Request::UpdateNow => self.runtime.block_on(self.updates.now()),
            Request::UpdateAutomatic { on } => self.updates.automatic(on),
            Request::HistoryBarSet { on } => self.history_bar.set(on, &self.registry),
            Request::AwakeSet { on } => self.awake.set(on),
            Request::Servers => self.servers_shown(),
            Request::ServerSet { name, on } => match self.servers.set(&name, on) {
                Ok(()) => self.servers_shown(),
                Err(code) => refusal(code),
            },
            Request::ServerShow {
                name,
                session,
                cwd,
                cols,
                rows,
            } => self.show_server(&name, session.as_deref(), cwd, TermSize { cols, rows }),
            Request::ServerStart {
                name,
                workspace,
                tool,
                cwd,
                cols,
                rows,
            } => self.start_on_server(&name, (workspace, tool), cwd, TermSize { cols, rows }),
            Request::AgentEntries => self.entries(),
            Request::AgentEntrySet { entry } => self.set_entry(*entry),
            Request::ShellCommandRead { name } => self.read_shell_command(&name),
            Request::TokenCounts { days } => self.token_counts(days),
            Request::CountTokens { entry, on } => self.count_tokens(&entry, on),
            Request::AgentEntryRemove { id } => self.remove_entry(&id),
            Request::AgentEntriesAll { may, first } => self.set_all_entries(may, first),
            Request::StartEntry {
                entry,
                alias,
                cwd,
                cols,
                rows,
            } => self.start_entry(&entry, alias, cwd, TermSize { cols, rows }),
            Request::Jobs => self.scheduled.list(),
            Request::JobSet { job } => self.scheduled.set(job),
            Request::JobDelete { id } => self.scheduled.delete(&id),
            Request::JobRun { id } => self.run_job(&id),
            Request::Artifacts => self.artifacts.list(),
            Request::ArtifactsSet { settings } => self.artifacts.set(settings),
            Request::ArtifactPin { id, on } => self.artifacts.pin(&id, on),
            Request::ArtifactDelete { id } => self.artifacts.delete(id.as_deref()),
            #[cfg(feature = "lock-messages")]
            Request::ReadNotesSet { on } => self.talk.set_read_notes(on),
            Request::Usage { look } => self.usage(look),
            Request::ToolVersions => self.tool_versions(),
            Request::ChatOpen {
                target,
                drops_text,
                begins,
                cols,
                rows,
            } => self.chat_open(&target, drops_text, begins, TermSize { cols, rows }),
            Request::ChatClose { target, cols, rows } => {
                self.chat_close(&target, TermSize { cols, rows })
            }
            Request::ChatRead {
                target,
                after,
                wait_ms,
            } => self.chat_read(&target, after, Duration::from_millis(wait_ms.into())),
            Request::ChatSay { target, text } => self.chat_say(&target, &text),
            Request::ChatAnswer {
                target,
                question,
                yes,
            } => self.chat_answer(&target, &question, yes),
            Request::ChatMode { target, mode } => self.chat_mode(&target, mode),
            Request::ChatStop { target } => self.chat_stop(&target),
            Request::ChatOffers { target } => self.chat_offers(&target),
            Request::ChatModel { target, model } => self.chat_model(&target, &model),
            Request::CountAsk => self.count.ask(self.updates.off()),
            Request::CountAnswer { question, yes } => self.count.answer(question, yes),
            Request::CountApp { version, mods } => self.count.app_open(&version, &mods),
            Request::Grant {
                grantee,
                what,
                capabilities,
                duration_secs,
                mode,
                team,
            } => {
                // The server finds people by their login (`conversation-10` N-11).
                let names_one = |login: &String| self.talk.is_one_person(login);
                if !grantee.as_ref().is_none_or(names_one) {
                    return refusal("login_changed");
                }
                let (scope, workspace, alias) = match self.share_scope(&what) {
                    Ok(found) => found,
                    Err(reply) => return reply,
                };
                let grant = crate::grants::NewGrant {
                    grantee,
                    scope,
                    workspace,
                    alias,
                    capabilities,
                    length: duration_secs
                        .map_or(weavr_policy::Length::Unlimited, weavr_policy::Length::Secs),
                    mode,
                    team,
                };
                let make = |g: &_| crate::grants::make(&self.paths, &self.runtime, g);
                let reply = if grant.is_live() {
                    self.share_live(&grant, make)
                } else {
                    crate::grants::create(&self.paths, &self.runtime, &grant)
                };
                self.shares_changed();
                reply
            }
            Request::Revoke {
                grant_id,
                capability,
            } => {
                let reply = self.revoke_grant(&grant_id, capability.as_deref());
                self.shares_changed();
                reply
            }
            Request::RevokeSession { target } => {
                // A session that already ended can still have its grants taken back by id.
                let id = match self.target(&target) {
                    Ok(info) => info.id.to_string(),
                    Err(_) if target.starts_with("ses_") => target,
                    Err(reply) => return reply,
                };
                let reply = self.revoke_session_grants(&id);
                self.shares_changed();
                reply
            }
            Request::ReloadAccount => self.reload_account(),
            Request::PersonCheck => Response::Json {
                value: serde_json::Value::Null,
            },
            Request::InboxAccept { request_id } => self.conversations.accept(&request_id),
            Request::InboxDecline { request_id } => self.conversations.decline(&request_id, false),
            Request::InboxDiscard { request_id } => self.conversations.decline(&request_id, true),
            Request::InboxRelease { request_id, text } => {
                self.conversations.release(&request_id, text)
            }
            Request::RemoteSet { on } => self.remote_set(on),
            Request::TalkSend {
                team,
                to,
                login,
                text,
            } => (self.talk).send_to(&team, to.as_deref(), login.as_deref(), &text),
            Request::TalkRead { room } => {
                let read = self.talk.read(&room);
                self.tell_what_was_read();
                read
            }
            Request::TalkCommands { names, own } => self.talk.show_commands(names, own),
            #[cfg(feature = "lock-messages")]
            Request::TalkGiven { message, account } => {
                self.talk.given(&message, account.as_deref());
                Response::Saved
            }
            #[cfg(feature = "lock-messages")]
            Request::ComputerConfirm { .. }
            | Request::CodeShow { .. }
            | Request::CodeEnter { .. } => self.computer_request(request),
            Request::RemoteApproval { on, browser } => self.remote_approval(on, browser.as_deref()),
            Request::RemoteMessages { on, browser } => self.remote_messages(on, browser.as_deref()),
            Request::RemoteNotices { on } => self.notices.set(on),
            Request::RemotePair => self.remote_pair(),
            Request::DecidedInBrowser => Response::DecidedInBrowser {
                request_ids: self.conversations.browser_news(),
            },
            Request::Describe {
                target,
                description,
            } => self.describe_session(&target, &description),
            other => self.change_account(other),
        }
    }
}

/// Whether a caller is part of an answer to a teammate's question, or of what a teammate types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Answers {
    No,
    /// Nobody can tell who it is, and it could be.
    Perhaps,
    Yes,
}

/// [`Caller::in_session`] for the program `pid`; what a session left behind here came from one,
/// whatever its environment says (ADR-0010).
fn marked(table: &[weavr_adapter::ProcInfo], pid: u32, caller: &Caller) -> Option<bool> {
    match crate::grants::left_a_session(table, pid) {
        true => Some(true),
        false => caller.in_session(),
    }
}

/// Whether the program `pid` runs in one of the terminals `held`, which are among `sessions`;
/// all of them by their processes. `marked`: [`marked`].
fn within(
    table: &[weavr_adapter::ProcInfo],
    pid: u32,
    marked: Option<bool>,
    sessions: &[u32],
    held: &[u32],
) -> Answers {
    if crate::grants::descends_from(table, pid, held) {
        return Answers::Yes;
    }
    match (crate::grants::descends_from(table, pid, sessions), marked) {
        (true, _) | (_, Some(false)) => Answers::No,
        // From some session, but no longer below any: it could be that one.
        (_, Some(true)) => Answers::Yes,
        // Its owner's too, as in a terminal of the administrator.
        (_, None) => Answers::Perhaps,
    }
}

/// The same for the terminals others type in, of which at least one was there: `held` are those
/// that still run. `process`: the caller's id and all processes, if they can be told.
fn typed_in(
    process: Option<(u32, &[weavr_adapter::ProcInfo])>,
    marked: Option<bool>,
    sessions: &[u32],
    held: &[u32],
) -> Answers {
    let found = process.map(|(pid, table)| within(table, pid, marked, sessions, held));
    match found.unwrap_or(Answers::Perhaps) {
        // Nobody can tell who it is: that counts only while such a terminal runs.
        Answers::Perhaps if held.is_empty() => Answers::No,
        found => found,
    }
}

/// An answer that says no more than that there is one.
fn nothing() -> Response {
    Response::Json {
        value: serde_json::Value::Null,
    }
}

/// From when on `request` is refused to a caller; `None`: never for that reason.
fn refused_from(request: &Request) -> Option<Answers> {
    match request {
        // What reaches other sessions, or ends them.
        Request::MayAsk
        | Request::AskRemote { .. }
        | Request::AskAgent { .. }
        | Request::StartSession { .. }
        | Request::StartAgain { .. }
        | Request::StartAgent { .. }
        | Request::OpenWorkspace { empty: false, .. }
        | Request::Attach { .. }
        | Request::Terminate { .. }
        | Request::StopDaemon => Some(Answers::Perhaps),
        // What its owner arranged, and what others asked them. An owner who cannot be told from
        // others must not lose these while a question is answered.
        Request::Rename { .. }
        | Request::OpenWorkspace { .. }
        | Request::RenameWorkspace { .. }
        | Request::OrderWorkspaces { .. }
        | Request::ForgetWorkspace { .. }
        | Request::SaveLayout { .. }
        | Request::CancelRequest { .. }
        | Request::RemoteSet { .. }
        | Request::RemoteForget { .. }
        | Request::RemoteRename { .. }
        | Request::RemoteApproval { .. }
        | Request::RemoteMessages { .. }
        | Request::RemoteNotices { .. }
        | Request::Conversation { .. }
        | Request::Conversations
        | Request::Questions
        | Request::OpenQuestions
        | Request::Inbox
        | Request::InboxShow { .. }
        | Request::Talk { .. }
        | Request::Computers { .. }
        // What other agents run, and what they wrote (`adapter-11` K-6).
        | Request::Work { .. }
        | Request::AgentExplain { .. } => Some(Answers::Yes),
        _ => None,
    }
}

impl Handler for DaemonHandler {
    /// Neither a teammate's question nor what a teammate types reaches other sessions with their
    /// owner's rights (WR-SEC-03).
    fn refuses(&self, request: &Request, caller: &Caller) -> Option<Response> {
        let from = self.refused_from(request, caller)?;
        let code = if self.answers(caller) >= from {
            "answering_question"
        } else if self.others_type_in(caller) >= from {
            "shared_to_type"
        } else {
            return None;
        };
        tracing::warn!(
            code,
            "a request refused: from a session that is not to reach further"
        );
        Some(refusal(code))
    }

    fn handle_from(&self, request: Request, caller: Caller) -> Response {
        if person::only(&request) {
            return match self.person_check(&caller) {
                Ok(()) => self.person_request(request),
                Err(refused) => refused,
            };
        }
        if let Some(refusal) = self.refuses(&request, &caller) {
            return refusal;
        }
        match request {
            // Its name stands in the sign and in every list of who sees what (`remote-2` R-19).
            Request::Rename { ref target, .. } => {
                let live = |s: SessionInfo| self.remote.shares_live(s.id.as_str());
                let may = match self.target(target).is_ok_and(live) {
                    true => self.person_check(&caller),
                    false => Ok(()),
                };
                may.map_or_else(|refused| refused, |()| self.handle(request))
            }
            Request::StartSession { .. } | Request::StartAgent { .. } => {
                let by = self.session_of(&caller);
                if self.is_too_deep(by.as_ref()) {
                    return refusal("started_too_deep");
                }
                let start = || self.start_request(request, by.as_ref());
                self.starts.counted(self, &caller, start)
            }
            Request::UsageTold { limits } => self.usage_told(limits, &caller),
            Request::RemoteStatus {} => {
                self.windows.told(caller.pid());
                self.remote_status()
            }
            Request::PersonHere => {
                self.sizes
                    .presence()
                    .said(caller.pid(), std::time::Instant::now());
                nothing()
            }
            Request::OpenWorkspace {
                path,
                cols,
                rows,
                empty: true,
                ended,
                go_on,
                unseen,
            } => {
                let open = |go_on| Request::OpenWorkspace {
                    path: path.clone(),
                    cols,
                    rows,
                    empty: true,
                    ended,
                    go_on,
                    unseen,
                };
                // Too much was started from inside sessions already: it still opens.
                let full = refusal("too_many_started");
                let started = go_on.is_some().then(|| {
                    let start = || self.handle(open(go_on));
                    self.starts.counted(self, &caller, start)
                });
                started
                    .filter(|reply| *reply != full)
                    .unwrap_or_else(|| self.handle(open(None)))
            }
            Request::StartAgain { .. } | Request::OpenWorkspace { .. } => {
                self.starts.counted(self, &caller, || self.handle(request))
            }
            Request::AskRemote { .. } => {
                let reply = self.handle(request);
                self.askers.note(&reply, &caller);
                reply
            }
            Request::Conversation { request_id } => {
                let person = || {
                    self.askers.asked(&request_id, &caller)
                        || crate::grants::person_check(&caller, &self.session_pids()).is_ok()
                };
                self.conversations.show_sent(&request_id, person)
            }
            Request::Agents
            | Request::AgentFeatures { .. }
            | Request::AskAgent { .. }
            | Request::AgentTools
            | Request::AgentExplain { .. }
            | Request::AgentTemplate { .. } => self.agents_request(request, &caller),
            Request::Stages => match self.stages(&caller) {
                Ok(stages) => Response::Stages { stages },
                Err(refused) => refused,
            },
            Request::AgentStages => match self.stages(&caller) {
                Ok(stages) => Response::Json {
                    value: serde_json::json!(stages),
                },
                Err(refused) => refused,
            },
            other => self.handle(other),
        }
    }

    fn lost_sessions(&self) -> Vec<SessionView> {
        self.registry
            .take_unreported_lost()
            .map(|lost| views(&lost))
            .unwrap_or_default()
    }

    fn sizes(&self) -> Arc<SizeHub> {
        Arc::clone(&self.sizes)
    }

    fn seat(
        &self,
        session: &str,
        process: &Arc<weavr_session::PtyProcess>,
        program: Option<u32>,
    ) -> crate::sizes::Seat {
        if !self.sizes.shown_by(program) {
            program.into_iter().for_each(|p| self.windows.begins(p));
            let presence = self.sizes.presence();
            let now = std::time::Instant::now();
            presence.forget(now, |program| self.sizes.shown_by(program));
        }
        self.sizes.local_of(session, process, program)
    }

    /// An agent is not to stand in for a sign that nobody sees.
    fn sign_window(&self, caller: &Caller) -> Result<SignWindow, Response> {
        let shows = || self.windows.open_for(caller.pid());
        self.person_check(caller).map(|()| shows())
    }

    fn attach_target(
        &self,
        target: &str,
    ) -> Result<(SessionView, Arc<weavr_session::PtyProcess>), Response> {
        let info = self.target(target)?;
        if self.registry.piped(&info.id).is_some() {
            return Err(refusal("open_as_chat"));
        }
        let process = self.registry.process(&info.id).ok_or(Response::NotFound)?;
        Ok((view_with_program(&self.registry, &info), process))
    }

    fn ended_target(&self, target: &str) -> Option<(SessionView, Arc<weavr_session::LastScreen>)> {
        match self.registry.ended(target) {
            Some((info, last)) => Some((self.whole_view(&info), last)),
            None => {
                let (view, empty) = self.without_screen(target)?;
                Some((view, Arc::new(empty)))
            }
        }
    }

    fn continues(&self, session: &str) -> Option<weavr_types::Continues> {
        self.continues_in(&SessionId::parse(session).ok()?)
    }

    fn handle(&self, request: Request) -> Response {
        // Only answered through `handle_from`, which checks the caller first.
        if person::only(&request) {
            return refusal("caller_unverified");
        }
        match request {
            Request::LinkStatus => Response::Link {
                state: self.link.state(),
            },
            Request::Unsupported => refusal("unsupported_request"),
            Request::Shutdown { .. } => refusal("not_first_message"),
            Request::RemoteStatus {} => self.remote_status(),
            Request::UpdateStatus { look } => self.runtime.block_on(self.updates.status(look)),
            Request::HistoryBar => self.history_bar.status(),
            Request::Awake => self.awake.status(),
            // Only answered through `handle_from`, which knows the caller.
            Request::UsageTold { .. } => refusal("caller_unverified"),
            #[cfg(feature = "lock-messages")]
            Request::ReadNotes => self.talk.read_notes(),
            Request::CountStatus => self.count.status(),
            Request::CountAnswer { question, yes } => self.count.answer(question, yes),
            Request::RemoteSet { on } => self.remote_set(on),
            Request::RemoteForget { browser } => self.remote_forget(&browser),
            Request::RemoteRename { browser, name } => self.remote_rename(&browser, &name),
            Request::RemoteApproval { on, browser } => self.remote_approval(on, browser.as_deref()),
            Request::RemoteMessages { on, browser } => self.remote_messages(on, browser.as_deref()),
            Request::RemoteNotices { on } => self.notices.set(on),
            // The one is refused in `handle_from` when it may not, the other is noted there.
            Request::MayAsk | Request::PersonHere => nothing(),
            Request::AskRemote {
                owner,
                alias,
                session_id,
                text,
                tell,
            } => self
                .conversations
                .ask((&owner, &alias, &session_id), &text, tell),
            Request::Conversation { request_id } => {
                self.conversations.show_sent(&request_id, || false)
            }
            Request::Work { id } => {
                let work = self.work(&id);
                work.map_or(Response::NotFound, |work| Response::Work { work })
            }
            Request::SharesHere => Response::Shares {
                shares: crate::grants::for_surfaces(crate::grants::local_copy(&self.paths)),
            },
            Request::Questions => Response::Questions {
                questions: self.conversations.questions(),
            },
            Request::OpenQuestions => Response::Json {
                value: serde_json::json!(self.conversations.questions()),
            },
            Request::Conversations => self.conversations.list_sent(),
            Request::CancelRequest { request_id } => self.conversations.cancel(&request_id),
            Request::Talk { known, sealed } => self.talk.list_for(known, sealed),
            #[cfg(feature = "lock-messages")]
            Request::Computers { team } => self.known_people(team.as_deref()),
            Request::Inbox => self.conversations.list_inbox(),
            Request::InboxShow { request_id } => self.conversations.show_incoming(&request_id),
            Request::Hello { .. } => refusal("already_connected"),
            // The IPC layer turns an attach into a stream; a resize only means something there.
            Request::Attach { .. } | Request::Resize { .. } => refusal("not_attached"),
            Request::ListSessions => Response::Sessions {
                sessions: views_with_pids(&self.registry, &self.registry.list()),
            },
            Request::Resolve { target } => match self.target(&target) {
                Ok(info) => Response::Session {
                    session: Box::new(ipc::view(&info)),
                },
                Err(reply) => reply,
            },
            Request::StartSession { .. } | Request::StartAgent { .. } => {
                self.start_request(request, None)
            }
            Request::GoingOn { sessions } => self.going_on_now(&sessions),
            Request::StartAgain {
                session,
                going_on,
                cols,
                rows,
            } => {
                // Another surface may let the same one go on in this moment.
                let _alone = self.going();
                self.start_again(&session, going_on, TermSize { cols, rows })
            }
            Request::Terminate { target } => match self.target(&target) {
                Ok(info) => session_reply(self.registry.terminate(&info.id), "terminate_failed"),
                Err(reply) => reply,
            },
            Request::Rename { target, alias } => {
                let Ok(alias) = Alias::given(&alias) else {
                    return refusal("invalid_alias");
                };
                match self.target(&target) {
                    Ok(info) => {
                        session_reply(self.rename_session(&info.id, alias), "rename_failed")
                    }
                    Err(reply) => reply,
                }
            }
            Request::OpenWorkspace {
                path,
                cols,
                rows,
                go_on,
                unseen: true,
                ..
            } => self.go_on_unseen(&path, go_on, TermSize { cols, rows }),
            Request::OpenWorkspace {
                path,
                cols,
                rows,
                empty,
                ended,
                go_on,
                unseen: false,
            } => {
                // While something goes on, the panes still name what it was before.
                let _alone = self.going();
                let size = TermSize { cols, rows };
                let shell = (!empty).then_some(size);
                match self.registry.open_workspace(&path, shell, ended) {
                    Ok((path, mut layout)) => {
                        let went_on = match go_on.filter(|_| ended) {
                            Some(away) => self.go_on_in(&path, &mut layout, &away, size),
                            None => Vec::new(),
                        };
                        let sessions = self.sessions_in(&layout, ended);
                        Response::Workspace {
                            path,
                            revision: weavr_session::revision(&layout),
                            layout: Box::new(layout),
                            sessions,
                            went_on,
                        }
                    }
                    Err(e) => session_reply(Err(e), "open_workspace_failed"),
                }
            }
            Request::OrderWorkspaces { paths } => match self.registry.order_workspaces(&paths) {
                Ok(()) => Response::Saved,
                Err(e) => refusal(&format!("order_workspaces_failed: {e}")),
            },
            Request::ListWorkspaces => match self.registry.workspaces_with_places() {
                Ok(list) => Response::Workspaces {
                    workspaces: list
                        .into_iter()
                        .map(|(path, updated_at_ms, place)| {
                            let layout = self.registry.layout_of(&path).ok().flatten();
                            let tabs = layout.as_ref().map_or(0, |l| l.tabs.len());
                            let sessions_running = self.running_in(&path, layout.as_ref());
                            WorkspaceView {
                                path,
                                title: layout.and_then(|l| l.title),
                                tabs,
                                sessions_running,
                                updated_at_ms,
                                place,
                            }
                        })
                        .collect(),
                },
                Err(e) => refusal(&format!("list_workspaces_failed: {e}")),
            },
            Request::RenameWorkspace { path, title } => {
                match self.registry.rename_workspace(&path, &title) {
                    Ok(true) => Response::Saved,
                    Ok(false) => Response::NotFound,
                    Err(e) => refusal(&format!("rename_workspace_failed: {e}")),
                }
            }
            Request::ForgetWorkspace { path } => match self.registry.forget_workspace(&path) {
                Ok(0) => Response::Saved,
                Ok(_) => refusal("workspace_in_use"),
                Err(e) => refusal(&format!("forget_workspace_failed: {e}")),
            },
            Request::SaveLayout {
                path,
                layout,
                revision,
                knows_pins,
            } => match self
                .registry
                .save_layout(&path, layout, revision, knows_pins)
            {
                Ok(Some(stored)) if revision.is_some() => Response::LayoutSaved {
                    revision: weavr_session::revision(&stored),
                },
                Ok(Some(_)) => Response::Saved,
                Ok(None) => refusal("layout_changed"),
                Err(e) => refusal(&format!("save_layout_failed: {e}")),
            },
            Request::StopDaemon => {
                if let Ok(seen) = self.agents_seen() {
                    self.note_tools(&seen, true);
                }
                for session in self
                    .registry
                    .list()
                    .into_iter()
                    .filter(|s| s.state == SessionState::Running)
                {
                    let _ = self.registry.stop(&session.id);
                }
                let shutdown = Arc::clone(&self.shutdown);
                std::thread::spawn(move || {
                    std::thread::sleep(STOP_GRACE);
                    shutdown.notify_one();
                });
                Response::Stopped
            }
            other => self.read_account(other),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::{Answers, Request, SeenAgent, Telling};

    /// In one of these terminals, in another, in none, or nobody knows.
    #[test]
    fn a_caller_is_placed_by_its_processes_and_its_mark() {
        let p = |pid, parent| weavr_adapter::ProcInfo {
            pid,
            parent,
            name: "x".into(),
            command_line: String::new(),
        };
        // The service (1) has the terminals 10 and 20; 30 is the owner's own shell, and what
        // started 41 is gone.
        let table = [
            p(10, 1),
            p(11, 10),
            p(20, 1),
            p(21, 20),
            p(30, 2),
            p(41, 40),
        ];
        for (pid, marked, is) in [
            (10, Some(true), Answers::Yes),
            (11, Some(true), Answers::Yes),
            (11, None, Answers::Yes),
            (21, Some(true), Answers::No),
            (21, None, Answers::No),
            (30, Some(false), Answers::No),
            (30, None, Answers::Perhaps),
            (41, Some(true), Answers::Yes),
        ] {
            let found = super::within(&table, pid, marked, &[10, 20], &[10]);
            assert_eq!(found, is, "{pid} {marked:?}");
        }
        // The terminal has ended. What it left behind is below none any more, and nobody can
        // say that it is not from there.
        for (pid, marked, is) in [
            (21, Some(true), Answers::No),
            (30, Some(false), Answers::No),
            (30, None, Answers::No),
            (41, Some(true), Answers::Yes),
        ] {
            let found = super::typed_in(Some((pid, &table)), marked, &[20], &[]);
            assert_eq!(found, is, "{pid} {marked:?}");
        }
        assert_eq!(super::typed_in(None, None, &[20], &[]), Answers::No);
        let runs = |process| super::typed_in(process, None, &[10, 20], &[10]);
        assert_eq!(runs(None), Answers::Perhaps);
        assert_eq!(runs(Some((30, &table[..]))), Answers::Perhaps);
    }

    /// Who cannot be told from others keeps what is their own, and still cannot end the service
    /// while a question is answered.
    #[test]
    fn an_owner_nobody_can_identify_keeps_their_layout() {
        let least = |request| super::refused_from(&request);
        assert_eq!(least(Request::StopDaemon), Some(Answers::Perhaps));
        assert_eq!(least(Request::Inbox), Some(Answers::Yes));
        assert_eq!(least(Request::RemoteSet { on: false }), Some(Answers::Yes));
        let (on, browser) = (false, None);
        let approval = Request::RemoteApproval { on, browser };
        assert_eq!(least(approval), Some(Answers::Yes));
        assert_eq!(least(Request::ListSessions), None);
        assert!(Answers::No < Answers::Perhaps && Answers::Perhaps < Answers::Yes);
    }

    /// `adapter-11` K-6: a teammate's question does not learn what other agents run.
    #[test]
    fn an_answer_does_not_look_into_the_work_of_others() {
        let least = |request| super::refused_from(&request);
        let work = Request::Work { id: "task".into() };
        let explain = Request::AgentExplain {
            target: "api".into(),
        };
        assert_eq!(least(work), Some(Answers::Yes));
        assert_eq!(least(explain), Some(Answers::Yes));
    }

    /// `conversation-4`: nor what people of a team write to each other. Reading and sending are a
    /// person's, which the run that answers a question is not.
    #[test]
    fn an_answer_does_not_look_into_messages_between_people() {
        let list = Request::Talk {
            known: None,
            sealed: true,
        };
        assert_eq!(super::refused_from(&list), Some(Answers::Yes));
        let room = "team_1".to_owned();
        assert!(super::person::only(&Request::TalkRead { room }));
        let (team, text) = ("team_1".to_owned(), "hello".to_owned());
        let (to, login) = (None, None);
        let send = Request::TalkSend {
            team,
            to,
            login,
            text,
        };
        assert!(super::person::only(&send));
        let (names, own) = (vec!["review".to_owned()], Vec::new());
        assert!(super::person::only(&Request::TalkCommands { names, own }));
    }

    /// `conversation-10` N-12 and M-8: what makes a computer known, or lets it start work, is a
    /// person's. Whom one knows can be read.
    #[test]
    fn n_12_only_a_person_confirms_and_compares_computers() {
        let device = "dev_1".to_owned();
        let code = crate::ipc::PairCode("7K3M-Q2XV-9TBD-H4NE".into());
        let message = "msg_1".to_owned();
        for request in [
            Request::ComputerConfirm { device },
            Request::CodeShow { account: None },
            Request::CodeEnter {
                code,
                account: None,
                device: None,
            },
            Request::TalkGiven {
                message,
                account: None,
            },
        ] {
            assert!(super::person::only(&request), "{request:?}");
        }
        assert!(!super::person::only(&Request::Computers { team: None }));
    }

    /// `adapter-9` G-1: calling itself so makes no program the tool.
    #[test]
    fn a_name_that_a_program_gives_itself_is_not_the_tool() {
        let session = serde_json::json!({"id": "ses_1", "alias": "a", "workspace": "/w",
            "pid": 7, "state": "running", "started_at_ms": 0, "exit_code": null});
        let mut seen = SeenAgent {
            session: serde_json::from_value(session).unwrap(),
            agent: "claude-code".into(),
            name: "claude-code".into(),
            known: false,
            pid: 7,
            stage: None,
            background: None,
            covered: false,
        };
        assert_eq!(seen.provider(), None);
        seen.known = true;
        assert_eq!(seen.provider(), Some(weavr_types::Provider::ClaudeCode));
    }

    #[test]
    fn one_listing_at_a_time_and_the_last_request_is_never_lost() {
        let mut t = Telling::default();
        assert!(t.begin());
        assert!(!t.begin() && !t.begin(), "the one at work takes it");
        assert!(t.again(), "once more for both");
        assert!(!t.again(), "then it is done");
        assert!(t.begin(), "and the next one starts");
        assert!(!t.again());
    }

    /// `session-10`, H-5: standing in a shared workspace shares nothing.
    #[test]
    fn a_share_of_a_workspace_does_not_reach_a_helper_in_another_folder() {
        let dir = tempfile::tempdir().unwrap();
        let paths = weavr_client::StatePaths::at(dir.path());
        let folder = |name: &str| dir.path().join(name);
        let shop = weavr_session::workspace_key(&folder("shop-api"));
        let share = serde_json::json!([{"id": "grt_1", "team_id": "team_1", "team": "core",
            "grantee": "elif", "scope": {"kind": "workspace", "id": "wsp_1"}, "workspace": shop,
            "capabilities": ["discover", "ask"], "unlimited": true}]);
        std::fs::write(dir.path().join("grants.json"), share.to_string()).unwrap();
        let view = |id: &str, place: &str, home: Option<&str>| {
            let mut view: super::SessionView = serde_json::from_value(serde_json::json!({
                "id": id, "alias": id, "workspace": folder(place), "state": "running",
                "started_at_ms": 0, "exit_code": null}))
            .unwrap();
            view.home = home.map(folder);
            view
        };
        let running = [
            view("ses_1", "shop-api", None),
            view("ses_2", "web-shop", Some("shop-api")),
            view("ses_3", "shop-api", Some("web-shop")),
        ];
        let told = super::directory(&paths, &running, &[]).sessions;
        let told: Vec<&str> = told.iter().map(|s| s.session_id.as_str()).collect();
        assert_eq!(told, ["ses_1", "ses_3"]);
    }

    /// `session-21` H-9: a shared folder, and a shared computer, leave out what shows a server.
    #[test]
    fn a_server_that_is_shown_in_a_shared_workspace_is_told_to_nobody() {
        let dir = tempfile::tempdir().unwrap();
        let paths = weavr_client::StatePaths::at(dir.path());
        let shop = dir.path().join("mağaza");
        let key = weavr_session::workspace_key(&shop);
        let share = |id: &str, scope: serde_json::Value| {
            serde_json::json!({"id": id, "team_id": "team_1", "team": "core", "grantee": "elif",
                "scope": scope, "workspace": key, "capabilities": ["discover", "ask"],
                "unlimited": true})
        };
        let wide = [
            share(
                "grt_1",
                serde_json::json!({"kind": "workspace", "id": "wsp_1"}),
            ),
            share("grt_2", serde_json::json!({"kind": "device"})),
        ];
        let write = |all: &[serde_json::Value]| {
            let text = serde_json::json!(all).to_string();
            std::fs::write(dir.path().join("grants.json"), text).unwrap();
        };
        write(&wide);
        let view = |id: &str, args: Vec<String>| -> super::SessionView {
            serde_json::from_value(serde_json::json!({"id": id, "alias": id, "workspace": shop,
                "state": "running", "started_at_ms": 0, "exit_code": null, "args": args}))
            .unwrap()
        };
        let shell = weavr_client::ssh_shows("elif@üretim", None).unwrap();
        let running = [view("ses_1", Vec::new()), view("ses_2", shell)];
        let told = || -> Vec<String> {
            let all = super::directory(&paths, &running, &[]).sessions;
            all.into_iter().map(|s| s.session_id).collect()
        };
        assert_eq!(told(), ["ses_1"]);
        // Its person may still share that one terminal.
        let own = share(
            "grt_3",
            serde_json::json!({"kind": "session", "id": "ses_2"}),
        );
        write(&[own]);
        assert_eq!(told(), ["ses_2"]);
    }

    /// `remote-2` R-5: whoever only watches a terminal does not learn what it is for.
    #[test]
    fn a_terminal_that_is_only_shared_live_goes_without_its_description() {
        let dir = tempfile::tempdir().unwrap();
        let paths = weavr_client::StatePaths::at(dir.path());
        let grant = |session: &str, capabilities: &[&str]| {
            serde_json::json!({"id": "grt_1", "team_id": "team_1", "team": "core",
                "grantee": "deniz", "scope": {"kind": "session", "id": session},
                "capabilities": capabilities, "expires_at": "2999-01-01T00:00:00Z"})
        };
        let watch = ["discover", "status", "view"];
        let shares = [
            grant("ses_1", &watch),
            grant("ses_2", &["discover", "status", "view", "control"]),
            grant("ses_3", &["discover", "ask"]),
            grant("ses_4", &watch),
            grant("ses_4", &["discover", "ask"]),
        ];
        let shares = serde_json::json!(shares).to_string();
        std::fs::write(dir.path().join("grants.json"), shares).unwrap();
        let running = ["ses_1", "ses_2", "ses_3", "ses_4"].map(|id| {
            serde_json::from_value(serde_json::json!({
                "id": id, "alias": id, "workspace": dir.path(), "state": "running",
                "started_at_ms": 0, "exit_code": null, "description": "Runs the shop"}))
            .unwrap()
        });
        let told = super::directory(&paths, &running, &[]).sessions;
        let told: Vec<_> = told.iter().map(|s| s.description.is_some()).collect();
        assert_eq!(told, [false, false, true, true]);
    }
}
