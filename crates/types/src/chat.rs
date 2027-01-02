//! An agent as a chat instead of a terminal (`session-16`): what of it a surface shows. Nothing in
//! here names a tool.

use serde::{Deserialize, Serialize};

/// What the agent may do without asking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatMode {
    #[default]
    Ask,
    /// It changes files by itself and asks for everything else.
    Edits,
    /// It changes nothing and makes a plan.
    Plan,
    /// It decides itself what it has to ask for (`session-22`).
    Auto,
    /// It may do everything: Weavr says yes for its person (`session-22`, S-3).
    All,
}

/// A command that the agent knows, as its person writes it after a `/` (`session-22`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatCommand {
    pub name: String,
    pub about: String,
    /// What is written behind it, in the tool's own words.
    #[serde(default)]
    pub hint: String,
}

/// A model that the agent can go on with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatModel {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatState {
    #[default]
    Idle,
    Working,
    /// It waits for an answer to [`ChatQuestion`].
    Asks,
}

/// One value of a step, under the name that the tool gives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatField {
    pub name: String,
    pub text: String,
}

/// The agent wants to do something and may not without its person (C-7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatQuestion {
    pub id: String,
    /// What the tool calls the step.
    pub step: String,
    /// All of it: the whole command, the whole change.
    pub fields: Vec<ChatField>,
    /// `false`: there is more than can be shown, or signs in it that nobody sees. Then only a no
    /// is taken.
    pub whole: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepState {
    Runs,
    Done,
    /// It went wrong, or its person said no.
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatPiece {
    /// The person wrote this.
    Said { text: String },
    /// The agent's words; `whole` once nothing more is added to them.
    Answer { text: String, whole: bool },
    /// Something the agent does; `about` says shortly with what.
    Step {
        name: String,
        about: String,
        state: StepState,
    },
    /// A turn that ended in an error, in the tool's own words.
    Trouble { text: String },
}

/// A piece in its place. One that changes keeps its number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatItem {
    pub number: u64,
    #[serde(flatten)]
    pub piece: ChatPiece,
}
