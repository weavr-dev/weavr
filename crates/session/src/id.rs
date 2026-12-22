//! Where new session ids come from (D-2).

use crate::{IdError, SessionId};

const PREFIX: &str = "ses_";
const HEX_LEN: usize = 32;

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
        SessionId::parse(&format!("{PREFIX}{}", self.hex128()?))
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
}
