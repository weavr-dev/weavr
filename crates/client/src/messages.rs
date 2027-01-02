//! Control messages between surfaces and the local service (K-4).

use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use weavr_types::{
    AgentState, AnswerSource, ApprovalMode, Capability, ChatCommand, ChatItem, ChatMode, ChatModel,
    ChatQuestion, ChatState, Child, Continues, Feature, Layout, Provider, SessionState, Support,
    UsageLimit,
};

use crate::account::Account;
use crate::grants::Held;
use crate::watched::{QuestionView, StageView};

/// Version of the local protocol. A daemon refuses clients of another version (WR-CODE-13).
pub const PROTOCOL: u32 = 1;

/// What this build's service can be asked, as a number: it rises by one whenever a request is
/// added that a surface relies on. Within one [`PROTOCOL`] requests are only ever added, so a
/// service with a lower number still answers everything it knows. 0: from before the number.
///
/// 2: [`Request::Stages`], [`Request::Questions`]; what a [`SessionView`] was started with;
/// `empty` in [`Request::OpenWorkspace`]; revisions of layouts.
///
/// 3: last screens: [`Request::Attach`] to a session that ended, `ended` in
/// [`Request::OpenWorkspace`].
///
/// 4: [`Request::StartAgain`]; whether an agent's conversation goes on, in a [`SessionView`] and
/// in [`Response::Ended`]; panes keep the agents that ended with the service.
///
/// 5: [`Request::OrderWorkspaces`]; the place of a workspace in a [`WorkspaceView`].
///
/// 7: [`Request::Work`]; ids of background work in a [`StageView`].
///
/// 8: `go_on` in [`Request::OpenWorkspace`]; [`Request::GoingOn`]; the starter and the home of a
/// session in a [`SessionView`]; `app_available` in an [`UpdateView`].
///
/// 9: `unseen` in [`Request::OpenWorkspace`].
///
/// 10: [`Request::Talk`], [`Request::TalkSend`], [`Request::TalkRead`].
///
/// 11: [`Response::SharedLive`] to a [`Request::Grant`] of a live terminal.
///
/// 12: `watching` in a [`RemoteStatus`]. A window sends [`Request::ShowsSign`] only to a service
/// that says who watches: without it the window would stand for a sign that it cannot show.
///
/// 13: `shared` in a [`RemoteStatus`].
///
/// 14: `login` in [`Request::TeamRemove`]; `shared_to_type` and `typing_ended_only` as answers.
///
/// 15: [`Request::TalkCommands`]; `commands` in a [`TalkList`].
///
/// 16: [`Request::RemoteApproval`]; `remote_approval` in a [`RemoteBrowser`].
///
/// 17: [`Request::DecidedInBrowser`].
///
/// 18: pinned tabs: `knows_pins` in [`Request::SaveLayout`]. A service from before drops the pins
/// of a layout, so a surface offers none with it.
///
/// 19: [`Request::CountStatus`] and the three below it. A service that says 16, 17 or 18 may know
/// them, but takes no yes: a surface shows it neither the question nor a switch.
///
/// 20: [`Request::RemoteNotices`]; `notices` in a [`RemoteStatus`]; [`Request::PersonHere`].
///
/// 21: [`Request::RemoteMessages`]; `remote_messages` in a [`RemoteBrowser`]; `written_on` in a
/// [`TalkView`].
///
/// 22: `own` in [`Request::TalkCommands`].
///
/// 23: the names for messages that are locked between computers (`conversation-10`): `sealed` in
/// [`Request::Talk`]; `account`, `locked`, `may_run` and `left` in a [`TalkView`]; `lines` in a
/// [`TalkList`]; [`Request::TalkGiven`], [`Request::Computers`], [`Request::ComputerConfirm`],
/// [`Request::CodeShow`], [`Request::CodeEnter`]. The number says that these have a meaning, not
/// that the service locks anything: one that does not leaves the fields out and answers the
/// requests with `unsupported_request`. A surface goes by what it is told. The same holds of
/// `login` in [`Request::TalkSend`], and of `known`, `called` and `called_is_another` in a member of
/// [`Request::TeamMembers`] and [`Request::TeamFind`], which came to it later.
///
/// 24: [`Request::HistoryBar`], [`Request::HistoryBarSet`].
///
/// 25: `sign` and `tries_until_ms` in a [`TalkView`].
///
/// 26: [`Request::ReadNotes`], [`Request::ReadNotesSet`].
///
/// 27: [`Request::Usage`], [`Request::UsageTold`].
///
/// 28: [`Request::ChatOpen`] and the five below it; `chat` in a [`SessionView`].
///
/// 29: a chat of every [`Provider`](weavr_types::Provider); `modes` in a [`ChatView`].
///
/// 30: [`Request::RemoteRename`]; `app` in a [`RemoteBrowser`].
///
/// 31: [`Request::ToolVersions`].
///
/// 32: [`Request::Awake`], [`Request::AwakeSet`].
///
/// 33: [`Request::Artifacts`], [`Request::ArtifactsSet`], [`Request::ArtifactPin`],
/// [`Request::ArtifactDelete`].
///
/// 34: [`Request::Jobs`], [`Request::JobSet`], [`Request::JobDelete`], [`Request::JobRun`].
///
/// 35: `over_ssh` in [`Request::Hello`]; [`Request::Servers`], [`Request::ServerSet`],
/// [`Request::ServerShow`], [`Request::ServerStart`].
///
/// 36: [`Request::ChatStop`], [`Request::ChatOffers`], [`Request::ChatModel`]; `begins` in
/// [`Request::ChatOpen`]; `all_modes` and `stops` in a [`ChatView`].
///
/// 37: [`Request::AgentEntries`], [`Request::AgentEntrySet`], [`Request::AgentEntryRemove`],
/// [`Request::AgentEntriesAll`], [`Request::StartEntry`], [`Request::ShellCommandRead`].
///
/// 38: [`Request::TokenCounts`], [`Request::CountTokens`].
pub const CONTRACT: u32 = 38;

