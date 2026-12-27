//! What a browser can have done on this computer (`remote-1` §3.6). [`Local`] is the whole
//! list: requests of the local channel are never passed on, so nothing here can give a grant,
//! change a setting or stop the service. The questions of teammates are for the owner's own
//! browser alone, and only while its switch is on (`conversation-6`).

use std::fmt;
use std::sync::Arc;

use weavr_protocol::remote::{RemoteError, StateBody, WorkBody};
use weavr_session::{PtyProcess, TermSize};

use super::access::{Approval, Gate};
use super::questions::{self, Asked};
use crate::conversation::{Choice, Owner};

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
    /// What teammates asked `account`, the oldest first; nothing while another one is here.
    fn questions(&self, account: &str) -> Vec<Asked>;
    /// Decides on a question of `account` as its owner, at the gates that every surface of this
    /// computer passes.
    fn decide(&self, press: &Press, owner: Owner<'_>) -> Result<(), No>;
}

/// What the owner pressed in their browser.
#[derive(Clone, PartialEq, Eq)]
pub struct Press {
    /// Whose stream it came on.
    pub account: String,
    pub request_id: String,
    /// The number of the question as the page had it.
    pub rev: u64,
    pub choice: Choice,
}

/// Without the text (WR-SEC-07).
impl fmt::Debug for Press {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Press")
            .field("request_id", &self.request_id)
            .field("rev", &self.rev)
            .finish_non_exhaustive()
    }
}

/// Why something was not done, as the browser is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct No {
    pub code: RemoteError,
    /// With [`RemoteError::Refused`].
    pub reason: Option<String>,
}

impl No {
    pub fn refused(reason: impl Into<String>) -> No {
        No {
            code: RemoteError::Refused,
            reason: Some(reason.into()),
        }
    }
}

impl From<RemoteError> for No {
    fn from(code: RemoteError) -> No {
        No { code, reason: None }
    }
}

/// Whether the stream may have to do with the questions of teammates now.
pub fn approves(gate: &Gate) -> Result<(), No> {
    match gate.approval() {
        Approval::Allowed => Ok(()),
        Approval::SwitchedOff => Err(No::refused("not_allowed")),
        // Answered like a word it does not know.
        Approval::Never => Err(RemoteError::Unsupported.into()),
    }
}

/// A request that takes a while.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    Start { workspace: String, size: TermSize },
    Rename { session_id: String, name: String },
    Terminate { session_id: String },
    Decide(Press),
}

impl Op {
    /// Carries it out for the browser of `gate`; a new session's id comes back.
    pub fn run(self, local: &dyn Local, gate: &Gate) -> Result<Option<String>, No> {
        match self {
            Op::Start { workspace, size } => return Ok(Some(local.start(&workspace, size)?)),
            Op::Rename { session_id, name } => local.rename(&session_id, &name)?,
            Op::Terminate { session_id } => local.terminate(&session_id)?,
            Op::Decide(press) => decide(&press, local, gate)?,
        }
        Ok(None)
    }
}

fn decide(press: &Press, local: &dyn Local, gate: &Gate) -> Result<(), No> {
    approves(gate)?;
    let asked = local.questions(&press.account);
    let mut asked = asked
        .iter()
        .filter(|a| a.view.request_id == press.request_id);
    if press.choice.says_yes() && asked.any(|a| !questions::complete(a)) {
        return Err(No::refused("not_allowed"));
    }
    let browser = gate.browser();
    // Once more after everything that takes a moment: the switch, the pairing, remote access or
    // the stream itself may be gone by then (S-4).
    let may = || approves(gate).is_ok();
    let owner = Owner {
        browser: browser.as_deref(),
        saw: Some(press.rev),
        may: Some(&may),
        unseen: false,
    };
    local.decide(press, owner)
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
