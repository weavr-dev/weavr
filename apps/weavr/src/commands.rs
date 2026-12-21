//! Command dispatch, prompts and exit codes (`30` CLI rules 4–6).

use std::io::{BufRead, IsTerminal, Write};
use std::process::ExitCode;

use weavr_session::SessionState;

use crate::agents::{self, AgentJson, AnswerJson, CoreError};
use crate::client;
use crate::ipc::{self, ConnectError, Connection, Request, Response, SessionView};
use crate::messages::Messages;
use crate::output::{SessionJson, iso8601_utc, sessions_table};
use crate::paths::StatePaths;
use crate::{AgentsAction, Cli, Command, DaemonAction, SessionAction, WorkspaceAction};

/// Exit codes (`30` CLI rule 4).
const EXIT_UNEXPECTED: u8 = 1;
pub(crate) const EXIT_USAGE: u8 = 2;
const EXIT_REFUSED: u8 = 3;
const EXIT_UNREACHABLE: u8 = 4;
const EXIT_TIMED_OUT: u8 = 5;

/// How long `daemon stop` waits for the service process to end.
const STOP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

/// Size given to sessions started from the command line, until a view attaches.
const DEFAULT_SIZE: (u16, u16) = (120, 30);

pub(crate) struct Failure {
    pub(crate) code: u8,
    pub(crate) message: String,
}

pub(crate) fn failure(code: u8, message: String) -> Failure {
    Failure { code, message }
}

pub(crate) type Outcome = Result<(), Failure>;

/// Runs one command. `program` is the `weavr` executable started as the local service when
/// none runs; callers other than `main` must pass the real binary, never a test runner.
pub fn run(cli: Cli, program: &std::path::Path) -> ExitCode {
    let messages = Messages::load();
    if let Command::Daemon {
        action: DaemonAction::Run,
    } = cli.command
    {
        return match StatePaths::resolve()
            .map_err(anyhow::Error::from)
            .and_then(|paths| crate::daemon::run(&paths))
        {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::from(EXIT_UNEXPECTED),
        };
    }
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!(
                "{}",
                messages.fmt("error.unexpected", &[("detail", &e.to_string())])
            );
            return ExitCode::from(EXIT_UNEXPECTED);
        }
    };
    match runtime.block_on(execute(cli.command, &messages, program)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(f) => {
            eprintln!("{}", f.message);
            ExitCode::from(f.code)
        }
    }
}

pub(crate) fn interactive() -> bool {
    std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
}

fn ask(prompt: &str) -> Option<String> {
    eprint!("{prompt}");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).ok()?;
    Some(line.trim().to_owned())
}

fn confirmed(prompt: &str) -> bool {
    ask(prompt).is_some_and(|a| matches!(a.to_lowercase().as_str(), "y" | "yes" | "e" | "evet"))
}

pub(crate) fn unexpected(m: &Messages, detail: impl std::fmt::Display) -> Failure {
    failure(
        EXIT_UNEXPECTED,
        m.fmt("error.unexpected", &[("detail", &detail.to_string())]),
    )
}

fn connect_failure(m: &Messages, paths: &StatePaths, e: ConnectError) -> Failure {
    match e {
        ConnectError::Incompatible { daemon_version } => failure(
            EXIT_UNEXPECTED,
            m.fmt("error.incompatible", &[("version", &daemon_version)]),
        ),
        _ => failure(
            EXIT_UNREACHABLE,
            m.fmt(
                "error.daemon_unreachable",
                &[("log", &paths.log.display().to_string())],
            ),
        ),
    }
}

async fn call(conn: &mut Connection, m: &Messages, request: Request) -> Result<Response, Failure> {
    conn.call(request).await.map_err(|e| unexpected(m, e))
}

fn print_lost_notice(conn: &Connection, m: &Messages) {
    if !conn.lost.is_empty() {
        let aliases: Vec<&str> = conn.lost.iter().map(|s| s.alias.as_str()).collect();
        eprintln!(
            "{}",
            m.fmt("notice.lost", &[("aliases", &aliases.join(", "))])
        );
    }
}

