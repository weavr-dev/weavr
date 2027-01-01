//! The service's side of remote access (`remote-1`): it answers the relay's call to a stream,
//! and does what a browser can have done here.

use std::collections::HashMap;
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use weavr_client::{RemoteNear, question_ends};
use weavr_policy::Capability;
use weavr_protocol::remote::{
    AgentStage, AgentState, RemoteError, SWITCH_FEATURE, ServerSessionState, ServerState,
    StateBody, WorkBody,
};
use weavr_protocol::{Envelope, Kind, RemoteOpenBody, RemoteRefuseBody, RemoteSwitchBody};
use weavr_session::{
    Alias, CommandSpec, PtyProcess, SessionError, SessionId, SessionInfo, SessionState, TermSize,
};

use super::{DaemonHandler, SeenAgent, to_relay};
use crate::account::{self, Account};
use crate::conversation::Owner;
use crate::credentials;
use crate::desk::Desk;
use crate::ipc::{RemoteBrowser, RemoteCut, RemoteStatus, Response, refusal};
use crate::link;
use crate::remote_access::access::{Left, RemoteAccess, Ticket, is_stream_id};
use crate::remote_access::messages::{Look, Person};
use crate::remote_access::near;
use crate::remote_access::noise::DeviceKey;
use crate::remote_access::ops::{Letter, Local, No, Press};
use crate::remote_access::questions::Asked;
use crate::remote_access::state::{self, Inside};
use crate::remote_access::store::{Browser, Switch};
use crate::remote_access::stream::{self, Frames};
use crate::remote_access::work;
use crate::talk::{FromPhone, NotWritten};

/// How long what browsers are shown may be passed on again: all of them ask once a second.
const LISTED: Duration = Duration::from_millis(900);

impl DaemonHandler {
    /// The relay calls this computer to a stream (`remote-1` §3.9). Runs on the link's own
    /// task, so the stream gets one of its own.
    pub(super) fn called(&self, envelope: Envelope) {
        if envelope.sender_account_id.as_deref() != Some(weavr_protocol::RELAY_ACCOUNT) {
            return;
        }
        let Ok(body) = serde_json::from_value::<RemoteOpenBody>(envelope.body) else {
            return;
        };
        if !is_stream_id(&body.stream_id) {
            return;
        }
        let ticket = match self.remote.admit(&body) {
            Ok(ticket) => ticket,
            Err(reason) => {
                let stream_id = body.stream_id;
                let refusal = RemoteRefuseBody { stream_id, reason };
                let refusal = to_relay(Kind::RemoteRefuse, "msg_remote", &refusal);
                if let Some(account) = crate::account::load(&self.paths) {
                    self.link.send(&account.account_id, &refusal);
                }
                return;
            }
        };
        let Some(local) = self.me.upgrade() else {
            return;
        };
        self.runtime.spawn(async move {
            let wait = Duration::from_secs(body.expires_in_secs.into());
            let wait = wait.min(ticket.access().limits().join_wait);
            let mut cut = ticket.cut();
            let joined = tokio::select! {
                joined = tokio::time::timeout(wait, join(&ticket, &body.stream_id)) => joined,
                // Turned off meanwhile: nobody joins, and the relay gives up by itself.
                _ = cut.wait_for(Option::is_some) => return,
            };
            match joined {
                Ok(Some((frames, key))) => stream::run(frames, key, ticket, local).await,
                Ok(None) => {}
                Err(_) => tracing::warn!("joining a remote stream took too long"),
            }
        });
    }

    /// The account that left this computer takes the key for its browsers along.
    pub(super) fn drop_key(&self, left: Option<Account>) {
        self.remote.drop_key(left, credentials::delete_remote_key);
    }

    pub(super) fn remote_status(&self) -> Response {
        self.remote.drop_ended(|id| self.running(id).is_ok());
        let (offer, pairing) = self.remote.pairing();
        let mut watching = self.remote.watching();
        for one in &mut watching {
            // It may have another name since it was shared.
            if let Ok(info) = self.running(&one.session_id) {
                one.alias = info.alias.to_string();
            }
        }
        let mut shared = self.remote.shared();
        for one in &mut shared {
            if let Ok(info) = self.running(&one.session_id) {
                one.alias = info.alias.to_string();
            }
        }
        let mut connected = self.remote.connected();
        for one in &mut connected {
            // It may have another name since it connected.
            let browsers = self.remote.browsers().into_iter();
            if let Some(known) = browsers.into_iter().find(|b| b.id == one.browser_id) {
                one.label = known.shown();
            }
        }
        Response::Remote(Box::new(RemoteStatus {
            on: self.remote.is_on(),
            connected,
            browsers: self
                .remote
                .browsers()
                .into_iter()
                .map(browser_view)
                .collect(),
            offer,
            pairing,
            last_arrival: self.remote.last_arrival(),
            watching,
            shared,
            notices: Some(self.notices.is_on()),
            near: near::is_offered().then(|| RemoteNear {
                on: self.remote.is_near_on(),
                at: self.remote.near().map(|at| at.to_string()),
            }),
        }))
    }

