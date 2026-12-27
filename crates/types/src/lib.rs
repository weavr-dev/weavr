//! The words Weavr's parts share: what a session, a layout, a capability and an agent are
//! called and what values they have. Pure data: nothing here reads a file, starts a program or
//! speaks to anybody, so every surface can use it.
//!
//! The rules about these words stay with the module that owns them (`weavr-session`,
//! `weavr-policy`, `weavr-adapter`), which hand on the ones they own under their old names.
//!
//! ```
//! use weavr_types::{Layout, SessionId, SplitDir};
//!
//! let id = |c: &str| SessionId::parse(&format!("ses_{}", c.repeat(32)));
//! let mut layout = Layout::new(Some(id("a")?));
//! let left = layout.tabs[0].focus;
//! if let Some(right) = layout.split(left, SplitDir::SideBySide) {
//!     layout.assign(right, id("b")?);
//! }
//! # Ok::<(), weavr_types::IdError>(())
//! ```

// `--all-features` switches them on too, so a program that is built to be released cannot have
// them. `share-to-type` holds `share-to-watch`, and is named where it is there.
#[cfg(all(feature = "share-to-type", not(debug_assertions)))]
compile_error!("share-to-type is for trying it out: no release may hold it (remote-2, D-2)");
#[cfg(all(
    feature = "share-to-watch",
    not(feature = "share-to-type"),
    not(debug_assertions)
))]
compile_error!("share-to-watch is for trying it out: no release may hold it (remote-2, D-2)");
#[cfg(all(feature = "answer-in-browser", not(debug_assertions)))]
compile_error!("answer-in-browser waits for a review: no release may hold it (WR-SEC-13)");

mod agent;
mod alias;
mod base64;
mod capability;
mod description;
mod env;
mod feature;
mod finished;
mod id;
mod layout;
mod provider;
mod started;
mod state;
mod time;

pub use agent::{AgentState, AnswerSource, Child, Kind, Said, Stage, Work};
pub use alias::{Alias, AliasError, default_name, is_shown, shown_text};
pub use base64::base64;
pub use capability::{
    ApprovalMode, Capability, LONGEST_SECS, Preview, Scope, bundle, normalize, preview,
};
pub use description::{DESCRIPTION_MAX_CHARS, Description, DescriptionError};
pub use env::{ANSWERING_ENV, SERVICE_MARKER_ENV, SESSION_MARKER_ENV, claude_dir};
pub use feature::{Feature, Support};
pub use finished::{Finished, HELPER_STAYS, Leaving};
pub use id::{IdError, SessionId};
pub use layout::{
    Direction, Layout, MAX_RATIO, MIN_RATIO, PaneId, PaneNode, Panes, Rect, SplitDir, SplitHandle,
    Tab, pane_rects, split_border_at, workspace_key,
};
pub use provider::{ADD_MCP_TOOLS, Provider};
pub use started::{Continues, below_a_shell, tool_in};
pub use state::{SessionState, TermSize};
pub use time::{iso8601_utc, ms_of_iso8601};
