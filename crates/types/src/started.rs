//! What a terminal of an AI tool is started with, and whether its conversation can go on.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{Provider, claude_dir};

/// Whether an agent that ended can take up its conversation again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Continues {
    /// It is known which conversation was open.
    Yes,
    /// There are conversations, but not for certain which one was open: the tool lets the
    /// person choose.
    Choose,
    No,
}

/// Behind the tool the person's shell goes on; what follows it reaches the tool.
fn script(tool: Provider) -> String {
    format!("{} \"$@\"; exec \"$0\" -i", tool.program())
}

/// The same with a folder of its own for the tool's records, given as the first argument. Only
/// the tool gets it, not the shell behind it.
#[must_use]
pub fn script_with_config(tool: Provider) -> String {
    let program = tool.program();
    format!("d=$1; shift; CLAUDE_CONFIG_DIR=\"$d\" {program} \"$@\"; exec \"$0\" -i")
}

/// A program and its arguments that run `tool` below a shell: one that was installed as a
/// script cannot be started directly on Windows, and when it ends the shell is left. There it
/// is started from where it was `found`: by its name alone, a file of that name in the project
/// would run instead. `shell` is the person's own elsewhere. Arguments added at the end are the
/// tool's.
pub fn below_a_shell(
    tool: Provider,
    windows: bool,
    found: &Path,
    shell: Option<&str>,
) -> (String, Vec<String>) {
    if windows {
        // Behind `call` the shell leaves the quotes of a path with spaces alone.
        let found = found.display().to_string();
        let args = ["/d", "/k", "call", &found].map(str::to_owned);
        return ("cmd.exe".to_owned(), args.to_vec());
    }
    let shell = shell.filter(|s| !s.is_empty()).unwrap_or("/bin/sh");
    let args = ["-i", "-c", &script(tool), shell].map(str::to_owned);
    (shell.to_owned(), args.to_vec())
}

/// The tool whose program is the file `path`, also when it was installed as a script.
fn tool_at(path: &str) -> Option<Provider> {
    let name = path.rsplit(['/', '\\']).next()?.to_ascii_lowercase();
    let script = [".cmd", ".bat"].iter().find_map(|e| name.strip_suffix(e));
    Provider::from_program(script.unwrap_or(&name))
}

/// The tool whose `script` Node.js, the `program`, runs: `…/bin/codex.js`.
fn tool_of_script(program: &str, script: &str) -> Option<Provider> {
    let name = |path: &str| path.rsplit(['/', '\\']).next().map(str::to_ascii_lowercase);
    let node = matches!(name(program)?.as_str(), "node" | "node.exe");
    let script = node.then(|| name(script))??;
    Provider::from_program(script.strip_suffix(".js")?)
}

/// Where the program stands among the arguments of `env NAME=value … program`. `None` when the
/// line is not written so, also with an option of `env`: what that does is not known here.
fn behind_env(program: &str, args: &[String]) -> Option<usize> {
    if program.rsplit('/').next()? != "env" {
        return None;
    }
    let at = args.iter().position(|word| !word.contains('='))?;
    (!args[..at].iter().any(|word| word.starts_with('-'))).then_some(at)
}

/// Where a Claude Code that is started so keeps its files: what the line itself says with `env`,
/// otherwise as [`claude_dir`].
pub fn claude_dir_of(home: &Path, program: Option<&str>, args: &[String]) -> PathBuf {
    let set = program
        .and_then(|program| behind_env(program, args))
        .and_then(|at| {
            let mut words = args[..at].iter().rev();
            words.find_map(|word| word.strip_prefix("CLAUDE_CONFIG_DIR="))
        });
    set.filter(|folder| !folder.is_empty())
        .map_or_else(|| claude_dir(home), PathBuf::from)
}

