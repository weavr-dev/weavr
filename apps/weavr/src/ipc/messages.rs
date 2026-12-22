//! Control messages between surfaces and the local service (K-4).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use weavr_session::{Layout, SessionInfo, SessionState};

pub use crate::remote_access::access::Connected as RemoteConnected;
pub use crate::remote_access::pair::{PairCode, PairState};
use crate::remote_access::store::Browser;

/// Version of the local protocol. A daemon refuses clients of another version (WR-CODE-13).
pub const PROTOCOL: u32 = 1;

/// Written by the running service to `daemon.json`; readable only by its user (K-1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonFile {
    /// Named pipe name on Windows, socket path on Unix.
    pub endpoint: String,
    pub cookie: String,
    pub pid: u32,
    pub daemon_version: String,
    pub protocol: u32,
    pub instance: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Request {
    /// The state of the link to the relay.
    LinkStatus,
    /// Re-read the account after `weavr login` or `weavr logout`.
    ReloadAccount,
    /// Stops the service. Accepted as the first message whatever the protocol version, so
    /// any later `weavr` can stop this one (Review Focus 1). Keep this variant forever.
    Shutdown {
        cookie: String,
    },
    Hello {
        protocol: u32,
        client_version: String,
        cookie: String,
    },
    ListSessions,
    /// Finds a running session by id or alias without changing it.
    Resolve {
        target: String,
    },
    StartSession {
        alias: Option<String>,
        program: Option<String>,
        args: Vec<String>,
        cwd: PathBuf,
        cols: u16,
        rows: u16,
    },
    Terminate {
        target: String,
    },
    Rename {
        target: String,
        alias: String,
    },
    /// Says what a session is for (`session-5`); an empty text takes it back. Only from a person.
    Describe {
        target: String,
        description: String,
    },
    /// Turns the connection into a view of one session (PR-3).
    Attach {
        target: String,
        cols: u16,
        rows: u16,
    },
    /// During an attach: the view changed size.
    Resize {
        cols: u16,
        rows: u16,
    },
    StopDaemon,
    /// Opens a folder as a workspace (`Workspaces.open`).
    OpenWorkspace {
        path: PathBuf,
        cols: u16,
        rows: u16,
    },
    ListWorkspaces,
    /// Names a stored workspace; an empty title returns it to its folder's name.
    RenameWorkspace {
        path: PathBuf,
        title: String,
    },
    /// Takes a workspace off the list; refused while sessions run in it.
    ForgetWorkspace {
        path: PathBuf,
    },
    SaveLayout {
        path: PathBuf,
        layout: Layout,
    },
    /// Gives a teammate capabilities on one of this computer's sessions (`policy-1`). Refused
    /// when it comes from inside a session (OQ-19).
    Grant {
        /// Login; `None`: everyone on the team.
        grantee: Option<String>,
        what: ShareWhat,
        capabilities: Vec<weavr_policy::Capability>,
        /// `None`: no end.
        duration_secs: Option<i64>,
        mode: weavr_policy::ApprovalMode,
        team: Option<String>,
    },
    /// Takes a grant back, or one capability of it.
    Revoke {
        grant_id: String,
        capability: Option<String>,
    },
    /// Takes every grant of a session back.
    RevokeSession {
        target: String,
    },
    /// Whether the caller is a person and not a program started from a session (OQ-19): asked
    /// before team changes, which go to the relay directly.
    PersonCheck,
    /// Whether the caller may put a question to another session now: not while it answers a
    /// teammate's (`adapter-3` K-8).
    MayAsk,
    /// What the agents in the running sessions are doing, read from their screens
    /// (`adapter-2`); the reply holds stages and what each still runs in the background, with
    /// its name, never other screen text (A-7).
    AgentStages,
    /// Teammates' questions that wait for the owner, are being answered, or ended just now
    /// (`conversation-2`), oldest first.
    OpenQuestions,
    /// Asks a teammate's session (`conversation-1`); the answer arrives later.
    AskRemote {
        owner: String,
        alias: String,
        session_id: String,
        text: String,
    },
    /// One request this computer sent.
    Conversation {
        request_id: String,
    },
    Conversations,
    CancelRequest {
        request_id: String,
    },
    /// Questions that came to this computer's sessions.
    Inbox,
    InboxShow {
        request_id: String,
    },
    /// The gates (a person only, OQ-19): accept or decline a question; release or discard a
    /// draft, as it is or edited.
    InboxAccept {
        request_id: String,
    },
    InboxDecline {
        request_id: String,
    },
    InboxRelease {
        request_id: String,
        text: Option<String>,
    },
    InboxDiscard {
        request_id: String,
    },
    /// Who may reach this computer from a browser (`remote-1`). With `shows_sign` the caller
    /// says that it shows its person whatever browser the reply names as connected; that, a
    /// new code and turning remote access on are a person's (OQ-19), the rest is not.
    RemoteStatus {
        shows_sign: bool,
        /// Asked by the window that shows it while no interface does (`weavr remote sign`).
        #[serde(default)]
        window: bool,
    },
    RemoteSet {
        on: bool,
    },
    /// Makes the code that introduces one browser.
    RemotePair,
    RemoteForget {
        /// Its id.
        browser: String,
    },
}