async fn execute(command: Command, m: &Messages, program: &std::path::Path) -> Outcome {
    let paths = StatePaths::resolve().map_err(|e| unexpected(m, e))?;
    if let Command::Daemon {
        action: DaemonAction::Stop { yes },
    } = command
    {
        return daemon_stop(&paths, m, yes).await;
    }
    let mut conn = client::connect_or_start(&paths, program)
        .await
        .map_err(|e| connect_failure(m, &paths, e))?;
    print_lost_notice(&conn, m);
    match command {
        Command::Sessions { json } => list(&mut conn, m, json).await,
        Command::Session {
            action:
                SessionAction::Start {
                    name,
                    cwd,
                    json,
                    command,
                },
        } => start(&mut conn, m, name, cwd, json, command).await,
        Command::Session {
            action: SessionAction::Terminate { target, yes },
        } => terminate(&mut conn, m, &target, yes).await,
        Command::Session {
            action: SessionAction::Attach { target },
        } => crate::attach::run(conn, m, &target).await,
        Command::Session {
            action: SessionAction::Rename { target, alias },
        } => rename(&mut conn, m, &target, &alias).await,
        Command::Workspace {
            action: WorkspaceAction::Open { path },
        } => crate::tui::run(conn, &paths, m, path).await,
        Command::Workspace {
            action: WorkspaceAction::List { json },
        } => workspace_list(&mut conn, m, json).await,
        Command::Agents { action: None, json } => agents_list(&mut conn, m, json).await,
        Command::Agents {
            action: Some(AgentsAction::Features { target, json }),
            ..
        } => agents_features(&mut conn, m, &target, json).await,
        Command::Ask {
            target,
            question,
            json,
            timeout,
        } => ask_agent(&mut conn, m, &target, &question, json, timeout).await,
        Command::Mcp => crate::mcp::serve(conn, m).await,
        Command::Daemon { .. } => Ok(()),
    }
}

/// A core command's refusal or failure as this surface says it (AC-6: same reason codes).
pub(crate) fn core_failure(m: &Messages, target: &str, e: CoreError) -> Failure {
    match e {
        CoreError::NotFound => failure(
            EXIT_UNREACHABLE,
            m.fmt("error.not_found", &[("target", target)]),
        ),
        CoreError::Ambiguous(_) => {
            failure(EXIT_USAGE, m.fmt("error.ambiguous", &[("target", target)]))
        }
        CoreError::NoAgent(session) => failure(
            EXIT_UNREACHABLE,
            m.fmt("error.no_agent", &[("alias", &session.alias)]),
        ),
        CoreError::Refused { code, agent } => failure(
            EXIT_REFUSED,
            m.fmt(
                &format!("error.{code}"),
                &[
                    ("provider", agent.provider.name()),
                    ("alias", &agent.session.alias),
                    ("workspace", &agent.session.workspace.display().to_string()),
                ],
            ),
        ),
        CoreError::Failed {
            code,
            detail,
            agent,
        } => {
            let exit = match code {
                "timed_out" => EXIT_TIMED_OUT,
                "not_installed" => EXIT_UNREACHABLE,
                _ => EXIT_UNEXPECTED,
            };
            let seconds = detail.trim_end_matches('s').to_owned();
            failure(
                exit,
                m.fmt(
                    &format!("error.{code}"),
                    &[
                        ("provider", agent.provider.name()),
                        ("program", agent.provider.program()),
                        ("seconds", &seconds),
                        ("detail", &detail),
                    ],
                ),
            )
        }
        CoreError::Unexpected(detail) => unexpected(m, detail),
    }
}

