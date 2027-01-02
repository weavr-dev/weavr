//! What a browser and a device say to each other on a remote stream (`remote-1` §3.8), and the
//! relay's call to the device. Layout only: nothing here encrypts, and the relay, which carries
//! the frames, never sees a record.
//!
//! These types say whether a message has the right shape. Which side may send it, whether a
//! size, name or label is within its limits and whether an id was used before is decided by
//! whoever acts on it, because the answer is an `error` message there, not a broken stream.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The WebSocket subprotocol of both ends of a stream.
pub const SUBPROTOCOL: &str = "weavr-remote.1";
/// What a device lists in `hello` when it can be called to a stream.
pub const FEATURE: &str = "remote.1";
/// The same for a call that names a grant (`remote-2`): a teammate watches a shared terminal. The
/// relay does not learn from it whether typing is open too (D-8).
pub const SHARE_FEATURE: &str = "remote.share.1";
/// What a relay lists in `welcome` when it takes a [`RemoteSwitchBody`] (`remote-5`).
pub const SWITCH_FEATURE: &str = "remote.switch.1";
/// Largest WebSocket message: a record, its 16-byte seal and the frame's kind.
pub const MAX_FRAME: usize = MAX_RECORD + 16 + 1;
/// Largest record before it is sealed, kind byte included.
pub const MAX_RECORD: usize = 32_768;
/// Largest JSON message from the device, and from the browser, once its parts are joined.
pub const MAX_CONTROL_DOWN: usize = 262_144;
pub const MAX_CONTROL_UP: usize = 8_192;
/// Largest piece of input the browser puts in one record.
pub const INPUT_CHUNK: usize = 16_384;
/// Output a view may have unacknowledged, when it may go on, and how often it is acknowledged.
pub const VIEW_WINDOW: usize = 262_144;
pub const VIEW_RESUME: usize = 131_072;
pub const ACK_EVERY: usize = 65_536;
/// Pieces of background work listed for one agent, and the characters of a title (`remote-3`).
pub const MAX_WORK: usize = 20;
pub const MAX_WORK_NAME: usize = 80;
/// The id of a piece that can be looked into, and what such a look gives at most: characters of
/// the command or task, rows and their characters, and the bytes of the whole answer.
pub const MAX_WORK_ID: usize = 128;
pub const MAX_ABOUT: usize = 4_000;
pub const MAX_ROWS: usize = 300;
pub const MAX_ROW: usize = 500;
pub const MAX_WORK_ANSWER: usize = 32_768;
/// The file of an icon (`remote-3` C-5).
pub const MAX_PICTURE: usize = 32_768;
/// What a computer lists in `welcome` when its owner can read and decide on questions in the
/// browser (`conversation-6`). No released program does yet: it waits for a review (WR-SEC-13).
pub const QUESTIONS_FEATURE: &str = "questions.1";
/// The feature with the messages of people of the owner's teams, for their own paired phone or
/// browser (`conversation-9`).
pub const MESSAGES_FEATURE: &str = "messages.1";
/// What a computer lists in `welcome` when its agents that are chats can be opened as such
/// (`remote-7`).
pub const CHAT_FEATURE: &str = "chat.1";
/// Pieces of a chat in one message, and the characters of one.
pub const MAX_PIECES: usize = 50;
pub const MAX_PIECE: usize = 16_000;
/// The most messages in one [`ToBrowser::TalkPage`] or [`ToBrowser::TalkChange`].
pub const MAX_PAGE: usize = 50;
/// The most rooms in a [`TalkBody`], and people in a [`ToBrowser::TalkPeople`].
pub const MAX_ROOMS: usize = 300;
pub const MAX_PEOPLE: usize = 200;
/// Questions listed at once.
pub const MAX_QUESTIONS: usize = 50;
/// Terminals one stream may show, and streams one device accepts.
pub const MAX_VIEWS: usize = 8;
pub const MAX_STREAMS: usize = 4;

/// The other side broke the contract; the stream ends with `invalid`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Invalid;

impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the message does not follow the remote contract")
    }
}

impl std::error::Error for Invalid {}

/// The relay's call: the device joins this stream or refuses it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteOpenBody {
    pub stream_id: String,
    pub expires_in_secs: u32,
    /// The grant a teammate's browser comes with (`remote-2`); without it the call is for the
    /// owner's own. A computer from before this field cannot tell them apart, so it is only sent
    /// to one that lists [`SHARE_FEATURE`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grant_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteRefuseBody {
    pub stream_id: String,
    pub reason: RefuseReason,
}

/// Whether remote access is on at a device, for its owner's list of computers. It decides
/// nothing: the device answers every call by itself, whatever it said here (WR-SEC-04).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteSwitchBody {
    pub on: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefuseReason {
    RemoteOff,
    NoSign,
    LimitExceeded,
    /// Nothing is shared by the grant that the call names (`remote-2`). Only said to such a call,
    /// which no relay from before this word makes.
    EndedByOwner,
}

/// Why a stream's WebSocket was closed. The relay can make these up, so they choose the text a
/// person sees and never a security decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum CloseCode {
    NotAvailable = 4000,
    TargetOffline = 4001,
    DeviceOutdated = 4002,
    RemoteOff = 4003,
    NotPaired = 4004,
    NoSign = 4005,
    LimitExceeded = 4006,
    EndedByOwner = 4007,
    Unauthenticated = 4008,
    PairFailed = 4009,
    Timeout = 4010,
    Invalid = 4011,
    Renew = 4012,
    Internal = 4013,
}

impl CloseCode {
    pub const ALL: [CloseCode; 14] = [
        CloseCode::NotAvailable,
        CloseCode::TargetOffline,
        CloseCode::DeviceOutdated,
        CloseCode::RemoteOff,
        CloseCode::NotPaired,
        CloseCode::NoSign,
        CloseCode::LimitExceeded,
        CloseCode::EndedByOwner,
        CloseCode::Unauthenticated,
        CloseCode::PairFailed,
        CloseCode::Timeout,
        CloseCode::Invalid,
        CloseCode::Renew,
        CloseCode::Internal,
    ];

    pub fn as_u16(self) -> u16 {
        self as u16
    }

    pub fn from_u16(code: u16) -> Option<CloseCode> {
        CloseCode::ALL.into_iter().find(|c| c.as_u16() == code)
    }

    /// Whether the relay passes this code on when a device closes with it; the others are the
    /// relay's own word.
    pub fn device_may_send(self) -> bool {
        !matches!(
            self,
            CloseCode::NotAvailable
                | CloseCode::TargetOffline
                | CloseCode::DeviceOutdated
                | CloseCode::Unauthenticated
        )
    }
}

/// The first byte of every WebSocket message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FrameKind {
    /// A handshake between a browser and a device that know each other.
    Connect = 1,
    /// A handshake that pairs them with a code.
    Pair = 2,
    /// A sealed record.
    Transport = 3,
}