/// A session as shown to users and scripts. Field names are a contract (`--json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionView {
    pub id: String,
    pub alias: String,
    pub workspace: PathBuf,
    pub state: SessionState,
    pub started_at_ms: i64,
    pub exit_code: Option<i32>,
    /// The session's process id while it runs; lets `weavr agents` find what runs inside it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// What it is for, in its owner's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl From<&SessionInfo> for SessionView {
    fn from(info: &SessionInfo) -> SessionView {
        SessionView {
            id: info.id.to_string(),
            alias: info.alias.to_string(),
            workspace: info.workspace.clone(),
            state: info.state,
            started_at_ms: info.started_at_ms,
            exit_code: info.exit_code,
            pid: None,
            description: info.description.clone().map(String::from),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Response {
    Link {
        state: LinkState,
    },
    Welcome {
        daemon_version: String,
        lost: Vec<SessionView>,
    },
    Rejected {
        reason: String,
        daemon_version: String,
    },
    Sessions {
        sessions: Vec<SessionView>,
    },
    Session {
        session: Box<SessionView>,
    },
    Ambiguous {
        candidates: Vec<SessionView>,
    },
    NotFound,
    Stopped,
    Workspace {
        path: PathBuf,
        layout: Layout,
        sessions: Vec<SessionView>,
    },
    Workspaces {
        workspaces: Vec<WorkspaceView>,
    },
    Saved,
    /// During an attach: the session\'s process ended.
    Ended {
        exit_code: Option<i32>,
    },
    Error {
        code: String,
    },
    /// A relay answer passed on as it came.
    Json {
        value: serde_json::Value,
    },
    Remote(Box<RemoteStatus>),
    RemoteCode {
        code: PairCode,
        /// [`RemoteStatus::offer`] while the status is about this code.
        offer: u64,
        expires_in_secs: u32,
    },
    /// Remote access was turned off; every browser is cut.
    RemoteOff(RemoteCut),
    /// A browser was forgotten, and cut if it was connected.
    RemoteForgotten(RemoteCut),
    /// During an attach: a browser took the terminal's size, or gave it back. Views from
    /// before this message existed pass it over.
    Resized {
        cols: u16,
        rows: u16,
        by_browser: bool,
    },
}

/// What cutting browsers off did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteCut {
    /// If not, it may be undone after a restart of the service.
    pub saved: bool,
    /// Whether such a browser was here at all since remote access was turned on.
    pub used: bool,
    /// Names of the running sessions in which it had typed.
    pub typed_in: Vec<String>,
}

/// Remote access as this computer's surfaces show it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteStatus {
    pub on: bool,
    /// The longest connected first.
    pub connected: Vec<RemoteConnected>,
    pub browsers: Vec<RemoteBrowser>,
    /// The number of the last code, and what came of it.
    pub offer: u64,
    pub pairing: PairState,
    /// An interface shows the marker, so the window that would is not needed.
    #[serde(default)]
    pub interface: bool,
    /// Another number than before says that a browser came, 0 that none did yet: the surfaces
    /// ring then.
    #[serde(default)]
    pub last_arrival: i64,
}

/// A paired browser, without its key. Times are milliseconds since the Unix epoch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteBrowser {
    pub id: String,
    pub label: String,
    pub paired_at_ms: i64,
    pub last_used_at_ms: i64,
}

impl From<Browser> for RemoteBrowser {
    fn from(browser: Browser) -> RemoteBrowser {
        RemoteBrowser {
            id: browser.id,
            label: browser.label,
            paired_at_ms: browser.paired_at,
            last_used_at_ms: browser.last_used_at,
        }
    }
}

/// What a grant is asked for (`policy-2` P-1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareWhat {
    /// A running session, by name or id.
    Session(String),
    /// Every session in the workspace's folder.
    Workspace(PathBuf),
    /// Every session on this computer.
    Device,
}

impl ShareWhat {
    /// As the relay names the scope.
    pub fn kind(&self) -> &'static str {
        match self {
            ShareWhat::Session(_) => "session",
            ShareWhat::Workspace(_) => "workspace",
            ShareWhat::Device => "device",
        }
    }
}

/// A stored workspace as listed to users and scripts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceView {
    pub path: PathBuf,
    /// The name its owner gave it, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub tabs: usize,
    pub sessions_running: usize,
    pub updated_at_ms: i64,
}

/// The local service's link to the relay (`relay-1` §4, `weavr status`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum LinkState {
    /// Not logged in: no link, by design.
    Local,
    Connecting,
    Connected {
        since_ms: i64,
    },
    Disconnected {
        retry_in_secs: u64,
        detail: String,
    },
    /// The relay no longer accepts this device; local use goes on.
    Removed,
    /// Logged in, but the credential cannot be read from the secure store (for example after
    /// a reboot on some systems): not the same as removed (B3 review).
    CredentialMissing,
}
