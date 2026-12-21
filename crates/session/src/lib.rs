//! Weavr `session` module: workspaces, sessions and the pseudo terminals they run in.

mod alias;
mod clock;
mod id;
mod info;

pub use alias::{Alias, AliasError, Resolution, resolve};
pub use clock::{Clock, SystemClock};
pub use id::{IdError, IdSource, RandomIds, SessionId};
pub use info::{SessionInfo, SessionState};
