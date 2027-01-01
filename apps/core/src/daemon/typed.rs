//! AI tools in the sessions as the processes tell them, also those that a person typed in a shell:
//! which one runs, where, and which conversation it has open. After the service or the computer
//! stopped, such a tool goes on in its shell.

use std::path::PathBuf;

use weavr_adapter::in_shell;
use weavr_session::{CommandSpec, OpenTool, SessionInfo};
use weavr_types::{Provider, SessionState};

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
            let mut here = seen.iter().filter(|a| a.session.id == info.id.as_str());
            let tool = here.find_map(known).and_then(|(provider, pid, kept)| {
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
            self.registry.saw_tool(&info.id, tool, last);
        }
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