    /// Tells the relay whether remote access is on, for the owner's own list of computers
    /// (`remote-5`). It allows and refuses nothing: every call is decided on here.
    pub(super) fn tell_switch(&self) {
        self.link.tell(SWITCH_FEATURE, |account| {
            let on = self.remote.is_on_for(account)?;
            let word = RemoteSwitchBody { on };
            Some(to_relay(Kind::RemoteSwitch, "msg_remote_switch", &word))
        });
    }

    pub(super) fn remote_set(&self, on: bool) -> Response {
        if on {
            if let Err(refused) = Desk::open(&self.paths) {
                return refused;
            }
            let turned = self.remote.set_on(true).map(|()| Response::Saved);
            self.tell_switch();
            return saved(turned, "remote_on_failed");
        }
        let (left, kept) = self.remote.turn_off();
        self.tell_switch();
        if let Err(e) = &kept {
            tracing::warn!(kind = ?e.kind(), "remote access is off, but that was not saved");
        }
        Response::RemoteOff(self.cut(&left, kept.is_ok()))
    }

    /// `remote-6` N-1.
    pub(super) fn remote_near(&self, on: bool) -> Response {
        if on && !near::is_offered() {
            return refusal("capability_unavailable");
        }
        if on && !self.remote.is_on() {
            return refusal("remote_off");
        }
        let turned = self.remote.set_near(on).map(|()| Response::Saved);
        saved(turned, "remote_near_failed")
    }

    pub(super) fn listen_near(&self) {
        if !near::is_offered() {
            return;
        }
        let Some(me) = self.me.upgrade() else { return };
        let me: Arc<dyn Local> = me;
        let key =
            |access: &RemoteAccess, account: &Account| access.key(account, credentials::remote_key);
        let near = near::listen(
            self.remote.clone(),
            Arc::downgrade(&me),
            Arc::new(key),
            near::Network::REAL,
        );
        self.runtime.spawn(near);
    }

    fn cut(&self, left: &Left, saved: bool) -> RemoteCut {
        let running = left.typed_in.iter().filter_map(|id| self.running(id).ok());
        RemoteCut {
            saved,
            used: left.used,
            typed_in: running.map(|s| s.alias.to_string()).collect(),
        }
    }

    pub(super) fn remote_pair(&self) -> Response {
        // Without the credential no browser could reach this computer.
        if let Err(refused) = Desk::open(&self.paths) {
            return refused;
        }
        if !self.remote.is_on() {
            return refusal("remote_off");
        }
        let offered = self.remote.offer_code().map(|o| Response::RemoteCode {
            code: o.code,
            offer: o.offer,
            expires_in_secs: o.expires_in_secs,
        });
        saved(offered, "remote_code_failed")
    }

    /// Lets the owner decide on questions in one paired browser (`conversation-6` S-2), or takes
    /// that back from one or from all. What takes it away holds even if it cannot be saved.
    pub(super) fn remote_approval(&self, on: bool, browser: Option<&str>) -> Response {
        self.remote_switch(Switch::Questions, on, browser)
    }

    /// The same for the messages of the team (`conversation-9` S-2).
    pub(super) fn remote_messages(&self, on: bool, browser: Option<&str>) -> Response {
        self.remote_switch(Switch::Messages, on, browser)
    }

