//! Session aliases and target resolution (§3.2 item 2, AC-5).

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{SessionId, SessionInfo, SessionState};

const MAX_CHARS: usize = 64;

/// A name the owner gives a session. Not unique and not an identity (D-2).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Alias(String);

/// The text cannot be used as an alias.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum AliasError {
    #[error("an alias cannot be empty")]
    Empty,
    #[error("an alias can have at most 64 characters")]
    TooLong,
    #[error("an alias cannot contain spaces, invisible characters, '@' or '/'")]
    InvalidCharacter,
}

/// Whether `c` is seen where it stands. Not so control characters, separators of lines, and
/// Unicode's format characters (category Cf), which turn, join or hide the letters around them.
pub fn is_shown(c: char) -> bool {
    !c.is_control()
        && !matches!(c,
            '\u{ad}' | '\u{600}'..='\u{605}' | '\u{61c}' | '\u{6dd}' | '\u{70f}'
            | '\u{890}'..='\u{891}' | '\u{8e2}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}' | '\u{110bd}' | '\u{110cd}' | '\u{13430}'..='\u{1343f}'
            | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e007f}')
}

/// Whether an alias may contain `c`.
fn fits(c: char) -> bool {
    is_shown(c) && !c.is_whitespace() && c != '@' && c != '/'
}

impl Alias {
    pub fn new(text: &str) -> Result<Alias, AliasError> {
        if text.is_empty() {
            return Err(AliasError::Empty);
        }
        if text.chars().count() > MAX_CHARS {
            return Err(AliasError::TooLong);
        }
        if !text.chars().all(fits) {
            return Err(AliasError::InvalidCharacter);
        }
        Ok(Alias(text.to_owned()))
    }

    /// A name made from free text such as a tab's: what an alias cannot contain becomes `-`.
    /// `None` if nothing usable is left.
    pub fn from_text(text: &str) -> Option<Alias> {
        let words: Vec<&str> = text.split(|c| !fits(c)).filter(|w| !w.is_empty()).collect();
        let name: String = words.join("-").chars().take(MAX_CHARS).collect();
        Alias::new(&name).ok()
    }

    /// A name saved by an earlier version, whose rules allowed more.
    pub(crate) fn from_saved(text: &str) -> Alias {
        Alias::new(text)
            .ok()
            .or_else(|| Alias::from_text(text))
            .unwrap_or_else(Alias::fallback)
    }

    /// This name, or with the first number from 2 on that `taken` does not refuse.
    pub fn free(&self, taken: impl Fn(&str) -> bool) -> Alias {
        if !taken(&self.0) {
            return self.clone();
        }
        let numbered = (2u32..).map(|n| {
            let end = format!("-{n}");
            let kept = self.0.chars().take(MAX_CHARS - end.len());
            kept.collect::<String>() + &end
        });
        let mut free = numbered.filter(|name| !taken(name));
        free.next().map_or_else(|| self.clone(), Alias)
    }

    /// Whether this is `base`, or `base` with a number as [`Alias::free`] adds it.
    pub fn is_numbered(&self, base: &Alias) -> bool {
        self.0.strip_prefix(base.as_str()).is_some_and(|rest| {
            let number = rest.strip_prefix('-').and_then(|n| n.parse::<u32>().ok());
            rest.is_empty() || number.is_some_and(|n| n > 1)
        })
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// `shell`: used when no other name can be derived. A valid alias by construction.
    pub(crate) fn fallback() -> Alias {
        Alias("shell".to_owned())
    }
}

impl fmt::Display for Alias {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for Alias {
    type Error = AliasError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Alias::new(&value)
    }
}

impl From<Alias> for String {
    fn from(alias: Alias) -> String {
        alias.0
    }
}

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
        }
    }

    #[test]
    fn alias_accepts_turkish_letters() {
        assert_eq!(Alias::new("ön-yüz").unwrap().as_str(), "ön-yüz");
        assert_eq!(Alias::new(""), Err(AliasError::Empty));
        assert_eq!(Alias::new("a b"), Err(AliasError::InvalidCharacter));
        assert_eq!(Alias::new("a\u{7}"), Err(AliasError::InvalidCharacter));
        assert_eq!(Alias::new("@deniz/api"), Err(AliasError::InvalidCharacter));
        assert_eq!(
            Alias::new(&"ş".repeat(64))
                .unwrap()
                .as_str()
                .chars()
                .count(),
            64
        );
        assert_eq!(Alias::new(&"a".repeat(65)), Err(AliasError::TooLong));
    }

    /// A name must not turn, hide or join what is written around it.
    #[test]
    fn a_name_has_no_invisible_characters_and_saved_ones_are_cleaned() {
        for hidden in [
            '\u{202e}', '\u{200b}', '\u{2066}', '\u{feff}', '\u{2028}', '\u{ad}',
        ] {
            let name = format!("api{hidden}yedek");
            assert_eq!(Alias::new(&name), Err(AliasError::InvalidCharacter));
            assert_eq!(Alias::from_saved(&name).as_str(), "api-yedek");
        }
        assert_eq!(Alias::from_saved("\u{202e}").as_str(), "shell");
        assert_eq!(Alias::from_saved("ön-yüz").as_str(), "ön-yüz");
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