/// The number of the question about the daily count that this build's surfaces have the text of
/// (`count-1` Q-7). A yes to it goes only to a service that asks the same one.
pub const COUNT_QUESTION: u32 = 1;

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
    /// Re-read the account: a `weavr` from before the service logged in by itself wrote it.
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
        /// It came from another computer (`session-21`): then nothing that only a person may do.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        over_ssh: bool,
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
    /// Starts an AI tool in a terminal of its own (`adapter-8`); [`Response::Session`].
    StartAgent {
        /// Its stable name or that of its program.
        tool: String,
        /// As the tool calls it.
        model: Option<String>,
        /// What it begins with.
        task: Option<String>,
        alias: Option<String>,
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
    /// Turns the connection into a view of one session (PR-3). A running one comes first, then
    /// the last one that ended by itself and whose last screen is still there: its stream is the
    /// size it was drawn for, that screen, and [`Response::Ended`].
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
        /// A folder that is not stored yet begins without a shell.
        #[serde(default)]
        empty: bool,
        /// Panes also keep sessions that ended by themselves and whose last screen is still
        /// there, and those that ended with the service, whose screen is empty;
        /// `sessions` has them too, and [`Request::Attach`] shows it. Otherwise such panes are
        /// emptied, here and in the stored layout.
        #[serde(default)]
        ended: bool,
        /// With `ended`: what stopped with the service and can surely go on is started again
        /// first, in its pane, except the sessions named here. `None`: nothing starts.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        go_on: Option<Vec<String>>,
        /// With `go_on`, for a stored workspace that nobody looks at: only what ran when the
        /// service stopped last goes on, each one is tried once, and nothing else about the
        /// workspace changes, neither its tabs nor when it was used last. One that is not
        /// stored is [`Response::NotFound`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        unseen: bool,
    },
    /// In which of these running sessions something goes on that closing them would end; of all
    /// when none is named. [`Response::GoingOn`]. What cannot be told goes on.
    GoingOn {
        sessions: Vec<String>,
    },
    /// Starts what ran in a session that ended once more, in a session of its own with the same
    /// name and folder. [`Response::Session`], or the code `nothing_to_continue`, or
    /// `still_running` when it has not ended.
    StartAgain {
        session: String,
        /// An AI tool takes up its conversation, as [`SessionView::continues`] says it can;
        /// otherwise it begins a new one.
        going_on: bool,
        cols: u16,
        rows: u16,
    },
    ListWorkspaces,
    /// Names a stored workspace; an empty title returns it to its folder's name.
    RenameWorkspace {
        path: PathBuf,
        title: String,
    },
    /// Gives the stored workspaces their places in the list, in this order; answered by
    /// [`Response::Saved`]. A folder that is not stored gets none, and one that is not named here
    /// loses its place.
    OrderWorkspaces {
        paths: Vec<PathBuf>,
    },
    /// Takes a workspace off the list; refused while sessions run in it.
    ForgetWorkspace {
        path: PathBuf,
    },
    SaveLayout {
        path: PathBuf,
        layout: Layout,
        /// The revision this layout was made from. The reply is then
        /// [`Response::LayoutSaved`], or the error `layout_changed` when another one is stored
        /// by now. `None`: the last one wins, and the reply is [`Response::Saved`].
        #[serde(default)]
        revision: Option<u64>,
        /// The surface knows pinned tabs, so that a tab without a pin was unpinned by a person.
        /// Otherwise the service keeps the pins it has stored, and puts those tabs first.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        knows_pins: bool,
    },
    /// Gives a teammate capabilities on one of this computer's sessions (`policy-1`). Refused
    /// when it comes from inside a session (OQ-19).
    Grant {
        /// Login; `None`: everyone on the team.
        grantee: Option<String>,
        what: ShareWhat,
        capabilities: Vec<Capability>,
        /// `None`: no end.
        duration_secs: Option<i64>,
        mode: ApprovalMode,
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
    /// before a surface bothers its person with a question. The change itself is checked again.
    PersonCheck,
    /// Whether the caller may put a question to another session now: not while it answers a
    /// teammate's (`adapter-3` K-8).
    MayAsk,
    /// What the agents in the running sessions are doing, read from their screens
    /// (`adapter-2`); [`Response::Stages`] has stages and what each still runs in the
    /// background, with its name and what a subagent does now, never other screen text (A-7).
    Stages,
    /// What the background work with this id, from [`Request::Stages`], did so far
    /// (`adapter-11`): [`Response::Work`], or [`Response::NotFound`].
    Work {
        id: String,
    },
    /// Teammates' questions that wait for the owner, are being answered, or ended just now
    /// (`conversation-2`), oldest first; [`Response::Questions`].
    Questions,
    /// As [`Request::Stages`] and [`Request::Questions`], with the same objects in
    /// [`Response::Json`]: for surfaces from before those.
    AgentStages,
    OpenQuestions,
    /// Asks a teammate's session (`conversation-1`); the answer arrives later.
    AskRemote {
        owner: String,
        alias: String,
        session_id: String,
        text: String,
        /// A person asks and wants to hear how it ends: it is then `unread` in
        /// [`Request::Conversations`] until a surface has shown it. An agent looks itself.
        #[serde(default)]
        tell: bool,
    },
    /// One request this computer sent. A person who gets one that ended has read it: it is no
    /// longer `unread`, for any surface. A caller in a session does not change that, unless it
    /// asked the question on this same connection: then it waited for the answer.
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
    /// What people of the account's teams wrote (`conversation-4`); [`Response::Talk`].
    Talk {
        /// The revision the surface has: while it is still that one, `messages` stay out.
        #[serde(default)]
        known: Option<u64>,
        /// The surface goes by [`TalkView::may_run`] and shows [`TalkList::lines`]. To one that
        /// does not, a service that locks messages gives none with a command that may not run.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        sealed: bool,
    },
    /// Writes to a teammate, or to the whole team. A person's; [`Response::Saved`].
    TalkSend {
        team: String,
        /// An account id; `None`: everybody.
        #[serde(default)]
        to: Option<String>,
        /// The login under which the surface showed `to`. If this computer knows somebody else
        /// there, the message is refused with `other_person`, also later, before it leaves.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        login: Option<String>,
        text: String,
    },
    /// A person has read what is in this room. A person's.
    TalkRead {
        room: String,
    },
    /// The owner has pressed "Give it to the agent" on this message: from now on commands from the
    /// computer that wrote it may run by themselves (`conversation-10` M-8). A person's;
    /// [`Response::Saved`].
    TalkGiven {
        message: String,
        /// Who wrote it, as [`TalkView::account`] says: ids are their writer's, so that two
        /// messages can have the same. `None`: that is not known, and the press counts for this one
        /// message only.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account: Option<String>,
    },
    /// The computers of people and how each is known (`conversation-10` §3.2);
    /// [`Response::Computers`].
    Computers {
        /// The people of this team. `None`: only the person of this computer.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        team: Option<String>,
    },
    /// "It is elif": the person says whose computer this is (N-4), by its id. A person's, like the
    /// two that follow; [`Response::Saved`].
    ComputerConfirm {
        device: String,
    },
    /// Shows a code for one other computer to type (N-5, N-6); [`Response::CodeShown`]. It takes
    /// the place of one that was shown before.
    CodeShow {
        /// The teammate who types it. `None`: this person, at another computer of theirs.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account: Option<String>,
    },
    /// Types the code that another computer shows. The reply comes when the two have compared:
    /// [`Response::Compared`]; `code_not_accepted` when none that was reached took it.
    CodeEnter {
        /// As it was typed; the service reads it.
        code: PairCode,
        /// The teammate at whose computer it stands. `None`: one of this person's own.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account: Option<String>,
        /// Only that computer of theirs. `None`: whichever shows a code.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        device: Option<String>,
    },
    /// The names of all team commands that teammates may see now (`conversation-5`); none takes
    /// them all back. The service keeps them and tells teammates by itself. A person's;
    /// [`Response::Saved`].
    TalkCommands {
        names: Vec<String>,
        /// The names of all team commands of this person, also of those that teammates do not
        /// see, for the list on their own phone (`conversation-9`). Nobody else is told them.
        /// Those of `names` count as well, also where a surface from before this leaves it out.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        own: Vec<String>,
    },
    /// Who may reach this computer from a browser (`remote-1`), and who does now. A new code
    /// and turning remote access on are a person's (OQ-19), the rest is not.
    RemoteStatus {},
    RemoteSet {
        on: bool,
    },
    /// Makes the code that introduces one browser.
    RemotePair,
    RemoteForget {
        /// Its id.
        browser: String,
    },
    /// Gives a paired browser or phone a name, an empty one its own again. [`Response::Saved`],
    /// [`Response::NotFound`], or refused with `invalid_name`, `remote_name_not_saved`.
    RemoteRename {
        browser: String,
        name: String,
    },
    /// Whether its owner may decide on teammates' questions in a paired browser
    /// (`conversation-6` S-2). `on` is a person's, for one browser and only while remote access is
    /// on; [`Response::Saved`].
    RemoteApproval {
        on: bool,
        /// Its id. Without one it is turned off for all.
        #[serde(default)]
        browser: Option<String>,
    },
    /// Whether its owner may read and write the messages of their teams on this paired browser or
    /// phone (`conversation-9`); without `browser`: on all of them, which can only be turned off.
    /// What the person has to know before a yes, a surface says itself. `on` is a person's;
    /// [`Response::Saved`].
    RemoteMessages {
        on: bool,
        #[serde(default)]
        browser: Option<String>,
    },
    /// Whether this computer may tell its owner's phones that an agent has finished or waits
    /// (`notify-1` N-6), whichever account is here. It is so until it is turned off, and says
    /// nothing before a phone asks for it. `on` is a person's; [`Response::Saved`].
    RemoteNotices {
        on: bool,
    },
    /// The questions that were decided on in a browser while no window was open
    /// (`conversation-6` A-2). Each is told once: [`Response::DecidedInBrowser`].
    DecidedInBrowser,
    /// Says that this interface shows its person who is connected from elsewhere (`remote-2`
    /// R-7), and turns the connection into nothing but that: [`Response::Counted`], and the
    /// window counts until the connection ends, which anything else said on it does too. An
    /// interface keeps another one for its requests, and says it again to a service that started
    /// anew. Meanwhile it counts only while the same program asks for [`Request::RemoteStatus`]
    /// every few seconds: one that hangs shows nobody anything. A person's: a program started
    /// from a session is told so and does not count.
    ShowsSign,
    /// Says that a person is using the window of this program now (`notify-1` N-3): keys, the
    /// mouse, or that it came to the front. An interface says it at most every 20 seconds and
    /// never takes it back; it counts for two minutes. Until then the owner's phones hear
    /// nothing of the terminals that the program shows. Of a program that never says it, what is
    /// typed into its terminals counts instead. [`Response::Json`] with nothing in it.
    PersonHere,
    /// What is known about newer versions of Weavr (`update-1`); [`Response::Update`], as for
    /// the two below. `look`: asks weavr.dev now, and installs nothing.
    UpdateStatus {
        look: bool,
    },
    /// Installs a newer version if there is one; takes as long as the download. A person's.
    UpdateNow,
    /// Whether newer versions are installed without being asked for. A person's.
    UpdateAutomatic {
        on: bool,
    },
    /// Whether Claude Code keeps its history in the terminals of Weavr (`session-14`);
    /// [`Response::HistoryBar`], as for the one below.
    HistoryBar,
    /// Holds for every session that starts afterwards. A person's.
    HistoryBarSet {
        on: bool,
    },
    /// Whether the computer is kept awake while an agent works (`session-17`); [`Response::Awake`], as
    /// for the one below.
    Awake,
    /// Holds at once. A person's.
    AwakeSet {
        on: bool,
    },
    /// The servers that its person reaches with `ssh` (`session-21`); [`Response::Servers`], as for the
    /// one below. A person's.
    Servers,
    /// Adds the server with this name for `ssh`, or takes it out. What runs there goes on. One that is
    /// there already is tried again at once.
    ServerSet {
        name: String,
        on: bool,
    },
    /// Starts a terminal here that shows this one of the server; [`Response::Session`]. Without a
    /// session it is the shell there, in which `ssh` can ask what it has to. A person's.
    ServerShow {
        name: String,
        session: Option<String>,
        /// The workspace here that lists it; without one the person's home folder.
        cwd: Option<PathBuf>,
        cols: u16,
        rows: u16,
    },
    /// Starts a terminal there, with this agent or a shell, and shows it. A person's.
    ServerStart {
        name: String,
        workspace: PathBuf,
        tool: Option<String>,
        cwd: Option<PathBuf>,
        cols: u16,
        rows: u16,
    },
    /// How each agent is started (`adapter-20`); [`Response::AgentEntries`], as for the three
    /// below. A person's only, like all of them.
    AgentEntries,
    /// Changes one, or adds one that has no id.
    AgentEntrySet {
        entry: Box<crate::AgentEntry>,
    },
    /// Forgets one that a person added, or what was set for a tool.
    AgentEntryRemove {
        id: String,
    },
    /// What holds where an entry says nothing of its own.
    AgentEntriesAll {
        may: Option<ChatMode>,
        first: Option<String>,
    },
    /// What a command of the person's shell starts, such as a function of theirs for a second account;
    /// [`Response::ShellCommand`], or the code `no_such_shell_command`. It does not run.
    ShellCommandRead {
        name: String,
    },
    /// What the agents used on the last `days` days (`adapter-21`), 30 at most;
    /// [`Response::TokenCounts`]. A person's only, like the one below.
    TokenCounts {
        days: u16,
    },
    /// Whether the records of this entry are read. Turned off, what was counted is deleted.
    /// [`Response::TokenCounts`] of 30 days.
    CountTokens {
        entry: String,
        on: bool,
    },
    /// Starts an agent as its entry says, full access included: a person pressed it.
    /// [`Response::Session`].
    StartEntry {
        entry: String,
        alias: Option<String>,
        cwd: PathBuf,
        cols: u16,
        rows: u16,
    },
    /// The work that starts at a set time (`session-20`); [`Response::Jobs`], as for the three below. A
    /// person's.
    Jobs,
    /// A new one, or what was changed of one.
    JobSet {
        job: crate::JobView,
    },
    JobDelete {
        id: String,
    },
    /// Starts it now as well.
    JobRun {
        id: String,
    },
    /// What the agents here published (`session-19`); [`Response::Artifacts`], as for the three below.
    /// A person's, for it tells of the work of other agents.
    Artifacts,
    /// What its person decided about the copies. Holds at once.
    ArtifactsSet {
        settings: crate::ArtifactSettings,
    },
    /// A copy with a pin is not deleted for time or room.
    ArtifactPin {
        id: String,
        on: bool,
    },
    /// Deletes the copy, never what was published; without an id all of them.
    ArtifactDelete {
        #[serde(default)]
        id: Option<String>,
    },
    /// Whether this computer tells the writer of a message that it was read, and hears it of others
    /// (`conversation-12` 4.4); [`Response::ReadNotes`], as for the one below. A service that locks no
    /// messages answers with `unsupported_request`.
    ReadNotes,
    /// Holds at once, for every account of this computer. A person's.
    ReadNotesSet {
        on: bool,
    },
    /// How much of the accounts of the agents is used (`adapter-16`); [`Response::Usage`]. Takes as
    /// long as the tools need, at most about 20 seconds. A person's: no program that runs in a
    /// session is told it.
    Usage {
        look: UsageLook,
    },
    /// An agent at rest goes on as a chat with the same conversation, in a new session in the place
    /// of the old one (`session-16`); [`Response::ChatMoved`]. Refused with `agent_works`,
    /// `agent_asks`, `agent_unclear`, `agent_left_work`, `nothing_said`, `text_typed` unless
    /// `drops_text`, `open_elsewhere`, `line_unknown`, `no_chat`, `no_agent`. This and the five below
    /// are a person's.
    ChatOpen {
        target: String,
        /// What is typed and not sent may be lost.
        drops_text: bool,
        /// What the agent may do unasked from the beginning; `None`: it asks (`session-22`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        begins: Option<ChatBegins>,
        /// The size of the terminal, should the chat not begin.
        cols: u16,
        rows: u16,
    },
    /// Back to a terminal, as above.
    ChatClose {
        target: String,
        cols: u16,
        rows: u16,
    },
    /// What changed in a chat after the revision `after`, 0 for all; [`Response::Chat`]. Waits for
    /// news for `wait_ms`, at most 20 seconds.
    ChatRead {
        target: String,
        after: u64,
        wait_ms: u32,
    },
    /// The person says something to an agent at rest. [`Response::Json`] with nothing in it, as for
    /// the two below.
    ChatSay {
        target: String,
        text: String,
    },
    /// Yes or no to a [`weavr_types::ChatQuestion`], by its id.
    ChatAnswer {
        target: String,
        question: String,
        yes: bool,
    },
    ChatMode {
        target: String,
        mode: ChatMode,
    },
    /// The agent leaves what it is at, and what it asked is a no; `agent_rests` where it does
    /// nothing. This and the two below are a person's, too.
    ChatStop {
        target: String,
    },
    /// What can be written after a `/`, and the models; [`Response::ChatOffers`].
    ChatOffers {
        target: String,
    },
    /// The agent goes on with another of these models.
    ChatModel {
        target: String,
        model: String,
    },
    /// What a tool in a session said by itself about the limits of its account; [`Response::Json`]
    /// with nothing in it. Only from inside a session.
    UsageTold {
        limits: Vec<UsageLimit>,
    },
    /// The daily count (`count-1`); [`Response::Count`], as for the three below. Sends nothing.
    CountStatus,
    /// A window in front would show the question now. `ask` in the answer is true for the first
    /// one only, so a surface whose question has another number than `question` in a
    /// [`CountView`] does not send this. A person's.
    CountAsk,
    /// The answer to the question with this number. A yes is a person's, a no anybody's.
    CountAnswer {
        question: u32,
        yes: bool,
    },
    /// The app is open now, in this version and with these mods of the gallery on:
    /// `owner/repository`, at most 50. A person's.
    CountApp {
        version: String,
        mods: Vec<String>,
    },
    /// Starts logging this computer in; [`Response::LoginStarted`] has what to show. A person's,
    /// like everything that changes the account, its devices and its teams (OQ-19).
    LoginStart {
        server: String,
        /// This computer's name in the account.
        name: String,
        /// Development relays only: log in as this name.
        #[serde(default)]
        dev: Option<String>,
        /// Also when an account is still here that the relay no longer lets in.
        #[serde(default)]
        replace_removed: bool,
        /// Also when an account works here: that one stays until this login is confirmed, and
        /// leaves then (`identity-2`). A service from before this refuses it as it refuses any
        /// other, with `already_logged_in`, and has changed nothing.
        #[serde(default)]
        change: bool,
    },
    /// Asks once whether the login was confirmed. Asked again and again while a surface waits;
    /// without that nothing more comes of the login.
    LoginWait {
        login: String,
    },
    Logout,
    /// The accounts of this computer, the active one first (`identity-3`). A person's, like the
    /// three that follow. A service from before them answers `unsupported_request` and has done
    /// nothing.
    Accounts,
    /// Makes an account of [`Request::Accounts`] the active one, by its id there.
    AccountUse {
        account: String,
        /// The person agreed that connected browsers and terminals shared live end.
        #[serde(default)]
        end_live: bool,
    },
    /// Starts a login like [`Request::LoginStart`]; the active account is kept.
    AccountAdd {
        server: String,
        /// This computer's name in the account.
        name: String,
        /// Development relays only: log in as this name.
        #[serde(default)]
        dev: Option<String>,
    },
    /// Takes an account off this computer; the active one is logged out by it.
    AccountRemove {
        account: String,
    },
    /// Whether the relay still knows this computer.
    AccountCheck,
    /// The account's computers, as the relay lists them.
    Devices,
    /// The computer with this name or id.
    DeviceFind {
        device: String,
    },
    /// `device` is an id here and below.
    DeviceRename {
        device: String,
        name: String,
    },
    /// Removing this computer logs it out.
    DeviceRemove {
        device: String,
    },
    /// The account's teams; [`Response::Teams`].
    Teams,
    /// Which team a person means by a name or an id, or by none (the active one), and which
    /// member by a login; [`Response::TeamFound`]. What comes below names both by id.
    TeamFind {
        #[serde(default)]
        team: Option<String>,
        #[serde(default)]
        member: Option<String>,
    },
    /// The members, as the relay gives them, with the `login` that this computer knows each by. In a
    /// member can stand besides: `called`, what the relay calls them now, if that is another login;
    /// instead of it `called_is_another: true`, if it is the login of somebody else here; and
    /// `known: false` for somebody this computer does not know yet, who cannot be written to alone.
    ///
    /// The relay finds people by `called`. So whoever sends it (a [`Request::Grant`]) has to show it
    /// to the person first, beside the login; without that the answer is `login_changed`.
    TeamMembers {
        team: String,
    },
    TeamInvites {
        team: String,
    },
    /// The sessions teammates share with this person.
    TeamSessions,
    /// Grants this account gave and got.
    Grants,
    /// Creates a team and makes it the active one.
    TeamCreate {
        name: String,
    },
    /// Makes a team the one commands act on.
    TeamUse {
        team: String,
    },
    /// Joins with an invite's code or link and makes the team the active one.
    TeamJoin {
        invite: String,
    },
    /// Invites `login`, or whoever has the code first; [`Response::TeamInvited`].
    TeamInvite {
        team: String,
        #[serde(default)]
        login: Option<String>,
        /// `None`: as long as the relay lets it.
        #[serde(default)]
        expires_in_secs: Option<i64>,
    },
    TeamUninvite {
        team: String,
        invite: String,
    },
    /// `role`: `admin` or `member`. A member is named by account id, here and below.
    TeamRole {
        team: String,
        member: String,
        role: String,
    },
    TeamRemove {
        team: String,
        member: String,
        /// Whose sharings end here at once; without it those of everybody on the team.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        login: Option<String>,
    },
    TeamLeave {
        team: String,
    },
    TeamTransfer {
        team: String,
        member: String,
    },
    TeamRename {
        team: String,
        name: String,
    },
    TeamDelete {
        team: String,
        /// The team's name as its person typed it.
        confirm_name: String,
    },
    /// The grants this computer made, from the service's own copy: no network. Their approval mode
    /// always reads `manual` here; [`Request::Grants`] has the real one.
    SharesHere,
    /// The agents in this computer's running sessions; [`Response::Agents`].
    Agents,
    /// What Weavr can do with the agent in a session; [`Response::AgentFeatures`].
    AgentFeatures {
        target: String,
    },
    /// Asks the agent in a session of this computer, read-only and in a run of its own; the
    /// reply comes when it has answered: [`Response::Answered`] or [`Response::AgentRefused`].
    /// `no_agent`: none runs there. `answering_question`: the caller answers one itself now.
    AskAgent {
        target: String,
        question: String,
        asker: Asker,
        timeout_secs: u64,
    },
    /// Which AI tools take questions, and which others are followed; [`Response::AgentTools`].
    AgentTools,
    /// Which versions of the AI tools are on this computer (`adapter-19`); [`Response::ToolVersions`].
    /// Takes some seconds. A person's: it starts programs.
    ToolVersions,
    /// How the screen of the agent in a session is read (`adapter-7`); [`Response::Json`].
    AgentExplain {
        target: String,
    },
    /// The built-in template of a tool, by its name or its program's; [`Response::Json`].
    AgentTemplate {
        tool: String,
    },
    /// Any request this build does not know; never sent. The service answers it with the code
    /// `unsupported_request` and goes on.
    #[serde(other)]
    Unsupported,
}

