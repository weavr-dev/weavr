//! How much of the accounts of the agents is used (`adapter-16`). What the tools say is kept in
//! memory and goes only to the person's own surfaces (U-7): no log names a value.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use weavr_adapter::NoUsage;
use weavr_types::{Provider, UsageLimit};

use super::DaemonHandler;
use crate::ipc::{Response, ToolUsage, UsageLook};

/// U-2, AC-2: a tool that has not answered by then is ended.
const TOOL_LIMIT: Duration = Duration::from_secs(20);

/// Two windows that ask at once, or one that is pressed again and again, start no program twice.
const STILL_NEW: Duration = Duration::from_secs(30);

#[derive(Default)]
pub(super) struct Usage {
    /// By the tool's stable name. Held while the tools are asked.
    said: Mutex<BTreeMap<&'static str, Told>>,
}

struct Told {
    provider: Provider,
    asked: Instant,
    limits: Vec<UsageLimit>,
    read_at_ms: Option<i64>,
    trouble: Option<NoUsage>,
}

type Answer = Result<Vec<UsageLimit>, NoUsage>;

impl Usage {
    /// `running`: the tools with an agent here, by their stable name and the one for people.
    fn look(
        &self,
        look: UsageLook,
        running: &BTreeMap<String, String>,
        now_ms: i64,
        ask: impl Fn(Provider) -> Answer + Sync,
    ) -> Vec<ToolUsage> {
        let mut said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        let wanted = Provider::ALL.into_iter().filter(|p| {
            let new = said
                .get(p.id())
                .is_some_and(|t| t.asked.elapsed() < STILL_NEW);
            let meant = running.contains_key(p.id())
                || (look == UsageLook::Installed && weavr_adapter::is_installed(*p));
            weavr_adapter::says_usage(*p) && meant && !new
        });
        let wanted: Vec<Provider> = wanted.collect();
        let answers: Vec<(Provider, Answer)> = std::thread::scope(|scope| {
            let ask = &ask;
            let asked: Vec<_> = wanted
                .into_iter()
                .map(|p| (p, scope.spawn(move || ask(p))))
                .collect();
            let answer = |(p, thread): (Provider, std::thread::ScopedJoinHandle<'_, Answer>)| {
                (p, thread.join().unwrap_or(Err(NoUsage::Unreadable)))
            };
            asked.into_iter().map(answer).collect()
        });
        for (provider, answer) in answers {
            let told = said.entry(provider.id()).or_insert(Told {
                provider,
                asked: Instant::now(),
                limits: Vec::new(),
                read_at_ms: None,
                trouble: None,
            });
            told.asked = Instant::now();
            told.trouble = answer.as_ref().err().copied();
            // What it said before stands, with its time, while it says nothing (AC-4).
            if let Ok(limits) = answer {
                (told.limits, told.read_at_ms) = (limits, Some(now_ms));
            }
        }
        let mut tools: Vec<ToolUsage> = said.values().map(Told::view).collect();
        let others = running
            .iter()
            .filter(|(id, _)| !said.contains_key(id.as_str()));
        tools.extend(others.map(|(id, name)| ToolUsage {
            tool: id.clone(),
            name: name.clone(),
            says: false,
            limits: Vec::new(),
            read_at_ms: None,
            trouble: None,
        }));
        tools.sort_by(|a, b| a.name.cmp(&b.name));
        tools
    }
}

impl Told {
    fn view(&self) -> ToolUsage {
        ToolUsage {
            tool: self.provider.id().to_owned(),
            name: self.provider.name().to_owned(),
            says: true,
            limits: self.limits.clone(),
            read_at_ms: self.read_at_ms,
            trouble: self.trouble.map(|why| why.code().to_owned()),
        }
    }
}

impl DaemonHandler {
    pub(super) fn usage(&self, look: UsageLook) -> Response {
        let seen = self.agents_seen().unwrap_or_default();
        let known = seen.into_iter().filter(|agent| agent.known);
        let running = known.map(|agent| (agent.agent, agent.name)).collect();
        let ask = |provider: Provider| {
            // What it starts is a program's doing, never a person's (OQ-19).
            let marked = crate::platform::mark_session_process;
            let answer = weavr_adapter::usage(provider, &self.paths.root, TOOL_LIMIT, marked);
            if let Err(why) = &answer {
                tracing::info!(
                    tool = provider.id(),
                    why = why.code(),
                    "a tool did not say its limits"
                );
            }
            answer
        };
        let tools = self.usage.look(look, &running, weavr_client::now_ms(), ask);
        Response::Usage { tools }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    use super::*;

    fn limit(used_percent: u8) -> Vec<UsageLimit> {
        vec![UsageLimit {
            window_mins: Some(300),
            about: None,
            used_percent,
            renews_at_ms: None,
        }]
    }

    fn running(ids: &[&str]) -> BTreeMap<String, String> {
        ids.iter()
            .map(|id| ((*id).to_owned(), id.to_uppercase()))
            .collect()
    }

    /// U-4, U-5: only what runs is asked, and what cannot say it is named.
    #[test]
    fn only_tools_that_run_here_are_asked() {
        let (usage, asked) = (Usage::default(), AtomicUsize::new(0));
        let ask = |provider: Provider| {
            asked.fetch_add(1, Relaxed);
            assert_eq!(provider, Provider::Codex);
            Ok(limit(86))
        };
        let nothing = usage.look(UsageLook::Running, &running(&[]), 5, ask);
        assert!(nothing.is_empty() && asked.load(Relaxed) == 0);
        let tools = usage.look(UsageLook::Running, &running(&["codex", "copilot"]), 7, ask);
        assert_eq!(tools.len(), 2);
        assert!(!tools[0].says && tools[0].tool == "copilot");
        assert!(tools[1].says && tools[1].read_at_ms == Some(7));
        // Again at once, from another window.
        usage.look(UsageLook::Running, &running(&["codex"]), 8, ask);
        assert_eq!(asked.load(Relaxed), 1);
    }

    /// AC-4: the old value stays with its time.
    #[test]
    fn what_was_said_stands_while_a_tool_says_nothing() {
        let (usage, runs) = (Usage::default(), running(&["codex"]));
        usage.look(UsageLook::Running, &runs, 7, |_| Ok(limit(40)));
        let long_ago = Instant::now().checked_sub(STILL_NEW * 2).unwrap();
        usage.said.lock().unwrap().get_mut("codex").unwrap().asked = long_ago;
        let tools = usage.look(UsageLook::Running, &runs, 9, |_| Err(NoUsage::TimedOut));
        assert_eq!(
            (&tools[0].limits, tools[0].read_at_ms),
            (&limit(40), Some(7))
        );
        assert_eq!(tools[0].trouble.as_deref(), Some("timed_out"));
    }
}
