//! The page of the agents (`adapter-20`): what there is, what a person sets, and starting by it.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use weavr_adapter::{Templates, choices};
use weavr_client::{AgentEntries, AgentEntry, EntryView, ReadCommand};
use weavr_session::{IdSource, RandomIds, TermSize};
use weavr_types::{ChatMode, Provider};

use super::DaemonHandler;
use super::starting::Wanted;
use crate::entries::Entries;
use crate::ipc::{Response, refusal};
use crate::paths::StatePaths;

/// A shell with many settings of its person needs a moment.
const SHELL_LIMIT: Duration = Duration::from_secs(20);

pub(super) struct KeptEntries(Mutex<Entries>);

impl KeptEntries {
    pub fn load(paths: &StatePaths) -> KeptEntries {
        KeptEntries(Mutex::new(Entries::load(paths)))
    }

    pub fn now(&self) -> MutexGuard<'_, Entries> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn provider(tool: &str) -> Option<Provider> {
    Provider::ALL.into_iter().find(|p| p.id() == tool)
}

/// The tools that Weavr can start: their stable names, those for people, and whether they are here.
fn tools(templates: &Templates) -> Vec<(String, String, bool)> {
    let first = Provider::ALL.into_iter().map(|p| {
        let here = weavr_adapter::is_installed(p);
        (p.id().to_owned(), p.name().to_owned(), here)
    });
    let others = templates.list.iter();
    let others = others.filter(|t| t.starts() && provider(&t.id).is_none());
    first
        .chain(others.map(|t| (t.id.clone(), t.name.clone(), t.is_installed())))
        .collect()
}

/// A line for people to read: a word with a space stands in quotes.
fn to_read(program: &str, args: &[String]) -> String {
    let quoted = |word: &str| match word.contains(' ') {
        true => format!("\"{word}\""),
        false => word.to_owned(),
    };
    let words = std::iter::once(program).chain(args.iter().map(String::as_str));
    words.map(quoted).collect::<Vec<_>>().join(" ")
}

impl DaemonHandler {
    fn templates(&self) -> Templates {
        Templates::load(Some(&self.paths.agents_dir()))
    }

    pub(super) fn entries(&self) -> Response {
        let templates = self.templates();
        let kept = self.entries.now();
        let view = |mut entry: AgentEntry, name: &str, own: bool, installed: bool| {
            let tool = provider(&entry.tool);
            let has = choices(tool);
            let may = entry.may.or(kept.may());
            let program = match (tool, templates.by_id(&entry.tool)) {
                (Some(tool), _) => tool.program().to_owned(),
                (None, Some(template)) => template.programs[0].clone(),
                (None, None) => entry.tool.clone(),
            };
            let program = entry.program.clone().unwrap_or(program);
            let model = entry.model.iter().filter(|_| !has.model_apart);
            let mut args: Vec<String> = model
                .flat_map(|model| ["--model".to_owned(), model.clone()])
                .collect();
            args.extend(match tool {
                Some(tool) => {
                    weavr_adapter::options_for(tool, entry.effort.as_deref(), may, &entry.args)
                }
                None => entry.args.clone(),
            });
            if !own {
                name.clone_into(&mut entry.name);
            }
            EntryView {
                all: weavr_adapter::gives_all(&args, &entry.variables),
                own,
                installed: installed || entry.program.is_some(),
                line: to_read(&program, &args),
                efforts: has.efforts.iter().map(|e| (*e).to_owned()).collect(),
                modes: has.modes(),
                models: true,
                chats: tool.is_some_and(|tool| weavr_adapter::speaks(tool.id()).is_some()),
                home_variable: has.home_variable.map(str::to_owned),
                entry,
            }
        };
        let mut entries = Vec::new();
        for (id, name, here) in tools(&templates) {
            entries.push(view(kept.of_tool(&id), &name, false, here));
            let own = kept.own().filter(|one| one.tool == id);
            entries.extend(own.map(|one| view(one.clone(), &name, true, here)));
        }
        Response::AgentEntries {
            all: Box::new(AgentEntries {
                may: kept.may(),
                first: kept.first().map(str::to_owned),
                entries,
            }),
        }
    }

    pub(super) fn set_entry(&self, entry: AgentEntry) -> Response {
        let Ok(id) = RandomIds.hex128() else {
            return refusal("entries_not_saved");
        };
        let tools: Vec<String> = tools(&self.templates())
            .into_iter()
            .map(|(id, ..)| id)
            .collect();
        let set = self.entries.now().set(entry, id, &tools);
        set.map_or_else(refusal, |()| self.entries())
    }

