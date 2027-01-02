//! What a browser can have done on this computer (`remote-1` §3.6). [`Local`] is the whole
//! list: requests of the local channel are never passed on, so nothing here can give a grant,
//! change a setting or stop the service. The questions of teammates are for the owner's own
//! browser alone, and only while its switch is on (`conversation-6`).

use std::fmt;
use std::sync::Arc;

use weavr_protocol::remote::{ChatBody, RemoteError, StateBody, WorkBody};
use weavr_session::{PtyProcess, TermSize};

use super::access::{Gate, Standing};
use super::chat::{ChatDoes, ChatLook, Offers};
use super::messages::{Look, Person};
use super::questions::{self, Asked};
use super::store::Switch;
use crate::conversation::{Choice, Owner};

/// The local service as a stream uses it. The calls may block for a moment.
pub trait Local: Send + Sync + 'static {
    fn state(&self) -> StateBody;
    /// The same with the servers of its owner, who alone is shown them: to look starts `ssh`.
    fn state_for_owner(&self) -> StateBody {
        self.state()
    }
    /// The running session with this id; never by its name.
    fn process(&self, session_id: &str) -> Result<Arc<PtyProcess>, RemoteError>;
    /// Starts the default shell in a stored workspace and gives the session's id.
    fn start(&self, workspace: &str, size: TermSize) -> Result<String, RemoteError>;
    /// Shows a terminal of one of its owner's servers in a session here, whose id comes back.
    fn show_server(
        &self,
        server: &str,
        session_id: &str,
        size: TermSize,
    ) -> Result<String, RemoteError>;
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
    /// The messages and teams of `account`; `None` while another one is here. Without the
    /// messages if they are still those of the revision `known`.
    fn messages(&self, account: &str, known: Option<u64>) -> Option<Look>;
    /// The people of one of its teams. May wait for the relay.
    fn people(&self, account: &str, team: &str) -> Result<Vec<Person>, No>;
    /// The names of all team commands of `account` itself; none while another one is here.
    fn own_commands(&self, account: &str) -> Vec<String>;
    /// Writes a message as its person. `device`: what they wrote it on. `may`: asked right before.
    fn write(&self, letter: &Letter, device: &str, may: &dyn Fn() -> bool) -> Result<(), No>;
    /// They read these messages of a room, each by its id and its writer.
    fn read_these(&self, account: &str, room: &str, messages: &[(String, String)]);
    /// A part of a chat here, and the revision that it shows (`remote-7`).
    fn chat(&self, session_id: &str, look: ChatLook) -> Result<(ChatBody, u64), RemoteError>;
    fn chat_offers(&self, session_id: &str) -> Result<Offers, RemoteError>;
    /// Does it as its person; a new session's id comes back.
    fn chat_does(&self, session_id: &str, does: ChatDoes) -> Result<Option<String>, No>;
}

/// A message to people of a team, written on a paired phone or browser.
#[derive(Clone, PartialEq, Eq)]
pub struct Letter {
    /// Whose stream it came on.
    pub account: String,
    pub team: String,
    /// The team, or the account of the one it is for.
    pub room: String,
    pub message_id: String,
    pub text: String,
}

/// Without the text (WR-SEC-07).
impl fmt::Debug for Letter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Letter")
            .field("message_id", &self.message_id)
            .finish_non_exhaustive()
    }
}

/// `msg_` and 32 lower case hexadecimal digits, as every message of Weavr has.
pub fn is_message_id(id: &str) -> bool {
    let digits = id.strip_prefix("msg_").unwrap_or_default().as_bytes();
    digits.len() == 32
        && digits
            .iter()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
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
    has(gate, Switch::Questions)
}

/// The same for the messages of the team.
pub fn messages(gate: &Gate) -> Result<(), No> {
    has(gate, Switch::Messages)
}

fn has(gate: &Gate, switch: Switch) -> Result<(), No> {
    match gate.standing(switch) {
        Standing::Allowed => Ok(()),
        Standing::SwitchedOff => Err(No::refused("not_allowed")),
        // Answered like a word it does not know.
        Standing::Never => Err(RemoteError::Unsupported.into()),
    }
}

/// A request that takes a while.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    Start {
        workspace: String,
        size: TermSize,
    },
    ShowServer {
        server: String,
        session_id: String,
        size: TermSize,
    },
    Rename {
        session_id: String,
        name: String,
    },
    Terminate {
        session_id: String,
    },
    Decide(Press),
    Write(Letter),
    Chat {
        session_id: String,
        does: ChatDoes,
    },
}

impl Op {
    /// Carries it out for the browser of `gate`; a new session's id comes back.
    pub fn run(self, local: &dyn Local, gate: &Gate) -> Result<Option<String>, No> {
        match self {
            Op::Start { workspace, size } => return Ok(Some(local.start(&workspace, size)?)),
            Op::ShowServer {
                server,
                session_id,
                size,
            } => {
                return Ok(Some(local.show_server(&server, &session_id, size)?));
            }
            Op::Chat { session_id, does } => return local.chat_does(&session_id, does),
            Op::Rename { session_id, name } => local.rename(&session_id, &name)?,
            Op::Terminate { session_id } => local.terminate(&session_id)?,
            Op::Decide(press) => decide(&press, local, gate)?,
            Op::Write(letter) => {
                messages(gate)?;
                let device = gate.browser().unwrap_or_default();
                // Once more right before it is written (S-4).
                local.write(&letter, &device, &|| messages(gate).is_ok())?;
            }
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
    fn a_message_id_has_one_shape() {
        let digits = "0123456789abcdef0123456789abcdef";
        assert!(is_message_id(&format!("msg_{digits}")));
        for wrong in [
            digits.to_owned(),
            format!("msg_{}", &digits[1..]),
            format!("msg_{digits}0"),
            format!("msg_{}", digits.to_uppercase()),
            format!("req_{digits}"),
            "msg_".into(),
        ] {
            assert!(!is_message_id(&wrong), "{wrong}");
        }
    }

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
