//! `weavr mcp`: the narrow Weavr tools offered to local agents over MCP (stdio, JSON-RPC 2.0,
//! one message per line). Every tool calls the same core command as the CLI and refuses for
//! the same reasons with the same words (adapter-1 §4, AC-6, WR-ARC-02).

use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::agents::{self, AgentJson, AnswerJson};
use crate::commands::{Outcome, core_failure, unexpected};
use crate::ipc::Connection;
use crate::messages::Messages;

/// The MCP revision this server speaks when the client does not say.
const PROTOCOL_VERSION: &str = "2025-06-18";
/// How long `ask_agent` waits for the agent's answer.
const ASK_TIMEOUT: Duration = Duration::from_secs(300);
/// What the provider is told about who asks (for its context, not shown to people).
const ASKED_FROM_MCP: &str = "another AI agent on this computer, through Weavr's MCP tools";

/// Tool descriptions are read by agents, not people, so they are not in the catalog.
fn tools() -> Value {
    let target = json!({"type": "string", "description": "The session's alias or id."});
    json!([
        {
            "name": "list_agents",
            "description": "List the AI agents running in Weavr sessions on this computer.",
            "inputSchema": {"type": "object", "properties": {}}
        },
        {
            "name": "get_agent_status",
            "description": "Which agent runs in a session and whether it is busy.",
            "inputSchema": {"type": "object", "properties": {"target": target}, "required": ["target"]}
        },
        {
            "name": "ask_agent",
            "description": "Ask the agent in another Weavr session a question. It answers read-only: it changes no file and runs no command.",
            "inputSchema": {
                "type": "object",
                "properties": {"target": target, "question": {"type": "string"}},
                "required": ["target", "question"]
            }
        }
    ])
}

fn reply(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn error(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// A tool result: the JSON both as text and as structured content.
fn tool_result(content: Value, is_error: bool) -> Value {
    json!({
        "content": [{"type": "text", "text": content.to_string()}],
        "structuredContent": content,
        "isError": is_error
    })
}

fn refusal(m: &Messages, target: &str, e: agents::CoreError) -> Value {
    let code = e.code();
    let message = core_failure(m, target, e).message;
    tool_result(json!({"error": code, "message": message}), true)
}

async fn call_tool(conn: &mut Connection, m: &Messages, name: &str, args: &Value) -> Option<Value> {
    let target = args
        .get("target")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    Some(match name {
        "list_agents" => match agents::list(conn).await {
            Ok(found) => {
                let items: Vec<AgentJson> = found.iter().map(AgentJson::from).collect();
                tool_result(json!({"agents": items}), false)
            }
            Err(e) => refusal(m, "", e),
        },
        "get_agent_status" => {
            let found = match agents::resolve(conn, &target).await {
                Ok(session) => agents::agent_in(conn, &session).await,
                Err(e) => Err(e),
            };
            match found {
                Ok(agent) => tool_result(json!(AgentJson::from(&agent)), false),
                Err(e) => refusal(m, &target, e),
            }
        }
        "ask_agent" => {
            let question = args
                .get("question")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let asked = match agents::resolve(conn, &target).await {
                Ok(session) => {
                    agents::ask(conn, &session, question, ASKED_FROM_MCP, ASK_TIMEOUT).await
                }
                Err(e) => Err(e),
            };
            match asked {
                Ok((agent, answer)) => tool_result(
                    json!(AnswerJson {
                        session_id: agent.session.id.clone(),
                        alias: agent.session.alias.clone(),
                        provider: agent.provider,
                        answer: answer.text,
                        source: answer.source,
                        conversation: answer.conversation,
                    }),
                    false,
                ),
                Err(e) => refusal(m, &target, e),
            }
        }
        _ => return None,
    })
}

async fn handle(conn: &mut Connection, m: &Messages, message: &Value) -> Option<Value> {
    let id = message.get("id")?.clone();
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let method = message
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or_default();
    Some(match method {
        "initialize" => {
            let version = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or(PROTOCOL_VERSION);
            reply(
                &id,
                json!({
                    "protocolVersion": version,
                    "capabilities": {"tools": {"listChanged": false}},
                    "serverInfo": {"name": "weavr", "version": env!("CARGO_PKG_VERSION")}
                }),
            )
        }
        "ping" => reply(&id, json!({})),
        "tools/list" => reply(&id, json!({"tools": tools()})),
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            match call_tool(conn, m, name, &args).await {
                Some(result) => reply(&id, result),
                None => error(&id, -32602, &format!("unknown tool: {name}")),
            }
        }
        _ => error(&id, -32601, &format!("unknown method: {method}")),
    })
}

/// Serves MCP on standard input and output until the client closes it.
pub(crate) async fn serve(mut conn: Connection, m: &Messages) -> Outcome {
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut out = tokio::io::stdout();
    while let Some(line) = lines.next_line().await.map_err(|e| unexpected(m, e))? {
        if line.trim().is_empty() {
            continue;
        }
        let answer = match serde_json::from_str::<Value>(&line) {
            // Notifications (no id) get no reply.
            Ok(message) => handle(&mut conn, m, &message).await,
            Err(_) => Some(error(&Value::Null, -32700, "parse error")),
        };
        if let Some(answer) = answer {
            out.write_all(format!("{answer}\n").as_bytes())
                .await
                .map_err(|e| unexpected(m, e))?;
            out.flush().await.map_err(|e| unexpected(m, e))?;
        }
    }
    Ok(())
}
