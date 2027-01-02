//! One file for each AI tool that can be asked: everything Weavr knows about that tool beyond
//! its name ([`Provider`]) and how its screen looks (`templates/<id>.json`).
//!
//! A new tool is a value of [`Provider`], a file here with its [`Tool`], and a line in [`of`];
//! the compiler names what is missing. A tool that is only followed on its screen needs none of
//! this: a template is enough.

mod antigravity;
pub(crate) mod claude;
pub(crate) mod codex;
pub(crate) mod opencode;

use crate::entries::Choices;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::Value;

use crate::ask::{Answer, AskError, Question};
use crate::record::Event;
use crate::start::{NewAgent, NoStart};
use crate::tokens::Counts;
use crate::usage::Usage;
use crate::{Child, Feature, Provider, Stage, Support, Work};

/// The run of a question, once the tool has said how: in which conversation and with which
/// arguments.
pub(crate) type Run<'a> =
    Box<dyn FnOnce(&Question<'_>, Vec<String>) -> Result<Answer, AskError> + 'a>;

/// What a tool printed for an answer.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Said {
    pub text: String,
    /// The conversation it was said in, when it can still be found there.
    pub conversation: Option<String>,
}

/// Why there is no answer in what a tool printed.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NoAnswer {
    /// It says itself what went wrong.
    Error(String),
    Unreadable,
}

/// Where a tool keeps what was said in it, and how that is read (ADR-0013).
pub(crate) enum Keeps {
    /// Files with one JSON value on each line.
    Lines {
        /// All of them, in every folder: the agent may have been started below the session's own.
        files: fn(&Path) -> Vec<PathBuf>,
        read: fn(&Value) -> Option<Event>,
    },
    /// What was said since the question `id`, which was put to it after `since`. `None` when it
    /// cannot be read now.
    Events(fn(&Path, &str, SystemTime) -> Option<Vec<Event>>),
}

/// What Weavr knows about one tool. What a tool cannot do stays at what is written here.
pub(crate) trait Tool: Sync {
    /// Every `Yes` rests on a real test (§3.3).
    fn support(&self, feature: Feature) -> Support;

    /// Whether [`Tool::support`] is true for the installed version, for a tool that is only asked
    /// in versions that keep to its rules. `None` when it does not start.
    fn is_as_tried(&self, _program: &Path) -> Option<bool> {
        Some(true)
    }

    /// The arguments that ask read-only. What is asked comes after them.
    fn args(&self, q: &Question<'_>) -> Vec<String>;

    /// Whether it reads what is asked from its standard input. Arguments can be seen by other
    /// users of a computer, and Windows limits their length.
    fn reads_input(&self) -> bool {
        false
    }

    /// The answer in the lines of JSON it printed.
    fn answer(&self, printed: &[Value]) -> Result<Said, NoAnswer>;

    /// The arguments its interface starts with. A task and a model are values, whatever they look
    /// like: neither may be taken for an option.
    fn starting(&self, program: &Path, new: &NewAgent<'_>) -> Result<Vec<String>, NoStart>;

    /// What a person can set for it (`adapter-20`).
    fn choices(&self) -> Choices {
        Choices::default()
    }

    /// Its own arguments without the task.
    fn without_task(&self, args: &[String]) -> Vec<String> {
        let own = args.iter().take_while(|word| *word != "--");
        own.cloned().collect()
    }

    /// Whether a question is asked in a copy of the open conversation, where one is known.
    fn copies(&self) -> bool {
        false
    }

    /// What a line of its output says it is doing now.
    fn stage(&self, _line: &Value) -> Option<Stage> {
        None
    }

    /// What its run in `folder` is given through the environment.
    fn environment(&self, _folder: &Path) -> Vec<(&'static str, String)> {
        Vec::new()
    }

    /// Asks `q` with `run`, for a tool that needs something before or after it.
    fn ask(&self, _program: &Path, q: &Question<'_>, run: Run<'_>) -> Result<Answer, AskError> {
        run(q, self.args(q))
    }

    /// `None` when Weavr cannot read what it keeps.
    fn keeps(&self) -> Option<Keeps> {
        None
    }

    /// The conversations it keeps for each folder, when Weavr can tell them apart.
    fn conversations(&self) -> Option<&'static dyn Conversations> {
        None
    }

    /// How it is asked how much of its account is used; `None` for a tool that does not say it.
    fn usage(&self) -> Option<Usage> {
        None
    }

    /// Where its records say what it used; `None` where they do not (`adapter-21`).
    fn counts(&self) -> Option<Counts> {
        None
    }

    /// Its own command that brings it to the newest version.
    fn updates(&self) -> &'static str {
        "update"
    }

    /// How it goes on as a chat; `None` for a tool that only has a terminal.
    fn speaks(&self) -> Option<&'static dyn crate::chat::Speaks> {
        None
    }

    /// What it publishes, for a tool whose record says that.
    fn publishes(&self) -> Option<Box<dyn crate::artifacts::Publishes>> {
        None
    }

    /// Its background work by name, for a tool that writes that down.
    fn tasks(&self) -> Option<Box<dyn Tasks>> {
        None
    }

    /// As [`Tool::tasks`], for a process that was started with `line`.
    fn tasks_with(&self, _home: &Path, _line: (Option<&str>, &[String])) -> Option<Box<dyn Tasks>> {
        self.tasks()
    }
}