impl FrameKind {
    pub fn from_byte(byte: u8) -> Option<FrameKind> {
        match byte {
            1 => Some(FrameKind::Connect),
            2 => Some(FrameKind::Pair),
            3 => Some(FrameKind::Transport),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FromBrowser {
    Hello {
        id: u32,
        client: String,
    },
    Attach {
        id: u32,
        view: u16,
        session_id: String,
    },
    Detach {
        view: u16,
    },
    Resize {
        view: u16,
        cols: u16,
        rows: u16,
    },
    Release {
        view: u16,
    },
    /// `bytes` is the view's running total, not what came since the last one.
    Ack {
        view: u16,
        bytes: u64,
    },
    Start {
        id: u32,
        workspace: String,
        cols: u16,
        rows: u16,
    },
    /// Shows a terminal of a server in a session here, whose id comes back (`session-21`).
    ServerShow {
        id: u32,
        server: String,
        session_id: String,
        cols: u16,
        rows: u16,
    },
    Rename {
        id: u32,
        session_id: String,
        name: String,
    },
    Terminate {
        id: u32,
        session_id: String,
    },
    /// Into a piece of background work (`remote-3`).
    Look {
        id: u32,
        work_id: String,
    },
    /// For the icon that `state` gave this key.
    Icon {
        id: u32,
        key: String,
    },
    /// For the text and the draft of a question (`conversation-6`).
    Open {
        id: u32,
        request_id: String,
    },
    /// What the owner decided on a question.
    Decide {
        id: u32,
        request_id: String,
        /// The `rev` of what they saw. A question that changed since is not decided on.
        rev: u64,
        decision: OwnerDecision,
        /// With `send`: what the owner wrote or edited. Without it the draft goes as it is.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    /// For the rooms, and to hear of every change from now on (`conversation-9`).
    TalkOpen {
        id: u32,
    },
    /// For the messages of a room that stand before the one with this number; `None`: the newest,
    /// and this is the room whose changes are told from now on.
    TalkPage {
        id: u32,
        room: String,
        before: Option<u32>,
    },
    /// For the people of a team.
    TalkPeople {
        id: u32,
        team: String,
    },
    /// A message to a room: a whole team, or one other person.
    TalkWrite {
        id: u32,
        team: String,
        room: String,
        /// Made by the phone, so that what it sends again is there once.
        message_id: String,
        text: String,
    },
    /// The messages of this room up to this number were read, of those that this stream was sent.
    /// Numbers rise as messages come, so it is the highest one that was shown.
    TalkRead {
        room: String,
        up_to: u32,
    },
    TalkClose,
    /// For the newest pieces of a chat, and to hear of every change in it from now on
    /// (`remote-7`). It takes the place of the one before.
    ChatOpen {
        id: u32,
        session_id: String,
    },
    /// For the pieces before the one with this number.
    ChatBefore {
        id: u32,
        session_id: String,
        number: u64,
    },
    ChatSay {
        id: u32,
        session_id: String,
        text: String,
    },
    /// Yes or no to a [`ChatAsk`].
    ChatAnswer {
        id: u32,
        session_id: String,
        question: String,
        yes: bool,
    },
    ChatStop {
        id: u32,
        session_id: String,
    },
    ChatMode {
        id: u32,
        session_id: String,
        mode: ChatWay,
    },
    ChatModel {
        id: u32,
        session_id: String,
        model: String,
    },
    /// For its commands and models.
    ChatOffers {
        id: u32,
        session_id: String,
    },
    /// It goes on in a terminal, whose id comes back.
    ChatToTerminal {
        id: u32,
        session_id: String,
    },
    ChatClose,
    Pong,
    Bye,
}

/// What the agent of a chat may do without asking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatWay {
    Ask,
    Edits,
    Plan,
    Auto,
    /// Everything. It begins only at the computer.
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatStage {
    Idle,
    Working,
    Asks,
}

/// A chat, or what changed in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatBody {
    pub session_id: String,
    /// These are the newest pieces, and take the place of all that came before.
    pub fresh: bool,
    /// With `fresh`: there are older ones.
    pub more: bool,
    /// The tool, for people.
    pub name: String,
    pub stage: ChatStage,
    /// It was stopped, and has not ended yet.
    pub stops: bool,
    pub mode: ChatWay,
    pub modes: Vec<ChatWay>,
    pub question: Option<ChatAsk>,
    /// In their order. One that changed comes again under its number, whole.
    pub items: Vec<ChatItem>,
}

/// The agent wants to do something and may not without its person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatAsk {
    pub id: String,
    pub step: String,
    pub fields: Vec<ChatField>,
    /// `false`: there is more than is shown here. Then only a no is taken.
    pub whole: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatField {
    pub name: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatItem {
    pub number: u64,
    /// More than [`MAX_PIECE`]: the rest stands at the computer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
    #[serde(flatten)]
    pub piece: ChatPiece,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatPiece {
    Said {
        text: String,
    },
    /// `whole` once nothing more is added to it.
    Answer {
        text: String,
        whole: bool,
    },
    Step {
        name: String,
        about: String,
        state: ChatStep,
    },
    /// A turn that ended in an error.
    Trouble {
        text: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatStep {
    Runs,
    Done,
    Failed,
}

/// Something that can be written after a `/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatCommand {
    pub name: String,
    pub about: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub hint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatModel {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToBrowser {
    Paired {
        browser_id: String,
    },
    Welcome {
        id: u32,
        device_name: String,
        version: String,
        /// What this computer can do beyond the first version, such as [`QUESTIONS_FEATURE`].
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        features: Vec<String>,
    },
    State(StateBody),
    Ok {
        id: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session_id: Option<String>,
    },
    Error {
        code: RemoteError,
        /// With `refused`: `not_allowed`, `changed`, or the code that the computer's own surfaces
        /// get.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        view: Option<u16>,
    },
    Attached {
        id: u32,
        view: u16,
        session_id: String,
        cols: u16,
        rows: u16,
        owner: SizeOwner,
    },
    Size {
        view: u16,
        cols: u16,
        rows: u16,
        owner: SizeOwner,
    },
    Ended {
        view: u16,
        exit_code: Option<i64>,
    },
    Work {
        id: u32,
        #[serde(flatten)]
        work: WorkBody,
    },
    /// The answer to `icon`: the content of an `.ico` file in Base64.
    Picture {
        id: u32,
        data: String,
    },
    /// Comes after `state`, and whenever something in it changed (`conversation-6`).
    Questions(QuestionsBody),
    /// The answer to `open`.
    Question {
        id: u32,
        request_id: String,
        rev: u64,
        text: String,
        /// The answer that waits to be sent.
        draft: Option<String>,
        /// The draft was read from the agent's screen.
        from_screen: bool,
    },
    /// After `talk_open`, and whenever something in it changed.
    Talk(RoomsBody),
    /// The answer to `talk_page`.
    TalkPage {
        id: u32,
        room: String,
        /// The oldest first, at most [`MAX_PAGE`].
        messages: Vec<TalkMessage>,
        /// There are older ones.
        more: bool,
    },
    /// New messages of the open room, and changed ones, each whole; at most [`MAX_PAGE`].
    TalkChange {
        room: String,
        messages: Vec<TalkMessage>,
    },
    /// The answer to `talk_people`, without the owner.
    TalkPeople {
        id: u32,
        team: String,
        people: Vec<TalkPerson>,
        /// The names of all the owner's own team commands, also of those that teammates do not
        /// see. They go to the owner's own devices and to nobody else. None: there are none, or
        /// the computer is from before them.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        own: Vec<String>,
    },
    /// After `chat_open`, and whenever something in it changed (`remote-7`).
    Chat(ChatBody),
    /// The answer to `chat_before`, the oldest first.
    ChatPage {
        id: u32,
        session_id: String,
        items: Vec<ChatItem>,
        /// There are older ones.
        more: bool,
    },
    /// The answer to `chat_offers`.
    ChatOffers {
        id: u32,
        commands: Vec<ChatCommand>,
        models: Vec<ChatModel>,
        /// The id of the one that was chosen here.
        model: Option<String>,
    },
    /// The chat that is followed is over, or a terminal again.
    ChatGone {
        session_id: String,
    },
    Ping,
    Bye {
        reason: ByeReason,
    },
}

/// Everything the browser lists; always the whole state, never a difference.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateBody {
    pub workspaces: Vec<WorkspaceState>,
    pub sessions: Vec<SessionState>,
    /// Something was left out to stay within the limits.
    pub truncated: bool,
    /// The servers that this computer reaches with `ssh` (`session-21`), for its owner alone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub servers: Vec<ServerState>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerState {
    pub name: String,
    /// It answers; with neither this nor `trouble` it is being asked.
    pub here: bool,
    /// `ssh_asks`, `ssh_away`, `ssh_no_weavr`, `ssh_old_weavr` or `ssh_missing`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trouble: Option<String>,
    pub sessions: Vec<ServerSessionState>,
}

/// A terminal on a server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerSessionState {
    pub id: String,
    pub name: String,
    /// The name of its workspace there.
    pub workspace: String,
    pub agent: Option<AgentState>,
    /// The session of the list that shows it already.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown_by: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceState {
    pub path: String,
    pub name: String,
    /// Place in `tabs`, from 0.
    pub active_tab: u32,
    /// Where its owner put it in the list. Those come first, the others after them by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<u32>,
    pub tabs: Vec<TabState>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabState {
    pub name: String,
    pub title: Option<String>,
    pub root: PaneState,
}

/// A tab's panes: one, or two parts side by side or stacked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PaneState {
    Pane {
        pane: u32,
        session_id: Option<String>,
    },
    Split {
        split: SplitWay,
        /// The first part's share, in thousandths.
        ratio: u16,
        first: Box<PaneState>,
        second: Box<PaneState>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitWay {
    /// Side by side.
    Columns,
    /// One above the other.
    Rows,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionState {
    pub id: String,
    pub name: String,
    /// The `path` of a listed workspace.
    pub workspace: Option<String>,
    /// UTC, ISO 8601 (WR-CODE-16).
    pub started_at: String,
    pub agent: Option<AgentState>,
    /// The session of the list from inside which it was started (`remote-3`). This and what
    /// follows is for the owner's own browser. It stands beside `agent`, not in it: a teammate
    /// gets `agent` as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_by: Option<String>,
    /// The `path` of the workspace that lists it, if that is not `workspace`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<String>,
    /// What its agent runs in the background, at most [`MAX_WORK`] pieces. Empty: nothing.
    /// `None`: it cannot be told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<Vec<WorkState>>,
    /// How many pieces were left out of `background`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_more: Option<u32>,
    /// The key of its agent's icon for an `icon` request: the first 32 hexadecimal digits of the
    /// file's SHA-256.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Its agent is a chat and has no terminal (`remote-7`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chat: bool,
}

/// A piece of background work in the list (`remote-3`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkState {
    pub kind: WorkKind,
    /// One row of at most [`MAX_WORK_NAME`] characters.
    pub name: Option<String>,
    /// Names it for a `look`, if it can be looked into: at most [`MAX_WORK_ID`] letters, digits
    /// and the signs `-`, `_` and `/`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The session of the list that this command only waits for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waits_for: Option<String>,
}

/// What a piece of background work was started for and what it did so far.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkBody {
    pub kind: WorkKind,
    pub name: Option<String>,
    /// The whole command, or the task of a subagent.
    pub about: Option<String>,
    /// The end of its output, or its last steps.
    pub rows: Vec<String>,
    pub running: bool,
    /// Something was left out of `about` or `rows`.
    pub cut: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkKind {
    Subagent,
    Shell,
    Monitor,
    /// Not known, or a later computer's word.
    #[serde(other)]
    Task,
}

/// The rooms of the owner's teams (`conversation-9`); always all of them, never a difference.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomsBody {
    /// Whether this device may read and write messages. If not, `rooms` is empty.
    pub allowed: bool,
    pub carried: Carried,
    /// At most [`MAX_ROOMS`], in the order to show them.
    pub rooms: Vec<TalkRoom>,
    /// There are more rooms.
    pub truncated: bool,
}

/// Whether the relay takes messages from this computer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Carried {
    Yes,
    /// It is from before them.
    No,
    /// There is no link now. Also a later computer's word.
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TalkRoom {
    /// The team's id, or the account id of the other person.
    pub room: String,
    /// The team through which a message goes there.
    pub team: String,
    pub name: String,
    /// The room of the whole team.
    pub to_all: bool,
    pub unread: u32,
    /// When the newest message was written: UTC, ISO 8601 (WR-CODE-16), like every time here.
    pub last_at: Option<String>,
}

/// One message. They stand by the second of `at`, and within one by `n`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TalkMessage {
    /// Its number, for as long as the stream lasts.
    pub n: u32,
    /// Who wrote it.
    pub from: String,
    /// The owner of this computer wrote it.
    pub mine: bool,
    pub text: String,
    pub at: String,
    pub unread: bool,
    /// This and what follows: only with `mine`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<MessageState>,
    /// The same as one sign (`conversation-12`), which a phone shows instead of words. Not there from
    /// an older computer, and where only words can say it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign: Option<MessageSign>,
    /// With `waiting`: whose computers it still waits for, as far as their names are known.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waits_for: Vec<String>,
    /// With `refused`: the relay's code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// The paired device it was written on, by the label it had then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written_on: Option<String>,
}

/// How far a message of the owner came.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageState {
    /// It has not left the computer.
    Sending,
    /// Somebody has no computer on that took it.
    Waiting,
    /// Everybody it is for has it.
    Arrived,
    /// Those it waited for did not come in time.
    GivenUp,
    Refused,
}

/// The same in one word, by the reader who is furthest behind (`conversation-12` 4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageSign {
    /// For somebody it is still only at the computer.
    Here,
    /// It waits at the relay for everybody who does not have it.
    Server,
    Arrived,
    Read,
    /// Three days are over and somebody does not have it. It is still tried.
    Late,
    GivenUp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TalkPerson {
    /// The room of the two.
    pub account: String,
    pub login: String,
    /// The names of the team commands they show.
    pub commands: Vec<String>,
}

/// The questions of teammates; always all of them, never a difference.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionsBody {
    /// Whether this browser may decide. If not, `items` is empty.
    pub allowed: bool,
    /// At most [`MAX_QUESTIONS`], the oldest first. One that ended stays for a minute.
    pub items: Vec<QuestionItem>,
}

/// How a question stands, without its text and its draft: those come only when it is opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionItem {
    pub request_id: String,
    /// Rises with everything that happens to the question.
    pub rev: u64,
    pub session_id: String,
    /// The terminal's.
    pub name: String,
    /// Login and computer of who asks.
    pub from: String,
    pub from_device: String,
    /// The agent of the terminal.
    pub agent: Option<String>,
    /// How it would be answered, while it waits to be accepted.
    pub way: Option<AnswerWay>,
    /// The agent's answer is shown to its owner before it goes.
    pub approve_answer: bool,
    /// In the words of the computer's own surfaces: `delivered`, `running`, `draft` and so on.
    pub status: String,
    /// UTC, ISO 8601 (WR-CODE-16), like every time here.
    pub created_at: String,
    /// The earlier end of the question and its share.
    pub expires_at: String,
    /// Its owner's last decision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_by: Option<DecidedBy>,
}

/// When and where a question was decided on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecidedBy {
    pub at: String,
    /// The browser, by the label it had then; `None`: at the computer.
    pub browser: Option<String>,
}

/// Whether an agent can answer a question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerWay {
    /// The one that is open in the terminal.
    Live,
    /// None is open there.
    None,
    /// Not the one that is open there: the owner can write the answer. Also a later computer's
    /// word.
    #[serde(other)]
    Yourself,
}

/// What an owner can decide on a question. A word that is not here ends the stream: nothing is
/// done that was not understood.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnerDecision {
    Accept,
    Decline,
    Send,
    Discard,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentState {
    pub name: String,
    pub stage: Option<AgentStage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentStage {
    Thinking,
    Tool,
    Working,
    Waiting,
    Idle,
}

/// Who decides a terminal's size now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SizeOwner {
    Computer,
    /// This view.
    Browser,
    OtherBrowser,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemoteError {
    NotFound,
    InvalidRequest,
    InvalidName,
    LimitExceeded,
    StartFailed,
    Unsupported,
    /// A question was not decided on; `reason` says why (`conversation-6`).
    Refused,
    Internal,
}

/// Why the device ended the stream, said inside the encryption.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ByeReason {
    EndedByOwner,
    Renew,
    NoSign,
    Invalid,
    NotPaired,
    Internal,
}

/// One record: what a transport frame holds once opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Record {
    /// A JSON message, or its last part.
    Control(Vec<u8>),
    /// A part of a JSON message that goes on in the next record.
    ControlPart(Vec<u8>),
    Output {
        view: u16,
        bytes: Vec<u8>,
    },
    Snapshot {
        view: u16,
        bytes: Vec<u8>,
        last: bool,
    },
    Input {
        view: u16,
        bytes: Vec<u8>,
    },
}

