//! Hears what the agents here publish and keeps a copy of it (`session-19`).

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use weavr_adapter::{Published, Publishes};
use weavr_client::{ArtifactSettings, now_ms};
use weavr_session::{IdSource, RandomIds};
use weavr_types::Provider;

use super::{DaemonHandler, SessionState, refusal};
use crate::artifacts::{Artifacts, From};
use crate::ipc::Response;
use crate::paths::StatePaths;

/// How often the records are read on.
const LOOK: Duration = Duration::from_secs(5);

/// One agent whose record is followed.
struct Followed {
    record: Box<dyn Publishes>,
    tool: String,
    name: String,
    alias: String,
}

pub(super) struct Publishing(Mutex<Artifacts>);

impl Publishing {
    pub fn load(paths: &StatePaths) -> Publishing {
        Publishing(Mutex::new(Artifacts::load(paths)))
    }

    fn kept(&self) -> MutexGuard<'_, Artifacts> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn list(&self) -> Response {
        let hears = |p: &Provider| weavr_adapter::publishes(p.id()).is_some();
        let tools = Provider::ALL.into_iter().filter(hears);
        let mut kept = self.kept();
        kept.look(now_ms());
        Response::Artifacts {
            settings: kept.settings().clone(),
            items: kept.views(),
            gone: kept.gone(),
            tools: tools.map(|p| (p.id().into(), p.name().into())).collect(),
        }
    }

    pub fn set(&self, settings: ArtifactSettings) -> Response {
        let set = self.kept().set(settings, now_ms());
        self.after(set.map(|()| true))
    }

    pub fn pin(&self, id: &str, on: bool) -> Response {
        let pinned = self.kept().pin(id, on);
        self.after(pinned)
    }

    pub fn delete(&self, id: Option<&str>) -> Response {
        let deleted = self.kept().delete(id);
        self.after(deleted.map(|found| found || id.is_none()))
    }

    fn after(&self, done: std::io::Result<bool>) -> Response {
        match done {
            Ok(true) => self.list(),
            Ok(false) => refusal("artifact_not_found"),
            Err(e) => {
                tracing::warn!(kind = ?e.kind(), "the list of artifacts could not be saved");
                refusal("artifacts_not_saved")
            }
        }
    }

    fn add(&self, published: Published, agent: &Followed) {
        let Ok(id) = RandomIds.hex128() else {
            return;
        };
        let from = From {
            tool: &agent.tool,
            name: &agent.name,
            alias: &agent.alias,
            at_ms: now_ms(),
        };
        if let Err(e) = self.kept().add(id, published, &from) {
            tracing::warn!(kind = ?e.kind(), "the list of artifacts could not be saved");
        }
    }
}

impl DaemonHandler {
    /// K-1.
    pub(super) fn keep_what_is_published(&self) {
        let me = self.me.clone();
        self.runtime.spawn(async move {
            let mut agents = HashMap::new();
            loop {
                tokio::time::sleep(LOOK).await;
                let Some(h) = me.upgrade() else { return };
                let turn = tokio::task::spawn_blocking(move || {
                    h.hear_what_is_published(&mut agents);
                    agents
                });
                agents = turn.await.unwrap_or_default();
            }
        });
    }

    fn hear_what_is_published(&self, agents: &mut HashMap<u32, Followed>) {
        let sessions = self.registry.list();
        let any = sessions.iter().any(|s| s.state == SessionState::Running);
        let seen = match any {
            // What cannot be looked at now is not gone.
            true => match self.agents_seen() {
                Ok(seen) => seen,
                Err(_) => return,
            },
            false => Vec::new(),
        };
        for agent in &seen {
            if let Some(known) = agents.get_mut(&agent.pid) {
                known.alias.clone_from(&agent.session.alias);
            } else if let Some(record) = weavr_adapter::publishes(&agent.agent) {
                let known = Followed {
                    record,
                    tool: agent.agent.clone(),
                    name: agent.name.clone(),
                    alias: agent.session.alias.clone(),
                };
                agents.insert(agent.pid, known);
            }
        }
        let home = weavr_client::user_home().unwrap_or_default();
        // One that is gone is heard a last time.
        agents.retain(|pid, agent| {
            for published in agent.record.read(&home, *pid) {
                self.artifacts.add(published, agent);
            }
            seen.iter().any(|a| a.pid == *pid)
        });
    }
}
