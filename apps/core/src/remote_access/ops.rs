//! What a browser can have done on this computer (`remote-1` §3.6). [`Local`] is the whole
//! list: requests of the local channel are never passed on, so nothing here can answer a
//! question, give a grant, change a setting or stop the service.

use std::sync::Arc;

use weavr_protocol::remote::{RemoteError, StateBody, WorkBody};
use weavr_session::{PtyProcess, TermSize};

/// The local service as a stream uses it. The calls may block for a moment.
pub trait Local: Send + Sync + 'static {
    fn state(&self) -> StateBody;
    /// The running session with this id; never by its name.
    fn process(&self, session_id: &str) -> Result<Arc<PtyProcess>, RemoteError>;
    /// Starts the default shell in a stored workspace and gives the session's id.
    fn start(&self, workspace: &str, size: TermSize) -> Result<String, RemoteError>;
    fn rename(&self, session_id: &str, name: &str) -> Result<(), RemoteError>;
    fn terminate(&self, session_id: &str) -> Result<(), RemoteError>;
    /// What a piece of background work of an agent here did so far. Only read.
    fn look(&self, work_id: &str) -> Result<WorkBody, RemoteError>;
    /// The icon that has this key in the list as it is now.
    fn icon(&self, key: &str) -> Result<Vec<u8>, RemoteError>;
}

/// A request that takes a while.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    Start { workspace: String, size: TermSize },
    Rename { session_id: String, name: String },
    Terminate { session_id: String },
}

impl Op {
    /// Carries it out; a new session's id comes back.
    pub fn run(self, local: &dyn Local) -> Result<Option<String>, RemoteError> {
        match self {
            Op::Start { workspace, size } => local.start(&workspace, size).map(Some),
            Op::Rename { session_id, name } => local.rename(&session_id, &name).map(|()| None),
            Op::Terminate { session_id } => local.terminate(&session_id).map(|()| None),
        }
    }
}

/// A size a browser may ask for (`remote-1` §3.8).
pub fn size(cols: u16, rows: u16) -> Result<TermSize, RemoteError> {
    if (20..=500).contains(&cols) && (5..=200).contains(&rows) {
        Ok(TermSize { cols, rows })
    } else {
        Err(RemoteError::InvalidRequest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_taken_up_to_their_limits() {
        for (cols, rows, fits) in [
            (20, 5, true),
            (500, 200, true),
            (19, 5, false),
            (20, 4, false),
            (501, 200, false),
            (500, 201, false),
            (0, 0, false),
        ] {
            assert_eq!(size(cols, rows).is_ok(), fits, "{cols} {rows}");
        }
    }
}
