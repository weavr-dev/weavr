//! Agents in sessions (`adapter-1`): the core commands behind `weavr agents`, `weavr ask` and
//! the MCP tools. Surfaces carry no rules; they all come here (WR-ARC-02).

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use weavr_adapter::{Answer, AskError, Feature, Provider, Question, Stage, Support};
use weavr_session::SessionState;

use crate::ipc::{Connection, Request, Response, SessionView};

/// A Claude Code conversation written to within this time counts as busy.
const BUSY_WINDOW: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentState {
    Busy,
    /// Waiting for its owner: a permission or confirmation prompt on its screen.
    Blocked,
    Idle,
    Unknown,
}

impl From<Stage> for AgentState {
    fn from(stage: Stage) -> AgentState {
        match stage {
            Stage::Waiting => AgentState::Blocked,
            Stage::Idle => AgentState::Idle,
            Stage::Thinking | Stage::Tool | Stage::Working => AgentState::Busy,
        }
    }
}

/// An agent found in a running session.
#[derive(Debug, Clone)]
pub struct Agent {
    pub session: SessionView,
    pub provider: Provider,
    /// The provider conversation that belongs to the session, when it can be told.
    pub conversation: Option<String>,
    /// Several conversations of this provider in the same folder and none named: which one
    /// belongs to the session cannot be told (AC-1).
    pub ambiguous: bool,
    pub state: AgentState,
    /// This process runs inside the agent's session.
    pub current: bool,
}

/// `--json` and MCP form of an agent. Field names are a contract.
#[derive(Debug, Serialize)]
pub struct AgentJson {
    pub session_id: String,
    pub alias: String,
    /// What the session is for, in its owner's words (`session-5`).
    pub description: Option<String>,
    pub workspace: String,
    pub provider: Provider,
    pub conversation: Option<String>,
    pub state: AgentState,
    /// The session this list was asked for from (`adapter-3` K-7).
    pub current: bool,
}

impl From<&Agent> for AgentJson {
    fn from(a: &Agent) -> AgentJson {
        AgentJson {
            session_id: a.session.id.clone(),
            alias: a.session.alias.clone(),
            description: a.session.description.clone(),
            workspace: a.session.workspace.to_string_lossy().into_owned(),
            provider: a.provider,
            conversation: a.conversation.clone(),
            state: a.state,
            current: a.current,
        }
    }
}

/// `--json` and MCP form of an answer.
#[derive(Debug, Serialize)]
pub struct AnswerJson {
    pub session_id: String,
    pub alias: String,
    pub provider: Provider,
    pub answer: String,
    pub source: weavr_adapter::AnswerSource,
    pub conversation: Option<String>,
}

/// Why a core command did not give its result. Surfaces turn these into their own messages
/// and codes; the reason codes are the same everywhere (AC-6).
#[derive(Debug)]
pub enum CoreError {
    NotFound,
    Ambiguous(Vec<SessionView>),
    NoAgent(Box<SessionView>),
    /// The caller answers a question itself now.
    Answering,
    Refused {
        code: &'static str,
        agent: Box<Agent>,
    },
    Failed {
        code: &'static str,
        detail: String,
        agent: Box<Agent>,
    },
    Unexpected(String),
}

impl CoreError {
    /// The stable reason code (`not_found`, `no_agent`, `read_only_unverified`, …).
    pub fn code(&self) -> &'static str {
        match self {
            CoreError::NotFound => "not_found",
            CoreError::Ambiguous(_) => "ambiguous",
            CoreError::NoAgent(_) => "no_agent",
            CoreError::Answering => "answering_question",
            CoreError::Refused { code, .. } | CoreError::Failed { code, .. } => code,
            CoreError::Unexpected(_) => "unexpected",
        }
    }
}

async fn call(conn: &mut Connection, request: Request) -> Result<Response, CoreError> {
    conn.call(request)
        .await
        .map_err(|e| CoreError::Unexpected(e.to_string()))
}

/// The person's own folder; `WEAVR_USER_HOME` names another, so that tests leave it alone.
pub(crate) fn home() -> Option<PathBuf> {
    if let Some(other) = std::env::var_os("WEAVR_USER_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(other));
    }
    directories::BaseDirs::new().map(|d| d.home_dir().to_path_buf())
}

/// Whether `provider`'s program is on the PATH.
pub(crate) fn installed(provider: Provider) -> bool {
    let endings: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat"]
    } else {
        &[""]
    };
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|dir| {
            endings
                .iter()
                .any(|end| dir.join(format!("{}{end}", provider.program())).is_file())
        })
    })
}

fn modified_within(path: &Path, window: Duration) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age < window)
}

