//! The rules of the daily count (`count-1`, ADR-0024): what a computer whose user said yes tells
//! once a day, and when. Nothing here reaches the network, the disk, the clock or the
//! environment; the local service brings the time and the chance, keeps the [`State`] and sends.
//!
//! Nothing is sent before somebody said yes, and no message holds an identifier.

mod message;
mod state;

pub use message::Message;
pub use state::{Here, Off, QUESTION, State};

/// Why something was refused. It never repeats what was refused: that may end in a log
/// (WR-SEC-07).
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CountError {
    #[error("a yes to another question than the one that is asked now")]
    OtherQuestion,
    #[error("not a version, not the name of a repository, or too many mods")]
    Invalid,
}

impl CountError {
    /// Stable, for surfaces and scripts (WR-CODE-17).
    pub fn code(self) -> &'static str {
        match self {
            CountError::OtherQuestion => "count_other_question",
            CountError::Invalid => "invalid_request",
        }
    }
}
