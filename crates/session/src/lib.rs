//! Weavr `session` module: workspaces, sessions and the pseudo terminals they run in.

mod clock;
mod console;
mod drawn;
mod id;
mod info;
mod piped;
mod pty;
mod registry;
mod resolve;
mod revision;
mod said;
mod size;
mod snapshot;
pub use snapshot::SNAPSHOT_MAX_BYTES;
mod store;
mod wall;

pub use clock::{Clock, SystemClock};
pub use drawn::OnlyDrawn;
pub use id::{IdSource, RandomIds};
pub use info::SessionInfo;
pub use piped::{Hear, PipedProcess};
pub use pty::{CommandSpec, LastScreen, ProcessStatus, PtyError, PtyProcess, SCROLLBACK_LINES};
pub use registry::{Conversations, OpenTool, SessionError, SessionEvent, SessionRegistry};
pub use resolve::{Resolution, resolve};
pub use revision::revision;
pub use said::OwnWord;
pub use size::{Change, LocalView, Owner, RemoteView, SizeArbiter};
pub use store::{Store, StoreError};
pub use wall::wall_offset;
pub use weavr_types::{
    Alias, AliasError, DESCRIPTION_MAX_CHARS, Description, DescriptionError, Direction, IdError,
    Layout, MAX_RATIO, MIN_RATIO, PaneId, PaneNode, Provider, Rect, SERVICE_MARKER_ENV,
    SESSION_MARKER_ENV, SessionId, SessionState, SplitDir, SplitHandle, Tab, TermSize,
    default_name, is_shown, pane_rects, split_border_at, workspace_key,
};