async fn agents_list(conn: &mut Connection, m: &Messages, json: bool) -> Outcome {
    let found = agents::list(conn)
        .await
        .map_err(|e| core_failure(m, "", e))?;
    if json {
        let items: Vec<AgentJson> = found.iter().map(AgentJson::from).collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&items).map_err(|e| unexpected(m, e))?
        );
        return Ok(());
    }
    if found.is_empty() {
        println!("{}", m.get("agents.none"));
        return Ok(());
    }
    println!("{}", m.get("agents.header"));
    for a in &found {
        let state = match a.state {
            agents::AgentState::Busy => "busy",
            agents::AgentState::Idle => "idle",
            agents::AgentState::Unknown => "unknown",
        };
        println!(
            "{}\t{}\t{}\t{}\t{}",
            a.session.alias,
            a.provider.name(),
            m.get(&format!("agents.state.{state}")),
            a.conversation.as_deref().unwrap_or("-"),
            a.session.workspace.display()
        );
    }
    Ok(())
}

async fn agents_features(conn: &mut Connection, m: &Messages, target: &str, json: bool) -> Outcome {
    let session = resolve_target(conn, m, target).await?;
    let agent = agents::agent_in(conn, &session)
        .await
        .map_err(|e| core_failure(m, target, e))?;
    let table = agents::features(agent.provider);
    if json {
        let mut object = serde_json::Map::new();
        object.insert("provider".into(), serde_json::json!(agent.provider));
        for (feature, support) in &table {
            object.insert(
                serde_json::to_value(feature)
                    .ok()
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_default(),
                serde_json::json!(support),
            );
        }
        println!(
            "{}",
            serde_json::to_string_pretty(&object).map_err(|e| unexpected(m, e))?
        );
        return Ok(());
    }
    println!(
        "{}",
        m.fmt(
            "agents.features_title",
            &[
                ("provider", agent.provider.name()),
                ("alias", &agent.session.alias)
            ]
        )
    );
    for (feature, support) in table {
        let feature = serde_json::to_value(feature)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        let support = serde_json::to_value(support)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        println!(
            "  {}: {}",
            m.get(&format!("feature.{feature}")),
            m.get(&format!("support.{support}"))
        );
    }
    Ok(())
}

/// What the provider is told about who asks (for its context, not shown to people).
const ASKED_FROM_CLI: &str = "the owner of this computer, from the command line";

async fn ask_agent(
    conn: &mut Connection,
    m: &Messages,
    target: &str,
    question: &str,
    json: bool,
    timeout: u64,
) -> Outcome {
    let session = resolve_target(conn, m, target).await?;
    let (agent, answer) = agents::ask(
        conn,
        &session,
        question,
        ASKED_FROM_CLI,
        std::time::Duration::from_secs(timeout),
    )
    .await
    .map_err(|e| core_failure(m, target, e))?;
    if json {
        let out = AnswerJson {
            session_id: agent.session.id.clone(),
            alias: agent.session.alias.clone(),
            provider: agent.provider,
            answer: answer.text,
            source: answer.source,
            conversation: answer.conversation,
        };
        println!(
            "{}",
            serde_json::to_string_pretty(&out).map_err(|e| unexpected(m, e))?
        );
        return Ok(());
    }
    println!("{}", answer.text);
    let source = match answer.source {
        weavr_adapter::AnswerSource::LiveSession => "ask.source.live_session",
        weavr_adapter::AnswerSource::SeparateCall => "ask.source.separate_call",
    };
    eprintln!("{}", m.get(source));
    Ok(())
}

fn print_json(value: &impl serde::Serialize, m: &Messages) -> Outcome {
    let text = serde_json::to_string_pretty(value).map_err(|e| unexpected(m, e))?;
    println!("{text}");
    Ok(())
}

async fn list(conn: &mut Connection, m: &Messages, json: bool) -> Outcome {
    let Response::Sessions { sessions } = call(conn, m, Request::ListSessions).await? else {
        return Err(unexpected(m, "unexpected reply"));
    };
    if json {
        return print_json(
            &sessions.iter().map(SessionJson::from).collect::<Vec<_>>(),
            m,
        );
    }
    println!("{}", sessions_table(&sessions, m));
    Ok(())
}