const CONTROL: u8 = 0x01;
const CONTROL_PART: u8 = 0x02;
const OUTPUT: u8 = 0x10;
const SNAPSHOT_PART: u8 = 0x11;
const SNAPSHOT_END: u8 = 0x12;
const INPUT: u8 = 0x20;

impl Record {
    /// The bytes to seal. Whoever builds a record keeps it within [`MAX_RECORD`].
    pub fn encode(&self) -> Vec<u8> {
        let (kind, view, bytes) = match self {
            Record::Control(bytes) => (CONTROL, None, bytes),
            Record::ControlPart(bytes) => (CONTROL_PART, None, bytes),
            Record::Output { view, bytes } => (OUTPUT, Some(view), bytes),
            Record::Snapshot { view, bytes, last } => {
                let kind = if *last { SNAPSHOT_END } else { SNAPSHOT_PART };
                (kind, Some(view), bytes)
            }
            Record::Input { view, bytes } => (INPUT, Some(view), bytes),
        };
        let mut raw = Vec::with_capacity(bytes.len() + 3);
        raw.push(kind);
        if let Some(view) = view {
            raw.extend_from_slice(&view.to_be_bytes());
        }
        raw.extend_from_slice(bytes);
        raw
    }

    /// Refuses an unknown kind, a missing view and anything above [`MAX_RECORD`].
    pub fn decode(raw: &[u8]) -> Result<Record, Invalid> {
        if raw.len() > MAX_RECORD {
            return Err(Invalid);
        }
        let (kind, rest) = raw.split_first().ok_or(Invalid)?;
        match *kind {
            CONTROL => return Ok(Record::Control(rest.to_vec())),
            CONTROL_PART => return Ok(Record::ControlPart(rest.to_vec())),
            _ => {}
        }
        let (view, bytes) = rest.split_first_chunk::<2>().ok_or(Invalid)?;
        let (view, bytes) = (u16::from_be_bytes(*view), bytes.to_vec());
        match *kind {
            OUTPUT => Ok(Record::Output { view, bytes }),
            SNAPSHOT_PART | SNAPSHOT_END => Ok(Record::Snapshot {
                view,
                bytes,
                last: *kind == SNAPSHOT_END,
            }),
            INPUT => Ok(Record::Input { view, bytes }),
            _ => Err(Invalid),
        }
    }
}

