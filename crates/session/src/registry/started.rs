//! What was started in the sessions that ended, for as long as a terminal can show them, and the
//! conversations that AI tools had in them.

use std::path::{Path, PathBuf};

use super::{SessionError, SessionRegistry, lock};
use crate::store::Had;
use crate::{
    CommandSpec, Provider, SessionId, SessionInfo, SessionState, StoreError, workspace_key,
};

/// So many sessions are looked through for the conversations of a folder.
const MOST_SESSIONS: u32 = 1000;
/// A tool that was not seen for so long has been left.
const GONE_AFTER_MS: i64 = 5_000;

/// An AI tool in a session, also one that the person typed in a shell. Nothing of its command
/// line is in here but the background session that it shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenTool {
    pub provider: Provider,
    /// The conversation it has open, if it says that.
    pub conversation: Option<String>,
    /// The folder it runs in, if it says that: a shell may have gone elsewhere.
    pub folder: Option<PathBuf>,
    /// The folder of its own for its records, when the person's shell named one for it alone.
    pub config: Option<PathBuf>,
    /// The background session of which it is only a view (`attach <id>`).
    pub job: Option<String>,
}

/// What is known about the conversations of a session and of the others.
#[derive(Debug, Default)]
pub struct Conversations {
    /// The one its tool was last seen with.
    pub last: Option<String>,
    /// Those of the other sessions that ran at some time since this one started.
    pub others: Vec<String>,
    /// Those that are open in another session now.
    pub open: Vec<String>,
}

/// What was started, as it is written down: the program and its arguments as a JSON list, with
/// `null` for the default shell.
pub(super) fn command_text(spec: &CommandSpec) -> String {
    let args = spec.args.iter().map(|arg| Some(arg.as_str()));
    let words: Vec<Option<&str>> = std::iter::once(spec.program.as_deref())
        .chain(args)
        .collect();
    serde_json::to_string(&words).unwrap_or_default()
}

/// The other way around; `None` when it was forgotten.
fn read_command(text: &str, cwd: PathBuf) -> Option<CommandSpec> {
    let mut words = serde_json::from_str::<Vec<Option<String>>>(text)
        .ok()?
        .into_iter();
    Some(CommandSpec {
        program: words.next()?,
        args: words.collect::<Option<_>>()?,
        cwd,
    })
}

/// The one its tool was last seen with.
fn last_seen(had: &Had) -> Option<&String> {
    let last = had.names.last().filter(|(_, seen)| seen.is_some());
    last.map(|(name, _)| name)
}

impl SessionRegistry {
    /// A session that ended, in this instance or an earlier one, and what was started in it;
    /// not one that its owner ended, or that no terminal can show any more.
    pub fn remembered(&self, id: &SessionId) -> Option<(SessionInfo, CommandSpec)> {
        let (info, command) = self.inner.store.started(id).ok()??;
        // A session of this instance is known better here: what it was called, how it ended.
        let info = self.find(id).unwrap_or(info);
        let spec = read_command(&command, info.workspace.clone())?;
        let ended = info.state != SessionState::Running;
        ended.then_some((info, spec))
    }

    /// Whether a session is of the time just before this instance, and not left from longer ago.
    /// An instance in which nothing was started does not count.
    pub fn ran_last(&self, id: &SessionId) -> bool {
        let last = self.inner.store.ran_last(id, &self.inner.instance);
        last.unwrap_or(false)
    }

    /// Forgets what was started in a session: nobody starts it again.
    pub fn forget(&self, id: &SessionId) -> Result<(), SessionError> {
        if let Some((_, command)) = self.inner.store.started(id)? {
            let name = self.name_in(&command);
            self.inner.store.forget_commands(&[(id.clone(), name)])?;
        }
        Ok(())
    }