/// The tool that such a program and its arguments run, and where its own arguments begin: one
/// started by [`below_a_shell`], behind `env`, or directly. `None` for anything else, a shell in
/// which the person started a tool among them.
pub fn tool_in(program: Option<&str>, args: &[String]) -> Option<(Provider, usize)> {
    let program = program?;
    if let Some(tool) = tool_at(program) {
        return Some((tool, 0));
    }
    if let Some(at) = behind_env(program, args) {
        return Some((tool_at(&args[at])?, at + 1));
    }
    if tool_at(program.trim_end_matches(".exe")).is_none()
        && let Some(tool) = args
            .first()
            .and_then(|script| tool_of_script(program, script))
    {
        return Some((tool, 1));
    }
    if let [i, c, line, _, _, ..] = args
        && (i.as_str(), c.as_str()) == ("-i", "-c")
        && let Some(tool) = Provider::ALL
            .into_iter()
            .find(|t| script_with_config(*t) == *line)
    {
        return Some((tool, 5));
    }
    let words: Vec<&str> = args.iter().take(4).map(String::as_str).collect();
    match words[..] {
        ["/d", "/k", "call", found] => Some((tool_at(found)?, 4)),
        ["-i", "-c", line, _] => {
            let tool = Provider::ALL.into_iter().find(|t| script(*t) == line)?;
            Some((tool, 4))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    #[test]
    fn a_tool_below_a_shell_is_recognised_and_takes_more_arguments() {
        for tool in Provider::ALL {
            for (windows, found) in [(true, "C:\\Tools of mine\\x.cmd"), (false, "")] {
                let found = found.replace('x', tool.program());
                let (program, mut args) =
                    below_a_shell(tool, windows, Path::new(&found), Some("/bin/zsh"));
                let at = args.len();
                assert_eq!(tool_in(Some(&program), &args), Some((tool, at)));
                args.push("--model".into());
                assert_eq!(tool_in(Some(&program), &args), Some((tool, at)));
            }
        }
    }

    #[test]
    fn a_tool_started_directly_is_recognised_and_other_programs_are_not() {
        let claude = Some((Provider::ClaudeCode, 0));
        assert_eq!(tool_in(Some("claude"), &[]), claude);
        assert_eq!(tool_in(Some(r"C:\bin\Claude.exe"), &[]), claude);
        assert_eq!(tool_in(Some("/usr/bin/claude"), &["-c".into()]), claude);
        assert_eq!(tool_in(None, &[]), None);
        // Behind `env`, which only sets something first.
        let line = ["CLAUDE_CONFIG_DIR=/a", "B=", "/usr/bin/claude", "-c"].map(str::to_owned);
        let found = tool_in(Some("/usr/bin/env"), &line);
        assert_eq!(found, Some((Provider::ClaudeCode, 3)));
        let home = Path::new("/home/x");
        let own = claude_dir_of(home, Some("/usr/bin/env"), &line);
        assert_eq!(own, Path::new("/a"));
        assert_eq!(claude_dir_of(home, Some("claude"), &line), claude_dir(home));
        for other in [&["-i", "claude"][..], &["--unset=A", "claude"], &["A=1"]] {
            let other: Vec<String> = other.iter().map(|word| (*word).to_owned()).collect();
            assert_eq!(tool_in(Some("env"), &other), None, "{other:?}");
        }
        // One that npm installed as a script, and any other script.
        let args = [r"C:\npm\node_modules\@tool\codex\bin\codex.js", "-m"].map(str::to_owned);
        let found = tool_in(Some(r"C:\nodejs\node.exe"), &args);
        assert_eq!(found, Some((Provider::Codex, 1)));
        let args = ["claude".to_owned()];
        assert_eq!(tool_in(Some("node"), &args), None);
        let args = ["/c", "echo", "claude"].map(str::to_owned);
        assert_eq!(tool_in(Some("cmd.exe"), &args), None);
        let args = ["-i", "-c", "claude; rm -r x", "/bin/sh"].map(str::to_owned);
        assert_eq!(tool_in(Some("/bin/sh"), &args), None);
    }

    #[test]
    fn whether_it_continues_has_stable_names() {
        let names = [Continues::Yes, Continues::Choose, Continues::No];
        assert_eq!(
            serde_json::to_string(&names).unwrap(),
            r#"["yes","choose","no"]"#
        );
    }
}
