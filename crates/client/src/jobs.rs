//! Work that the service starts at a set time, as surfaces see it (`session-20`).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// One piece of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobView {
    /// Empty for a new one.
    #[serde(default)]
    pub id: String,
    pub name: String,
    /// As [`Request::StartAgent`](crate::Request::StartAgent) takes it.
    pub tool: String,
    #[serde(default)]
    pub model: Option<String>,
    pub task: String,
    pub cwd: PathBuf,
    /// 1 is Monday, 7 is Sunday.
    pub days: Vec<u8>,
    /// Of the day, on the clock of this computer: 540 is nine o'clock.
    pub minute: u16,
    pub on: bool,
    /// The service says it; `None` while it is off.
    #[serde(default)]
    pub next_ms: Option<i64>,
    /// What came of the last times, the newest first. The service says it.
    #[serde(default)]
    pub runs: Vec<JobRun>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobRun {
    pub at_ms: i64,
    pub came: JobCame,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum JobCame {
    /// This session began.
    Started { session_id: String },
    /// The computer was off or slept.
    Missed,
    /// The one before still ran.
    StillRan,
    /// It did not start, for this reason.
    Refused { code: String },
    /// Of a newer service.
    #[serde(other)]
    Unknown,
}
