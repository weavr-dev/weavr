//! Agents that start agents (`adapter-8`): the command line of a new one, and how many sessions
//! may be started from inside sessions.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use weavr_adapter::{NewAgent, Templates};
use weavr_client::AgentEntry;
use weavr_session::{CommandSpec, SessionInfo, SessionState, TermSize};
use weavr_types::{Alias, Provider, SessionId};

use super::DaemonHandler;
use crate::entries::with_variables;
use crate::ipc::{Caller, Response, refusal};

/// Sessions started from inside one that may run at the same time (G-2, 🟡). An agent that
/// starts agents which start agents would otherwise have no end.
const MOST: usize = 10;

/// [`MOST`], or what `WEAVR_MAX_STARTED` says.
fn most() -> usize {
    let set = std::env::var("WEAVR_MAX_STARTED").ok();
    set.and_then(|n| n.parse().ok()).unwrap_or(MOST)
}

/// So many may stand below each other: an agent that a person started, its helper, and so on (G-5).
const DEEPEST: usize = 4;

/// How many of `sessions` stand above one that `starter` starts, `starter` itself not counted where a
/// person started it. Who started whom may end in a circle only if the list is wrong; it ends then.
fn level(starter: &SessionId, sessions: &[SessionInfo]) -> usize {
    let above = |id: &SessionId| {
        let one = sessions.iter().find(|s| s.id == *id)?;
        one.started_by.clone()
    };
    std::iter::successors(Some(starter.clone()), above)
        .take(DEEPEST + 1)
        .count()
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
            return refusal("too_many_started");
        }
        let before: HashSet<String> = list.iter().map(|s| s.id.to_string()).collect();
        let reply = start();
        let sessions = match &reply {
            Response::Session { session } => std::slice::from_ref(&**session),
            // Opening a workspace starts a shell where there was nothing.
            Response::Workspace { sessions, .. } => sessions,
            _ => &[],
        };
        let new = sessions.iter().filter(|s| !before.contains(&s.id));
        started.extend(new.map(|s| s.id.clone()));
        reply
    }
}

