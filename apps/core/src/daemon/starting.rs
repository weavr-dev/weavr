//! Agents that start agents (`adapter-8`): the command line of a new one, and how many sessions
//! may be started from inside sessions.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use weavr_adapter::NewAgent;
use weavr_session::{CommandSpec, SessionState, TermSize};
use weavr_types::{Alias, Provider};

use super::DaemonHandler;
use crate::ipc::{Caller, Response};

/// Sessions started from inside one that may run at the same time (G-2, 🟡). An agent that
/// starts agents which start agents would otherwise have no end.
const MOST: usize = 10;

/// [`MOST`], or what `WEAVR_MAX_STARTED` says.
fn most() -> usize {
    let set = std::env::var("WEAVR_MAX_STARTED").ok();
    set.and_then(|n| n.parse().ok()).unwrap_or(MOST)
}

fn error(code: &str) -> Response {
    Response::Error { code: code.into() }
}

/// The ids of the sessions that were started from inside one.
#[derive(Default)]
pub(super) struct Starts(Mutex<HashSet<String>>);

impl Starts {
    /// Runs `start`, unless `caller` is in a session and too many were started from there. One
    /// at a time, so that nobody slips past the count.
    pub(super) fn counted(
        &self,
        handler: &DaemonHandler,
        caller: &Caller,
        start: impl FnOnce() -> Response,
    ) -> Response {
        if caller.in_session() != Some(true) {
            return start();
        }
        let mut started = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let list = handler.registry.list();
        let runs = |id: &String| {
            let mut running = list.iter().filter(|s| s.state == SessionState::Running);
            running.any(|s| s.id.as_str() == id)
        };
        started.retain(runs);
        if started.len() >= most() {
            tracing::warn!("a start refused: too many were started from inside sessions");
            return error("too_many_started");
        }
        let reply = start();
        if let Response::Session { session } = &reply {
            started.insert(session.id.clone());
        }
        reply
    }
}

/// A new agent, as it was asked for.
pub(super) struct Wanted {
    pub tool: String,
    pub model: Option<String>,
    pub task: Option<String>,
    pub alias: Option<String>,
    pub cwd: PathBuf,
}

impl DaemonHandler {
    pub(super) fn start_agent(&self, wanted: &Wanted, size: TermSize) -> Response {
        let by_id = |p: &Provider| p.id() == wanted.tool;
        let provider = Provider::ALL.into_iter().find(by_id);
        let Some(provider) = provider.or_else(|| Provider::from_program(&wanted.tool)) else {
            return error("unknown_tool");
        };
        let alias = wanted.alias.as_deref().unwrap_or(provider.program());
        let Ok(alias) = Alias::new(alias) else {
            return error("invalid_alias");
        };
        if !wanted.cwd.is_dir() {
            return error("folder_missing");
        }
        let new = NewAgent {
            provider,
            model: wanted.model.as_deref(),
            task: wanted.task.as_deref(),
            cwd: &wanted.cwd,
        };
        match weavr_adapter::start(&new) {
            Ok((program, args)) => {
                let spec = CommandSpec {
                    program: Some(program),
                    args,
                    cwd: wanted.cwd.clone(),
                };
                self.start_session(Some(alias), spec, size)
            }
            Err(why) => error(why.code()),
        }
    }
}