/// What people of a team wrote to each other.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TalkList {
    pub revision: u64,
    /// The relay carries messages. `None`: not known while there is no link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carried: Option<bool>,
    /// The oldest first; `None`: as at the revision the surface has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub messages: Option<Vec<TalkView>>,
    /// The team commands that teammates show, by account; there when `messages` are. `None`
    /// beside them: the service is from before the names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commands: Option<Vec<ShownCommands>>,
    /// What else a room has to say about computers and locked messages; there when `messages` are.
    /// `None` beside them: the service locks nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<Vec<TalkLine>>,
    /// Other logins by which teammates know the person of this computer: a message that names one of
    /// them names this person. There when `messages` are, if there is any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub own_logins: Vec<String>,
}

/// One line in a room, or above all of them (`conversation-10` section 5). The words, and the
/// buttons that go with a case, are the surface's; whether a case holds is the service's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TalkLine {
    pub case: LineCase,
    /// Since when it holds, or when it came about.
    pub at_ms: i64,
    /// The room it stands in, as in a [`TalkView`]; one line for each. `None`: it is about this
    /// person or this computer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    /// Whom it is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub login: Option<String>,
    /// Which computer of theirs: its id for the requests about it, and its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub computer: Option<String>,
    /// The other name in the line: the computer that can confirm a [`LineCase::NewComputer`], or
    /// the login from before an [`LineCase::OtherLogin`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<String>,
}

