//! What commands print: tables for people, stable JSON for scripts (`30` CLI rule 3).

use serde::Serialize;
use weavr_types::SessionState;

use crate::ipc::SessionView;
use crate::messages::Messages;
pub use weavr_client::now_ms;
pub use weavr_types::iso8601_utc;

/// `--json` form of a session. Field names are a contract.
#[derive(Debug, Serialize)]
pub struct SessionJson<'a> {
    pub id: &'a str,
    pub alias: &'a str,
    /// What it is for, in its owner's words (`session-5`).
    pub description: Option<&'a str>,
    pub workspace: String,
    pub state: SessionState,
    pub started_at: String,
    pub exit_code: Option<i32>,
    /// The running process's id; absent once the session ended.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
}

impl<'a> From<&'a SessionView> for SessionJson<'a> {
    fn from(s: &'a SessionView) -> SessionJson<'a> {
        SessionJson {
            id: &s.id,
            alias: &s.alias,
            description: s.description.as_deref(),
            workspace: s.workspace.to_string_lossy().into_owned(),
            state: s.state,
            started_at: iso8601_utc(s.started_at_ms),
            exit_code: s.exit_code,
            pid: s.pid,
        }
    }
}

pub fn state_label(state: SessionState) -> &'static str {
    match state {
        SessionState::Running => "running",
        SessionState::Exited => "exited",
        SessionState::Lost => "lost",
    }
}

/// A tab-separated table with a catalog header.
pub fn sessions_table(sessions: &[SessionView], messages: &Messages) -> String {
    if sessions.is_empty() {
        return messages.get("sessions.empty");
    }
    let mut lines = vec![messages.get("sessions.header")];
    for s in sessions {
        lines.push(format!(
            "{}\t{}\t{}\t{}\t{}",
            s.alias,
            s.id,
            state_label(s.state),
            iso8601_utc(s.started_at_ms),
            s.workspace.display()
        ));
    }
    lines.join("\n")
}
