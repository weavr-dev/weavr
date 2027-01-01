//! The command line of a tool that goes on as a chat, where it has few options (`adapter-17`, M-6).

use std::path::{Path, PathBuf};

use weavr_types::{Provider, tool_in};

use crate::program::to_start;

/// An option, and whether a value follows it.
pub(crate) type Known = (&'static str, bool);

/// The options of a tool. With any other word the line is left alone.
pub(crate) struct Options {
    pub tool: Provider,
    /// Those that the terminal is started with again. A chat has what it needs by itself.
    pub kept: &'static [Known],
    /// Those about a conversation and a task, which are not given twice.
    pub once: &'static [Known],
    pub model: &'static [&'static str],
    /// Those whose value is a conversation.
    pub names: &'static [&'static str],
    /// A command that takes up the conversation named behind it.
    pub takes_up: Option<&'static str>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Line {
    /// How many arguments stand before the tool's own.
    pub before: usize,
    pub kept: Vec<String>,
    pub model: Option<String>,
    pub named: Option<String>,
}

impl Options {
    pub fn read(&self, program: Option<&str>, args: &[String]) -> Option<Line> {
        let (_, before) = tool_in(program, args).filter(|(tool, _)| *tool == self.tool)?;
        let (mut kept, mut model, mut named) = (Vec::new(), None, None);
        let mut words = args.get(before..)?.iter();
        while let Some(word) = words.next() {
            if word == "--" {
                break;
            }
            if named.is_none() && self.takes_up == Some(word.as_str()) {
                let id = words.next().filter(|id| !id.starts_with('-'))?;
                named = Some(id.clone());
                continue;
            }
            let (name, inline) = match word.split_once('=') {
                Some((name, value)) if name.starts_with("--") => (name, Some(value)),
                _ => (word.as_str(), None),
            };
            let of = |all: &[Known]| all.iter().find(|(known, _)| *known == name).map(|k| k.1);
            let (keeps, takes) = match (of(self.kept), of(self.once)) {
                (Some(takes), _) => (true, takes),
                (_, Some(takes)) => (false, takes),
                _ => return None,
            };
            let value = match (takes, inline) {
                (true, None) => Some(words.next()?.as_str()),
                (false, Some(_)) => return None,
                (_, inline) => inline,
            };
            if self.model.contains(&name) {
                model = value.map(str::to_owned);
            }
            if self.names.contains(&name) {
                named = value.map(str::to_owned);
            }
            if keeps {
                kept.push(word.clone());
                kept.extend(value.filter(|_| inline.is_none()).map(str::to_owned));
            }
        }
        Some(Line {
            before,
            kept,
            model,
            named,
        })
    }

    /// What stands before the tool's own arguments, and those to start it again with.
    pub fn split(&self, program: Option<&str>, args: &[String]) -> Option<(Vec<String>, Line)> {
        let line = self.read(program, args)?;
        Some((args[..line.before].to_vec(), line))
    }

    pub fn afresh(&self, program: Option<&str>, args: &[String]) -> Option<Vec<String>> {
        let (mut out, line) = self.split(program, args)?;
        out.extend(line.kept);
        Some(out)
    }
}

/// The program of `tool` that such a line starts, without a shell, and what has to come before its
/// own arguments. `None` where it is not started directly.
pub(crate) fn directly(
    tool: Provider,
    program: &str,
    args: &[String],
    before: usize,
) -> Option<(PathBuf, Vec<String>)> {
    // Behind a shell, as a list of Weavr starts it in a terminal, it is found again: `/d` on Windows,
    // `-i` elsewhere (`below_a_shell`).
    let of_shell = before == 4
        && args
            .first()
            .is_some_and(|word| word == "/d" || word == "-i");
    if before != 0 && !of_shell {
        return None;
    }
    let is_path = before == 0 && Path::new(program).components().count() > 1;
    Some(match is_path && !is_script(program) {
        true => (PathBuf::from(program), Vec::new()),
        false => to_start(tool.id(), tool.program()),
    })
}

fn is_script(program: &str) -> bool {
    let end = Path::new(program).extension().unwrap_or_default();
    ["cmd", "bat"]
        .iter()
        .any(|script| end.eq_ignore_ascii_case(script))
}

/// Whether both are the same folder, however a tool writes it.
pub(crate) fn same_folder(one: &Path, other: &Path) -> bool {
    let plain = |path: &Path| {
        let path = path.to_string_lossy();
        let path = path.strip_prefix(r"\\?\").unwrap_or(&path);
        match cfg!(windows) {
            true => path.replace('\\', "/").trim_end_matches('/').to_lowercase(),
            false => path.trim_end_matches('/').to_owned(),
        }
    };
    plain(one) == plain(other)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use weavr_types::below_a_shell;

    use crate::chat::speaks;

    use super::*;

    /// As the list of Weavr starts them on each system: every one of them can be a chat, and is then
    /// started without the shell.
    #[test]
    fn what_a_list_started_can_be_a_chat_on_every_system() {
        for tool in Provider::ALL {
            let id = match tool {
                Provider::OpenCode => "ses_1a",
                _ => "11111111-2222-4333-8444-555555555555",
            };
            for windows in [true, false] {
                let found = format!("{}.cmd", tool.program());
                let (program, args) =
                    below_a_shell(tool, windows, Path::new(&found), Some("/bin/zsh"));
                let speaks = speaks(tool.id()).unwrap();
                let line = speaks.line(&program, &args, id);
                let line = line.unwrap_or_else(|| panic!("{} {args:?}", tool.id()));
                assert!(
                    !line.args.iter().any(|a| a == "-c" || a == "/k"),
                    "{line:?}"
                );
                assert_ne!(line.program, Path::new("/bin/zsh"));
                let back = speaks.back(Some(&program), &args, id).unwrap();
                assert_eq!(back[..args.len()], args, "in its shell again");
            }
        }
        let other = ["-i", "-c", "claude; rm -r x", "/bin/zsh"].map(str::to_owned);
        assert!(directly(Provider::ClaudeCode, "/bin/zsh", &other, 3).is_none());
    }
}
