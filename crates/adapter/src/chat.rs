//! A tool that speaks JSON through pipes instead of drawing a terminal (`session-16`): the command
//! line for it, what is told it and what it says. A surface and the service know only these words.

use std::path::{Path, PathBuf};

use serde_json::Value;
use weavr_types::{ChatField, ChatMode, UsageLimit};

/// How a conversation goes on as a chat, and in a terminal again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatLine {
    pub program: PathBuf,
    pub args: Vec<String>,
}

/// What a tool said in one line. What Weavr does not know is passed over.
#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    /// It listens.
    Ready,
    /// The conversation it has open, and what it may do. `None`: something Weavr knows nothing of,
    /// so perhaps everything.
    Begins {
        conversation: String,
        mode: Option<ChatMode>,
    },
    /// It may do this from now on.
    Mode(ChatMode),
    /// The person said this, in a turn from before.
    Said(String),
    /// More of its answer.
    More(String),
    /// A whole piece of its answer, in the place of what came of it before.
    Answer(String),
    Step {
        id: String,
        name: String,
        about: String,
    },
    StepDone {
        id: String,
        failed: bool,
    },
    Asks(Asking),
    /// It does not wait for the answer to this any more.
    Withdrawn(String),
    /// It asks something that nobody here can answer; it has to be told so.
    Unknown(String),
    /// The turn ended; why, if it did not end well.
    Over(Option<String>),
    Limits(Vec<UsageLimit>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Asking {
    pub id: String,
    pub step: String,
    pub fields: Vec<ChatField>,
    pub whole: bool,
    /// What it wants to do, as it is told back with a yes.
    pub input: Value,
}

/// A tool's way to speak so. Every text it is told is one line without its end.
pub trait Speaks: Sync {
    /// The command line that takes up `conversation`, made from that of its terminal. `None` where
    /// not everything on that is known, or it is not started directly.
    fn line(&self, program: &str, args: &[String], conversation: &str) -> Option<ChatLine>;

    /// The first thing it is told; it answers with [`Heard::Ready`].
    fn greets(&self) -> String;
    fn says(&self, text: &str) -> String;
    fn answers(&self, asked: &Asking, yes: bool) -> String;
    fn cannot(&self, id: &str) -> String;
    fn mode(&self, mode: ChatMode) -> String;

    fn hears(&self, line: &Value) -> Vec<Heard>;

    /// What was said in `conversation` before, from the tool's own record (C-5).
    fn earlier(&self, home: &Path, folder: &Path, conversation: &str) -> Vec<Heard>;
}

/// How the tool with this stable name speaks; `None` for one that only has a terminal.
pub fn speaks(tool: &str) -> Option<&'static dyn Speaks> {
    crate::tools::by_id(tool)?.speaks()
}
