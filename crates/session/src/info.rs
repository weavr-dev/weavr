//! What the module tells others about a session.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{Alias, Description, SessionId, SessionState};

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
    /// The session from inside which it was started.
    #[serde(default)]
    pub started_by: Option<SessionId>,
    /// The folder in whose workspace it is listed, where that is not its own: its starter's.
    /// It says nothing about what is shared (`session-10`, H-5).
    #[serde(default)]
    pub home: Option<PathBuf>,
}

impl SessionInfo {
    /// The folder of the workspace that lists it.
    pub fn listed_in(&self) -> &Path {
        self.home.as_deref().unwrap_or(&self.workspace)
    }
}
