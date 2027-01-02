//! How much of the accounts of the agents is used (`adapter-16`). What the tools say is kept in
//! memory and goes only to the person's own surfaces (U-7): no log names a value.

use std::collections::BTreeMap;
use std::io::Read;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use weavr_adapter::{NoUsage, TELLS_BY_ITSELF, settings_folder};
use weavr_client::StatePaths;
use weavr_session::CommandSpec;
use weavr_types::{Provider, UsageLimit};

use super::{DaemonHandler, nothing};
use crate::ipc::{Caller, Request, Response, ToolUsage, UsageLook, refusal};

/// U-2, AC-2: a tool that has not answered by then is ended.
const TOOL_LIMIT: Duration = Duration::from_secs(20);

/// Two windows that ask at once, or one that is pressed again and again, start no program twice.
const STILL_NEW: Duration = Duration::from_secs(30);

/// So long a number stands against a lower one. Then nobody says it any longer, and the account
/// may have got more.
const STANDS_MS: i64 = 60 * 60 * 1000;
/// Two that renew within this renew at once.
const AT_ONCE_MS: i64 = 60 * 1000;

#[derive(Default)]
pub(super) struct Usage {
    /// By the tool's stable name.
    said: Mutex<BTreeMap<String, Told>>,
    /// Held while the tools are asked.
    asking: Mutex<()>,
}

struct Told {
    /// For people: of the tool, or of the entry with another account.
    name: String,
    asked: Instant,
    limits: Vec<UsageLimit>,
    read_at_ms: Option<i64>,
    trouble: Option<NoUsage>,
}

type Answer = Result<Vec<UsageLimit>, NoUsage>;

/// Whose limits they are. A tool can run with more than one account (`adapter-20`, E-17).
pub(super) struct Account {
    /// The stable name of the tool, or the id of an entry.
    pub id: String,
    pub name: String,
}

impl Account {
    /// The one that the tool uses by itself.
    fn first(provider: Provider) -> Account {
        Account {
            id: provider.id().to_owned(),
            name: provider.name().to_owned(),
        }
    }
}

/// Claude Code is not asked: it tells its status line.
fn tells_by_itself(tool: &str) -> bool {
    tool == TELLS_BY_ITSELF.id()
}

impl Usage {
    fn said(&self) -> MutexGuard<'_, BTreeMap<String, Told>> {
        self.said.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The same by the tool's stable name, from a chat.
    pub fn tells(&self, tool: &str, account: Option<Account>, limits: Vec<UsageLimit>) {
        if let Some(provider) = Provider::ALL.into_iter().find(|p| p.id() == tool) {
            let account = account.unwrap_or_else(|| Account::first(provider));
            self.told(account, limits, weavr_client::now_ms());
        }
    }

    /// Every terminal tells what its own last answer said, also one that has rested for hours: an
    /// older word does not hide a newer one.
    fn told(&self, of: Account, limits: Vec<UsageLimit>, now_ms: i64) {
        let mut said = self.said();
        let kept = said.get(&of.id);
        if kept.is_some_and(|kept| kept.is_newer_than(&limits, now_ms)) {
            return;
        }
        let told = Told {
            name: of.name,
            asked: Instant::now(),
            limits,
            read_at_ms: Some(now_ms),
            trouble: None,
        };
        said.insert(of.id, told);
    }

