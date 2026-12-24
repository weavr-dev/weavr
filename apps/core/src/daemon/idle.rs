//! What would end with a terminal (`session-10`, C-1 to C-3): an agent that works, waits or left
//! something running, and a program in a shell. What cannot be told counts as going on.

use weavr_client::GoingOnView;
use weavr_session::{SessionInfo, SessionState};
use weavr_types::Stage;

use super::{DaemonHandler, SeenAgent};
use crate::ipc::Response;

/// An agent at its prompt that left nothing running.
fn at_rest(agent: &SeenAgent) -> bool {
    let nothing_left = agent.background.as_ref().map(|b| b.children.is_empty());
    agent.stage == Some(Stage::Idle) && nothing_left == Some(true)
}

impl DaemonHandler {
    pub(super) fn going_on_now(&self, asked: &[String]) -> Response {
        let sessions = self.registry.list();
        let running = sessions.iter().filter(|s| s.state == SessionState::Running);
        let running =
            running.filter(|s| asked.is_empty() || asked.iter().any(|a| a == s.id.as_str()));
        let agents = self.agents_seen();
        let table = crate::platform::processes();
        let known = agents.ok().zip(table.ok());
        let going = running.filter_map(|s| {
            let nobody_knows = || GoingOnView {
                session_id: s.id.to_string(),
                alias: s.alias.to_string(),
                what: String::new(),
                stage: None,
                agent: false,
            };
            match &known {
                Some((agents, table)) => {
                    let agent = agents.iter().find(|a| a.session.id == s.id.as_str());
                    self.goes_on_in(s, agent, table, nobody_knows)
                }
                None => Some(nobody_knows()),
            }
        });
        Response::GoingOn {
            sessions: going.collect(),
        }
    }

    fn goes_on_in(
        &self,
        info: &SessionInfo,
        agent: Option<&SeenAgent>,
        table: &[weavr_adapter::ProcInfo],
        view: impl Fn() -> GoingOnView,
    ) -> Option<GoingOnView> {
        if let Some(agent) = agent {
            return (!at_rest(agent)).then(|| GoingOnView {
                what: agent.name.clone(),
                stage: agent.stage,
                agent: true,
                ..view()
            });
        }
        // It ended just now.
        let process = self.registry.process(&info.id)?;
        let spec = self.registry.spec(&info.id)?;
        let what = |program: &str| {
            let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
            // Windows knows some of its own programs in capitals.
            let name = match name.to_ascii_lowercase().strip_suffix(".exe") {
                Some(stem) if !name.chars().any(|c| c.is_ascii_lowercase()) => stem.to_owned(),
                Some(stem) => name[..stem.len()].to_owned(),
                None => name.to_owned(),
            };
            weavr_types::shown_text(&name).chars().take(32).collect()
        };
        let named = |what| GoingOnView { what, ..view() };
        if let Some(program) = &spec.program {
            let args: Vec<&str> = spec.args.iter().map(String::as_str).collect();
            if !weavr_adapter::waits_for_commands(program, &args) {
                return Some(named(what(program)));
            }
        }
        let Some(root) = process.pid() else {
            return Some(view());
        };
        let line = |p: &weavr_adapter::ProcInfo| {
            let listed = Some(p.command_line.clone()).filter(|l| !l.is_empty());
            listed.or_else(|| crate::platform::command_line(p.pid))
        };
        if let Some(program) = weavr_adapter::runs_in_shell(table, root, line) {
            return Some(named(what(&program.name)));
        }
        // What the shell does itself has no process, but no prompt either.
        let (before, _) = process.cursor_line();
        before.trim().is_empty().then(view)
    }
}