    fn remote_switch(&self, switch: Switch, on: bool, browser: Option<&str>) -> Response {
        let [failed, not_saved] = match switch {
            Switch::Questions => ["remote_approval_failed", "remote_approval_not_saved"],
            Switch::Messages => ["remote_messages_failed", "remote_messages_not_saved"],
        };
        let (known, unsaved) = if on {
            if account::load(&self.paths).is_none() {
                return refusal("not_logged_in");
            }
            if switch == Switch::Questions && !Capability::Ask.may_be_approved_in_browser() {
                return refusal("capability_unavailable");
            }
            if !self.remote.is_on() {
                return refusal("remote_off");
            }
            // Never for all at once: what a browser may do is said for that one (S-1, S-3).
            let Some(id) = browser else {
                return refusal("invalid_request");
            };
            (self.remote.allow(switch, id), failed)
        } else {
            (self.remote.end(switch, browser), not_saved)
        };
        let reply = known.map(|known| match known {
            true => Response::Saved,
            false => Response::NotFound,
        });
        saved(reply, unsaved)
    }

    pub(super) fn remote_rename(&self, id: &str, name: &str) -> Response {
        let name = weavr_types::shown_text(name).trim().to_owned();
        if name.contains(['\n', '\t']) || name.chars().count() > LONGEST_NAME {
            return refusal("invalid_name");
        }
        let renamed = self.remote.rename(id, (!name.is_empty()).then_some(name));
        let reply = renamed.map(|known| match known {
            true => Response::Saved,
            false => Response::NotFound,
        });
        saved(reply, "remote_name_not_saved")
    }

    pub(super) fn remote_forget(&self, id: &str) -> Response {
        let (left, forgotten) = self.remote.forget(id);
        match forgotten {
            Ok(None) => return Response::NotFound,
            Ok(Some(_)) => {}
            Err(ref e) => tracing::warn!(kind = ?e.kind(), "a browser may be known again"),
        }
        Response::RemoteForgotten(self.cut(&left, forgotten.is_ok()))
    }

    /// The running session with this id. A browser never names one by its alias.
    pub(super) fn running(&self, session_id: &str) -> Result<SessionInfo, RemoteError> {
        let id = SessionId::parse(session_id).map_err(|_| RemoteError::NotFound)?;
        self.registry
            .find(&id)
            .filter(|s| s.state == SessionState::Running)
            .ok_or(RemoteError::NotFound)
    }
}

fn saved(reply: std::io::Result<Response>, failed: &str) -> Response {
    reply.unwrap_or_else(|e| {
        tracing::warn!(kind = ?e.kind(), failed, "changing remote access");
        refusal(failed)
    })
}

/// A server as the owner's phone and browser are told of it.
fn server(view: weavr_client::ServerView) -> ServerState {
    let sessions = view.sessions.into_iter().map(|one| {
        let folder = one.workspace.to_string_lossy();
        // It may be a path of another system.
        let workspace = folder.rsplit(['/', '\\']).find(|part| !part.is_empty());
        ServerSessionState {
            workspace: workspace.unwrap_or_default().to_owned(),
            id: one.id,
            name: one.alias,
            agent: one.agent.map(|name| AgentState {
                name,
                stage: one.stage.map(stage),
            }),
            shown_by: one.view,
        }
    });
    ServerState {
        name: view.name,
        here: view.here,
        trouble: view.trouble,
        sessions: sessions.collect(),
    }
}

/// The joined stream, and this computer's key for it.
async fn join(
    ticket: &Ticket,
    stream_id: &str,
) -> Option<(impl Frames + 'static + use<>, DeviceKey)> {
    let (access, account) = (Arc::clone(ticket.access()), ticket.account().clone());
    let address = link::remote_url(&account.server, stream_id)?;
    let kept = tokio::task::spawn_blocking(move || {
        let credential = credentials::credential(&account)?;
        let key = access.key(&account, credentials::remote_key);
        Some(key.map(|key| (credential, key)))
    });
    let (credential, key) = match kept.await.ok()?? {
        Ok(kept) => kept,
        Err(e) => {
            tracing::warn!(kind = ?e.kind(), "the remote access key cannot be read");
            return None;
        }
    };
    match link::join_stream(&address, &credential).await {
        Ok(frames) => Some((frames, key)),
        Err(e) => {
            tracing::warn!(error = %e, "joining a remote stream failed");
            None
        }
    }
}

