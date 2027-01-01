//! AI tools in the sessions as the processes tell them, also those that a person typed in a shell:
//! which one runs, where, and which conversation it has open. After the service or the computer
//! stopped, such a tool goes on in its shell.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::PoisonError;

use weavr_adapter::{AtRest, Stage, in_shell, named_conversation, open_at_rest};
use weavr_session::{CommandSpec, OpenTool, SessionInfo};
use weavr_types::{Provider, SessionId, SessionState};

use super::chat::typed;
use super::{DaemonHandler, SeenAgent};

/// How Windows ends what still runs when the computer shuts down or its person logs off.
const ENDED_BY_WINDOWS: [u32; 2] = [0xC000_013A, 0x4001_0004];

/// The shell of `spec` that runs `tool` with `args` in `folder` first.
pub(super) fn in_its_shell(
    tool: Provider,
    spec: &CommandSpec,
    args: &[String],
    folder: PathBuf,
) -> Option<CommandSpec> {
    let (program, args) = in_shell(tool, spec.program.as_deref(), &spec.args, args)?;
    Some(CommandSpec {
        program: Some(program),
        args,
        cwd: folder,
    })
}

/// What was compared last, for each session.
pub(super) type Compared = HashMap<SessionId, Met>;

/// An agent whose records were compared with its screen.
pub(super) struct Met {
    pid: u32,
    /// The screen of the last look, and whether that was compared.
    rows: u64,
    done: bool,
    conversation: Option<String>,
    /// Where it runs, when it was typed in a shell.
    folder: Option<PathBuf>,
}

impl Met {
    fn new(pid: u32) -> Met {
        Met {
            pid,
            rows: 0,
            done: false,
            conversation: None,
            folder: None,
        }
    }

    /// Whether it is time to compare: reading the records costs something, so only once for a
    /// screen that stood still since the look before (`adapter-18` R-2), or now when it is the
    /// `last` look.
    fn is_due(&mut self, rows: &[String], rests: bool, last: bool) -> bool {
        let mut hash = DefaultHasher::new();
        rows.hash(&mut hash);
        let now = hash.finish();
        let still = self.rows == now;
        if !still {
            (self.rows, self.done) = (now, false);
        }
        let due = rests && !self.done && (still || last);
        self.done |= due;
        due
    }
}

impl DaemonHandler {
    /// Notes the tools that were just seen, while they can be asked: `/clear` and `/resume` inside
    /// them are told nowhere else. `last`: the sessions end now.
    pub(super) fn note_tools(&self, seen: &[SeenAgent], last: bool) {
        let Some(home) = weavr_client::user_home() else {
            return;
        };
        let sessions = self.registry.list();
        let running = sessions.iter().filter(|s| s.state == SessionState::Running);
        for info in running {
            if let Some(chat) = self.chats.of(info.id.as_str()) {
                self.registry.saw_tool(&info.id, chat.open_tool(), last);
                continue;
            }
            // Only a tool whose conversations are known can take one up again.
            let known = |a: &SeenAgent| {
                let provider = a.provider()?;
                Some((provider, a.pid, weavr_adapter::conversations(provider)?))
            };
            let spec = self.registry.spec(&info.id);
            let line = spec.as_ref().map_or((None, &[][..]), |spec| {
                (spec.program.as_deref(), spec.args.as_slice())
            });
            let here = || seen.iter().filter(|a| a.session.id == info.id.as_str());
            let tool = here().find_map(known).and_then(|(provider, pid, kept)| {
                let said = kept.open_since(&home, line, pid, info.started_at_ms);
                // One that only answers a program is not what the person had open.
                if said.as_ref().is_some_and(|s| !s.interactive) {
                    return None;
                }
                let (conversation, folder) = said.map(|s| (s.conversation, s.folder)).unzip();
                Some(OpenTool {
                    provider,
                    conversation,
                    folder: folder.flatten(),
                })
            });
            let tool = tool.or_else(|| {
                let spec = spec.as_ref()?;
                here().find_map(|a| self.compared_tool(info, spec, a, &home, last))
            });
            self.registry.saw_tool(&info.id, tool, last);
        }
    }

