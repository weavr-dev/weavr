//! How the agents of this computer are started, as their person set it (`adapter-20`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use weavr_types::ChatMode;

/// One row of the page: a tool, and what differs from how it starts by itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentEntry {
    /// The stable name of the tool for its own entry; empty for a new one.
    pub id: String,
    /// The stable name of the tool.
    pub tool: String,
    /// What people call it. The tool's own entry has the tool's name.
    pub name: String,
    /// Another program than the one that is found.
    pub program: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// What it may do unasked; `None`: as [`AgentEntries::may`] says.
    pub may: Option<ChatMode>,
    pub opens_as_chat: bool,
    pub args: Vec<String>,
    /// Never a key (E-16).
    pub variables: BTreeMap<String, String>,
    /// Not offered for new terminals.
    pub off: bool,
}

/// An entry, and what the service knows of its tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryView {
    pub entry: AgentEntry,
    /// A person added it, beside the tool's own.
    pub own: bool,
    pub installed: bool,
    /// What a person's start runs, for them to read.
    pub line: String,
    /// That line lets it do everything without asking, as far as its words are known.
    pub all: bool,
    /// What can be chosen. Empty where the tool has no such choice.
    pub efforts: Vec<String>,
    pub modes: Vec<ChatMode>,
    /// Whether it takes a model, a chat and variables.
    pub models: bool,
    pub chats: bool,
    /// The variable with the folder of its login, for a second account (E-14).
    pub home_variable: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentEntries {
    /// What agents may do unasked that have no choice of their own; `None`: as each tool has it.
    pub may: Option<ChatMode>,
    /// The entry that is chosen first for a new terminal.
    pub first: Option<String>,
    pub entries: Vec<EntryView>,
}

/// What the text of a command of the person's shell says (`adapter-20`, E-15). The command did not
/// run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadCommand {
    /// The stable name of the tool that it starts, if it is one.
    pub tool: Option<String>,
    pub program: Option<String>,
    pub args: Vec<String>,
    pub variables: BTreeMap<String, String>,
    /// The names of variables with a key in them. Their values are not told.
    pub keys: Vec<String>,
    /// Lines that are no plain values: their number, and their first word.
    pub unread: Vec<(u32, String)>,
}