/// Which line it is, in the order of the table in section 5 of `conversation-10`; then the codes
/// of its §4.3 for which nothing leaves this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineCase {
    /// What is written to them now goes unlocked, until the last day.
    NotLocked,
    /// The same, because this computer cannot keep a key.
    NotLockedHere,
    /// After the last day: they have no computer with a key.
    NoKey,
    /// They wrote something that was not locked. It is not shown.
    RefusedNotLocked,
    NewPerson,
    /// Not confirmed; its owner can do that at `other`.
    NewComputer,
    /// Not confirmed, and no other computer of theirs could do it: "It is elif" is offered, as
    /// in the two below.
    NewComputerAlone,
    /// Their computer had no key, and got one after the last day.
    FirstKeyLate,
    /// Another account has a login that is known already.
    OtherAccount,
    /// A known account has another login; `other` is the one from before.
    OtherLogin,
    ComputerRemoved,
    /// The relay no longer names it.
    ComputerNotNamed,
    /// A new computer in this person's own account waits for its code to be typed here.
    OwnNewComputer,
    /// This computer is the new one: a [`Request::CodeShow`] gives the code to type at another.
    /// The code itself is never in a list.
    OwnNotJoined,
    Compared,
    /// The relay names another key than the known one. Nothing is sent there.
    OtherKey,
    /// Something came in their name that their computer did not lock.
    NotOpened,
    ClocksDiffer,
    /// The secure store does not answer.
    KeyUnreadable,
    /// Its key is gone: a new login is needed.
    KeyLost,
    /// The relay cannot carry locked messages, and a key of a reader is known.
    ServerTooOld,
    /// This computer cannot keep a key and its person has another one that does, so nobody takes
    /// what is written here. What others write still comes, until the last day.
    NotSentHere,
    /// This computer cannot keep a key, and the last day is over: nothing goes out or comes in.
    NoKeyHere,
    /// Which computers are known cannot be read here, so everything waits.
    ListUnreadable,
    /// What is written goes unlocked to everybody: the relay does not know locked messages, and
    /// nobody was ever named here. Until the last day.
    NotLockedYet,
    /// The code that this computer shows does not work any more: five wrong ones were tried.
    CodeUsedUp,
    /// The server gave this login another account, and it goes on with the list of the one before
    /// (N-13).
    WentOn,
    /// Another computer of this person's own account that the server named on the first day, and
    /// nobody confirmed since: it gets their messages.
    OwnFirstSeen,
    /// A login under another name came in the place of one here, so nobody is known yet.
    FirstDayAgain,
    /// One that this surface has no words for; it shows nothing.
    #[serde(other)]
    Unknown,
}

/// What an agent may do unasked when its chat begins (`session-22`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatBegins {
    /// What it may do in its terminal, as far as that is known; else it asks.
    AsThere,
    With(ChatMode),
}

/// What the agent of a chat knows and can go on with.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatOffers {
    pub commands: Vec<ChatCommand>,
    pub models: Vec<ChatModel>,
    /// The id of the one that was chosen; `None` where nobody here chose one.
    #[serde(default)]
    pub model: Option<String>,
}

/// A chat, or what changed in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatView {
    pub session_id: String,
    /// The tool, for people.
    pub name: String,
    pub state: ChatState,
    pub mode: ChatMode,
    /// What its person may choose from; empty from a service of contract 28, which has all.
    #[serde(default)]
    pub modes: Vec<ChatMode>,
    /// The same with those that came later, which an earlier surface could not read.
    #[serde(default)]
    pub all_modes: Vec<ChatMode>,
    /// Its person stopped it, and it has not ended yet.
    #[serde(default)]
    pub stops: bool,
    /// The question that waits longest.
    #[serde(default)]
    pub question: Option<ChatQuestion>,
    /// The pieces that are new or changed, in their order.
    pub items: Vec<ChatItem>,
    /// Older pieces than this one are not kept any more.
    pub first: u64,
    /// To ask with the next time.
    pub revision: u64,
    /// There is more already: to be asked for at once.
    #[serde(default)]
    pub more: bool,
}

