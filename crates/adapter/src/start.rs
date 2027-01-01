//! Starting a tool with a model and a first task (`adapter-8`).

use std::path::{Path, PathBuf};

use weavr_types::tool_in;

use crate::program::{to_start, without_a_shell};
use crate::tools::of;
use crate::{Provider, Template, Templates};

/// Windows takes a command line of at most 32,767 characters.
const LONGEST_TASK: usize = 16_000;
const LONGEST_MODEL: usize = 100;

/// An agent to be started.
#[derive(Debug, Clone, Copy)]
pub struct NewAgent<'a> {
    pub provider: Provider,
    /// As the tool itself calls it; its own choice without one.
    pub model: Option<&'a str>,
    pub task: Option<&'a str>,
    pub cwd: &'a Path,
}

/// Why there is no command line for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoStart {
    /// Not the name of a model, or not in the form this tool wants.
    Model,
    /// Too long, or with a character no command line can carry.
    Task,
    /// The tool gets no first task from Weavr (`adapter-15`).
    NoTask,
    /// The tool itself did not take the model.
    Refused,
    /// Only a file that `cmd.exe` runs is there, and that would read signs in the task.
    Shell,
    /// It runs under a name, or as a script, that would not be recognised as this tool
    /// afterwards, so that its task would be given again with every new start.
    Script,
    /// There is no such program.
    Missing,
}

impl NoStart {
    pub fn code(self) -> &'static str {
        match self {
            NoStart::Model => "invalid_model",
            NoStart::Task => "invalid_task",
            NoStart::NoTask => "task_not_taken",
            NoStart::Refused => "model_refused",
            NoStart::Shell => "task_through_shell",
            NoStart::Script => "script_unknown",
            NoStart::Missing => "task_program_missing",
        }
    }
}

/// The program and the arguments that start `new`.
pub fn start(new: &NewAgent<'_>) -> Result<(String, Vec<String>), NoStart> {
    check(new.model, new.task)?;
    let task = new.task.map(crate::in_marks);
    let new = &NewAgent {
        task: task.as_deref(),
        ..*new
    };
    let (mut program, before) = to_start(new.provider.id(), new.provider.program());
    if new.task.is_some() {
        program = for_a_task(program, |named| {
            tool_in(Some(named), &before).is_some_and(|(tool, _)| tool == new.provider)
        })?;
    }
    let own = of(new.provider).starting(&program, new)?;
    Ok(line(program, before, own))
}

/// The same for a tool without an adapter, whose template says how (`adapter-10`).
pub fn start_from(
    templates: &Templates,
    template: &Template,
    model: Option<&str>,
    task: Option<&str>,
) -> Result<(String, Vec<String>), NoStart> {
    check(model, task)?;
    let task = task.map(crate::in_marks);
    let own = template.starting(model, task.as_deref())?;
    let name = template.programs.first().map_or("", String::as_str);
    let (mut program, before) = to_start(&template.id, name);
    if task.is_some() {
        program = for_a_task(program, |named| {
            let found = templates.started_by(Some(named), &before);
            found.is_some_and(|t| t.id == template.id)
        })?;
    }
    Ok(line(program, before, own))
}

/// The file to start when it is given a task. `recognised` says whether the tool would be known
/// by it afterwards, as it has to be for the task to be left out of the next start.
fn for_a_task(program: PathBuf, recognised: impl Fn(&str) -> bool) -> Result<PathBuf, NoStart> {
    let program = without_a_shell(program)?;
    match recognised(&program.to_string_lossy()) {
        true => Ok(program),
        false => Err(NoStart::Script),
    }
}

fn line(program: PathBuf, before: Vec<String>, own: Vec<String>) -> (String, Vec<String>) {
    let program = program.to_string_lossy().into_owned();
    (program, [before, own].concat())
}

fn check(model: Option<&str>, task: Option<&str>) -> Result<(), NoStart> {
    if !model.is_none_or(is_model) {
        return Err(NoStart::Model);
    }
    if !task.is_none_or(can_be_given) {
        return Err(NoStart::Task);
    }
    Ok(())
}

/// The same command line without the task it began with: that is not given a second time.
pub fn without_task(program: Option<&str>, args: &[String]) -> Vec<String> {
    match tool_in(program, args) {
        Some((provider, before)) => {
            let (before, own) = args.split_at(before.min(args.len()));
            [before, &of(provider).without_task(own)].concat()
        }
        None => args.to_vec(),
    }
}

/// Never an option: it begins like a name, and has only what names of models are made of.
fn is_model(name: &str) -> bool {
    name.len() <= LONGEST_MODEL
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._:/@#[]-".contains(c))
}