/// Joins the parts of JSON messages. Give it every record of one direction, in order: a part
/// followed by anything but the rest of its message is refused, and so is a message above the
/// limit.
pub struct ControlReader {
    limit: usize,
    parts: Option<Vec<u8>>,
}

impl ControlReader {
    pub fn new(limit: usize) -> Self {
        ControlReader { limit, parts: None }
    }

    /// The whole message once its last part came.
    pub fn push(&mut self, record: &Record) -> Result<Option<Vec<u8>>, Invalid> {
        let (bytes, last) = match record {
            Record::Control(bytes) => (bytes, true),
            Record::ControlPart(bytes) => (bytes, false),
            _ if self.parts.is_some() => return Err(Invalid),
            _ => return Ok(None),
        };
        let mut joined = self.parts.take().unwrap_or_default();
        if joined.len() + bytes.len() > self.limit {
            return Err(Invalid);
        }
        joined.extend_from_slice(bytes);
        if last {
            return Ok(Some(joined));
        }
        self.parts = Some(joined);
        Ok(None)
    }
}

/// A JSON message as the records that carry it.
pub fn control_records(json: &[u8]) -> Vec<Record> {
    let mut parts: Vec<Record> = json
        .chunks(MAX_RECORD - 1)
        .map(|part| Record::ControlPart(part.to_vec()))
        .collect();
    let last = match parts.pop() {
        Some(Record::ControlPart(bytes)) => bytes,
        _ => Vec::new(),
    };
    parts.push(Record::Control(last));
    parts
}