/// Whose programs are asked for [`Request::Usage`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageLook {
    /// Of none: what is known already.
    Known,
    /// Of the tools with an agent that runs here.
    Running,
    /// Of every tool on this computer that can say it.
    Installed,
}

/// What one tool said about the limits of its account. It is in the memory of the service only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolUsage {
    /// The tool's stable name, and the one for people.
    pub tool: String,
    pub name: String,
    /// Whether Weavr can ask it at all.
    pub says: bool,
    /// What it said last, at `read_at_ms`.
    #[serde(default)]
    pub limits: Vec<UsageLimit>,
    #[serde(default)]
    pub read_at_ms: Option<i64>,
    /// Why it said nothing since: `not_installed`, `too_old`, `timed_out`, `refused`, `unreadable`.
    /// `not_yet`: it tells it by itself, and has not done so.
    #[serde(default)]
    pub trouble: Option<String>,
}

/// The names of the team commands that one teammate shows, on all their computers together: each
/// once, whatever its capital letters, in the order of the alphabet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShownCommands {
    pub account: String,
    pub names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TalkView {
    pub id: String,
    pub team: String,
    /// The team's id for the room of everybody, or the account id of the other person.
    pub room: String,
    /// Who wrote it, as the relay knows them.
    pub login: String,
    /// The account that wrote it, from this computer's own list of known people and never from what
    /// the relay adds (`conversation-10` M-3). `None`: the service does not know it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// The person of this computer wrote it, here or on another one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mine: bool,
    /// As it was written; a surface shows no control characters of it.
    pub text: String,
    pub at_ms: i64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unread: bool,
    #[serde(default)]
    pub state: TalkState,
    /// Accounts of which no computer was on yet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waits_for: Vec<String>,
    /// The paired phone or browser on which the person of this computer wrote it, by the label it
    /// had then (`conversation-9` M-7). Nobody else is told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written_on: Option<String>,
    /// Whether it came, or went, locked between computers (`conversation-10`). `None`: the service
    /// does not say, or it has not left yet; only `false` gets a mark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    /// Whether a command in it may run without a press (M-8). It allows and never orders: what the
    /// surface asks for besides stays. `None`: the service does not decide that, and the surface
    /// goes on as before. Worked out for each answer, so never kept in a file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub may_run: Option<bool>,
    /// Accounts it was for that are no longer in the team and never said that they have it (M-6).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left: Vec<String>,
    /// How far one's own message came, at the computer where it was written (`conversation-12`).
    /// `None`: words say it, it is not one's own from here, or the service does not say it. Who has
    /// it and who read it, no surface is told. Worked out for each answer, as `may_run`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign: Option<TalkSign>,
    /// With [`TalkSign::Late`]: until when it is tried.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tries_until_ms: Option<i64>,
}

/// What stands below one's own message (`conversation-12` 4.1). The reader who is furthest behind
/// decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TalkSign {
    /// For somebody it is still only at the computer where it was written.
    Here,
    /// For everybody who does not have it yet, it waits at the server.
    Server,
    /// A computer of everybody has it.
    Arrived,
    /// Everybody read it.
    Read,
    /// Three days are over and somebody does not have it. It is still tried.
    Late,
    /// Somebody did not get it, and it is not tried any more.
    GivenUp,
    /// One that a newer service sends.
    #[serde(other)]
    Unknown,
}

/// A person as this computer knows them, with all their computers but this one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownPerson {
    pub account: String,
    pub login: String,
    pub computers: Vec<KnownComputer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownComputer {
    pub device: String,
    pub name: String,
    pub known: KnownBy,
    /// Without one Weavr is old there, or cannot keep a key.
    pub has_key: bool,
    /// Whether a [`Request::ComputerConfirm`] is offered for it now.
    pub by_press: bool,
    /// The name under which it was first known here, if the relay has another one now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    /// Since when it is on the list here; 0: the service does not say it.
    #[serde(default)]
    pub since_ms: i64,
}

/// How a computer came to be known (`conversation-10` §3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnownBy {
    FirstSight,
    Code,
    Introduced,
    Press,
    /// It was removed.
    Gone,
    /// Also a word that is not known here.
    #[serde(other)]
    NotConfirmed,
}

/// How far a message of one's own came.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "is", content = "why")]
pub enum TalkState {
    /// It is where it can be now.
    #[default]
    Sent,
    /// It has not left this computer.
    Sending,
    /// Those it still waits for did not come in time.
    GivenUp,
    /// The relay took it from nobody, with its code.
    Refused(String),
}

/// Who puts a question, as the asked agent is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Asker {
    /// The owner of this computer, from the command line.
    Owner,
    /// Another agent on this computer.
    Agent,
}

/// An agent found in a running session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentView {
    pub session: SessionView,
    pub provider: Provider,
    /// The provider conversation that belongs to the session, when it can be told.
    #[serde(default)]
    pub conversation: Option<String>,
    /// Several conversations of this provider in the same folder and none named: which one
    /// belongs to the session cannot be told.
    #[serde(default)]
    pub ambiguous: bool,
    pub state: AgentState,
    /// What it runs in the background, as in a [`StageView`]. `None` too where only one agent was
    /// asked for, and from a service that does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<Vec<Child>>,
    /// Who asked for this runs inside the agent's session.
    #[serde(default)]
    pub current: bool,
}

/// What an adapter says about one of its features.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeatureView {
    pub feature: Feature,
    pub support: Support,
}

/// An agent's answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentAnswer {
    pub agent: AgentView,
    pub text: String,
    pub source: AnswerSource,
    /// The conversation it was given in.
    #[serde(default)]
    pub conversation: Option<String>,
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
    /// When its program ended. `None`: it runs, nobody saw the end, or the service is an older
    /// one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at_ms: Option<i64>,
    /// The session's process id while it runs; lets `weavr agents` find what runs inside it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    /// In [`Response::Sessions`]: it ended before any workspace layout had it, and its last
    /// screen is there. A surface that shows layouts gives it a pane, like a running one that it
    /// did not know.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unplaced: bool,
    /// Its agent has no terminal: it is a chat, for a surface that knows [`Request::ChatRead`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chat: bool,
    /// What it is for, in its owner's words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// What was started in it, to start it again: in [`Response::Sessions`] and
    /// [`Response::Workspace`], and when attaching. `None`: the default shell, or not told. The
    /// arguments can hold private things: a surface does not print them unasked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Whether the conversation of the AI tool that ended here can go on: in
    /// [`Response::Workspace`] and when attaching. `None`: it runs, no such tool was started
    /// here, or the service is an older one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continues: Option<Continues>,
    /// It did not end by itself: the service ended, or the computer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub left: bool,
    /// The id of the session from inside which it was started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_by: Option<String>,
    /// The folder of the workspace that lists it, where that is not `workspace`. It says where a
    /// surface shows it, and nothing about who may reach it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<PathBuf>,
}

impl SessionView {
    /// The folder of the workspace that lists it.
    pub fn listed_in(&self) -> &Path {
        self.home.as_deref().unwrap_or(&self.workspace)
    }

    /// Whether it shows a server of its person (`session-21`), wherever it was opened.
    pub fn shows_a_server(&self) -> bool {
        crate::servers::shows_a_server(&self.args)
    }
}

/// A session that was to go on by itself: `new` took its place, or why it could not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WentOn {
    pub old: String,
    pub alias: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
}