/// What a browser can have done here (`remote-1` §3.6).
impl Local for DaemonHandler {
    fn state(&self) -> StateBody {
        // Held while looking: streams that ask at the same time get the same answer.
        let mut listed = self.listed.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((at, state)) = &*listed
            && at.elapsed() < LISTED
        {
            return state.clone();
        }
        let stored = self.registry.workspaces_with_places();
        let stored = stored.unwrap_or_default().into_iter();
        let workspaces = stored
            .filter_map(|(path, _, place)| {
                let layout = self.registry.layout_of(&path).ok().flatten()?;
                Some((path, layout, place))
            })
            .collect();
        let seen = self.agents_seen().unwrap_or_default();
        let icon = |a: &SeenAgent| Some((a.session.id.clone(), self.icons.key(a.provider()?)?));
        let mut icons: HashMap<String, String> = seen.iter().filter_map(icon).collect();
        let mut agents: HashMap<String, Inside> = self
            .staged(seen)
            .into_iter()
            .map(|a| {
                let agent = AgentState {
                    name: a.name,
                    stage: a.stage.map(stage),
                };
                let inside = Inside {
                    agent: Some(agent),
                    background: a.background,
                    icon: icons.remove(&a.session_id),
                };
                (a.session_id, inside)
            })
            .collect();
        let sessions = self
            .registry
            .list()
            .into_iter()
            .filter(|s| s.state == SessionState::Running)
            .map(|s| {
                let inside = agents.remove(s.id.as_str()).unwrap_or_default();
                (s, inside)
            })
            .collect();
        let state = state::body(workspaces, sessions);
        *listed = Some((Instant::now(), state.clone()));
        state
    }

    fn state_for_owner(&self) -> StateBody {
        let servers = self.servers_seen().into_iter().map(server).collect();
        state::with_servers(self.state(), servers)
    }

    fn process(&self, session_id: &str) -> Result<Arc<PtyProcess>, RemoteError> {
        let info = self.running(session_id)?;
        self.registry.process(&info.id).ok_or(RemoteError::NotFound)
    }

    fn start(&self, workspace: &str, size: TermSize) -> Result<String, RemoteError> {
        let stored = self.registry.workspaces();
        let cwd = stored
            .map_err(|_| RemoteError::Internal)?
            .into_iter()
            .map(|(path, _)| path)
            .find(|path| path.to_string_lossy() == workspace)
            .ok_or(RemoteError::NotFound)?;
        let spec = CommandSpec {
            program: None,
            args: Vec::new(),
            cwd,
        };
        match self.start_session(None, spec, size) {
            Response::Session { session } => Ok(session.id),
            _ => Err(RemoteError::StartFailed),
        }
    }

    fn show_server(
        &self,
        server: &str,
        session_id: &str,
        size: TermSize,
    ) -> Result<String, RemoteError> {
        match DaemonHandler::show_server(self, server, Some(session_id), None, size) {
            Response::Session { session } => Ok(session.id),
            Response::NotFound => Err(RemoteError::NotFound),
            _ => Err(RemoteError::StartFailed),
        }
    }

    fn rename(&self, session_id: &str, name: &str) -> Result<(), RemoteError> {
        let info = self.running(session_id)?;
        let alias = Alias::given(name).map_err(|_| RemoteError::InvalidName)?;
        reply(self.rename_session(&info.id, alias))
    }

    fn terminate(&self, session_id: &str) -> Result<(), RemoteError> {
        let info = self.running(session_id)?;
        reply(self.registry.terminate(&info.id))
    }

    fn look(&self, work_id: &str) -> Result<WorkBody, RemoteError> {
        let found = self.work(work_id);
        found.map(work::answer).ok_or(RemoteError::NotFound)
    }

    fn icon(&self, key: &str) -> Result<Vec<u8>, RemoteError> {
        let listed = self.state().sessions;
        let mut keys = listed.iter().filter_map(|s| s.icon.as_deref());
        let found = keys.find(|one| *one == key);
        let file = found.and_then(|key| self.icons.file(key));
        file.ok_or(RemoteError::NotFound)
    }

    fn questions(&self, account: &str) -> Vec<Asked> {
        let views = self.conversations.questions_of(account);
        if views.is_empty() {
            return Vec::new();
        }
        let sessions = self.state().sessions;
        let grants = crate::grants::local_copy_of(&self.paths, account).unwrap_or_default();
        let asked = views.into_iter().map(|mut view| {
            let session = sessions.iter().find(|s| s.id == view.session_id);
            if let Some(session) = session {
                // It may have another name since it was asked.
                view.alias.clone_from(&session.name);
            }
            Asked {
                agent: session.and_then(|s| Some(s.agent.as_ref()?.name.clone())),
                ends_ms: question_ends(view.expires_ms, &view.grant_id, &grants),
                view,
            }
        });
        asked.collect()
    }