/// Every `type` [`FromBrowser`] knows.
const FROM_BROWSER: [&str; 32] = [
    "hello",
    "attach",
    "detach",
    "resize",
    "release",
    "ack",
    "start",
    "rename",
    "terminate",
    "server_show",
    "look",
    "icon",
    "open",
    "decide",
    "talk_open",
    "talk_page",
    "talk_people",
    "talk_write",
    "talk_read",
    "talk_close",
    "chat_open",
    "chat_before",
    "chat_say",
    "chat_answer",
    "chat_stop",
    "chat_mode",
    "chat_model",
    "chat_offers",
    "chat_to_terminal",
    "chat_close",
    "pong",
    "bye",
];

/// Reads a browser's message. A `type` this build does not know is `None`, not an error
/// (WR-CODE-18): when the message has an `id`, the caller answers it with `unsupported`. An
/// `id` or `view` of 0 is refused, because no answer could name it.
pub fn from_browser(json: &[u8]) -> Result<Option<FromBrowser>, Invalid> {
    let value: Value = serde_json::from_slice(json).map_err(|_| Invalid)?;
    let kind = value.get("type").and_then(Value::as_str).ok_or(Invalid)?;
    if !FROM_BROWSER.contains(&kind) {
        return Ok(None);
    }
    let zero = |name: &str| value.get(name).and_then(Value::as_u64) == Some(0);
    if zero("id") || zero("view") {
        return Err(Invalid);
    }
    serde_json::from_value(value).map(Some).map_err(|_| Invalid)
}