    /// `running`: the tools with an agent here, by their stable name and the one for people.
    fn look(
        &self,
        look: UsageLook,
        running: &BTreeMap<String, String>,
        now_ms: i64,
        ask: impl Fn(Provider) -> Answer + Sync,
    ) -> Vec<ToolUsage> {
        // What is known already waits for nobody who asks.
        let _asking = (look != UsageLook::Known)
            .then(|| self.asking.lock().unwrap_or_else(PoisonError::into_inner));
        let said = self.said();
        let wanted = Provider::ALL.into_iter().filter(|p| {
            let new = said
                .get(p.id())
                .is_some_and(|t| t.asked.elapsed() < STILL_NEW);
            let meant = running.contains_key(p.id())
                || (look == UsageLook::Installed && weavr_adapter::is_installed(*p));
            look != UsageLook::Known && weavr_adapter::says_usage(*p) && meant && !new
        });
        let wanted: Vec<Provider> = wanted.collect();
        drop(said);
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
        let mut said = self.said();
        for (provider, answer) in answers {
            let told = said.entry(provider.id().to_owned()).or_insert(Told {
                name: provider.name().to_owned(),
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
        let mut tools: Vec<ToolUsage> = said.iter().map(|(id, told)| told.view(id)).collect();
        let others = running
            .iter()
            .filter(|(id, _)| !said.contains_key(id.as_str()));
        tools.extend(others.map(|(id, name)| ToolUsage {
            tool: id.clone(),
            name: name.clone(),
            says: tells_by_itself(id),
            limits: Vec::new(),
            read_at_ms: None,
            trouble: tells_by_itself(id).then(|| "not_yet".to_owned()),
        }));
        tools.sort_by(|a, b| a.name.cmp(&b.name));
        tools
    }
}

impl Told {
    /// What is used only grows until it is renewed.
    fn is_newer_than(&self, limits: &[UsageLimit], now_ms: i64) -> bool {
        if self.limits.is_empty() {
            return false;
        }
        let stands = self.read_at_ms.is_some_and(|at| now_ms - at < STANDS_MS);
        limits.iter().any(|new| {
            let Some(renews) = new.renews_at_ms else {
                return false;
            };
            let same = |kept: &&UsageLimit| {
                let at = kept.renews_at_ms.unwrap_or(i64::MIN);
                (kept.window_mins, &kept.about) == (new.window_mins, &new.about)
                    && at.abs_diff(renews) < AT_ONCE_MS.unsigned_abs()
            };
            let kept = self.limits.iter().find(same);
            renews <= now_ms || stands && kept.is_some_and(|k| k.used_percent > new.used_percent)
        })
    }

    fn view(&self, id: &str) -> ToolUsage {
        ToolUsage {
            tool: id.to_owned(),
            name: self.name.clone(),
            says: true,
            limits: self.limits.clone(),
            read_at_ms: self.read_at_ms,
            trouble: self.trouble.map(|why| why.code().to_owned()),
        }
    }
}

/// `weavr-core --status-line`: hands on what Claude Code says on the standard input.
pub fn hand_on_limits() {
    let told = std::io::stdin().take(MOST_TOLD);
    let told = serde_json::from_reader::<_, serde_json::Value>(told).ok();
    let Some(limits) = told.and_then(|told| weavr_adapter::limits_told(&told)) else {
        return;
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    let (Ok(runtime), Ok(paths)) = (runtime, StatePaths::resolve()) else {
        return;
    };
    runtime.block_on(async {
        let told = async {
            let mut service = weavr_client::connect(&paths).await?;
            service.call(Request::UsageTold { limits }).await
        };
        // The next one says it again.
        let _ = tokio::time::timeout(Duration::from_secs(5), told).await;
    });
}

/// Far more than Claude Code says.
const MOST_TOLD: u64 = 1 << 20;

/// More limits than this no account has.
const MOST_LIMITS: usize = 16;

impl DaemonHandler {
    /// The arguments of a Claude Code with a status line that tells its limits, unless its person
    /// has one (U-3).
    pub(super) fn telling_limits(&self, spec: &CommandSpec) -> Vec<String> {
        let program = spec.program.as_deref();
        let home = weavr_client::user_home();
        let settings = home.and_then(|home| settings_folder(&home, program, &spec.args));
        let Some(settings) = settings else {
            return spec.args.clone();
        };
        let free = !weavr_adapter::has_status_line(&settings, &spec.cwd);
        // Written each time: without the file Claude Code would not start.
        let file = free.then(|| self.status_line_file()).flatten();
        weavr_adapter::with_status_line(program, &spec.args, file.as_deref())
    }

    fn status_line_file(&self) -> Option<String> {
        let own = std::env::current_exe().ok()?;
        let settings = weavr_adapter::status_line_settings(&own, weavr_client::STATUS_LINE)?;
        let file = self.paths.root.join(weavr_adapter::STATUS_LINE_FILE);
        let is_there = std::fs::read(&file).is_ok_and(|text| text == settings.as_bytes());
        if !is_there && let Err(e) = crate::files::write(&file, settings.as_bytes()) {
            tracing::warn!(kind = ?e.kind(), "the file with the status line could not be written");
            return None;
        }
        file.to_str().map(str::to_owned)
    }

    /// A person needs no such request, and a program outside could only make something up.
    pub(super) fn usage_told(&self, mut limits: Vec<UsageLimit>, caller: &Caller) -> Response {
        let Some(session) = self.session_of(caller) else {
            return refusal("not_in_session");
        };
        limits.truncate(MOST_LIMITS);
        for limit in &mut limits {
            limit.used_percent = limit.used_percent.min(100);
            limit.about = limit
                .about
                .take()
                .map(|about| about.chars().take(80).collect());
        }
        let spec = self.registry.spec(&session);
        let account = spec.and_then(|spec| self.account_of(&spec));
        self.usage.tells(TELLS_BY_ITSELF.id(), account, limits);
        nothing()
    }

    /// The account of what such a line starts, where it is not the tool's first one. Without an
    /// entry for its folder it is named by that: its numbers are never those of another account.
    pub(super) fn account_of(&self, spec: &CommandSpec) -> Option<Account> {
        let program = spec.program.as_deref();
        let (tool, _) = weavr_types::tool_in(program, &spec.args)?;
        let variable = weavr_adapter::choices(Some(tool)).home_variable?;
        let at = weavr_types::behind_env(program?, &spec.args)?;
        let folder = spec.args[..at].iter().rev().find_map(|word| {
            let (name, value) = word.split_once('=')?;
            (name == variable && !value.is_empty()).then_some(value)
        })?;
        let entries = self.entries.now();
        let mut own = entries.own().filter(|one| one.tool == tool.id());
        if let Some(one) = own.find(|one| one.variables.get(variable).is_some_and(|f| f == folder))
        {
            return Some(Account {
                id: one.id.clone(),
                name: one.name.clone(),
            });
        }
        let last = std::path::Path::new(folder).file_name();
        let last = last.unwrap_or_default().to_string_lossy();
        Some(Account {
            id: format!("{}:{folder}", tool.id()),
            name: format!("{} ({last})", tool.name()),
        })
    }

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

    /// U-3: it says it by itself, and nobody who asks another tool holds that up.
    #[test]
    fn what_claude_code_tells_is_kept_and_it_is_never_asked() {
        let (usage, runs) = (Usage::default(), running(&["claude-code"]));
        let never = |_: Provider| panic!("asked");
        let before = usage.look(UsageLook::Running, &runs, 5, never);
        assert!(before[0].says && before[0].trouble.as_deref() == Some("not_yet"));
        usage.told(Account::first(Provider::ClaudeCode), limit(91), 7);
        let _asking = usage.asking.lock().unwrap();
        let after = usage.look(UsageLook::Known, &running(&["codex"]), 9, never);
        let claude = after.iter().find(|t| t.tool == "claude-code").unwrap();
        assert_eq!((&claude.limits, claude.read_at_ms), (&limit(91), Some(7)));
        assert_eq!(claude.trouble, None);
    }

    /// Each Claude Code tells what its own last answer said. One that rests says an old number
    /// whenever its line is drawn anew.
    #[test]
    fn an_older_number_of_another_terminal_does_not_hide_the_newer_one() {
        const HOUR: i64 = 60 * 60 * 1000;
        let limits = |week: u8, ends: i64| {
            vec![UsageLimit {
                window_mins: Some(10_080),
                about: None,
                used_percent: week,
                renews_at_ms: Some(ends),
            }]
        };
        let usage = Usage::default();
        let tell = |limits, now| {
            usage.told(Account::first(TELLS_BY_ITSELF), limits, now);
        };
        let shown = || usage.said()[TELLS_BY_ITSELF.id()].limits[0].used_percent;
        tell(limits(99, 9 * HOUR), HOUR);
        tell(limits(97, 9 * HOUR), HOUR + 5);
        assert_eq!(shown(), 99);
        // A week that is over says nothing about the one that runs.
        tell(limits(100, HOUR / 2), HOUR + 6);
        assert_eq!(shown(), 99);
        // The account got more, and nobody says the old number any longer.
        tell(limits(50, 9 * HOUR), 3 * HOUR);
        assert_eq!(shown(), 50);
        tell(limits(2, 200 * HOUR), 3 * HOUR + 1);
        assert_eq!(shown(), 2);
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
