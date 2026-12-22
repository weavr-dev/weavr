//! What the module tells others about a session.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{Alias, Description, SessionId};

/// Lifecycle state of a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    Running,
    Exited,
    /// The service stopped unexpectedly while the session was running.
    Lost,
}

/// A session as seen by other modules and surfaces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub id: SessionId,
    pub alias: Alias,
    pub workspace: PathBuf,
    pub state: SessionState,
    pub started_at_ms: i64,
    pub ended_at_ms: Option<i64>,
    pub exit_code: Option<i32>,
    /// What it looks after, in its owner's words.
    #[serde(default)]
    pub description: Option<Description>,
}
