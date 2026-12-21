//! Weavr `session` module: workspaces, sessions and the pseudo terminals they run in.

mod alias;
mod clock;
mod console;
mod id;
mod info;
mod pty;

pub use alias::{Alias, AliasError, Resolution, resolve};
pub use clock::{Clock, SystemClock};
pub use id::{IdError, IdSource, RandomIds, SessionId};
pub use info::{SessionInfo, SessionState};
pub use pty::{CommandSpec, ProcessStatus, PtyError, PtyProcess, SCROLLBACK_LINES, TermSize};
