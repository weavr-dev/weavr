//! Starting again what ended, with the conversation of an AI tool or a new one. What is known
//! about a tool's conversations and its options is the adapter's (`weavr_adapter::continues`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{MutexGuard, PoisonError};

use weavr_adapter::{Known, Templates, afresh, continuing, named_conversation, naming};
use weavr_session::{
    CommandSpec, IdSource, LastScreen, Layout, ProcessStatus, RandomIds, SessionInfo, TermSize,
};
use weavr_types::{Continues, Provider, SessionId, SessionState, tool_in};

use super::{DaemonHandler, typed, view_with_program};
use weavr_client::WentOn;

use crate::ipc::{Response, SessionView, refusal};

/// The size of the empty screen of a session whose last one is not kept.
const EMPTY: TermSize = TermSize { cols: 80, rows: 24 };

/// The conversation that a command line names.
pub(super) fn name_in(spec: &CommandSpec) -> Option<String> {
    named_conversation(spec.program.as_deref(), &spec.args)
}

/// The conversations that the tools which run on this computer have open, in Weavr or not, and
/// since when.
fn open_in_programs(home: &Path) -> Vec<(String, i64)> {
    let table = crate::platform::processes().unwrap_or_default();
    let open = |p: &weavr_adapter::ProcInfo| {
        let kept = weavr_adapter::conversations(Provider::from_program(&p.name)?)?;
        kept.open_from(home, p.pid)
    };
    table.iter().filter_map(open).collect()
}

/// Whether another program than `pid` has the conversation open.
pub(super) fn is_open_elsewhere(home: &Path, conversation: &str, pid: u32) -> bool {
    let table = crate::platform::processes().unwrap_or_default();
    let has = |p: &weavr_adapter::ProcInfo| {
        let kept = weavr_adapter::conversations(Provider::from_program(&p.name)?)?;
        Some(kept.open(home, p.pid)? == conversation)
    };
    table.iter().any(|p| p.pid != pid && has(p) == Some(true))
}