    fn decide(&self, press: &Press, owner: Owner<'_>) -> Result<(), No> {
        let owner = Owner {
            // Whoever has one open sees it there.
            unseen: self.windows.count() == 0,
            ..owner
        };
        let Press {
            account,
            request_id,
            choice,
            ..
        } = press;
        let inbox = &self.conversations;
        let decided = inbox.decide_in_browser(account, request_id, choice, owner);
        decided.map_err(|code| code.map_or(RemoteError::NotFound.into(), No::refused))
    }

    fn messages(&self, account: &str, known: Option<u64>) -> Option<Look> {
        let list = self.talk.list_of(account, known)?;
        let teams = self.teams_of(account);
        Some(Look { list, teams })
    }

    fn people(&self, account: &str, team: &str) -> Result<Vec<Person>, No> {
        self.people_of(account, team)
    }

    fn own_commands(&self, account: &str) -> Vec<String> {
        self.talk.own_commands(account)
    }

    fn write(&self, letter: &Letter, device: &str, may: &dyn Fn() -> bool) -> Result<(), No> {
        let phone = FromPhone {
            id: &letter.message_id,
            device,
            may,
        };
        let to = Some(&*letter.room).filter(|room| *room != letter.team);
        let (account, team, text) = (&letter.account, &letter.team, &letter.text);
        let written = self.talk.send_from(account, team, to, text, &phone);
        written.map_err(not_written)
    }

    fn read_these(&self, account: &str, room: &str, messages: &[(String, String)]) {
        self.talk.read_these(account, room, messages);
        self.tell_what_was_read();
    }
}

/// Why a message from a phone was not written, in the words of the contract.
pub(crate) fn not_written(no: NotWritten) -> No {
    match no {
        NotWritten::Refused(code) => No::refused(code),
        NotWritten::NotAllowed => No::refused("not_allowed"),
        NotWritten::Taken => RemoteError::InvalidRequest.into(),
        NotWritten::TooMany => RemoteError::LimitExceeded.into(),
    }
}

fn reply(result: Result<SessionInfo, SessionError>) -> Result<(), RemoteError> {
    result.map(|_| ()).map_err(|e| match e {
        SessionError::NotFound => RemoteError::NotFound,
        e => {
            tracing::warn!(error = %e, "a browser's request failed");
            RemoteError::Internal
        }
    })
}

fn stage(stage: weavr_adapter::Stage) -> AgentStage {
    use weavr_adapter::Stage;
    match stage {
        Stage::Thinking => AgentStage::Thinking,
        Stage::Tool => AgentStage::Tool,
        Stage::Working => AgentStage::Working,
        Stage::Waiting => AgentStage::Waiting,
        Stage::Idle => AgentStage::Idle,
    }
}

#[cfg(test)]
mod approval_tests;