/// The line of a tool with what was set for it. Its options stand before all that is its own: a task
/// comes last, and what stands behind it is part of it.
fn with_entry(
    entry: &AgentEntry,
    provider: Option<Provider>,
    found: String,
    own: Vec<String>,
) -> Result<(String, Vec<String>), &'static str> {
    let Some(provider) = provider else {
        // Where such a tool keeps its files nobody here knows.
        if !entry.variables.is_empty() {
            return Err("variables_not_taken");
        }
        let program = entry.program.clone().unwrap_or(found);
        return Ok((program, [entry.args.clone(), own].concat()));
    };
    let (_, before) = weavr_types::tool_in(Some(&found), &own).unwrap_or((provider, 0));
    let (script, own) = own.split_at(before.min(own.len()));
    let (program, script) = match &entry.program {
        Some(program) => (program.clone(), Vec::new()),
        None => (found, script.to_vec()),
    };
    let set = weavr_adapter::options_for(provider, entry.effort.as_deref(), entry.may, &entry.args);
    let args = [script, set, own.to_vec()].concat();
    // Not recognised, nothing that depends on the tool would work in it, and its task would be given
    // again with every start.
    match weavr_types::tool_in(Some(&program), &args) {
        Some((tool, _)) if tool == provider => Ok((program, args)),
        _ => Err("program_unknown"),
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
    /// Whether one that `starter` starts would stand too deep.
    pub(super) fn is_too_deep(&self, starter: Option<&SessionId>) -> bool {
        let too_deep = starter.is_some_and(|id| level(id, &self.registry.list()) > DEEPEST);
        if too_deep {
            tracing::warn!("a start refused: too many stand below each other");
        }
        too_deep
    }

    /// For an agent that no person started by hand.
    pub(super) fn start_agent(
        &self,
        wanted: &Wanted,
        size: TermSize,
        by: Option<&SessionId>,
    ) -> Response {
        self.start_agent_by(wanted, size, by, false)
    }

    /// As the entry says that `wanted` names: that of a tool, or one that a person added
    /// (`adapter-20`).
    pub(super) fn start_agent_by(
        &self,
        wanted: &Wanted,
        size: TermSize,
        by: Option<&SessionId>,
        by_hand: bool,
    ) -> Response {
        // One that a person added. A name nobody knows is no tool either: never another account.
        let added = self.entries.now().named(&wanted.tool).cloned();
        let tool = added.as_ref().map_or(&wanted.tool, |one| &one.tool);
        let by_id = |p: &Provider| p.id() == tool;
        let provider = Provider::ALL.into_iter().find(by_id);
        let templates = Templates::load(Some(&self.paths.agents_dir()));
        let named = templates.by_id(tool);
        let named = named.filter(|t| provider.is_none() && t.starts());
        // An id says more than the name of a program, which another tool may have as its id.
        let by_program = || Provider::from_program(tool).filter(|_| named.is_none());
        let provider = provider.or_else(by_program);
        let template = named.or_else(|| templates.of_program(tool));
        let template = template.filter(|t| t.starts());
        let name = match (provider, template) {
            (Some(provider), _) => provider.program(),
            (None, Some(template)) => &template.programs[0],
            (None, None) => return refusal("unknown_tool"),
        };
        let id = match (provider, template) {
            (Some(provider), _) => provider.id(),
            (None, Some(template)) => &template.id,
            (None, None) => return refusal("unknown_tool"),
        };
        let entry = self.entry_for(added.as_ref().map_or(id, |one| &one.id), by_hand);
        let called = added.as_ref().and_then(|one| Alias::from_text(&one.name));
        let alias = match (&wanted.alias, called) {
            (None, Some(called)) => Ok(called),
            (alias, _) => Alias::given(alias.as_deref().unwrap_or(name)),
        };
        let Ok(alias) = alias else {
            return refusal("invalid_alias");
        };
        if !wanted.cwd.is_dir() {
            return refusal("folder_missing");
        }
        let model = wanted.model.as_deref().or(entry.model.as_deref());
        let task = wanted.task.as_deref();
        let line = match (provider, template) {
            (None, Some(template)) => weavr_adapter::start_from(&templates, template, model, task),
            (None, None) => return refusal("unknown_tool"),
            (Some(provider), _) => weavr_adapter::start(&NewAgent {
                provider,
                model,
                task,
                cwd: &wanted.cwd,
            }),
        };
        match line {
            Ok((program, args)) => {
                let (program, mut args) = match with_entry(&entry, provider, program, args) {
                    Ok(line) => line,
                    Err(code) => return refusal(code),
                };
                if self.history_bar.is_on() {
                    args = weavr_adapter::on_the_normal_screen(Some(&program), &args);
                }
                let (program, args) = with_variables(&entry.variables, program, args);
                let spec = CommandSpec {
                    program: Some(program),
                    args,
                    cwd: wanted.cwd.clone(),
                };
                self.start_session_as(Some(alias), spec, None, size, by)
            }
            Err(why) => refusal(why.code()),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use weavr_types::Alias;

    use super::*;

    fn one(n: u8, by: Option<u8>) -> SessionInfo {
        let id = |n: u8| SessionId::parse(&format!("ses_{n:032x}")).unwrap();
        SessionInfo {
            id: id(n),
            alias: Alias::given("api").unwrap(),
            started_by: by.map(id),
            workspace: PathBuf::new(),
            state: SessionState::Running,
            started_at_ms: 0,
            ended_at_ms: None,
            exit_code: None,
            description: None,
            home: None,
        }
    }

    /// AC-4b.
    #[test]
    fn the_level_is_how_many_stand_above() {
        let all: Vec<_> = (0..5).map(|n| one(n, n.checked_sub(1))).collect();
        let of = |n: usize| level(&all[n].id, &all);
        assert_eq!([0, 1, 2, 3, 4].map(of), [1, 2, 3, 4, 5]);
        let circle = [one(1, Some(2)), one(2, Some(1))];
        assert_eq!(level(&circle[0].id, &circle), DEEPEST + 1);
        assert_eq!(level(&one(9, None).id, &all), 1, "it is not known any more");
    }
}