fn can_be_given(task: &str) -> bool {
    !task.trim().is_empty() && task.len() <= LONGEST_TASK && !task.contains('\0')
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn new<'a>(provider: Provider, model: Option<&'a str>, task: Option<&'a str>) -> NewAgent<'a> {
        NewAgent {
            provider,
            model,
            task,
            cwd: Path::new("."),
        }
    }

    fn own(provider: Provider, model: Option<&str>, task: Option<&str>) -> Vec<String> {
        let new = new(provider, model, task);
        of(provider).starting(Path::new("x"), &new).unwrap()
    }

    /// AC-1, AC-2: as documented by each tool, and tried with those that are installed.
    #[test]
    fn a_model_and_a_task_are_handed_over_as_values() {
        let task = "--help & fix \"it\" %PATH%\nthen stop";
        for tool in [Provider::ClaudeCode, Provider::Codex] {
            assert!(own(tool, None, None).is_empty());
            assert_eq!(own(tool, Some("m-1"), None), ["--model", "m-1"]);
            assert_eq!(
                own(tool, Some("m-1"), Some(task)),
                ["--model", "m-1", "--", task]
            );
        }
        assert!(own(Provider::Antigravity, None, None).is_empty());
        assert_eq!(
            own(Provider::Antigravity, Some("m-1"), Some(task)),
            ["--model", "m-1", &format!("--prompt-interactive={task}")]
        );
        // Without a model nothing has to be made for it first.
        assert_eq!(
            own(Provider::OpenCode, None, Some(task)),
            [format!("--prompt={task}")]
        );
    }

    #[test]
    fn what_is_no_model_or_no_task_starts_nothing() {
        let long = "x".repeat(LONGEST_MODEL + 1);
        for bad in ["", "-p", "--dangerous", "a b", "a;b", "a\"b", "ü", &long] {
            let refused = start(&new(Provider::ClaudeCode, Some(bad), None));
            assert_eq!(refused, Err(NoStart::Model), "{bad:?}");
        }
        for good in [
            "opus",
            "claude-opus-5-6[1m]",
            "opencode/big-pickle",
            "a:b@c",
        ] {
            assert!(is_model(good), "{good}");
        }
        // This one's models are named with who offers them.
        for bad in ["big-pickle", "opencode/", "opencode//x"] {
            let refused = start(&new(Provider::OpenCode, Some(bad), None));
            assert_eq!(refused, Err(NoStart::Model), "{bad:?}");
        }
        let long = "x".repeat(LONGEST_TASK + 1);
        for bad in ["", " \n", "a\0b", &long] {
            let refused = start(&new(Provider::ClaudeCode, None, Some(bad)));
            assert_eq!(refused, Err(NoStart::Task), "{:.20}", bad);
        }
    }

    /// `adapter-10` G-2: what is not recognised would get its task again and again.
    #[test]
    fn a_task_needs_a_program_that_is_recognised_afterwards() {
        let templates = Templates::load(None);
        let known = |program: &str, before: &[&str]| {
            let before: Vec<String> = before.iter().map(|b| (*b).to_owned()).collect();
            let found = templates.started_by(Some(program), &before);
            found.is_some_and(|t| t.id == "qwen")
        };
        let folder = "/usr/lib/node_modules/@qwen-code/qwen-code";
        assert!(known("/usr/bin/node", &[&format!("{folder}/cli.js")]));
        assert!(!known("/usr/bin/node", &["/opt/other/cli.js"]));
        assert!(known("/opt/bin/qwen", &[]) && !known("/opt/bin/qwen-next", &[]));
        let itself = std::env::current_exe().unwrap();
        assert_eq!(for_a_task(itself.clone(), |_| true), Ok(itself.clone()));
        assert_eq!(for_a_task(itself, |_| false), Err(NoStart::Script));
    }

    /// D-2: what is left starts the same agent with the same model.
    #[test]
    fn a_task_is_not_given_a_second_time() {
        for provider in Provider::ALL {
            let args = own(provider, None, Some("fix it"));
            assert!(!args.is_empty());
            let left = without_task(Some(provider.program()), &args);
            assert!(left.is_empty(), "{provider:?}: {left:?}");
        }
        let args = own(Provider::Antigravity, Some("m-1"), Some("fix it"));
        assert_eq!(without_task(Some("agy"), &args), ["--model", "m-1"]);
        // Another program's words are its own.
        let args = ["test", "--", "--prompt=x"].map(str::to_owned);
        assert_eq!(without_task(Some("cargo"), &args), args);
        assert_eq!(without_task(None, &[]), Vec::<String>::new());
    }
}