    pub(super) fn remove_entry(&self, id: &str) -> Response {
        let removed = self.entries.now().remove(id);
        removed.map_or_else(refusal, |()| self.entries())
    }

    pub(super) fn set_all_entries(&self, may: Option<ChatMode>, first: Option<String>) -> Response {
        let set = self.entries.now().set_all(may, first);
        set.map_or_else(refusal, |()| self.entries())
    }

    /// The entry that `name` means, and with what it starts. What nobody started `by_hand` gets its
    /// program, its model, its effort and its account, and nothing else that was written for it: a
    /// tool has many ways to say that it may do everything, and gets new ones (E-12).
    pub(super) fn entry_for(&self, name: &str, by_hand: bool) -> AgentEntry {
        let kept = self.entries.now();
        let entry = kept.named(name).cloned();
        let mut entry = entry.unwrap_or_else(|| kept.of_tool(name));
        entry.may = entry.may.or(kept.may()).filter(|_| by_hand);
        if !by_hand {
            let account = choices(provider(&entry.tool)).home_variable;
            entry.args.clear();
            entry
                .variables
                .retain(|name, _| Some(name.as_str()) == account);
        }
        entry
    }

    /// E-15.
    pub(super) fn read_shell_command(&self, name: &str) -> Response {
        if !weavr_adapter::is_command_name(name) {
            return refusal("no_such_shell_command");
        }
        let home = weavr_client::user_home().unwrap_or_else(|| self.paths.root.clone());
        let Some(found) = weavr_adapter::shell_command(name, &home, SHELL_LIMIT) else {
            return refusal("no_such_shell_command");
        };
        Response::ShellCommand {
            command: Box::new(ReadCommand {
                tool: found.tool.map(|tool| tool.id().to_owned()),
                program: found.program,
                args: found.args,
                variables: found.variables,
                keys: found.keys,
                unread: found.unread,
            }),
        }
    }

    /// A person chose it in the app (E-9 to E-12).
    pub(super) fn start_entry(
        &self,
        id: &str,
        alias: Option<String>,
        cwd: std::path::PathBuf,
        size: TermSize,
    ) -> Response {
        let tool = {
            let kept = self.entries.now();
            let own = kept.named(id).map(|one| one.tool.clone());
            own.unwrap_or_else(|| id.to_owned())
        };
        // One that was removed meanwhile is no other agent.
        if tool == id && !tools(&self.templates()).iter().any(|(one, ..)| one == id) {
            return refusal("entry_gone");
        }
        let wanted = Wanted {
            tool: id.to_owned(),
            model: None,
            task: None,
            alias,
            cwd,
        };
        self.start_agent_by(&wanted, size, None, true)
    }
}

