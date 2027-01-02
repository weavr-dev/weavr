//! What the agents of this computer used (`adapter-21`). Numbers only.

use serde::{Deserialize, Serialize};
use weavr_types::Tokens;

/// The answer to [`Request::TokenCounts`](crate::Request::TokenCounts).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenCounts {
    /// The day it is here, counted from 1 January 1970.
    pub today: i64,
    /// The tools on this computer, and the entries with an account of their own.
    pub entries: Vec<EntryTokens>,
    /// How far the records are read, while they are.
    #[serde(default)]
    pub reading: Option<Reading>,
    /// Since the first one was turned on.
    #[serde(default)]
    pub worked: Option<Worked>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryTokens {
    /// The stable name of the tool, or the id of an entry.
    pub id: String,
    /// The stable name of the tool.
    pub tool: String,
    pub name: String,
    /// Whether its records have numbers that Weavr knows.
    pub tells: bool,
    pub on: bool,
    /// The days on which something was used, the oldest first.
    #[serde(default)]
    pub days: Vec<DayTokens>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayTokens {
    /// Counted from 1 January 1970, where this computer is.
    pub day: i64,
    pub models: Vec<ModelTokens>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelTokens {
    /// Empty where the tool does not name it.
    pub model: String,
    pub tokens: Tokens,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reading {
    pub done: u32,
    pub of: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Worked {
    /// In milliseconds since 1970.
    pub since_ms: i64,
    /// How many agents were started in Weavr.
    pub started: u32,
    /// How long they worked, all together.
    pub ms: u64,
}
