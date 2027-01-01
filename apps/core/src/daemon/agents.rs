//! The owner's requests about the agents in this computer's sessions (`adapter-1`).

use std::time::Duration;

use weavr_adapter::{Input, Templates};

use super::DaemonHandler;
use crate::ipc::{AgentAnswer, AgentView, Asker, Caller, FeatureView, Request, Response, refusal};
use crate::own_agents;

/// So long all tools together may take to say their versions (`adapter-19` V-1).
const VERSION_LIMIT: Duration = Duration::from_secs(5);

/// What the asked agent is told about who asks; not shown to people.
fn described(asker: Asker) -> &'static str {
    match asker {
        Asker::Owner => "the owner of this computer, from the command line",
        Asker::Agent => "another AI agent on this computer, through Weavr's MCP tools",
    }
}

impl DaemonHandler {
    pub(super) fn agents_request(&self, request: Request, caller: &Caller) -> Response {
        let reply = match request {
            Request::Agents => self
                .agents(caller)
                .map(|agents| Response::Agents { agents }),
            Request::AgentFeatures { target } => self.agent_in(&target, caller).map(|agent| {
                let support = weavr_adapter::support_here(agent.provider);
                let features = weavr_adapter::Feature::ALL.map(|feature| FeatureView {
                    feature,
                    support: support(feature),
                });
                Response::AgentFeatures {
                    agent: Box::new(agent),
                    features: features.into(),
                }
            }),
            Request::AskAgent {
                target,
                question,
                asker,
                timeout_secs,
            } => self.agent_in(&target, caller).map(|agent| {
                let timeout = Duration::from_secs(timeout_secs);
                match own_agents::ask(&agent, &question, described(asker), timeout, |_| {}) {
                    Ok(answer) => Response::Answered(Box::new(AgentAnswer {
                        agent,
                        text: answer.text,
                        source: answer.source,
                        conversation: answer.conversation,
                    })),
                    Err(e) => Response::AgentRefused {
                        code: e.code.into(),
                        detail: e.detail,
                        agent: Box::new(agent),
                    },
                }
            }),
            Request::AgentTools => Ok(self.agent_tools()),
            Request::AgentExplain { target } => self.explained(&target),
            Request::AgentTemplate { tool } => self.template(&tool),
            _ => Err(refusal("unsupported_request")),
        };
        reply.unwrap_or_else(|refused| refused)
    }

    /// The list as surfaces show it: what each agent does and runs in the background, from the
    /// same place as the interface has it (WR-ARC-02).
    fn agents(&self, caller: &Caller) -> Result<Vec<AgentView>, Response> {
        let mut agents = self.found(caller)?;
        if let Ok(seen) = self.agents_seen() {
            let stages = self.told_to(caller, self.staged(seen));
            let of = |id: &str| stages.iter().find(|s| s.session_id == id);
            own_agents::with_stages(&mut agents, |id| of(id).map(|s| s.stage));
            for agent in &mut agents {
                agent.background = of(&agent.session.id).and_then(|s| s.background.clone());
            }
        }
        Ok(agents)
    }

    fn found(&self, caller: &Caller) -> Result<Vec<AgentView>, Response> {
        let mut found = own_agents::list(&self.registry, caller.pid()).map_err(|e| {
            tracing::warn!(error = %e, "the processes could not be read");
            refusal("processes_unreadable")
        })?;
        // Only for this computer's own surfaces: a teammate's question finds none in this slice.
        found.extend(self.chats_as_agents());
        Ok(found)
    }

    /// The agent a question is for. Its screen is enough here: a question does not wait until the
    /// records of what runs in the background are read.
    fn agent_in(&self, target: &str, caller: &Caller) -> Result<AgentView, Response> {
        let id = self.target(target)?.id.to_string();
        let mut agents = self.found(caller)?;
        if let Ok(seen) = self.agents_seen() {
            own_agents::with_stages(&mut agents, |id| {
                let found = seen.iter().find(|s| s.session.id == id);
                found.map(|s| s.stage)
            });
        }
        let found = agents.into_iter().find(|a| a.session.id == id);
        found.ok_or_else(|| refusal("no_agent"))
    }