    /// The same for all that ended and that no terminal can show any more: no layout has them,
    /// and they did not end unseen just now.
    pub(super) fn forget_unseen(&self) -> Result<(), StoreError> {
        let store = &self.inner.store;
        let mut ended = store.ended_commands()?;
        let unplaced = self.unplaced();
        ended.retain(|(id, _)| !unplaced.contains(id));
        if ended.is_empty() {
            return Ok(());
        }
        let layouts = store.layouts()?;
        ended.retain(|(id, _)| !layouts.iter().any(|l| l.has(id)));
        if ended.is_empty() {
            return Ok(());
        }
        let named = ended.into_iter().map(|(id, command)| {
            let name = self.name_in(&command);
            (id, name)
        });
        store.forget_commands(&named.collect::<Vec<_>>())
    }

    /// The conversation that a command line names.
    fn name_in(&self, command: &str) -> Option<String> {
        (self.named)(&read_command(command, PathBuf::new())?)
    }

    /// The sessions of the folder of `path`, the newest first.
    fn had_in(&self, path: &Path) -> Vec<Had> {
        let key = workspace_key(path);
        let mut had = self.inner.store.had(MOST_SESSIONS).unwrap_or_default();
        had.retain(|h| workspace_key(&h.folder) == key);
        had
    }

    fn names(&self, had: &Had) -> Vec<String> {
        let seen = had.names.iter().map(|(name, _)| name.clone());
        seen.chain(self.name_in(&had.command)).collect()
    }

    /// The names of the conversations that sessions had in the folder of `path`.
    pub fn used_names(&self, path: &Path) -> Vec<String> {
        let had = self.had_in(path);
        had.iter().flat_map(|h| self.names(h)).collect()
    }

    /// The conversations of a session and of the others, in whatever folder: a shell may have
    /// gone to another one.
    pub fn conversations(&self, id: &SessionId) -> Conversations {
        let had = self.inner.store.had(MOST_SESSIONS).unwrap_or_default();
        let Some(own) = had.iter().find(|h| h.id == *id) else {
            return Conversations::default();
        };
        let mut found = Conversations {
            last: last_seen(own).cloned(),
            ..Conversations::default()
        };
        for other in had.iter().filter(|h| h.id != *id) {
            let runs = self.pid(&other.id).is_some();
            // One that was lost has no end: it ran until its service was gone.
            let since = match other.ended_at_ms {
                Some(ended) => ended >= own.started_at_ms,
                None => other.instance == own.instance || other.started_at_ms >= own.started_at_ms,
            };
            if runs {
                let now = other.open.clone();
                found
                    .open
                    .extend(now.or_else(|| self.name_in(&other.command)));
            }
            if runs || since {
                found.others.extend(self.names(other));
            }
        }
        found
    }

    /// Notes which AI tool runs in a running session now. That there is none any more counts
    /// after a while, or at once when `sure`: when the computer shuts down, a tool may end a
    /// moment before its session, and several windows may look in that moment. The same holds,
    /// also when `sure`, for a tool that is still there and says no longer which conversation it
    /// has: that is how one looks that is ending (`adapter-13` L-4).
    pub fn saw_tool(&self, id: &SessionId, tool: Option<OpenTool>, sure: bool) {
        let mut sessions = lock(&self.inner.sessions);
        let Some(entry) = sessions.iter_mut().find(|e| &e.info.id == id) else {
            return;
        };
        if entry.info.state != SessionState::Running {
            return;
        }
        let now = self.inner.clock.now_ms();
        let silent = tool.as_ref().is_some_and(|new| {
            let had = entry.tool.as_ref();
            new.conversation.is_none()
                && new.job.is_none()
                && had.is_some_and(|h| h.provider == new.provider && h.conversation.is_some())
        });
        if entry.tool == tool {
            entry.missed_since = None;
        } else if (silent || (tool.is_none() && !sure))
            && now - *entry.missed_since.get_or_insert(now) < GONE_AFTER_MS
        {
            // It may be back, or the session may end too.
        } else {
            if self.inner.store.saw_tool(id, tool.as_ref(), now).is_ok() {
                entry.tool = tool;
                entry.missed_since = None;
            }
        }
    }

    /// The AI tool that ran in a session when it ended.
    pub fn open_tool(&self, id: &SessionId) -> Option<OpenTool> {
        self.inner.store.open_tool(id).ok()?
    }
}
