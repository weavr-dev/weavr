//! What an agent is doing, and what it still runs in the background.

use serde::{Deserialize, Serialize};

/// What the screen says the agent is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Thinking,
    /// Running a tool: a command, a file read, an edit.
    Tool,
    /// Busy with something the screen does not name, usually writing its answer.
    Working,
    /// A permission or another question for its owner.
    Waiting,
    /// No rule matched. Never means "safe to type into".
    Idle,
}

impl Stage {
    pub fn busy(self) -> bool {
        matches!(self, Stage::Thinking | Stage::Tool | Stage::Working)
    }
}

/// What a piece of background work is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Shell,
    Monitor,
    Subagent,
    /// The screen counts it but does not say what it is.
    Task,
}

/// One piece of background work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Child {
    pub kind: Kind,
    /// What it was started for, or its command; `None` when only its number is known.
    pub name: Option<String>,
}