/// A pairing code's alphabet (Crockford base32): no `I`, `L`, `O` or `U`.
const CODE_LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The sixteen characters of a pairing code as a person may type it: any case, with spaces or
/// dashes, and with the letters that look like `0` and `1`.
pub fn parse_pair_code(text: &str) -> Option<[u8; 16]> {
    let code = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| {
            let letter = match u8::try_from(c).ok()?.to_ascii_uppercase() {
                b'O' => b'0',
                b'I' | b'L' => b'1',
                other => other,
            };
            CODE_LETTERS.contains(&letter).then_some(letter)
        })
        .collect::<Option<Vec<u8>>>()?;
    code.try_into().ok()
}

/// What a handshake is for; part of what both sides sign up to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose<'a> {
    /// The owner's own browser, paired earlier.
    Connect,
    /// The owner's own browser, for the first time.
    Pair,
    /// Somebody else's browser, for one grant and nothing else (`remote-2`): the first time with
    /// the code of that sharing, and when it comes back.
    Share { grant_id: &'a str },
}

/// The handshake's prologue (§3.3): with another account, device, purpose or grant in it the
/// handshake fails, so a relay that connects a browser to the wrong device, or to something it
/// did not ask for, is found out. It proves no right: a changed browser writes any grant's id
/// here. Whoever answers looks for its key, and for the code, only among those of this grant.
/// The ids are ones that were checked (`is_id`): a line end in one would run into the next.
pub fn prologue(purpose: Purpose<'_>, account_id: &str, device_id: &str) -> Vec<u8> {
    let (purpose, grant) = match purpose {
        Purpose::Connect => ("connect", None),
        Purpose::Pair => ("pair", None),
        Purpose::Share { grant_id } => ("share", Some(grant_id)),
    };
    let mut text = format!("weavr-remote/1\n{purpose}\n{account_id}\n{device_id}");
    if let Some(grant_id) = grant {
        text.push('\n');
        text.push_str(grant_id);
    }
    text.into_bytes()
}
