//! Starting again what ended, with the conversation of an AI tool or a new one. What is known
//! about a tool's conversations and its options is the adapter's (`weavr_adapter::continues`).

use weavr_adapter::{Known, afresh, continuing, named_conversation, naming};
use weavr_session::{CommandSpec, IdSource, LastScreen, ProcessStatus, RandomIds, TermSize};
use weavr_types::{Continues, SessionId, SessionState, tool_in};

use super::{DaemonHandler, SeenAgent, view_with_program};
use crate::ipc::{Response, SessionView};

/// The size of the empty screen of a session whose last one is not kept.
const EMPTY: TermSize = TermSize { cols: 80, rows: 24 };

/// The conversation that a command line names.
pub(super) fn name_in(spec: &CommandSpec) -> Option<String> {
    named_conversation(spec.program.as_deref(), &spec.args)
}

impl DaemonHandler {
    /// An AI tool whose conversation can be named gets a name for it, so that it can go on
    /// later. A surface may send back the arguments of a session that ended, with its name.
    pub(super) fn named(&self, mut spec: CommandSpec) -> CommandSpec {
        // Without one it still starts; it only cannot be told which conversation it had.
        if let Ok(random) = RandomIds.hex128() {
            let used = self.registry.used_names(&spec.cwd);
            spec.args = naming(spec.program.as_deref(), &spec.args, &random, &used);
        }
        spec
    }

    /// What was started in a session that ended, in this service or an earlier one.
    fn started(&self, id: &SessionId) -> Option<(weavr_session::SessionInfo, CommandSpec)> {
        let here = self.registry.find(id).zip(self.registry.spec(id));
        here.or_else(|| self.registry.remembered(id))
    }

    /// Whether the conversation of the AI tool in a session goes on, now that it ended.
    pub(super) fn continues_in(&self, id: &SessionId) -> Option<Continues> {
        let (info, spec) = self.started(id)?;
        tool_in(spec.program.as_deref(), &spec.args)?;
        let had = self.registry.conversations(id, &info.workspace);
        let known = Known {
            started_at_ms: info.started_at_ms,
            last: had.last.as_deref(),
            others: &had.others,
            open: &had.open,
        };
        weavr_adapter::continues(
            &weavr_client::user_home()?,
            &info.workspace,
            (spec.program.as_deref(), &spec.args),
            known,
        )
    }

    /// Notes which conversations the tools have open, while they can be asked: `/clear` and
    /// `/resume` inside them are told nowhere else.
    pub(super) fn note_conversations(&self, seen: &[SeenAgent]) {
        let Some(home) = weavr_client::user_home() else {
            return;
        };
        for agent in seen.iter().filter(|a| a.agent == "claude-code") {
            let started = agent.session.started_at_ms;
            let open = weavr_adapter::claude_open_since(&home, agent.pid, started);
            if let Some((name, id)) = open.zip(SessionId::parse(&agent.session.id).ok()) {
                self.registry.saw_open(&id, &name);
            }
        }
    }

    /// A session as a surface sees it, with whether it can go on when it ended.
    pub(super) fn whole_view(&self, info: &weavr_session::SessionInfo) -> SessionView {
        let mut view = view_with_program(&self.registry, info);
        if info.state != SessionState::Running {
            view.continues = self.continues_in(&info.id);
            // The exit code of what the service ended itself is not kept.
            let earlier = self.registry.find(&info.id).is_none();
            view.left = earlier && info.exit_code.is_none();
        }
        view
    }

    /// The sessions of an earlier service that a workspace's panes keep.
    pub(super) fn left_in(&self, ids: &[SessionId]) -> Vec<SessionView> {
        let kept = ids.iter().filter_map(|id| self.remembered_view(id));
        kept.collect()
    }

    fn remembered_view(&self, id: &SessionId) -> Option<SessionView> {
        let (info, spec) = self.registry.remembered(id)?;
        let mut view = self.whole_view(&info);
        (view.program, view.args) = (spec.program, spec.args);
        Some(view)
    }

    /// What there is to show of such a session: nothing but how it ended.
    pub(super) fn without_screen(&self, target: &str) -> Option<(SessionView, LastScreen)> {
        let view = self.remembered_view(&SessionId::parse(target).ok()?)?;
        let empty = LastScreen {
            size: EMPTY,
            bytes: Vec::new(),
        };
        Some((view, empty))
    }

    pub(super) fn start_again(&self, session: &str, going_on: bool, size: TermSize) -> Response {
        let known = SessionId::parse(session).ok();
        let Some((info, mut spec)) = known.as_ref().and_then(|id| self.started(id)) else {
            return Response::NotFound;
        };
        // Its process, not what is written down about it: that follows a moment later.
        let process = self.registry.process(&info.id);
        if process.is_some_and(|p| p.status() == ProcessStatus::Running) {
            return Response::Error {
                code: "still_running".into(),
            };
        }
        let program = spec.program.as_deref();
        let args = if going_on {
            let how = self.continues_in(&info.id).unwrap_or(Continues::No);
            let had = self.registry.conversations(&info.id, &info.workspace);
            continuing(program, &spec.args, had.last.as_deref(), how)
        } else {
            // Without a new name the tool would refuse the one it had.
            let random = RandomIds.hex128().ok();
            random.map(|random| afresh(program, &spec.args, &random))
        };
        let Some(args) = args else {
            return Response::Error {
                code: "nothing_to_continue".into(),
            };
        };
        spec.args = args;
        let started = self.start_session(Some(info.alias), spec, size);
        // The new terminal has it now.
        if matches!(started, Response::Session { .. })
            && let Err(e) = self.registry.forget(&info.id)
        {
            tracing::warn!(error = %e, "what was started again could not be forgotten");
        }
        started
    }
}