/// A running session in which something goes on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoingOnView {
    pub session_id: String,
    pub alias: String,
    /// The agent or the program, for people; empty when it cannot be told.
    pub what: String,
    /// What the agent does, when one is in it and its screen says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<weavr_types::Stage>,
    /// There is an agent in it.
    pub agent: bool,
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
        /// The service's [`CONTRACT`].
        #[serde(default)]
        contract: u32,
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
        layout: Box<Layout>,
        sessions: Vec<SessionView>,
        /// Tells this layout from every other one. 0: from a service before it.
        #[serde(default)]
        revision: u64,
        /// What was started again for `go_on`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        went_on: Vec<WentOn>,
    },
    GoingOn {
        sessions: Vec<GoingOnView>,
    },
    Workspaces {
        workspaces: Vec<WorkspaceView>,
    },
    Saved,
    /// The layout is stored; `revision` is the one to name next time. It is that of the layout as
    /// it is stored, which can have pins that the one sent did not.
    LayoutSaved {
        revision: u64,
    },
    /// During an attach: the session's process ended.
    Ended {
        exit_code: Option<i32>,
        /// As in [`SessionView::continues`], now that it ended.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        continues: Option<Continues>,
    },
    Error {
        code: String,
    },
    Talk(Box<TalkList>),
    Computers {
        people: Vec<KnownPerson>,
    },
    CodeShown {
        code: PairCode,
        expires_in_secs: u32,
    },
    /// This computer and that one have compared their keys.
    Compared {
        account: String,
        login: String,
        computer: Box<KnownComputer>,
    },
    /// A relay answer passed on as it came.
    Json {
        value: serde_json::Value,
    },
    Remote(Box<RemoteStatus>),
    Update(Box<UpdateView>),
    Count(Box<CountView>),
    HistoryBar {
        on: bool,
        /// The person set the variable themselves where the service was started. Theirs counts,
        /// and the switch changes nothing.
        #[serde(default)]
        own_variable: bool,
    },
    Awake {
        on: bool,
        /// It is being kept awake, as far as it is plugged in.
        now: bool,
        /// This system has let Weavr do it, or was not asked yet.
        possible: bool,
    },
    Servers {
        servers: Vec<crate::ServerView>,
    },
    Jobs {
        jobs: Vec<crate::JobView>,
    },
    AgentEntries {
        all: Box<crate::AgentEntries>,
    },
    ShellCommand {
        command: Box<crate::ReadCommand>,
    },
    TokenCounts {
        all: Box<crate::TokenCounts>,
    },
    Artifacts {
        settings: crate::ArtifactSettings,
        /// The newest first.
        items: Vec<crate::ArtifactView>,
        /// How many copies went by themselves, for time or room.
        #[serde(default)]
        gone: u32,
        /// The stable name and the one for people of each tool that Weavr can hear it of.
        #[serde(default)]
        tools: Vec<(String, String)>,
    },
    ReadNotes {
        on: bool,
    },
    /// The session that goes on in the place of the old one. `trouble`: a chat did not begin, and this
    /// is its terminal again: `chat_did_not_start`, `chat_silent`.
    ChatMoved {
        session: Box<SessionView>,
        #[serde(default)]
        trouble: Option<String>,
    },
    Chat(Box<ChatView>),
    ChatOffers(Box<ChatOffers>),
    /// By name: the tools with an agent that runs here, and those that said something before.
    Usage {
        tools: Vec<ToolUsage>,
    },
    RemoteCode {
        code: PairCode,
        /// [`RemoteStatus::offer`] while the status is about this code.
        offer: u64,
        expires_in_secs: u32,
    },
    /// A terminal is shared live with one person (`remote-2`).
    SharedLive {
        /// As [`Request::Grant`] is answered for the other capabilities.
        grant: serde_json::Value,
        /// For that person's browser, once. The owner tells it to them.
        code: PairCode,
        expires_in_secs: u32,
    },
    /// Remote access was turned off; every browser is cut.
    RemoteOff(RemoteCut),
    /// A browser was forgotten, and cut if it was connected.
    RemoteForgotten(RemoteCut),
    DecidedInBrowser {
        request_ids: Vec<String>,
    },
    /// This window counts now.
    Counted {
        /// How many do, this one among them.
        windows: usize,
    },
    /// During an attach: a browser took the terminal's size, or gave it back. Views from
    /// before this message existed pass it over.
    Resized {
        cols: u16,
        rows: u16,
        by_browser: bool,
    },
    LoginStarted {
        /// Names it in [`Request::LoginWait`].
        login: String,
        /// The person enters this code at that address.
        user_code: String,
        verification_uri: String,
    },
    /// Not confirmed yet: ask again after this time.
    LoginWaiting {
        again_in_ms: u64,
    },
    LoggedIn {
        account: Box<Account>,
        /// It is the account that was here already, and nothing changed (`identity-2`).
        #[serde(default)]
        same: bool,
        /// Why the relay could not be told that a login ended: that of the earlier account, or
        /// this one where one from before stays in use. The account still lists that computer.
        #[serde(default)]
        relay: Option<RelayError>,
    },
    LoginRefused {
        /// The relay's word for it.
        reason: String,
    },
    /// The account left this computer, which is in local use if it was the active one. `relay`:
    /// why the relay could not be told.
    LoggedOut {
        relay: Option<RelayError>,
    },
    /// To [`Request::Accounts`].
    Accounts {
        accounts: Vec<AccountView>,
    },
    /// The relay was asked and did not do it, or did not answer.
    RelayRefused {
        error: RelayError,
    },
    Teams {
        /// As the relay lists them.
        teams: Vec<serde_json::Value>,
        /// The id of the one commands act on when none is named.
        active: Option<String>,
    },
    TeamFound {
        team: serde_json::Value,
        /// There if one was asked for.
        member: Option<serde_json::Value>,
    },
    TeamInvited {
        invite: serde_json::Value,
        link: String,
    },
    Shares {
        shares: Vec<Held>,
    },
    Stages {
        stages: Vec<StageView>,
    },
    Work {
        work: weavr_types::Work,
    },
    Questions {
        questions: Vec<QuestionView>,
    },
    Agents {
        agents: Vec<AgentView>,
    },
    AgentFeatures {
        agent: Box<AgentView>,
        features: Vec<FeatureView>,
    },
    Answered(Box<AgentAnswer>),
    /// The agent was not asked (`read_only_unverified`, `conversation_ambiguous`), or did not
    /// answer (`not_installed`, `timed_out`, `provider_error`, `unreadable_output`).
    AgentRefused {
        code: String,
        /// The provider's own words, or how long it was waited for.
        detail: String,
        agent: Box<AgentView>,
    },
    ToolVersions {
        tools: Vec<ToolVersion>,
    },
    AgentTools {
        /// The tools that take questions.
        answering: Vec<Provider>,
        /// Names of tools followed through a file the person added.
        added: Vec<String>,
        /// Such files that cannot be read.
        broken: Vec<String>,
        /// The stable names of those that [`Request::StartAgent`] takes. Empty from a service
        /// that does not say.
        #[serde(default)]
        starting: Vec<String>,
        /// Those of them that have no adapter and are on this computer.
        #[serde(default)]
        others: Vec<OtherTool>,
    },
}

/// A tool that Weavr knows from a template only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtherTool {
    /// What [`Request::StartAgent`] takes.
    pub id: String,
    pub name: String,
    pub program: String,
}

/// An AI tool that is installed here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolVersion {
    pub tool: String,
    pub name: String,
    /// `None`: it did not say one.
    #[serde(default)]
    pub version: Option<String>,
    /// The program and arguments with which it updates itself, for a terminal; empty where Weavr does
    /// not know them.
    #[serde(default)]
    pub update: Vec<String>,
}

/// One account of this computer, as its person sees it (`identity-3`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountView {
    /// Names it in the requests about it, on this computer only.
    pub id: String,
    pub login: String,
    pub server: String,
    pub active: bool,
    /// The relay no longer accepts this computer for it.
    pub login_needed: bool,
}

/// Why the relay did not do what it was asked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum RelayError {
    /// The credential is not (or no longer) valid: the device was removed or logged out.
    Unauthorized,
    Unreachable(String),
    /// The HTTP status and the relay's stable code.
    Failed(u16, String),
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

/// Newer versions of Weavr as the surfaces show them. A build is `<version>+<commit>`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateView {
    pub automatic: bool,
    /// The build of the running service.
    pub running: String,
    /// An installed one that is used once the service starts again.
    pub installed: Option<String>,
    /// One that could be installed; only known after a look.
    pub available: Option<String>,
    /// Milliseconds since the Unix epoch; 0: never.
    pub checked_at_ms: i64,
    /// Why the last look or installation came to nothing: a code.
    pub problem: Option<String>,
    /// A newer build of the desktop app that could be installed; only known after a look.
    #[serde(default)]
    pub app_available: Option<String>,
    /// The build of the desktop app that this request installed.
    #[serde(default)]
    pub app: Option<String>,
}

/// The daily count (`count-1`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CountView {
    pub on: bool,
    /// `not_a_release`, `other_folder`, `environment`, `said_no` or `not_answered`: the first
    /// that holds.
    pub off_because: Option<String>,
    /// The number of the question that is asked now.
    pub question: u32,
    /// The question is to be shown now: only ever in the answer to a [`Request::CountAsk`].
    #[serde(default)]
    pub ask: bool,
    /// Exactly what belongs to today, or would if it were on.
    pub messages: Vec<String>,
    /// The last day in UTC on which something was sent, `YYYY-MM-DD`.
    pub last_day: Option<String>,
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
    /// Another number than before says that a browser came, 0 that none did yet: the surfaces
    /// ring then.
    #[serde(default)]
    pub last_arrival: i64,
    /// Teammates who are connected to a terminal that is shared live (`remote-2` R-7), each
    /// sharing once: who may type first, then the longest connected.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub watching: Vec<RemoteWatching>,
    /// Every terminal of this computer that is shared live, whether somebody is there or not, and
    /// for a minute also one whose sharing ended; the one that was shared first comes first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shared: Vec<RemoteShared>,
    /// The switch of [`Request::RemoteNotices`]; it does not depend on `on`. `None`: the service
    /// is from before it, and a surface shows none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notices: Option<bool>,
}