/// Agents running in this computer's sessions (`weavr agents`, MCP `list_agents`).
pub async fn list(conn: &mut Connection) -> Result<Vec<Agent>, CoreError> {
    let Response::Sessions { sessions } = call(conn, Request::ListSessions).await? else {
        return Err(CoreError::Unexpected(
            "unexpected reply to ListSessions".into(),
        ));
    };
    let table = tokio::task::spawn_blocking(weavr_adapter::process_table)
        .await
        .map_err(|e| CoreError::Unexpected(e.to_string()))?
        .map_err(|e| CoreError::Unexpected(e.to_string()))?;
    let found: Vec<(SessionView, Provider, Option<String>)> = sessions
        .into_iter()
        .filter(|s| s.state == SessionState::Running)
        .filter_map(|s| {
            let (provider, process) = weavr_adapter::find_agent(&table, s.pid?)?;
            let named = weavr_adapter::conversation_from_args(&process.command_line);
            Some((s, provider, named))
        })
        .collect();
    let home = home();
    let agents = found
        .iter()
        .map(|(session, provider, named)| {
            let key = weavr_session::workspace_key(&session.workspace);
            let siblings = found
                .iter()
                .filter(|(s, p, n)| {
                    p == provider
                        && n.is_none()
                        && weavr_session::workspace_key(&s.workspace) == key
                })
                .count();
            let mut conversation = named.clone();
            let mut ambiguous = false;
            if conversation.is_none() && *provider == Provider::ClaudeCode {
                if siblings > 1 {
                    ambiguous = true;
                } else if let Some(home) = &home {
                    conversation = weavr_adapter::claude_conversation(home, &session.workspace);
                }
            }
            let state = match (&conversation, &home, provider) {
                (Some(id), Some(home), Provider::ClaudeCode) => {
                    let file = weavr_adapter::claude_project_dir(home, &session.workspace)
                        .join(format!("{id}.jsonl"));
                    if modified_within(&file, BUSY_WINDOW) {
                        AgentState::Busy
                    } else {
                        AgentState::Idle
                    }
                }
                _ => AgentState::Unknown,
            };
            let own = session.pid.is_some_and(|pid| {
                crate::grants::descends_from(&table, std::process::id(), &[pid])
            });
            Agent {
                current: own,
                session: session.clone(),
                provider: *provider,
                conversation,
                ambiguous,
                state,
            }
        })
        .collect::<Vec<Agent>>();
    // The screen says more than a file's time: working, waiting for the owner, or idle.
    let mut agents = agents;
    let reply = call(conn, Request::AgentStages).await;
    if let Ok(Response::Json { value }) = reply
        && let Some(seen) = value.as_array()
    {
        for agent in &mut agents {
            let stage = seen
                .iter()
                .find(|s| s["session_id"] == agent.session.id)
                .and_then(|s| serde_json::from_value::<Stage>(s["stage"].clone()).ok());
            if let Some(stage) = stage {
                agent.state = stage.into();
            }
        }
    }
    Ok(agents)
}

/// Finds one running session by alias or id, without asking (for MCP).
pub async fn resolve(conn: &mut Connection, target: &str) -> Result<SessionView, CoreError> {
    match call(
        conn,
        Request::Resolve {
            target: target.to_owned(),
        },
    )
    .await?
    {
        Response::Session { session } => Ok(*session),
        Response::NotFound => Err(CoreError::NotFound),
        Response::Ambiguous { candidates } => Err(CoreError::Ambiguous(candidates)),
        other => Err(CoreError::Unexpected(format!("{other:?}"))),
    }
}

/// The agent in `session`.
pub async fn agent_in(conn: &mut Connection, session: &SessionView) -> Result<Agent, CoreError> {
    list(conn)
        .await?
        .into_iter()
        .find(|a| a.session.id == session.id)
        .ok_or_else(|| CoreError::NoAgent(Box::new(session.clone())))
}

/// The feature table of the agent in `session` (`weavr agents features`).
pub fn features(provider: Provider) -> Vec<(Feature, Support)> {
    Feature::ALL
        .iter()
        .map(|f| (*f, weavr_adapter::support(provider, *f)))
        .collect()
}

/// Whether this process may put a question to another session: not from a run or a session that
/// answers one itself (`adapter-3` K-8). Asked before every question, here or to a teammate.
pub async fn may_ask(conn: &mut Connection) -> Result<(), CoreError> {
    if std::env::var_os(weavr_adapter::ANSWERING_ENV).is_some() {
        return Err(CoreError::Answering);
    }
    match call(conn, Request::MayAsk).await? {
        Response::Error { code } if code == "answering_question" => Err(CoreError::Answering),
        // Also from a service that is older than this question.
        _ => Ok(()),
    }
}

/// Asks the agent in `session` read-only (`weavr ask`, MCP `ask_agent`).
pub async fn ask(
    conn: &mut Connection,
    session: &SessionView,
    question: &str,
    from: &str,
    timeout: Duration,
    progress: impl Fn(Stage) + Send + 'static,
) -> Result<(Agent, Answer), CoreError> {
    let agent = agent_in(conn, session).await?;
    if let Err(refusal) = weavr_adapter::can_answer(agent.provider) {
        return Err(CoreError::Refused {
            code: refusal.code,
            agent: Box::new(agent),
        });
    }
    if agent.ambiguous {
        return Err(CoreError::Refused {
            code: "conversation_ambiguous",
            agent: Box::new(agent),
        });
    }
    let provider = agent.provider;
    let cwd = agent.session.workspace.clone();
    let conversation = agent.conversation.clone();
    let (question, from) = (question.to_owned(), from.to_owned());
    let result = tokio::task::spawn_blocking(move || {
        let question = Question {
            provider,
            cwd: &cwd,
            conversation: conversation.as_deref(),
            text: &question,
            from: &from,
            timeout,
        };
        weavr_adapter::ask(&question, progress)
    })
    .await
    .map_err(|e| CoreError::Unexpected(e.to_string()))?;
    match result {
        Ok(answer) => Ok((agent, answer)),
        Err(AskError::Refused(refusal)) => Err(CoreError::Refused {
            code: refusal.code,
            agent: Box::new(agent),
        }),
        Err(AskError::Failed { code, detail }) => Err(CoreError::Failed {
            code,
            detail,
            agent: Box::new(agent),
        }),
    }
}
