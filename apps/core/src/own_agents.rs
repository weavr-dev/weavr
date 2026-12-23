//! The agents in this computer's own sessions (`adapter-1`): which there are, and asking one
//! read-only. The owner's surfaces come here through [`crate::ipc::Request`], and so does a
//! teammate's accepted question that gets a run of its own.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use weavr_adapter::{Answer, AskError, Provider, Question, Stage, conversations};
use weavr_client::user_home;
use weavr_session::{SessionRegistry, SessionState, workspace_key};
use weavr_types::AgentState;

use crate::ipc::{AgentView, SessionView};

/// A conversation written to within this time counts as busy.
const BUSY_WINDOW: Duration = Duration::from_secs(10);

/// Whether the agent's conversation was written to just now.
fn state_from_record(home: Option<&PathBuf>, agent: &AgentView) -> AgentState {
    let kept = conversations(agent.provider);
    let (Some(id), Some(home), Some(kept)) = (&agent.conversation, home, kept) else {
        return AgentState::Unknown;
    };
    let written = kept.written(home, &agent.session.workspace, id);
    let age = written.and_then(|t| SystemTime::now().duration_since(t).ok());
    match age.is_some_and(|age| age < BUSY_WINDOW) {
        true => AgentState::Busy,
        false => AgentState::Idle,
    }
}

/// The conversation an agent has open, as it says itself: the one on its command line may
/// have been cleared or changed for another one since.
fn open_now(home: Option<&PathBuf>, provider: Provider, pid: u32) -> Option<String> {
    conversations(provider)?.open(home?, pid)
}

/// The agents in the running sessions; `caller` is the process that asks. The state is a guess
/// from files, which the screen corrects where it can be read ([`with_stages`]).
pub(crate) fn list(
    registry: &SessionRegistry,
    caller: Option<u32>,
) -> std::io::Result<Vec<AgentView>> {
    let table = weavr_adapter::process_table()?;
    let home = user_home();
    let running = registry.list();
    let running = running.iter().filter(|s| s.state == SessionState::Running);
    let mut found: Vec<AgentView> = running
        .filter_map(|info| {
            let pid = registry.process(&info.id)?.pid()?;
            let (provider, process) = weavr_adapter::find_agent(&table, pid)?;
            Some(AgentView {
                session: SessionView {
                    pid: Some(pid),
                    ..crate::ipc::view(info)
                },
                provider,
                conversation: open_now(home.as_ref(), provider, process.pid)
                    .or_else(|| weavr_adapter::conversation_from_args(&process.command_line)),
                ambiguous: false,
                state: AgentState::Unknown,
                current: caller.is_some_and(|c| crate::grants::descends_from(&table, c, &[pid])),
            })
        })
        .collect();
    // Where conversations are kept by folder and none is named, the folder's newest is meant,
    // unless several agents share the folder.
    let is_unnamed =
        |a: &AgentView| a.conversation.is_none() && conversations(a.provider).is_some();
    let unnamed: Vec<String> = found
        .iter()
        .filter(|a| is_unnamed(a))
        .map(|a| workspace_key(&a.session.workspace))
        .collect();
    for agent in &mut found {
        if is_unnamed(agent) {
            let key = workspace_key(&agent.session.workspace);
            agent.ambiguous = unnamed.iter().filter(|k| **k == key).count() > 1;
            if !agent.ambiguous {
                agent.conversation = home.as_ref().and_then(|home| {
                    conversations(agent.provider)?.newest(home, &agent.session.workspace)
                });
            }
        }
        agent.state = state_from_record(home.as_ref(), agent);
    }
    Ok(found)
}

/// The screen says more than a file's time: working, waiting for the owner, or idle.
pub(crate) fn with_stages(agents: &mut [AgentView], stage_of: impl Fn(&str) -> Option<Stage>) {
    for agent in agents {
        if let Some(stage) = stage_of(&agent.session.id) {
            agent.state = stage.into();
        }
    }
}

/// Why an agent gave no answer.
pub(crate) struct NotAnswered {
    /// The stable reason code.
    pub code: &'static str,
    pub detail: String,
}

impl NotAnswered {
    /// For the owner of the agent: the code, and what the tool said itself without its links,
    /// which can name an account.
    pub(crate) fn reason(&self) -> String {
        let words = self.detail.split_whitespace();
        let words: Vec<&str> = words.filter(|w| !w.contains("://")).collect();
        let words: String = words.join(" ").chars().take(160).collect();
        match self.code {
            "provider_error" if !words.is_empty() => format!("{}: {words}", self.code),
            code => code.to_owned(),
        }
    }

    fn refused(code: &'static str) -> NotAnswered {
        NotAnswered {
            code,
            detail: String::new(),
        }
    }
}

/// Asks `agent` read-only and waits for the answer. `from` tells it who asks.
pub(crate) fn ask(
    agent: &AgentView,
    question: &str,
    from: &str,
    timeout: Duration,
    progress: impl Fn(Stage) + Send + 'static,
) -> Result<Answer, NotAnswered> {
    if let Err(refusal) = weavr_adapter::can_answer(agent.provider) {
        return Err(NotAnswered::refused(refusal.code));
    }
    if agent.ambiguous {
        return Err(NotAnswered::refused("conversation_ambiguous"));
    }
    let question = Question {
        provider: agent.provider,
        cwd: &agent.session.workspace,
        conversation: agent.conversation.as_deref(),
        text: question,
        from,
        timeout,
        since_ms: Some(agent.session.started_at_ms),
    };
    // What the run starts is a program's doing, never a person's (OQ-19).
    let marked = crate::platform::mark_session_process;
    weavr_adapter::ask(&question, marked, progress).map_err(|e| match e {
        AskError::Refused(refusal) => NotAnswered::refused(refusal.code),
        AskError::Failed { code, detail } => NotAnswered { code, detail },
    })
}