/// One live sharing, and what came of it so far (`remote-2` R-7): a short visit counts as well.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteShared {
    pub grant_id: String,
    pub login: String,
    pub session_id: String,
    /// The terminal's name now.
    pub alias: String,
    /// Whether the teammate may type.
    pub types: bool,
    /// When it was shared.
    pub since_ms: i64,
    /// When it ends by itself, in UTC as in a grant.
    pub expires_at: String,
    /// What came of its code.
    pub code: PairState,
    /// When the code was used. From then on that browser may come back without one.
    pub used_at_ms: Option<i64>,
    /// How often the teammate came; a higher number than before rings. Who was away for less
    /// than a minute did not come anew.
    pub visits: u32,
    /// Whether they are connected now.
    pub here: bool,
    /// When they were connected last.
    pub last_here_ms: Option<i64>,
    /// Whether they typed there.
    pub typed: bool,
    /// The sign names them: they are connected, or were until a moment ago.
    pub on_sign: bool,
    /// The sharing is over.
    pub ended: bool,
}

/// A teammate who sees one terminal of this computer now, and may type in it if it was shared so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteWatching {
    pub grant_id: String,
    pub login: String,
    pub session_id: String,
    /// The terminal's name now.
    pub alias: String,
    pub types: bool,
    pub since_ms: i64,
    /// When it ends by itself, in UTC as in a grant.
    pub expires_at: String,
}

/// A browser that is connected now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteConnected {
    pub browser_id: String,
    pub label: String,
    pub since_ms: i64,
}

/// A code as it is shown: `7K3M-Q2XV-9TBD-H4NE`. It never gets into a log or an error text.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PairCode(pub String);

impl fmt::Debug for PairCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PairCode(..)")
    }
}

/// What came of the last code, for the surface that shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PairState {
    /// No code was asked for yet.
    #[default]
    None,
    Waiting {
        expires_in_secs: u32,
    },
    Paired {
        browser_id: String,
        label: String,
    },
    Expired,
    /// Wrong codes used up its attempts.
    UsedUp,
    /// Remote access was turned off, or this computer left its account.
    Withdrawn,
    /// The browser knew the code, but could not be saved.
    NotSaved,
}

