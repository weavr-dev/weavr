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

/// Cells separated by tabs as columns that stand below each other. A row's last cell is as
/// long as it is.
pub fn aligned(table: &str) -> String {
    let rows: Vec<Vec<&str>> = table.lines().map(|l| l.split('\t').collect()).collect();
    let mut widths: Vec<usize> = Vec::new();
    for row in &rows {
        for (at, cell) in row.iter().enumerate().take(row.len() - 1) {
            let wide = usize::from(crate::tui::hits::width(cell));
            match widths.get_mut(at) {
                Some(width) => *width = wide.max(*width),
                None => widths.push(wide),
            }
        }
    }
    let line = |row: &Vec<&str>| {
        let mut line = String::new();
        for (at, cell) in row.iter().enumerate() {
            line.push_str(cell);
            if at + 1 < row.len() {
                let gap = widths[at] - usize::from(crate::tui::hits::width(cell)) + 2;
                line.push_str(&" ".repeat(gap));
            }
        }
        line.trim_end().to_owned()
    };
    rows.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// When something was, as people say it: it needs no time zone.
pub fn ago(m: &Messages, then_ms: i64, now_ms: i64) -> String {
    let minutes = (now_ms - then_ms).max(0) / 60_000;
    let (key, count) = match minutes {
        0 => return m.get("ago.moment"),
        1..60 => ("ago.minutes", minutes),
        60..1440 => ("ago.hours", minutes / 60),
        _ => ("ago.days", minutes / 1440),
    };
    m.fmt(key, &[("count", &count.to_string())])
}

fn state(s: &SessionView, m: &Messages) -> String {
    match (s.state, s.exit_code) {
        (SessionState::Running, _) => m.get("sessions.running"),
        (SessionState::Lost, _) => m.get("sessions.lost"),
        (SessionState::Exited, None) => m.get("sessions.exited"),
        (SessionState::Exited, Some(code)) => {
            m.fmt("sessions.exited_code", &[("code", &code.to_string())])
        }
    }
}

/// The sessions for people, those that run first.
pub fn sessions_table(sessions: &[SessionView], m: &Messages, now_ms: i64) -> String {
    if sessions.is_empty() {
        return m.get("sessions.empty");
    }
    let mut sorted: Vec<&SessionView> = sessions.iter().collect();
    sorted.sort_by_key(|s| s.state != SessionState::Running);
    let mut lines = vec![m.get("sessions.header")];
    lines.extend(sorted.into_iter().map(|s| {
        format!(
            "{}\t{}\t{}\t{}\t{}",
            s.alias,
            state(s, m),
            ago(m, s.started_at_ms, now_ms),
            s.workspace.display(),
            s.id,
        )
    }));
    aligned(&lines.join("\n"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn session(alias: &str, state: SessionState, exit_code: Option<i32>) -> SessionView {
        SessionView {
            id: format!("ses_{alias}"),
            alias: alias.into(),
            description: None,
            workspace: "C:/code/shop-api".into(),
            state,
            started_at_ms: 0,
            exit_code,
            pid: None,
            program: None,
            args: Vec::new(),
        }
    }

    #[test]
    fn columns_stand_below_each_other_and_what_runs_comes_first() {
        let m = Messages::for_language("en");
        let sessions = [
            session("çok-uzun-bir-ad", SessionState::Exited, Some(1)),
            session("api", SessionState::Running, None),
        ];
        let table = sessions_table(&sessions, &m, 5 * 60_000 + 1);
        let rows: Vec<Vec<char>> = table.lines().map(|l| l.chars().collect()).collect();
        assert!(table.lines().nth(1).unwrap().starts_with("api "), "{table}");
        assert!(table.contains("ended (code 1)") && table.contains("5 min ago"));
        let at = |row: &[char], what: &str| row.iter().collect::<String>().find(what);
        let folder = rows[1].iter().collect::<String>();
        assert_eq!(at(&rows[1], "C:/code"), folder.find("C:/code"));
        let column = |line: &str, what: &str| line[..line.find(what).unwrap()].chars().count();
        let lines: Vec<&str> = table.lines().collect();
        assert_eq!(column(lines[1], "C:/code"), column(lines[2], "C:/code"));
        assert_eq!(column(lines[0], "FOLDER"), column(lines[2], "C:/code"));
        assert!(!table.contains('\t'));
    }

    #[test]
    fn times_are_said_without_a_clock() {
        let m = Messages::for_language("en");
        let said = |minutes: i64| ago(&m, 0, minutes * 60_000);
        assert_eq!(said(0), "just now");
        assert_eq!(said(59), "59 min ago");
        assert_eq!(said(60), "1 h ago");
        assert_eq!(said(3 * 1440 + 5), "3 d ago");
        assert_eq!(ago(&m, 60_000, 0), "just now", "a clock that was set back");
    }
}
