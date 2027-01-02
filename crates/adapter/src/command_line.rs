//! The command line of a tool that goes on as a chat, where it has few options (`adapter-17`, M-6).

use std::path::{Path, PathBuf};

use weavr_types::{Provider, behind_env, tool_in};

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

/// What the last of these options was given, among [`Line::kept`].
pub(crate) fn value_of<'a>(kept: &'a [String], names: &[&str]) -> Option<&'a str> {
    let at = kept.iter().rposition(|word| {
        let name = word.split_once('=').map_or(word.as_str(), |(name, _)| name);
        names.contains(&name)
    })?;
    match kept[at].split_once('=') {
        Some((_, value)) => Some(value),
        None => kept.get(at + 1).map(String::as_str),
    }
}

/// The program of `tool` that such a line starts, without a shell, what has to come before its own
/// arguments, and the variables set for it. `None` where it is not started directly.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Direct {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub sets: Vec<(String, String)>,
}

pub(crate) fn directly(
    tool: Provider,
    program: &str,
    args: &[String],
    before: usize,
) -> Option<Direct> {
    if tool_in(Some(program), args) != Some((tool, before)) {
        return None;
    }
    // Behind `env`: the variables are set for the chat, and the tool is started itself.
    if let Some(at) = behind_env(program, args) {
        let mut sets = Vec::with_capacity(at);
        for word in &args[..at] {
            let (name, value) = word.split_once('=')?;
            if name.is_empty() {
                return None;
            }
            sets.push((name.to_owned(), value.to_owned()));
        }
        let word = &args[at];
        let is_path = Path::new(word).components().count() > 1;
        // A script of npm is found again, with the Node.js that runs it.
        let by_node = before > at + 1;
        let (program, args) = match is_path && !is_script(word) && !by_node {
            true => (PathBuf::from(word), Vec::new()),
            false => to_start(tool.id(), tool.program()),
        };
        return Some(Direct {
            program,
            args,
            sets,
        });
    }
    // Behind a shell, as a list of Weavr starts it in a terminal, it is found again: `/d` on Windows,
    // `-i` elsewhere (`below_a_shell`).
    let of_shell = before == 4
        && args
            .first()
            .is_some_and(|word| word == "/d" || word == "-i");
    if of_shell {
        let (program, args) = to_start(tool.id(), tool.program());
        return Some(Direct {
            program,
            args,
            sets: Vec::new(),
        });
    }
    let prefix = match before {
        0 => {
            let is_path = Path::new(program).components().count() > 1;
            match is_path && !is_script(program) {
                true => {
                    return Some(Direct {
                        program: PathBuf::from(program),
                        args: Vec::new(),
                        sets: Vec::new(),
                    });
                }
                false => to_start(tool.id(), tool.program()),
            }
        }
        // Node.js runs a script that npm installed.
        1 => (PathBuf::from(program), args[..1].to_vec()),
        _ => return None,
    };
    Some(Direct {
        program: prefix.0,
        args: prefix.1,
        sets: Vec::new(),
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

    /// A tool that a person started behind `env` goes on as a chat with what was set for it.
    #[test]
    fn a_tool_behind_env_keeps_the_variables_for_its_chat() {
        for tool in Provider::ALL {
            let id = match tool {
                Provider::OpenCode => "ses_1a",
                _ => "11111111-2222-4333-8444-555555555555",
            };
            let program = "/usr/bin/env";
            let tool_path = format!("/bin/{}", tool.program());
            let args = ["A=1", "B=two", &tool_path].map(str::to_owned);
            let speaks = speaks(tool.id()).unwrap();
            let line = speaks
                .line(program, &args, id)
                .unwrap_or_else(|| panic!("{} {args:?}", tool.id()));
            assert_eq!(line.program, Path::new(&tool_path), "{}", tool.id());
            let sets = [
                ("A".to_owned(), "1".to_owned()),
                ("B".to_owned(), "two".to_owned()),
            ];
            if tool == Provider::OpenCode {
                assert_eq!(&line.sets[..2], sets.as_slice());
                assert_eq!(line.sets.len(), 3);
                assert_eq!(line.sets[2].0, "OPENCODE_CONFIG_CONTENT");
            } else {
                assert_eq!(line.sets, sets, "{}", tool.id());
            }
            assert!(
                !line
                    .args
                    .iter()
                    .any(|a| a == program || a == &tool_path || a == "A=1"),
                "{line:?}"
            );
            let back = speaks.back(Some(program), &args, id).unwrap();
            assert_eq!(back[..args.len()], args, "{}", tool.id());
        }
    }

    /// A script that npm installed under Node.js goes on as a chat in Node.js.
    #[test]
    fn a_tool_under_node_keeps_the_script() {
        for tool in Provider::ALL {
            let id = match tool {
                Provider::OpenCode => "ses_1a",
                _ => "11111111-2222-4333-8444-555555555555",
            };
            let program = "/usr/bin/node";
            let script = format!("/npm/{}.js", tool.program());
            let args = vec![script.clone()];
            let speaks = speaks(tool.id()).unwrap();
            let line = speaks
                .line(program, &args, id)
                .unwrap_or_else(|| panic!("{} {args:?}", tool.id()));
            assert_eq!(line.program, Path::new(program), "{}", tool.id());
            assert_eq!(line.args[0], script, "{}", tool.id());
            match tool {
                Provider::OpenCode => {
                    assert_eq!(line.sets.len(), 1);
                    assert_eq!(line.sets[0].0, "OPENCODE_CONFIG_CONTENT");
                }
                _ => assert!(line.sets.is_empty(), "{}", tool.id()),
            }
            let back = speaks.back(Some(program), &args, id).unwrap();
            assert_eq!(back[..1], [script], "{}", tool.id());
        }
    }
}