/// The AI tool of a session that ended.
struct Ended {
    program: Option<String>,
    args: Vec<String>,
    folder: PathBuf,
    /// The conversation it was last seen with.
    last: Option<String>,
    /// The tool, when it ran in a shell that the person typed it in.
    typed: Option<Provider>,
    /// The folder for its records that the person gave it there.
    config: Option<PathBuf>,
    /// The background session that it was a view of.
    job: Option<String>,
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
        spec.args = self.telling_limits(&spec);
        spec
    }

    /// What was started in a session that ended, in this service or an earlier one.
    fn started(&self, id: &SessionId) -> Option<(SessionInfo, CommandSpec)> {
        let here = self.registry.find(id).zip(self.registry.spec(id));
        here.or_else(|| self.registry.remembered(id))
    }

    /// Whether the conversation of the AI tool in a session goes on, now that it ended.
    pub(super) fn continues_in(&self, id: &SessionId) -> Option<Continues> {
        let (info, spec) = self.started(id)?;
        self.goes_on(&info, &self.ended_tool(&info, &spec)?)
    }

    fn ended_tool(&self, info: &SessionInfo, spec: &CommandSpec) -> Option<Ended> {
        if tool_in(spec.program.as_deref(), &spec.args).is_some() {
            return Some(Ended {
                program: spec.program.clone(),
                args: spec.args.clone(),
                folder: info.workspace.clone(),
                last: self.registry.conversations(&info.id).last,
                typed: None,
                config: None,
                job: None,
            });
        }
        let tool = self.typed_tool(info, spec)?;
        let own = tool.config.as_deref();
        let (program, args) = own.map_or_else(
            || (tool.provider.program().to_owned(), Vec::new()),
            weavr_adapter::behind_folder,
        );
        Some(Ended {
            program: Some(program),
            args,
            folder: tool.folder.unwrap_or_else(|| info.workspace.clone()),
            last: tool.conversation,
            typed: Some(tool.provider),
            config: tool.config,
            job: tool.job,
        })
    }

    fn goes_on(&self, info: &SessionInfo, tool: &Ended) -> Option<Continues> {
        // The background session has the conversation, and went on without Weavr.
        if tool.job.is_some() {
            return Some(Continues::Yes);
        }
        let had = self.registry.conversations(&info.id);
        let known = Known {
            started_at_ms: info.started_at_ms,
            last: tool.last.as_deref(),
            others: &had.others,
            open: &had.open,
            elsewhere: &[],
        };
        let home = weavr_client::user_home()?;
        let started = (tool.program.as_deref(), tool.args.as_slice());
        let how = weavr_adapter::continues(&home, &tool.folder, started, known)?;
        if how != Continues::Choose {
            return Some(how);
        }
        // Only then it matters who has the other ones open (`adapter-13`, L-5).
        let elsewhere = open_in_programs(&home);
        let known = Known {
            elsewhere: &elsewhere,
            ..known
        };
        weavr_adapter::continues(&home, &tool.folder, started, known)
    }

    /// A session as a surface sees it, with whether it can go on when it ended.
    pub(super) fn whole_view(&self, info: &SessionInfo) -> SessionView {
        let mut view = view_with_program(&self.registry, info);
        if info.state != SessionState::Running {
            view.continues = self.continues_in(&info.id);
            // The exit code of what the service ended itself is not kept.
            let earlier = self.registry.find(&info.id).is_none();
            view.left = earlier && (info.exit_code.is_none() || self.has_typed_tool(info));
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

    /// The arguments to start with so that the conversation goes on, and what a shell runs first
    /// when the tool was typed in it.
    fn going_on(
        &self,
        info: &SessionInfo,
        spec: &CommandSpec,
    ) -> Option<(Vec<String>, Option<CommandSpec>)> {
        let tool = self.ended_tool(info, spec)?;
        let how = self.goes_on(info, &tool)?;
        // Never `--resume` for a view: a second one would write to the conversation.
        let args = match &tool.job {
            Some(job) => [&tool.args[..], &weavr_adapter::view_of(job)].concat(),
            None => continuing(
                tool.program.as_deref(),
                &tool.args,
                tool.last.as_deref(),
                how,
            )?,
        };
        let Some(typed) = tool.typed else {
            return Some((args, None));
        };
        // The shell is told the folder apart from what the tool gets.
        let config = tool.config.as_deref();
        let own = config.map_or(0, |_| tool.args.len());
        let run = typed::in_its_shell(typed, spec, args.get(own..)?, tool.folder, config)?;
        Some((spec.args.clone(), Some(run)))
    }

    pub(super) fn start_again(&self, session: &str, going_on: bool, size: TermSize) -> Response {
        let known = SessionId::parse(session).ok();
        let Some((info, mut spec)) = known.as_ref().and_then(|id| self.started(id)) else {
            return Response::NotFound;
        };
        // Its process, not what is written down about it: that follows a moment later.
        let process = self.registry.process(&info.id);
        if process.is_some_and(|p| p.status() == ProcessStatus::Running) {
            return refusal("still_running");
        }
        let nothing = refusal("nothing_to_continue");
        let mut run = None;
        if going_on {
            let Some((args, typed)) = self.going_on(&info, &spec) else {
                return nothing;
            };
            spec.args = args;
            run = typed;
        } else {
            // Without a new name the tool would refuse the one it had.
            let Ok(random) = RandomIds.hex128() else {
                return nothing;
            };
            let program = spec.program.as_deref();
            let templates = Templates::load(Some(&self.paths.agents_dir()));
            spec.args = templates.without_task(program, &afresh(program, &spec.args, &random));
        }
        let on = self.history_bar.is_on();
        spec.args = weavr_adapter::from_a_list(spec.program.as_deref(), &spec.args, on);
        let by = info.started_by.as_ref();
        let started = self.start_session_as(Some(info.alias), spec, run.as_ref(), size, by);
        // The new terminal has it now.
        if let Response::Session { session } = &started {
            let new = SessionId::parse(&session.id).ok();
            let moved = new.map_or(Ok(()), |new| self.registry.goes_on_as(&info.id, &new));
            if let Err(e) = moved.and_then(|()| self.registry.forget(&info.id)) {
                tracing::warn!(error = %e, "what was started again could not be forgotten");
            }
        }
        started
    }

    /// Whether a session that stopped with the service goes on without being asked, and if so
    /// whether that takes up a conversation: only what is certain (`adapter-13`, G-2 to G-4).
    fn goes_on_by_itself(&self, id: &SessionId) -> Option<bool> {
        let (info, spec) = self.registry.remembered(id)?;
        if !self.whole_view(&info).left {
            return None;
        }
        if let Some(tool) = self.ended_tool(&info, &spec) {
            return (self.goes_on(&info, &tool)? == Continues::Yes).then_some(true);
        }
        let shell = weavr_adapter::is_plain_shell(spec.program.as_deref(), &spec.args);
        // A tool was in it, and nobody can say how to get back to that.
        (shell && self.registry.open_tool(id).is_none()).then_some(false)
    }

    /// One at a time looks at a workspace and lets it go on, so two that ask at once start
    /// nothing twice (G-7). Holds what could not go on where nobody looks.
    pub(super) fn going(&self) -> MutexGuard<'_, HashSet<SessionId>> {
        self.going.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lets a stored workspace go on that nobody looks at. Only what ran last does, each is tried
    /// once, and nothing else about the workspace changes (`adapter-13`, G-11 to G-13).
    pub(super) fn go_on_unseen(
        &self,
        path: &Path,
        away: Option<Vec<String>>,
        size: TermSize,
    ) -> Response {
        let mut tried = self.going();
        let Ok(Some(mut layout)) = self.registry.layout_of(path) else {
            return Response::NotFound;
        };
        let went_on = away.map_or_else(Vec::new, |mut away| {
            let others = layout.sessions().into_iter();
            let stay = others.filter(|id| tried.contains(id) || !self.registry.ran_last(id));
            away.extend(stay.map(|id| id.to_string()));
            self.go_on_in(path, &mut layout, &away, size)
        });
        let refused = went_on.iter().filter(|w| w.refused.is_some());
        tried.extend(refused.filter_map(|w| SessionId::parse(&w.old).ok()));
        Response::Workspace {
            path: path.to_owned(),
            revision: weavr_session::revision(&layout),
            sessions: self.sessions_in(&layout, true),
            layout: Box::new(layout),
            went_on,
        }
    }

    /// Starts what stopped with the service again in the panes of `layout`, except `away`, and
    /// stores the layout. Whoever calls it holds [`Self::going`].
    pub(super) fn go_on_in(
        &self,
        path: &Path,
        layout: &mut Layout,
        away: &[String],
        size: TermSize,
    ) -> Vec<WentOn> {
        let mut done = Vec::new();
        for id in layout.sessions() {
            if away.iter().any(|a| a == id.as_str()) {
                continue;
            }
            let Some(conversation) = self.goes_on_by_itself(&id) else {
                continue;
            };
            let alias = self.registry.remembered(&id);
            let alias = alias.map_or(String::new(), |(info, _)| info.alias.to_string());
            let (new, refused) = match self.start_again(id.as_str(), conversation, size) {
                Response::Session { session } => (Some(session.id), None),
                Response::Error { code } => (None, Some(code)),
                _ => (None, Some("start_failed".to_owned())),
            };
            done.push(WentOn {
                old: id.to_string(),
                alias,
                new,
                refused,
            });
        }
        let new: Vec<(SessionId, SessionId)> = done
            .iter()
            .filter_map(|w| {
                let old = SessionId::parse(&w.old).ok()?;
                Some((old, SessionId::parse(w.new.as_deref()?).ok()?))
            })
            .collect();
        if !new.is_empty() {
            match self.registry.replace_in_layout(path, &new) {
                Ok(stored) => *layout = stored.unwrap_or_else(|| layout.clone()),
                Err(e) => tracing::warn!(error = %e, "the panes of what went on were not stored"),
            }
        }
        done
    }
}