/// A paired browser, without its key. Times are milliseconds since the Unix epoch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteBrowser {
    pub id: String,
    /// What its owner called it, or else what it calls itself.
    pub label: String,
    /// Whether it is the phone app and no browser. `None`: the service is from before it said so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<bool>,
    pub paired_at_ms: i64,
    pub last_used_at_ms: i64,
    /// Whether questions may be decided on there ([`Request::RemoteApproval`]). `None`: the
    /// service does not offer that, so surfaces do not either.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_approval: Option<bool>,
    /// Whether messages of the team may be read and written there ([`Request::RemoteMessages`]).
    /// `None`: the service is from before that, and a surface shows no switch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_messages: Option<bool>,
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
    /// Where its owner put it. Surfaces list these first and the others after them by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<u32>,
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
    /// a reboot on some systems): not the same as removed.
    CredentialMissing,
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn what_the_relay_said_arrives_as_it_was() {
        for error in [
            RelayError::Unauthorized,
            RelayError::Unreachable("no route".into()),
            RelayError::Failed(409, "last_owner".into()),
        ] {
            let reply = Response::RelayRefused { error };
            let text = serde_json::to_string(&reply).unwrap();
            assert_eq!(serde_json::from_str::<Response>(&text).unwrap(), reply);
        }
    }

    #[test]
    fn a_field_added_later_may_be_missing() {
        let text = r#"{"type": "TeamFind"}"#;
        let expected = Request::TeamFind {
            team: None,
            member: None,
        };
        assert_eq!(serde_json::from_str::<Request>(text).unwrap(), expected);
        let text = r#"{"type": "LoginStart", "server": "s", "name": "n", "later": 1}"#;
        assert!(serde_json::from_str::<Request>(text).is_ok());
    }

    /// `identity-2`: a surface or a service from before the change of the user names neither.
    #[test]
    fn a_login_from_before_the_change_of_the_user_is_one_like_any_other() {
        let text = r#"{"type":"LoginStart","server":"s","name":"n"}"#;
        let request: Request = serde_json::from_str(text).unwrap();
        assert!(matches!(request, Request::LoginStart { change: false, .. }));
        let account = r#"{"server":"s","account_id":"acc_1","login":"elif","device_id":"dev_1","device_name":"pc"}"#;
        let text = format!(r#"{{"type":"LoggedIn","account":{account}}}"#);
        let reply: Response = serde_json::from_str(&text).unwrap();
        let like_any = |r: &Response| {
            matches!(
                r,
                Response::LoggedIn {
                    same: false,
                    relay: None,
                    ..
                }
            )
        };
        assert!(like_any(&reply));
    }

    /// `identity-3`: what may end is ended only where a person said so.
    #[test]
    fn a_switch_ends_nothing_live_unless_it_says_so() {
        let text = r#"{"type":"AccountUse","account":"x"}"#;
        let request: Request = serde_json::from_str(text).unwrap();
        let expected = Request::AccountUse {
            account: "x".into(),
            end_live: false,
        };
        assert_eq!(request, expected);
    }

    /// `conversation-9`: likewise; and to turn it off nobody has to name a device.
    #[test]
    fn an_earlier_service_has_no_switch_for_messages() {
        let mut said = serde_json::json!({"id": "rbr_1", "label": "Weavr app on Pixel 8",
            "paired_at_ms": 1, "last_used_at_ms": 2});
        for switch in [None, Some(false), Some(true)] {
            if let Some(on) = switch {
                said["remote_messages"] = on.into();
            }
            let browser: RemoteBrowser = serde_json::from_value(said.clone()).unwrap();
            assert_eq!(browser.remote_messages, switch);
            assert_eq!(serde_json::json!(browser), said);
        }
        let all = r#"{"type":"RemoteMessages","on":false}"#;
        let expected = Request::RemoteMessages {
            on: false,
            browser: None,
        };
        assert_eq!(serde_json::from_str::<Request>(all).unwrap(), expected);
    }

    /// `notify-1` N-6: a service from before the switch has none, which is not "off".
    #[test]
    fn an_earlier_service_has_no_switch_for_phones() {
        let mut said = serde_json::json!({"on": true, "connected": [], "browsers": [],
            "offer": 0, "pairing": {"state": "none"}});
        for switch in [None, Some(false), Some(true)] {
            if let Some(on) = switch {
                said["notices"] = on.into();
            }
            let status: RemoteStatus = serde_json::from_value(said.clone()).unwrap();
            assert_eq!(status.notices, switch);
            let again = serde_json::json!(status);
            assert_eq!(again.get("notices"), said.get("notices"));
        }
        let request = serde_json::json!(Request::PersonHere);
        assert_eq!(request, serde_json::json!({"type": "PersonHere"}));
        let request = r#"{"type":"RemoteNotices","on":false}"#;
        let expected = Request::RemoteNotices { on: false };
        assert_eq!(serde_json::from_str::<Request>(request).unwrap(), expected);
    }

    /// `adapter-8` AC-9: a list from an earlier service names no work, and says so.
    #[test]
    fn an_agent_from_an_earlier_service_has_no_word_about_its_background() {
        let mut agent = serde_json::json!({
            "session": {"id": "ses_1", "alias": "api", "workspace": "shop-api", "pid": 7,
                "state": "running", "started_at_ms": 0, "exit_code": null},
            "provider": "claude-code", "conversation": null, "ambiguous": false,
            "state": "idle", "current": false,
        });
        let read = |agent: &serde_json::Value| -> AgentView {
            serde_json::from_value(agent.clone()).unwrap()
        };
        assert_eq!(read(&agent).background, None);
        assert!(serde_json::json!(read(&agent)).get("background").is_none());
        agent["background"] = serde_json::json!([{"kind": "shell", "name": "npm run dev"}]);
        assert_eq!(
            serde_json::json!(read(&agent))["background"],
            agent["background"]
        );
    }

    /// `conversation-5` G-1 and G-3. A service from before it says nothing of commands.
    #[test]
    fn the_names_of_commands_go_to_the_service_and_come_with_the_messages() {
        for told in [
            r#"{"type":"TalkCommands","names":["review"]}"#,
            r#"{"type":"TalkCommands","names":["review"],"own":["review","ship"]}"#,
        ] {
            let request: Request = serde_json::from_str(told).unwrap();
            assert_eq!(serde_json::to_string(&request).unwrap(), told);
        }

        let mut said = serde_json::json!({"revision": 7, "messages": []});
        for commands in [
            None,
            Some(serde_json::json!([])),
            Some(serde_json::json!([{"account": "acc_elif", "names": ["review"]}])),
        ] {
            if let Some(commands) = commands {
                said["commands"] = commands;
            }
            let list: TalkList = serde_json::from_value(said.clone()).unwrap();
            assert_eq!(serde_json::to_value(list).unwrap(), said);
        }
    }

    /// `conversation-6`: a service that does not offer the switch says nothing of it.
    #[test]
    fn a_browser_has_a_switch_only_where_the_service_offers_one() {
        let all = r#"{"type":"RemoteApproval","on":false}"#;
        let request: Request = serde_json::from_str(all).unwrap();
        let expected = Request::RemoteApproval {
            on: false,
            browser: None,
        };
        assert_eq!(request, expected);

        let mut said = serde_json::json!({"id": "rbr_1", "label": "Chrome · Android",
            "paired_at_ms": 1, "last_used_at_ms": 2});
        for switch in [None, Some(false), Some(true)] {
            if let Some(on) = switch {
                said["remote_approval"] = on.into();
            }
            let browser: RemoteBrowser = serde_json::from_value(said.clone()).unwrap();
            assert_eq!(browser.remote_approval, switch);
            assert_eq!(serde_json::to_value(browser).unwrap(), said);
        }
    }

    /// `session-10`, H-9: a service from before it leaves the time out, and so does a newer one
    /// of a session that runs.
    #[test]
    fn when_a_session_ended_is_said_where_it_is_known() {
        let mut said = serde_json::json!({"id": "ses_1", "alias": "api", "workspace": "/shop",
            "state": "exited", "started_at_ms": 5, "exit_code": 0});
        let read = |said: &serde_json::Value| -> SessionView {
            serde_json::from_value(said.clone()).unwrap()
        };
        assert_eq!(read(&said).ended_at_ms, None);
        assert_eq!(serde_json::to_value(read(&said)).unwrap(), said);
        said["ended_at_ms"] = 70.into();
        assert_eq!(read(&said).ended_at_ms, Some(70));
        assert_eq!(serde_json::to_value(read(&said)).unwrap(), said);
    }

    /// `conversation-10` §4.4: what a surface asks, and how it stands in a message to the service.
    #[test]
    fn a_surface_asks_about_computers_and_codes_by_name() {
        for told in [
            r#"{"type":"Talk","known":7,"sealed":true}"#,
            r#"{"type":"TalkGiven","message":"msg_1","account":"acc_elif"}"#,
            r#"{"type":"TalkGiven","message":"msg_1"}"#,
            r#"{"type":"Computers","team":"team_1"}"#,
            r#"{"type":"Computers"}"#,
            r#"{"type":"ComputerConfirm","device":"dev_1"}"#,
            r#"{"type":"CodeShow","account":"acc_elif"}"#,
            r#"{"type":"CodeShow"}"#,
            r#"{"type":"CodeEnter","code":"7K3M-Q2XV-9TBD-H4NE","account":"acc_elif"}"#,
            r#"{"type":"CodeEnter","code":"7K3M-Q2XV-9TBD-H4NE","device":"dev_1"}"#,
        ] {
            let request: Request = serde_json::from_str(told).unwrap();
            assert_ne!(request, Request::Unsupported, "{told}");
            assert_eq!(serde_json::to_string(&request).unwrap(), told);
            assert!(!format!("{request:?}").contains("7K3M"), "{told}");
        }
    }

    /// AC-22: whoever is from before the fields says nothing of them, and nothing is made of that.
    #[test]
    fn ac_22_a_message_from_a_service_that_locks_nothing_reads_and_is_written_as_before() {
        let old = serde_json::json!({"revision": 7, "carried": true, "messages": [
            {"id": "msg_1", "team": "team_1", "room": "team_1", "login": "elif",
             "text": "/review", "at_ms": 5, "state": {"is": "sent"}}], "commands": []});
        let read: TalkList = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(serde_json::to_value(read).unwrap(), old);
        let request = r#"{"type":"Talk","known":null}"#;
        let asked: Request = serde_json::from_str(request).unwrap();
        assert_eq!(serde_json::to_string(&asked).unwrap(), request);
    }

    #[test]
    fn what_the_service_knows_of_a_message_reaches_the_surface() {
        let new = serde_json::json!({"revision": 8, "messages": [
            {"id": "msg_1", "team": "team_1", "room": "team_1", "login": "elif",
             "account": "acc_elif", "text": "/review", "at_ms": 5, "state": {"is": "sent"}, "locked": true,
             "may_run": false, "left": ["acc_ada"]},
            {"id": "msg_2", "team": "team_1", "room": "team_1", "login": "mert",
             "text": "Hello", "at_ms": 6, "state": {"is": "sent"}, "locked": false,
             "may_run": true}],
            "lines": [
                {"case": "new_computer", "at_ms": 7, "room": "acc_elif", "account": "acc_elif",
                 "login": "elif", "device": "dev_2", "computer": "Laptop", "other": "Desktop"},
                {"case": "key_lost", "at_ms": 8}]});
        let read: TalkList = serde_json::from_value(new.clone()).unwrap();
        assert_eq!(serde_json::to_value(read).unwrap(), new);
    }

    #[test]
    fn the_list_of_computers_says_how_each_is_known() {
        for told in [
            serde_json::json!({"type": "Computers", "people": [
                {"account": "acc_elif", "login": "elif", "computers": [
                    {"device": "dev_1", "name": "Desktop", "known": "first_sight",
                     "has_key": true, "by_press": false, "before": "Work", "since_ms": 7},
                    {"device": "dev_2", "name": "Laptop", "known": "not_confirmed",
                     "has_key": true, "by_press": true, "since_ms": 8}]}]}),
            serde_json::json!({"type": "CodeShown", "code": "7K3M-Q2XV-9TBD-H4NE",
                "expires_in_secs": 300}),
            serde_json::json!({"type": "Compared", "account": "acc_elif", "login": "elif",
                "computer": {"device": "dev_1", "name": "Desktop", "known": "code",
                             "has_key": true, "by_press": false, "since_ms": 9}}),
        ] {
            let reply: Response = serde_json::from_value(told.clone()).unwrap();
            assert_eq!(serde_json::to_value(&reply).unwrap(), told);
            assert!(!format!("{reply:?}").contains("7K3M"));
        }
        // From a service that does not say since when it knows it.
        let before = r#"{"device": "dev_1", "name": "Desktop", "known": "code",
            "has_key": true, "by_press": false}"#;
        let before: KnownComputer = serde_json::from_str(before).unwrap();
        assert_eq!((before.before, before.since_ms), (None, 0));
    }

    /// A newer service may have cases that this surface does not know. One of them must not cost
    /// it the whole list, nor make a computer look confirmed.
    #[test]
    fn a_word_from_a_newer_service_is_read_on_the_safe_side() {
        let line = r#"{"case": "of_tomorrow", "at_ms": 1, "later": {}}"#;
        let line: TalkLine = serde_json::from_str(line).unwrap();
        assert_eq!(line.case, LineCase::Unknown);
        let known: KnownBy = serde_json::from_str(r#""of_tomorrow""#).unwrap();
        assert_eq!(known, KnownBy::NotConfirmed);
    }

    /// The table in section 5 of `conversation-10`, and the codes that hold for this computer.
    #[test]
    fn every_case_has_a_name_that_stays() {
        let names = [
            "not_locked",
            "not_locked_here",
            "no_key",
            "refused_not_locked",
            "new_person",
            "new_computer",
            "new_computer_alone",
            "first_key_late",
            "other_account",
            "other_login",
            "computer_removed",
            "computer_not_named",
            "own_new_computer",
            "own_not_joined",
            "compared",
            "other_key",
            "not_opened",
            "clocks_differ",
            "key_unreadable",
            "key_lost",
            "server_too_old",
            "not_sent_here",
            "no_key_here",
            "list_unreadable",
            "code_used_up",
            "went_on",
            "own_first_seen",
            "first_day_again",
        ];
        for name in names {
            let case: LineCase = serde_json::from_value(name.into()).unwrap();
            assert_ne!(case, LineCase::Unknown, "{name}");
            assert_eq!(serde_json::json!(case), name);
        }
        for name in [
            "first_sight",
            "code",
            "introduced",
            "press",
            "gone",
            "not_confirmed",
        ] {
            let known: KnownBy = serde_json::from_value(name.into()).unwrap();
            assert_eq!(serde_json::json!(known), name);
        }
    }
}