    /// The tool of `agent` with its conversation, for one of which only its screen tells that
    /// (`adapter-18`). `None` while it is not known.
    fn compared_tool(
        &self,
        info: &SessionInfo,
        spec: &CommandSpec,
        agent: &SeenAgent,
        home: &Path,
        last: bool,
    ) -> Option<OpenTool> {
        let provider = agent.provider()?;
        let speaks = weavr_adapter::speaks(provider.id())?;
        let rows = self.registry.process(&info.id)?.screen_rows();
        let mut all = self.compared.lock().unwrap_or_else(PoisonError::into_inner);
        all.retain(|id, _| self.registry.process(id).is_some());
        let met = all
            .entry(info.id.clone())
            .or_insert_with(|| Met::new(agent.pid));
        if met.pid != agent.pid {
            *met = Met::new(agent.pid);
        }
        if met.is_due(&rows, agent.stage == Some(Stage::Idle), last) {
            let typed = typed(spec, Some(provider), agent.pid, info, |_| None).ok()?;
            let line = match &typed {
                Some(typed) => (Some(typed.program.as_str()), typed.args.as_slice()),
                None => (spec.program.as_deref(), spec.args.as_slice()),
            };
            let had = self.registry.conversations(&info.id);
            let named = named_conversation(line.0, line.1);
            let others = [had.others, had.open].concat();
            let look = AtRest {
                folder: typed.as_ref().map_or(&info.workspace, |t| &t.folder),
                rows: &rows,
                started_at_ms: info.started_at_ms,
                kept: met.conversation.as_deref(),
                named: named.as_deref(),
                others: &others,
            };
            met.conversation = open_at_rest(speaks, home, look);
            met.folder = typed.map(|typed| typed.folder);
        }
        Some(OpenTool {
            provider,
            conversation: Some(met.conversation.clone()?),
            folder: met.folder.clone(),
        })
    }

    /// Whether a session of an earlier service ended because that did, or the computer, as far as
    /// its exit code tells: a shell also passes on how the last program in it ended.
    fn ended_with_the_service(&self, info: &SessionInfo) -> bool {
        let by_windows = |code: i32| ENDED_BY_WINDOWS.contains(&code.cast_unsigned());
        self.registry.find(&info.id).is_none() && info.exit_code.is_none_or(by_windows)
    }

    pub(super) fn has_typed_tool(&self, info: &SessionInfo) -> bool {
        let spec = self.registry.remembered(&info.id).map(|(_, spec)| spec);
        spec.is_some_and(|spec| self.typed_tool(info, &spec).is_some())
    }

    /// The tool that ran in the shell of `spec` when that ended with the service. If the person
    /// had left it, or ended the shell, there is none.
    pub(super) fn typed_tool(&self, info: &SessionInfo, spec: &CommandSpec) -> Option<OpenTool> {
        if !self.ended_with_the_service(info) {
            return None;
        }
        let tool = self.registry.open_tool(&info.id)?;
        in_shell(tool.provider, spec.program.as_deref(), &spec.args, &[])?;
        Some(tool)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// R-2.
    #[test]
    fn a_screen_is_compared_once_and_only_when_it_stands_still() {
        let mut met = Met::new(1);
        let rows = |text: &str| vec![text.to_owned()];
        assert!(!met.is_due(&rows("ş"), true, false), "it may still change");
        assert!(!met.is_due(&rows("ş"), false, false), "it works");
        assert!(met.is_due(&rows("ş"), true, false));
        assert!(!met.is_due(&rows("ş"), true, false), "done");
        assert!(!met.is_due(&rows("şi"), true, false));
        assert!(
            met.is_due(&rows("şik"), true, true),
            "there is no other look"
        );
    }
}