async fn start(
    conn: &mut Connection,
    m: &Messages,
    name: Option<String>,
    cwd: Option<std::path::PathBuf>,
    json: bool,
    command: Vec<String>,
) -> Outcome {
    let cwd = match cwd {
        Some(dir) => std::path::absolute(dir),
        None => std::env::current_dir(),
    }
    .map_err(|e| unexpected(m, e))?;
    let mut words = command.into_iter();
    let program = words.next();
    let request = Request::StartSession {
        alias: name.clone(),
        program,
        args: words.collect(),
        cwd,
        cols: DEFAULT_SIZE.0,
        rows: DEFAULT_SIZE.1,
    };
    match call(conn, m, request).await? {
        Response::Session { session } if json => print_json(&SessionJson::from(&session), m),
        Response::Session { session } => {
            println!(
                "{}",
                m.fmt(
                    "session.started",
                    &[("alias", &session.alias), ("id", &session.id)]
                )
            );
            Ok(())
        }
        Response::Error { code } if code == "invalid_alias" => Err(failure(
            EXIT_USAGE,
            m.fmt(
                "error.invalid_alias",
                &[("alias", name.as_deref().unwrap_or_default())],
            ),
        )),
        Response::Error { code } => Err(failure(
            EXIT_UNEXPECTED,
            m.fmt("error.start_failed", &[("detail", &code)]),
        )),
        other => Err(unexpected(m, format!("{other:?}"))),
    }
}

/// Finds one running session; asks which one when several match (K-7).
pub(crate) async fn resolve_target(
    conn: &mut Connection,
    m: &Messages,
    target: &str,
) -> Result<SessionView, Failure> {
    match call(
        conn,
        m,
        Request::Resolve {
            target: target.to_owned(),
        },
    )
    .await?
    {
        Response::Session { session } => Ok(session),
        Response::NotFound => Err(failure(
            EXIT_UNREACHABLE,
            m.fmt("error.not_found", &[("target", target)]),
        )),
        Response::Ambiguous { candidates } => {
            let lines: Vec<String> = candidates
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    format!(
                        "  {}. {}  {}  {}",
                        i + 1,
                        s.alias,
                        s.id,
                        s.workspace.display()
                    )
                })
                .collect();
            if !interactive() {
                let message = m.fmt("error.ambiguous", &[("target", target)]);
                return Err(failure(
                    EXIT_USAGE,
                    format!("{message}\n{}", lines.join("\n")),
                ));
            }
            eprintln!("{}", lines.join("\n"));
            let count = candidates.len().to_string();
            let answer = ask(&m.fmt("prompt.choose", &[("target", target), ("count", &count)]));
            answer
                .and_then(|a| a.parse::<usize>().ok())
                .and_then(|n| n.checked_sub(1))
                .and_then(|i| candidates.get(i).cloned())
                .ok_or_else(|| failure(EXIT_USAGE, m.get("error.cancelled")))
        }
        other => Err(unexpected(m, format!("{other:?}"))),
    }
}

async fn terminate(conn: &mut Connection, m: &Messages, target: &str, yes: bool) -> Outcome {
    let session = resolve_target(conn, m, target).await?;
    if session.state == SessionState::Running && !yes {
        let args = [("alias", session.alias.as_str())];
        if !interactive() {
            return Err(failure(EXIT_USAGE, m.fmt("error.confirm_terminate", &args)));
        }
        if !confirmed(&m.fmt("prompt.terminate", &args)) {
            return Err(failure(EXIT_USAGE, m.get("error.cancelled")));
        }
    }
    match call(
        conn,
        m,
        Request::Terminate {
            target: session.id.clone(),
        },
    )
    .await?
    {
        Response::Session { session } => {
            println!(
                "{}",
                m.fmt(
                    "session.terminated",
                    &[("alias", &session.alias), ("id", &session.id)]
                )
            );
            Ok(())
        }
        Response::NotFound => Err(failure(
            EXIT_UNREACHABLE,
            m.fmt("error.not_found", &[("target", target)]),
        )),
        _ => Err(failure(EXIT_UNEXPECTED, m.get("error.terminate_failed"))),
    }
}