    /// Which rule of which template says what the agent in a session does (`adapter-7`). Nothing
    /// that stands on the screen is in it (WR-SEC-07).
    fn explained(&self, target: &str) -> Result<Response, Response> {
        let info = self.target(target)?;
        let process = self.registry.process(&info.id).ok_or(Response::NotFound)?;
        let unreadable = |_| refusal("processes_unreadable");
        let table = crate::platform::processes().map_err(unreadable)?;
        let templates = Templates::load(Some(&self.paths.agents_dir()));
        // Those below the session's own program, for whoever writes a template for one of them.
        let programs = std::cell::RefCell::new(Vec::new());
        let known = |p: &weavr_adapter::ProcInfo| {
            programs.borrow_mut().push(p.name.clone());
            templates.of_process(p, crate::platform::command_line)
        };
        let pid = process.pid().ok_or(Response::NotFound)?;
        let found = weavr_adapter::find_program(&table, pid, known);
        let mut value = serde_json::json!({
            "session_id": info.id.as_str(), "alias": info.alias.as_str(),
            "says": process.own_word().map(|w| w.said), "tool": null, "programs": programs.into_inner(),
            "broken": templates.broken.iter()
                .map(|b| serde_json::json!({"file": b.file, "reason": b.reason}))
                .collect::<Vec<_>>(),
        });
        if let Some((template, _)) = found {
            let screen = process.screen_rows().join("\n");
            let read = template.reading(&screen);
            let (before, after) = process.cursor_line();
            let after = after.iter().map(|(t, s)| (t.as_str(), s.as_str()));
            value["tool"] = template.id.clone().into();
            value["name"] = template.name.clone().into();
            value["template"] = serde_json::json!(template.file);
            value["stage"] = serde_json::json!(read.stage);
            value["rule"] = read.rule.map_or(
                serde_json::Value::Null,
                |rule| serde_json::json!({"number": rule.number, "words": rule.words}),
            );
            value["input"] = match template.input_row(&before, after) {
                Input::Empty => "empty",
                Input::Typed => "typed",
                Input::Unseen => "unseen",
            }
            .into();
            value["background"] =
                serde_json::json!(template.background(&screen).map(|b| b.children));
        }
        Ok(Response::Json { value })
    }

    fn template(&self, tool: &str) -> Result<Response, Response> {
        let known = Templates::load(None);
        let found = known.by_id(tool).or_else(|| known.of_program(tool));
        let text = found.and_then(|t| weavr_adapter::built_in(&t.id).map(|text| (&t.id, text)));
        let (id, text) = text.ok_or_else(|| refusal("unknown_tool"))?;
        let file = self.paths.agents_dir().join(format!("{id}.json"));
        let value = serde_json::json!({"tool": id, "text": text, "file": file});
        Ok(Response::Json { value })
    }

    /// `adapter-19` V-1.
    pub(super) fn tool_versions(&self) -> Response {
        let known = Templates::load(Some(&self.paths.agents_dir()));
        let tools = weavr_adapter::versions(&known, VERSION_LIMIT).into_iter();
        let tools = tools.map(|tool| weavr_client::ToolVersion {
            tool: tool.id,
            name: tool.name,
            version: tool.version,
            update: tool.update,
        });
        Response::ToolVersions {
            tools: tools.collect(),
        }
    }

    fn agent_tools(&self) -> Response {
        let known = Templates::load(Some(&self.paths.agents_dir()));
        let tools = weavr_adapter::Provider::ALL;
        let added = known.list.into_iter();
        let added = added.filter(|t| !tools.iter().any(|p| p.id() == t.id));
        let added: Vec<_> = added.collect();
        let there = added.iter().filter(|t| t.starts() && t.is_installed());
        let others = there.map(|t| weavr_client::OtherTool {
            id: t.id.clone(),
            name: t.name.clone(),
            program: t.programs.first().cloned().unwrap_or_default(),
        });
        let others = others.collect();
        let by_template = added.iter().filter(|t| t.starts()).map(|t| t.id.clone());
        let adapted = tools.iter().map(|p| p.id().to_owned());
        let starting = adapted.chain(by_template).collect();
        Response::AgentTools {
            answering: tools
                .into_iter()
                .filter(|p| weavr_adapter::can_answer(*p).is_ok())
                .collect(),
            added: added.into_iter().map(|t| t.name).collect(),
            broken: known.broken.into_iter().map(|b| b.file).collect(),
            starting,
            others,
        }
    }
}