#[cfg(all(test, windows))]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use weavr_session::{RandomIds, SessionRegistry, Store, SystemClock};

    use super::*;

    const SIZE: TermSize = TermSize { cols: 80, rows: 24 };

    struct Service {
        handler: Arc<DaemonHandler>,
        dir: tempfile::TempDir,
    }

    impl Drop for Service {
        fn drop(&mut self) {
            for s in self.handler.registry.list() {
                let _ = self.handler.registry.terminate(&s.id);
            }
        }
    }

    impl Service {
        fn shell(&self, name: &str) -> String {
            let spec = CommandSpec {
                program: Some("cmd.exe".into()),
                args: ["/d", "/q", "/k"].map(String::from).to_vec(),
                cwd: self.dir.path().to_owned(),
            };
            let alias = Some(Alias::new(name).unwrap());
            match self.handler.start_session(alias, spec, SIZE) {
                Response::Session { session } => session.id,
                other => panic!("{other:?}"),
            }
        }

        /// The state as it is now, not as it was a moment ago.
        fn state(&self) -> StateBody {
            *self.handler.listed.lock().unwrap() = None;
            self.handler.state()
        }
    }

    /// The service's own handler, without an account and without a socket.
    fn service() -> Service {
        let dir = tempfile::tempdir().unwrap();
        let paths = crate::paths::StatePaths::at(dir.path());
        paths.ensure_root().unwrap();
        let runtime = tokio::runtime::Handle::current();
        let link = crate::link::Link::start(paths.clone(), runtime.clone());
        let registry = SessionRegistry::new(
            Store::open_in_memory().unwrap(),
            Arc::new(RandomIds),
            Arc::new(SystemClock),
            "test".into(),
        );
        let handler =
            DaemonHandler::new(&paths, registry, Arc::default(), &Arc::new(link), runtime);
        Service { handler, dir }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn ac_13_a_browser_has_sessions_shown_renamed_and_ended() {
        let service = service();
        let local: &dyn Local = &*service.handler;
        let id = service.shell("derleme");
        let state = service.state();
        let shown = state.sessions.iter().find(|s| s.id == id).unwrap();
        assert_eq!(shown.name, "derleme");
        assert!(shown.agent.is_none());
        assert!(local.process(&id).is_ok());

        local.rename(&id, "testler").unwrap();
        assert_eq!(service.state().sessions[0].name, "testler");
        assert_eq!(local.rename(&id, "a\u{1b}b"), Err(RemoteError::InvalidName));
        assert_eq!(local.rename(&id, &"x".repeat(64)), Ok(()));
        let long = "x".repeat(65);
        assert_eq!(local.rename(&id, &long), Err(RemoteError::InvalidName));

        // An id only: a name can stand for more than one session.
        for unknown in ["testler", "", "ses_0a1b2c3d0a1b2c3d0a1b2c3d0a1b2c3d"] {
            assert_eq!(local.process(unknown).err(), Some(RemoteError::NotFound));
            assert_eq!(local.rename(unknown, "x"), Err(RemoteError::NotFound));
            assert_eq!(local.terminate(unknown), Err(RemoteError::NotFound));
        }
        local.terminate(&id).unwrap();
        assert!(service.state().sessions.is_empty(), "only running ones");
        assert_eq!(local.process(&id).err(), Some(RemoteError::NotFound));
        assert_eq!(local.terminate(&id), Err(RemoteError::NotFound));
    }

    /// `remote-3` AC-1: what this computer's own windows show below an agent is told here too.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_1_a_browser_is_told_what_an_agent_runs_in_the_background() {
        let service = service();
        let agents = service.handler.paths.agents_dir();
        std::fs::create_dir_all(&agents).unwrap();
        // The tool is the shell: what it prints is its screen.
        let tool = serde_json::json!({
            "id": "example-agent", "name": "Example Agent", "programs": ["cmd"],
            "background": {
                "edge": "ready",
                "rows": [{"kind": "subagent", "starts": "* ", "name": "* {skip}  {name}  "}],
            },
        });
        std::fs::write(agents.join("example-agent.json"), tool.to_string()).unwrap();
        let id = service.shell("api");
        let told = || service.state().sessions.remove(0);
        assert_eq!(told().background, None, "its screen does not tell yet");
        let shell = Local::process(&*service.handler, &id).unwrap();
        let line = b"cls & echo ready & echo your turn & echo * one  Check the cart   3s\r";
        shell.write_input(line).unwrap();
        let start = Instant::now();
        while told().background.is_none() {
            assert!(start.elapsed() < Duration::from_secs(20));
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let session = serde_json::to_value(told()).unwrap();
        assert_eq!(session["agent"]["name"], "Example Agent");
        let work = serde_json::json!([{"kind": "subagent", "name": "Check the cart"}]);
        assert_eq!(session["background"], work);
    }

    /// `remote-3` AC-4, AC-7: what the agent's own record tells, as it may leave this computer.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_4_a_browser_looks_into_the_work_of_any_agent_here() {
        use weavr_adapter::{Child, Kind, Recorded, Tasks, Work};
        struct Record(&'static str);
        impl Tasks for Record {
            fn read(
                &mut self,
                _: &std::path::Path,
                _: u32,
                _: &[Child],
                _: fn(i64) -> String,
            ) -> Vec<Child> {
                Vec::new()
            }
            fn recorded(
                &mut self,
                _: &std::path::Path,
                _: u32,
                _: fn(i64) -> String,
            ) -> Option<Recorded> {
                None
            }
            fn look(&self, id: &str) -> Option<Work> {
                (id == self.0).then(|| Work {
                    kind: Kind::Shell,
                    name: Some("Build".into()),
                    about: Some("npm run build".into()),
                    rows: vec!["\u{202e}done".into()],
                    running: false,
                    cut: true,
                })
            }
            fn command(&self, _: &str) -> Option<&str> {
                None
            }
        }
        let service = service();
        let local: &dyn Local = &*service.handler;
        for (pid, id) in [(7, "b1"), (8, "b2")] {
            let mut agent = super::super::followed::Followed::of("");
            agent.record = Some(Box::new(Record(id)));
            service.handler.tasks.lock().unwrap().insert(pid, agent);
        }
        let told = local.look("b2").unwrap();
        assert_eq!(told.about.as_deref(), Some("npm run build"));
        assert_eq!(
            (told.rows, told.running, told.cut),
            (vec!["done".into()], false, true)
        );
        assert_eq!(local.look("b3"), Err(RemoteError::NotFound));
    }

    /// `remote-3` AC-14, AC-17: the icon of a tool that runs here, by the key that the list has
    /// for it, and of no other.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_17_a_browser_gets_the_icons_of_the_tools_in_its_list() {
        use weavr_types::Provider;
        let service = service();
        let local: &dyn Local = &*service.handler;
        let agents = service.handler.paths.agents_dir();
        std::fs::create_dir_all(&agents).unwrap();
        // The shell stands for a tool that Weavr knows.
        let id = Provider::OpenCode.id();
        let tool = serde_json::json!({"id": id, "name": "OpenCode", "programs": ["cmd"]});
        std::fs::write(agents.join(format!("{id}.json")), tool.to_string()).unwrap();
        service.handler.icons.know(Provider::OpenCode, vec![1]);
        service.handler.icons.know(Provider::Antigravity, vec![2]);
        let key = |tool| service.handler.icons.key(tool).unwrap();
        let (own, other) = (key(Provider::OpenCode), key(Provider::Antigravity));
        assert_eq!(service.state().sessions, []);
        assert_eq!(local.icon(&own), Err(RemoteError::NotFound), "none runs");

        let session = service.shell("api");
        let told = service.state().sessions.remove(0);
        assert_eq!(told.icon.as_deref(), Some(&*own));
        assert_eq!(local.icon(&own), Ok(vec![1]));
        for wrong in [&*other, "", &own[..31]] {
            assert_eq!(local.icon(wrong), Err(RemoteError::NotFound), "{wrong}");
        }
        local.terminate(&session).unwrap();
        service.state();
        assert_eq!(local.icon(&own), Err(RemoteError::NotFound), "it ended");
    }

    /// A browser names a workspace of the list, never a folder of its own choice.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_13_a_session_starts_only_in_a_known_workspace() {
        let service = service();
        let local: &dyn Local = &*service.handler;
        let work = service.dir.path().to_string_lossy().into_owned();
        assert_eq!(local.start(&work, SIZE), Err(RemoteError::NotFound));
        assert!(service.handler.registry.list().is_empty());
        let layout = weavr_session::Layout::new(None);
        let saved = service
            .handler
            .registry
            .save_layout(service.dir.path(), layout, None, true);
        saved.unwrap();
        let listed = service.state().workspaces;
        assert_eq!(listed.len(), 1);
        for other in [
            format!("{}\\..", listed[0].path),
            service.dir.path().parent().unwrap().display().to_string(),
        ] {
            assert_eq!(local.start(&other, SIZE), Err(RemoteError::NotFound));
        }
        let id = local.start(&listed[0].path, SIZE).unwrap();
        assert!(service.state().sessions.iter().any(|s| s.id == id));
        // Marked like every other session: what runs in it cannot change this feature.
        let caller = crate::ipc::Caller::of(local.process(&id).unwrap().pid());
        assert_eq!(caller.in_session(), Some(true));
    }

    /// A caller that cannot be told is refused only while there is a question to answer; the
    /// rest of the time nobody could reach further through it (`adapter-3` K-8).
    #[tokio::test(flavor = "multi_thread")]
    async fn asking_works_for_an_unknown_caller_while_nothing_is_answered() {
        use crate::ipc::{Caller, Handler, Request};
        let service = service();
        let asked = || {
            let unknown = Caller::default();
            service.handler.handle_from(Request::MayAsk, unknown)
        };
        assert!(matches!(asked(), Response::Json { .. }), "{:?}", asked());
    }

    /// OQ-19: whatever way it asks, a program in a session gets no more access;
    /// it may take access away.
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_4_a_session_can_only_narrow_remote_access() {
        use crate::ipc::{Caller, Handler, Request};
        let service = service();
        let id = service.shell("ajan");
        let pid = Local::process(&*service.handler, &id).unwrap().pid();
        let messages = |on: bool, browser: Option<&str>| Request::RemoteMessages {
            on,
            browser: browser.map(str::to_owned),
        };
        let approval = |on: bool, browser: &str| Request::RemoteApproval {
            on,
            browser: (!browser.is_empty()).then(|| browser.to_owned()),
        };
        let more = [
            Request::RemoteSet { on: true },
            Request::RemotePair,
            approval(true, "rbr_1"),
            messages(true, Some("rbr_1")),
            Request::RemoteNotices { on: true },
            // It is told once, so a program would keep it from its owner.
            Request::DecidedInBrowser,
        ];
        for request in more {
            let refused = |caller| service.handler.handle_from(request.clone(), caller);
            assert_eq!(refused(Caller::of(pid)), refusal("refused_from_session"));
            assert_eq!(refused(Caller::default()), refusal("caller_unverified"));
            let unchecked = service.handler.handle(request.clone());
            assert_eq!(unchecked, refusal("caller_unverified"));
        }
        let less = |request| service.handler.handle_from(request, Caller::of(pid));
        let off = less(Request::RemoteSet { on: false });
        assert!(matches!(
            off,
            Response::RemoteOff(RemoteCut { saved: true, .. })
        ));
        let browser = "rbr_1".to_owned();
        assert_eq!(less(Request::RemoteForget { browser }), Response::NotFound);
        // `conversation-6` S-2.
        assert_eq!(less(approval(false, "rbr_1")), Response::NotFound);
        assert_eq!(less(approval(false, "")), Response::Saved);
        // `conversation-9` S-2.
        assert_eq!(less(messages(false, Some("rbr_1"))), Response::NotFound);
        assert_eq!(less(messages(false, None)), Response::Saved);
        // `notify-1` N-6.
        let silent = less(Request::RemoteNotices { on: false });
        assert_eq!(silent, Response::Saved);
        // Looking is free.
        let look = Request::RemoteStatus {};
        assert!(matches!(less(look.clone()), Response::Remote(_)));
        let unknown = service.handler.handle_from(look, Caller::default());
        assert!(matches!(unknown, Response::Remote(_)));
    }

    /// OQ-19: nobody watches this terminal because of a sign that only a program in it "shows".
    #[tokio::test(flavor = "multi_thread")]
    async fn a_program_in_a_session_is_no_window_and_neither_is_who_cannot_be_told() {
        use crate::ipc::{Caller, Handler, Request};
        let service = service();
        let id = service.shell("ajan");
        let pid = Local::process(&*service.handler, &id).unwrap().pid();
        let refused = |caller: Caller| service.handler.sign_window(&caller).err();
        let inside = refusal("refused_from_session");
        assert_eq!(refused(Caller::of(pid)), Some(inside.clone()));
        let unknown = refusal("caller_unverified");
        assert_eq!(refused(Caller::default()), Some(unknown));
        // Nor by any other way in.
        let asked = service
            .handler
            .handle_from(Request::ShowsSign, Caller::of(pid));
        assert_eq!(asked, inside);
        assert_eq!(service.handler.windows.count(), 0);
    }

    /// One size per terminal, whether it is shown here or in a browser (AC-12).
    #[tokio::test(flavor = "multi_thread")]
    async fn ac_12_local_views_and_browsers_share_the_sizes() {
        let service = service();
        let here = crate::ipc::Handler::sizes(&*service.handler);
        assert!(std::ptr::eq(&*here, service.handler.remote.sizes()));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn streams_that_ask_together_share_one_look() {
        let service = service();
        let before = service.state();
        service.shell("yeni");
        let looked_at = |when| {
            let mut listed = service.handler.listed.lock().unwrap();
            listed.as_mut().unwrap().0 = when;
        };
        looked_at(Instant::now() + LISTED * 60);
        assert_eq!(service.handler.state(), before);
        looked_at(Instant::now() - LISTED);
        assert_eq!(service.handler.state().sessions.len(), 1);
    }
}

/// A browser as surfaces see it, without its key.
/// As long as what a browser may call itself.
const LONGEST_NAME: usize = 64;

fn browser_view(browser: Browser) -> RemoteBrowser {
    RemoteBrowser {
        label: browser.shown(),
        app: Some(browser.is_app()),
        id: browser.id,
        paired_at_ms: browser.paired_at,
        last_used_at_ms: browser.last_used_at,
        // Until the review no surface offers it (WR-SEC-13).
        remote_approval: Capability::Ask
            .may_be_approved_in_browser()
            .then_some(browser.remote_approval),
        remote_messages: Some(weavr_policy::messages_on(browser.remote_messages)),
    }
}
