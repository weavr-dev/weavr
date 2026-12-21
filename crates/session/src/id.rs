//! Session identity (D-2): an id belongs to one process and is never reused.

use std::fmt;

use serde::{Deserialize, Serialize};

const PREFIX: &str = "ses_";
const HEX_LEN: usize = 32;

/// Identity of one session: `ses_` followed by 32 lowercase hex characters (128 random bits).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SessionId(String);

/// The text is not a session id.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum IdError {
    #[error("not a session id")]
    Malformed,
    #[error("the operating system random source failed")]
    Random,
}

impl SessionId {
    pub fn parse(text: &str) -> Result<SessionId, IdError> {
        let hex = text.strip_prefix(PREFIX).ok_or(IdError::Malformed)?;
        let valid =
            hex.len() == HEX_LEN && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        if valid {
            Ok(SessionId(text.to_owned()))
        } else {
            Err(IdError::Malformed)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for SessionId {
    type Error = IdError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        SessionId::parse(&value)
    }
}

impl From<SessionId> for String {
    fn from(id: SessionId) -> String {
        id.0
    }
}

/// Source of unpredictable identifiers; injected so tests can fix them (WR-RS-11).
pub trait IdSource: Send + Sync {
    fn session_id(&self) -> Result<SessionId, IdError>;
    /// 128 random bits as 32 lowercase hex characters.
    fn hex128(&self) -> Result<String, IdError>;
}

/// Identifiers from the operating system's random source.
#[derive(Debug, Default, Clone, Copy)]
pub struct RandomIds;

impl IdSource for RandomIds {
    fn session_id(&self) -> Result<SessionId, IdError> {
        Ok(SessionId(format!("{PREFIX}{}", self.hex128()?)))
    }

    fn hex128(&self) -> Result<String, IdError> {
        let mut bytes = [0u8; HEX_LEN / 2];
        getrandom::fill(&mut bytes).map_err(|_| IdError::Random)?;
        Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn ac4_same_alias_gets_new_id() {
        let ids = RandomIds;
        let first = ids.session_id().unwrap();
        let second = ids.session_id().unwrap();
        assert_ne!(first, second);
        assert_eq!(SessionId::parse(first.as_str()).unwrap(), first);
        assert_eq!(SessionId::parse(second.as_str()).unwrap(), second);
    }

    #[test]
    fn parse_rejects_wrong_prefix_and_length() {
        let upper = format!("ses_{}", "A".repeat(32));
        let wrong_prefix = format!("sez_{}", "a".repeat(32));
        for text in ["abc", "ses_123", upper.as_str(), wrong_prefix.as_str()] {
            assert_eq!(SessionId::parse(text), Err(IdError::Malformed), "{text}");
        }
        assert!(SessionId::parse(&format!("ses_{}", "0f".repeat(16))).is_ok());
    }
}