/// The conversations of a tool that keeps them by folder and says which one it has open.
pub trait Conversations: Sync {
    /// The one that the process `pid` has open now.
    fn open(&self, home: &Path, pid: u32) -> Option<String>;

    /// As [`Conversations::open`], for a process that was started with `line`: its tool may keep
    /// its files somewhere else.
    fn open_with(&self, home: &Path, _line: (Option<&str>, &[String]), pid: u32) -> Option<String> {
        self.open(home, pid)
    }

    /// What the process `pid` says of itself, in a terminal that started at `started_at_ms` with
    /// this command line.
    fn open_since(
        &self,
        home: &Path,
        line: (Option<&str>, &[String]),
        pid: u32,
        started_at_ms: i64,
    ) -> Option<claude::ClaudeOpen>;

    /// The one that the process `pid` has open now, and since when it has had it: in milliseconds
    /// since 1970.
    fn open_from(&self, home: &Path, pid: u32) -> Option<(String, i64)>;

    /// The newest one of `folder`.
    fn newest(&self, home: &Path, folder: &Path) -> Option<String>;

    /// When `conversation` of `folder` was last written to.
    fn written(&self, home: &Path, folder: &Path, conversation: &str) -> Option<SystemTime>;

    /// As [`Conversations::written`], for a process that was started with `line`: its tool may
    /// keep its files somewhere else.
    fn written_with(
        &self,
        home: &Path,
        _line: (Option<&str>, &[String]),
        folder: &Path,
        conversation: &str,
    ) -> Option<SystemTime> {
        self.written(home, folder, conversation)
    }
}

/// What a tool's own record says while its screen tells nothing (`adapter-5`, S-10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    pub stage: Stage,
    /// What runs, oldest first.
    pub work: Vec<Child>,
    /// Whether nothing else can run. Without that, no work is no sign that all of it ended.
    pub all: bool,
}

/// The background work of one process, followed as its record grows.
pub trait Tasks: Send {
    /// What runs now, oldest first; `shown` is what the screen says of it. `utc` writes
    /// milliseconds since 1970 as ISO 8601.
    fn read(
        &mut self,
        home: &Path,
        pid: u32,
        shown: &[Child],
        utc: fn(i64) -> String,
    ) -> Vec<Child>;

    /// The stage and the work together, from one look. `None` where the record does not tell the
    /// stage for certain, and for a tool whose record is not read for that.
    fn recorded(&mut self, _home: &Path, _pid: u32, _utc: fn(i64) -> String) -> Option<Recorded> {
        None
    }

    /// What the work with this [`Child::id`] did so far (`adapter-11`), also when it has ended
    /// lately.
    fn look(&self, id: &str) -> Option<Work>;

    /// The command that runs with this [`Child::id`], as far as whole words of it are kept.
    /// `None` for a subagent, whose task is no command, and where the tool does not tell.
    fn command(&self, _id: &str) -> Option<&str> {
        None
    }
}

pub(crate) fn of(provider: Provider) -> &'static dyn Tool {
    match provider {
        Provider::ClaudeCode => &claude::Claude,
        Provider::Antigravity => &antigravity::Antigravity,
        Provider::OpenCode => &opencode::OpenCode,
        Provider::Codex => &codex::Codex,
    }
}

/// The tool with this stable name; `None` for one that is only followed on its screen.
pub(crate) fn by_id(id: &str) -> Option<&'static dyn Tool> {
    let provider = Provider::ALL.into_iter().find(|p| p.id() == id)?;
    Some(of(provider))
}

/// The conversations of `provider`, when Weavr can tell them apart.
pub fn conversations(provider: Provider) -> Option<&'static dyn Conversations> {
    of(provider).conversations()
}

/// Follows the background work of a process of the tool `id` by name.
pub fn tasks(id: &str) -> Option<Box<dyn Tasks>> {
    by_id(id)?.tasks()
}

/// The same for a process that was started with this line: its tool may keep its files somewhere
/// else.
pub fn tasks_with(
    id: &str,
    home: &Path,
    (program, args): (Option<&str>, &[String]),
) -> Option<Box<dyn Tasks>> {
    by_id(id)?.tasks_with(home, (program, args))
}

/// The last line whose field `name` is there, which has the result.
fn last_with<'a>(printed: &'a [Value], name: &str) -> Option<&'a Value> {
    printed.iter().rev().find(|v| v.get(name).is_some())
}

/// `--model <model> -- <task>`, as several tools take them.
fn option_and_words(new: &NewAgent<'_>) -> Vec<String> {
    let mut args = Vec::new();
    if let Some(model) = new.model {
        args.extend(owned(&["--model", model]));
    }
    if let Some(task) = new.task {
        args.extend(owned(&["--", task]));
    }
    args
}

fn owned(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn text_of(value: &Value, key: &str) -> Option<String> {
    value.get(key)?.as_str().map(|s| s.trim_end().to_owned())
}
