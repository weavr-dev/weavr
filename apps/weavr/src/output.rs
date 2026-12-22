//! What commands print: tables for people, stable JSON for scripts (`30` CLI rule 3).

use serde::Serialize;
use weavr_session::SessionState;

use crate::ipc::SessionView;
use crate::messages::Messages;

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

/// Milliseconds since the Unix epoch as `YYYY-MM-DDTHH:MM:SSZ` (WR-CODE-16).
pub fn iso8601_utc(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (days, day_secs) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (proleptic Gregorian calendar).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        day_secs / 3600,
        day_secs % 3600 / 60,
        day_secs % 60
    )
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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    #[test]
    fn wr_code_16_times_are_utc_iso8601() {
        assert_eq!(iso8601_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso8601_utc(951_782_400_000), "2000-02-29T00:00:00Z");
        assert_eq!(iso8601_utc(1_798_761_599_999), "2026-12-31T23:59:59Z");
        assert_eq!(iso8601_utc(1_798_761_600_000), "2027-01-01T00:00:00Z");
    }
}