#[cfg(all(test, windows))]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Instant;

    use weavr_session::{SessionRegistry, Store, SystemClock};
    use weavr_types::SessionId;

    use super::*;

    const SIZE: TermSize = TermSize { cols: 80, rows: 24 };

    /// The service's own handler, and a file that plays Claude Code: it writes down with which folder
    /// and which words it was started.
    struct Place {
        dir: tempfile::TempDir,
        service: Arc<DaemonHandler>,
    }

    impl Drop for Place {
        fn drop(&mut self) {
            for one in self.service.registry.list() {
                let _ = self.service.registry.terminate(&one.id);
            }
        }
    }

    impl Place {
        fn new() -> Place {
            let dir = tempfile::tempdir().unwrap();
            let paths = StatePaths::at(dir.path());
            paths.ensure_root().unwrap();
            let runtime = tokio::runtime::Handle::current();
            let link = crate::link::Link::start(paths.clone(), runtime.clone());
            let registry = SessionRegistry::new(
                Store::open_in_memory().unwrap(),
                Arc::new(RandomIds),
                Arc::new(SystemClock),
                "test".into(),
            );
            let link = Arc::new(link);
            let service = DaemonHandler::new(&paths, registry, Arc::default(), &link, runtime);
            let place = Place { dir, service };
            let calls = place.calls_file();
            let tool = format!("@echo %CLAUDE_CONFIG_DIR%^|%*>>\"{}\"\r\n", calls.display());
            std::fs::write(place.tool(), tool).unwrap();
            place.guard();
            place
        }

        fn tool(&self) -> PathBuf {
            self.dir.path().join("claude.cmd")
        }

        fn calls_file(&self) -> PathBuf {
            self.dir.path().join("calls.txt")
        }

        /// What the tool was started with, once it was `many` times.
        fn calls(&self, many: usize) -> Vec<String> {
            let ends = Instant::now() + Duration::from_secs(20);
            loop {
                // `cmd` writes in the code page of its console.
                let text = std::fs::read(self.calls_file()).unwrap_or_default();
                let text = String::from_utf8_lossy(&text).into_owned();
                let lines: Vec<String> = text.lines().map(|l| l.trim().to_owned()).collect();
                if lines.len() >= many {
                    assert_eq!(lines.len(), many, "{lines:?}");
                    return lines;
                }
                if Instant::now() >= ends {
                    let shown = |id: &SessionId| {
                        let process = self.service.registry.process(id);
                        (
                            self.service.registry.spec(id),
                            process.map(|p| p.screen_rows()),
                        )
                    };
                    let list = self.service.registry.list();
                    panic!(
                        "{lines:?} {:?}",
                        list.iter().map(|s| shown(&s.id)).collect::<Vec<_>>()
                    );
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }

        /// Whatever goes wrong, a test starts no real tool of this computer: what is set for the tool
        /// itself names the invented one, too.
        fn guard(&self) {
            let own = AgentEntry {
                id: "claude-code".into(),
                tool: "claude-code".into(),
                program: Some(self.tool().display().to_string()),
                ..AgentEntry::default()
            };
            entries(self.service.set_entry(own));
        }

        fn add(&self, name: &str, folder: &str) -> String {
            let entry = AgentEntry {
                tool: "claude-code".into(),
                name: name.into(),
                program: Some(self.tool().display().to_string()),
                effort: Some("high".into()),
                may: Some(ChatMode::All),
                variables: [("CLAUDE_CONFIG_DIR".to_owned(), folder.to_owned())].into(),
                ..AgentEntry::default()
            };
            let all = entries(self.service.set_entry(entry));
            let one = all.entries.into_iter().find(|one| one.entry.name == name);
            one.unwrap().entry.id
        }
    }

    fn entries(reply: Response) -> AgentEntries {
        match reply {
            Response::AgentEntries { all } => *all,
            other => panic!("{other:?}"),
        }
    }

    fn started(reply: Response) -> SessionId {
        match reply {
            Response::Session { session } => SessionId::parse(&session.id).unwrap(),
            other => panic!("{other:?}"),
        }
    }

    /// AC-3: two accounts of one tool, also after they were started again.
    #[tokio::test(flavor = "multi_thread")]
    async fn each_entry_has_its_own_folder_from_start_to_restart() {
        let place = Place::new();
        let h = &place.service;
        let (one, two) = (
            place.add("Claude demo", r"C:\bir ışık"),
            place.add("Claude iş", r"C:\iki"),
        );
        let folder = || place.dir.path().to_owned();
        let first = started(h.start_entry(&one, None, folder(), SIZE));
        let calls = place.calls(1);
        assert!(calls[0].starts_with(r"C:\bir "), "{calls:?}");
        let line = "--effort high --dangerously-skip-permissions";
        assert!(calls[0].contains(line), "{calls:?}");
        assert_eq!(
            h.registry.find(&first).unwrap().alias.as_str(),
            "Claude-demo"
        );
        started(h.start_entry(&two, None, folder(), SIZE));
        assert!(place.calls(2)[1].starts_with(r"C:\iki|"));

        let ends = Instant::now() + Duration::from_secs(20);
        while h
            .registry
            .find(&first)
            .is_some_and(|s| s.state == weavr_types::SessionState::Running)
        {
            assert!(Instant::now() < ends);
            std::thread::sleep(Duration::from_millis(50));
        }
        // It goes on with its account also when its entry is gone.
        entries(h.remove_entry(&one));
        started(h.start_again(first.as_str(), false, SIZE));
        let calls = place.calls(3);
        assert_eq!(calls[2].split('|').next(), calls[0].split('|').next());
        let gone = h.start_entry(&one, None, folder(), SIZE);
        assert!(matches!(gone, Response::Error { code } if code == "entry_gone"));
    }

    /// AC-2: another agent, a schedule or a phone may start it, and it asks then.
    #[tokio::test(flavor = "multi_thread")]
    async fn full_access_is_only_for_what_a_person_starts_by_hand() {
        let place = Place::new();
        let h = &place.service;
        place.add("Claude demo", r"C:\bir");
        let wanted = Wanted {
            tool: "claude demo".into(),
            model: Some("opus".into()),
            task: None,
            alias: None,
            cwd: place.dir.path().to_owned(),
        };
        started(h.start_agent(&wanted, SIZE, None));
        let call = place.calls(1).remove(0);
        assert!(
            call.starts_with(r"C:\bir|") && call.contains("--effort high"),
            "{call}"
        );
        assert!(
            call.contains("--model opus") && !call.contains("skip-permissions"),
            "{call}"
        );
        // Nor through what holds for all.
        let own = AgentEntry {
            id: "claude-code".into(),
            tool: "claude-code".into(),
            program: Some(place.tool().display().to_string()),
            args: vec![
                "--dangerously-skip-permissions".into(),
                "--new-way-unknown-here".into(),
            ],
            variables: [("NEW_WAY".to_owned(), "all".to_owned())].into(),
            ..AgentEntry::default()
        };
        entries(h.set_entry(own));
        entries(h.set_all_entries(Some(ChatMode::All), None));
        let wanted = Wanted {
            tool: "claude-code".into(),
            model: None,
            ..wanted
        };
        started(h.start_agent(&wanted, SIZE, None));
        let call = place.calls(2).remove(1);
        let kept = ["skip-permissions", "new-way"].map(|word| call.contains(word));
        assert_eq!(kept, [false, false], "{call}");
        let agent = h.entry_for("claude-code", false);
        assert!(agent.variables.is_empty() && agent.args.is_empty() && agent.may.is_none());
        started(h.start_entry("claude-code", None, wanted.cwd, SIZE));
        let call = place.calls(3).remove(2);
        assert!(
            call.contains("skip-permissions") && call.contains("new-way"),
            "{call}"
        );
    }

    /// AC-3: what one account tells is no number of the other.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_limits_of_two_accounts_stand_apart() {
        let place = Place::new();
        let h = &place.service;
        let one = place.add("Claude demo", r"C:\bir");
        let line = |folder: Option<&str>| {
            let set = folder.map(|f| ("CLAUDE_CONFIG_DIR".to_owned(), f.to_owned()));
            let set = set.into_iter().collect();
            let (program, args) = crate::entries::with_variables(&set, "claude".into(), Vec::new());
            weavr_session::CommandSpec {
                program: Some(program),
                args,
                cwd: PathBuf::new(),
            }
        };
        let of = |folder| h.account_of(&line(folder)).map(|a| (a.id, a.name));
        assert_eq!(of(None), None, "the tool's own");
        assert_eq!(of(Some(r"C:\bir")), Some((one, "Claude demo".to_owned())));
        let unknown = of(Some(r"C:\x\.claude-old")).unwrap();
        assert_eq!(unknown.1, "Claude Code (.claude-old)");
        let limit = |used_percent| {
            vec![weavr_types::UsageLimit {
                window_mins: Some(300),
                about: None,
                used_percent,
                renews_at_ms: None,
            }]
        };
        h.usage.tells(
            "claude-code",
            h.account_of(&line(Some(r"C:\bir"))),
            limit(8),
        );
        h.usage.tells("claude-code", None, limit(99));
        let Response::Usage { tools } = h.usage(weavr_client::UsageLook::Known) else {
            panic!()
        };
        let said: Vec<_> = tools
            .iter()
            .map(|t| (t.name.as_str(), t.limits[0].used_percent))
            .collect();
        assert_eq!(said, [("Claude Code", 99), ("Claude demo", 8)]);
    }

    /// AC-1, E-1: every tool is there, and one that nobody changed starts as it always did.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_page_has_every_tool_and_the_line_of_today() {
        let place = Place::new();
        // As on a computer where nobody set anything.
        entries(place.service.remove_entry("claude-code"));
        let all = entries(place.service.entries());
        let of = |id: &str| all.entries.iter().find(|one| one.entry.id == id).unwrap();
        for (tool, program) in [
            ("claude-code", "claude"),
            ("codex", "codex"),
            ("opencode", "opencode"),
        ] {
            assert_eq!(of(tool).line, program);
            assert!(!of(tool).own && of(tool).chats);
        }
        assert!(
            all.entries.iter().any(|one| one.entry.id == "qwen"),
            "those without an adapter, too"
        );
        assert_eq!(
            of("claude-code").home_variable.as_deref(),
            Some("CLAUDE_CONFIG_DIR")
        );
        assert!(of("codex").efforts.is_empty());
    }
}
