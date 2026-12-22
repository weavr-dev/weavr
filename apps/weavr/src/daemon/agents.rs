//! The owner's requests about the agents in this computer's sessions (`adapter-1`).

use std::time::Duration;

use super::DaemonHandler;
use crate::ipc::{AgentAnswer, AgentView, Asker, Caller, FeatureView, Request, Response};
use crate::own_agents;

/// What the asked agent is told about who asks; not shown to people.
fn described(asker: Asker) -> &'static str {
    match asker {
        Asker::Owner => "the owner of this computer, from the command line",
        Asker::Agent => "another AI agent on this computer, through Weavr's MCP tools",
    }
}

fn error(code: &str) -> Response {
    Response::Error { code: code.into() }
}

impl DaemonHandler {
    pub(super) fn agents_request(&self, request: Request, caller: &Caller) -> Response {
        let reply = match request {
            Request::Agents => self
                .agents(caller)
                .map(|agents| Response::Agents { agents }),
            Request::AgentFeatures { target } => self.agent_in(&target, caller).map(|agent| {
                let features = weavr_adapter::Feature::ALL.map(|feature| FeatureView {
                    feature,
                    support: weavr_adapter::support(agent.provider, feature),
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
            _ => Err(error("unsupported_request")),
        };
        reply.unwrap_or_else(|refused| refused)
    }

    fn agents(&self, caller: &Caller) -> Result<Vec<AgentView>, Response> {
        let mut agents = own_agents::list(&self.registry, caller.pid()).map_err(|e| {
            tracing::warn!(error = %e, "the processes could not be read");
            error("processes_unreadable")
        })?;
        if let Ok(seen) = self.agents_seen() {
            own_agents::with_stages(&mut agents, |id| {
                seen.iter().find(|s| s.session.id == id)?.stage
            });
        }
        Ok(agents)
    }

    fn agent_in(&self, target: &str, caller: &Caller) -> Result<AgentView, Response> {
        let id = self.target(target)?.id.to_string();
        let agents = self.agents(caller)?;
        let found = agents.into_iter().find(|a| a.session.id == id);
        found.ok_or_else(|| error("no_agent"))
    }

    fn agent_tools(&self) -> Response {
        let known = weavr_adapter::Templates::load(Some(&self.paths.agents_dir()));
        let tools = weavr_adapter::Provider::ALL;
        let added = known.list.into_iter();
        let added = added.filter(|t| !tools.iter().any(|p| p.id() == t.id));
        Response::AgentTools {
            answering: tools
                .into_iter()
                .filter(|p| weavr_adapter::can_answer(*p).is_ok())
                .collect(),
            added: added.map(|t| t.name).collect(),
            broken: known.broken,
        }
    }
}