async fn rename(conn: &mut Connection, m: &Messages, target: &str, alias: &str) -> Outcome {
    let session = resolve_target(conn, m, target).await?;
    match call(
        conn,
        m,
        Request::Rename {
            target: session.id.clone(),
            alias: alias.to_owned(),
        },
    )
    .await?
    {
        Response::Session { session } => {
            println!(
                "{}",
                m.fmt(
                    "session.renamed",
                    &[("id", &session.id), ("alias", &session.alias)]
                )
            );
            Ok(())
        }
        Response::Error { code } if code == "invalid_alias" => Err(failure(
            EXIT_USAGE,
            m.fmt("error.invalid_alias", &[("alias", alias)]),
        )),
        Response::NotFound => Err(failure(
            EXIT_UNREACHABLE,
            m.fmt("error.not_found", &[("target", target)]),
        )),
        other => Err(unexpected(m, format!("{other:?}"))),
    }
}

/// K-12: stops the service; never starts one just to stop it.
async fn daemon_stop(paths: &StatePaths, m: &Messages, yes: bool) -> Outcome {
    let running = match ipc::connect(paths).await {
        Ok(mut conn) => match call(&mut conn, m, Request::ListSessions).await? {
            Response::Sessions { sessions } => Some(
                sessions
                    .iter()
                    .filter(|s| s.state == SessionState::Running)
                    .count(),
            ),
            other => return Err(unexpected(m, format!("{other:?}"))),
        },
        Err(ConnectError::NotRunning) => {
            println!("{}", m.get("daemon.not_running"));
            return Ok(());
        }
        // Another version cannot list its sessions to us, but it can still be stopped.
        Err(ConnectError::Incompatible { .. }) => None,
        Err(e) => return Err(connect_failure(m, paths, e)),
    };
    if running != Some(0) && !yes {
        let (prompt, refusal, count) = match running {
            Some(count) => (
                "prompt.daemon_stop",
                "error.confirm_daemon_stop",
                count.to_string(),
            ),
            None => (
                "prompt.daemon_stop_other_version",
                "error.confirm_daemon_stop_other_version",
                String::new(),
            ),
        };
        let args = [("count", count.as_str())];
        if !interactive() {
            return Err(failure(EXIT_USAGE, m.fmt(refusal, &args)));
        }
        if !confirmed(&m.fmt(prompt, &args)) {
            return Err(failure(EXIT_USAGE, m.get("error.cancelled")));
        }
    }
    ipc::shutdown(paths).await.map_err(|e| unexpected(m, e))?;
    if !paths.wait_until_stopped(STOP_TIMEOUT) {
        return Err(unexpected(m, "the local service did not stop"));
    }
    println!("{}", m.get("daemon.stopped"));
    Ok(())
}

async fn workspace_list(conn: &mut Connection, m: &Messages, json: bool) -> Outcome {
    let Response::Workspaces { workspaces } = call(conn, m, Request::ListWorkspaces).await? else {
        return Err(unexpected(m, "unexpected reply"));
    };
    if json {
        let rows: Vec<serde_json::Value> = workspaces
            .iter()
            .map(|w| {
                serde_json::json!({
                    "path": w.path.to_string_lossy(),
                    "tabs": w.tabs,
                    "sessions_running": w.sessions_running,
                    "updated_at": iso8601_utc(w.updated_at_ms),
                })
            })
            .collect();
        return print_json(&rows, m);
    }
    if workspaces.is_empty() {
        println!("{}", m.get("workspaces.empty"));
        return Ok(());
    }
    println!("{}", m.get("workspaces.header"));
    for w in &workspaces {
        println!(
            "{}\t{}\t{}\t{}",
            w.path.display(),
            w.tabs,
            w.sessions_running,
            iso8601_utc(w.updated_at_ms)
        );
    }
    Ok(())
}
