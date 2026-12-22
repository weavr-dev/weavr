//! Weavr `session` module: workspaces, sessions and the pseudo terminals they run in.

mod alias;
mod clock;
mod console;
mod description;
mod id;
mod info;
mod layout;
mod pty;
mod registry;
mod size;
mod snapshot;
pub use snapshot::SNAPSHOT_MAX_BYTES;
mod store;

pub use alias::{Alias, AliasError, Resolution, is_shown, resolve};
pub use clock::{Clock, SystemClock};
pub use description::{DESCRIPTION_MAX_CHARS, Description, DescriptionError};
pub use id::{IdError, IdSource, RandomIds, SessionId};
pub use info::{SessionInfo, SessionState};
pub use layout::{
    Direction, Layout, MAX_RATIO, MIN_RATIO, PaneId, PaneNode, Rect, SplitDir, SplitHandle, Tab,
    pane_rects, split_border_at, workspace_key,
};
pub use pty::{
    CommandSpec, ProcessStatus, PtyError, PtyProcess, SCROLLBACK_LINES, SERVICE_MARKER_ENV,
    SESSION_MARKER_ENV, TermSize,
};
pub use registry::{SessionError, SessionEvent, SessionRegistry, default_name};
pub use size::{Change, LocalView, Owner, RemoteView, SizeArbiter};
pub use store::{Store, StoreError};
