//! Finding the session a person named (§3.2 item 2, AC-5).

use crate::{SessionId, SessionInfo, SessionState};

/// Outcome of looking up a target the user typed.
#[derive(Debug, PartialEq, Eq)]
pub enum Resolution<'a> {
    Found(&'a SessionInfo),
    /// More than one running session has this alias; the caller must ask, never guess.
    Ambiguous(Vec<&'a SessionInfo>),
    NotFound,
}

/// Resolves `query` among running sessions: an exact id first, then the alias (case-sensitive).
pub fn resolve<'a>(sessions: &'a [SessionInfo], query: &str) -> Resolution<'a> {
    let running = || sessions.iter().filter(|s| s.state == SessionState::Running);
    if let Ok(id) = SessionId::parse(query)
        && let Some(found) = running().find(|s| s.id == id)
    {
        return Resolution::Found(found);
    }
    let mut matches: Vec<&SessionInfo> = running().filter(|s| s.alias.as_str() == query).collect();
    match matches.len() {
        0 => Resolution::NotFound,
        1 => Resolution::Found(matches.remove(0)),
        _ => Resolution::Ambiguous(matches),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::path::PathBuf;

    use super::*;
    use crate::Alias;

    fn session(id_hex: char, alias: &str, state: SessionState) -> SessionInfo {
        SessionInfo {
            id: SessionId::parse(&format!("ses_{}", id_hex.to_string().repeat(32))).unwrap(),
            alias: Alias::new(alias).unwrap(),
            workspace: PathBuf::from(format!("C:/work/{id_hex}")),
            state,
            started_at_ms: 0,
            ended_at_ms: None,
            exit_code: None,
            description: None,
            started_by: None,
            home: None,
        }
    }

    #[test]
    fn ac5_ambiguous_alias_is_not_guessed() {
        let sessions = [
            session('a', "api", SessionState::Running),
            session('b', "api", SessionState::Running),
            session('c', "web", SessionState::Running),
        ];
        match resolve(&sessions, "api") {
            Resolution::Ambiguous(found) => {
                assert_eq!(found, vec![&sessions[0], &sessions[1]]);
            }
            other => panic!("expected Ambiguous, got {other:?}"),
        }
        assert_eq!(resolve(&sessions, "web"), Resolution::Found(&sessions[2]));
    }

    #[test]
    fn exact_id_wins_over_alias() {
        let first = session('a', "api", SessionState::Running);
        let id_text = first.id.as_str().to_owned();
        let second = SessionInfo {
            alias: Alias::new(&id_text).unwrap(),
            ..session('b', "x", SessionState::Running)
        };
        let sessions = [first, second];
        assert_eq!(
            resolve(&sessions, &id_text),
            Resolution::Found(&sessions[0])
        );
    }

    #[test]
    fn exited_sessions_are_not_targets() {
        let sessions = [session('a', "api", SessionState::Exited)];
        assert_eq!(resolve(&sessions, "api"), Resolution::NotFound);
        assert_eq!(
            resolve(&sessions, sessions[0].id.as_str()),
            Resolution::NotFound
        );
    }
}
