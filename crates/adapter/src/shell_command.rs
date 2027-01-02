//! What a command of a person's shell starts, read from its text (`adapter-20`, E-15). The command is
//! not run: what is not written there as a plain value is not guessed, but told.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use weavr_types::{Provider, tool_in};

use crate::ask::{quiet, said};
use crate::entries::looks_like_a_key;

/// What was found. Values that look like a key are not in it, only their names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShellCommand {
    pub tool: Option<Provider>,
    /// Only where the text names a file and not just the tool.
    pub program: Option<String>,
    pub args: Vec<String>,
    pub variables: BTreeMap<String, String>,
    pub keys: Vec<String>,
    /// The lines that say more than can be read here, counted from 1, each with its first word.
    pub unread: Vec<(u32, String)>,
}

/// A name that is handed to a shell: nothing in it can mean anything else.
pub fn is_command_name(name: &str) -> bool {
    let plain = |c: char| c.is_alphanumeric() || "-_.".contains(c);
    !name.is_empty()
        && name.len() <= 100
        && name.chars().all(plain)
        && !name.starts_with(['-', '.'])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Language {
    PowerShell,
    Posix,
}

/// A word, and whether all of it is a plain value.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Word {
    text: String,
    plain: bool,
}

/// What stands for a known folder or variable: `of` gives its value.
type Lookup<'a> = &'a dyn Fn(&str) -> Option<String>;

/// The name of a variable at the beginning of `rest`, behind its `$`, and how long that is.
fn variable_at(rest: &str) -> Option<(String, usize)> {
    let name_of = |text: &str| {
        let end = text.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == ':'));
        text[..end.unwrap_or(text.len())].to_owned()
    };
    let (name, long) = match rest.strip_prefix('{') {
        Some(inside) => {
            let name = name_of(inside);
            inside[name.len()..]
                .starts_with('}')
                .then(|| (name.clone(), name.len() + 2))?
        }
        None => {
            let name = name_of(rest).trim_end_matches(':').to_owned();
            (name.clone(), name.len())
        }
    };
    (!name.is_empty()).then_some((name, long))
}

/// The statements of a text, each as its words with the line it begins in.
fn statements(text: &str, language: Language, of: Lookup<'_>) -> Vec<(u32, Vec<Word>)> {
    let posix = language == Language::Posix;
    let (mut all, mut words): (Vec<(u32, Vec<Word>)>, Vec<Word>) = (Vec::new(), Vec::new());
    let (mut line, mut begins) = (1, 1);
    let mut word: Option<Word> = None;
    let mut at = 0;
    let mut quote: Option<char> = None;
    let empty = || Word {
        text: String::new(),
        plain: true,
    };
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at + c.len_utf8()..];
        at += c.len_utf8();
        if c == '\n' {
            line += 1;
        }
        if let Some(mark) = quote {
            if c == mark {
                quote = None;
                continue;
            }
            let into = word.get_or_insert_with(empty);
            if mark == '"' && c == '$' {
                match variable_at(rest).and_then(|(name, long)| Some((of(&name)?, long))) {
                    Some((value, long)) => {
                        into.text.push_str(&value);
                        at += long;
                    }
                    None => {
                        into.text.push(c);
                        into.plain = false;
                    }
                }
            } else if mark == '"' && (c == '`' || (posix && c == '\\')) {
                into.plain = false;
            } else {
                into.text.push(c);
            }
            continue;
        }
        let ends = matches!(c, '\n' | ';' | '{' | '}') || (posix && matches!(c, '(' | ')'));
        if c.is_whitespace() || ends {
            words.extend(word.take());
            if ends && !words.is_empty() {
                all.push((begins, std::mem::take(&mut words)));
            }
            continue;
        }
        if c == '#' && word.is_none() {
            at += rest.find('\n').unwrap_or(rest.len());
            continue;
        }
        if words.is_empty() && word.is_none() {
            begins = line;
        }
        let begins_word = word.is_none();
        let into = word.get_or_insert_with(empty);
        match c {
            '\'' | '"' => quote = Some(c),
            '$' if begins_word && !posix && rest.to_ascii_lowercase().starts_with("env:") => {
                into.text.push(c);
            }
            '$' => match variable_at(rest).and_then(|(name, long)| Some((of(&name)?, long))) {
                Some((value, long)) => {
                    into.text.push_str(&value);
                    at += long;
                }
                None => {
                    into.text.push(c);
                    into.plain = false;
                }
            },
            '~' if posix && (begins_word || into.text.ends_with('=')) => match of("HOME") {
                Some(home) => into.text.push_str(&home),
                None => into.plain = false,
            },
            '`' | '(' | ')' | '|' | '<' | '>' => {
                into.text.push(c);
                into.plain = false;
            }
            '\\' if posix => into.plain = false,
            _ => into.text.push(c),
        }
    }
    words.extend(word);
    if !words.is_empty() {
        all.push((begins, words));
    }
    all
}

fn is_variable(name: &str) -> bool {
    let good = |c: char| c.is_ascii_alphanumeric() || c == '_';
    !name.is_empty() && name.chars().all(good) && !name.starts_with(|c: char| c.is_ascii_digit())
}

/// `NAME=value` before a command, or what `export` has behind it.
fn assignment(word: &Word) -> Option<(&str, &str)> {
    word.text
        .split_once('=')
        .filter(|(name, _)| is_variable(name))
}

/// Words that only hold other statements together, or hand on what a person writes behind it.
const AROUND: [&str; 12] = [
    "try", "finally", "param", "process", "begin", "end", "function", "local", "export", "&",
    "exec", "command",
];
const HANDED_ON: [&str; 4] = ["@args", "$args", "$@", "$*"];

impl ShellCommand {
    fn set(&mut self, name: &str, value: &str) {
        if looks_like_a_key(name, value) {
            self.keys.push(name.to_owned());
        } else {
            self.variables.insert(name.to_owned(), value.to_owned());
        }
    }

    /// One statement before the tool was found. `true`: it starts the tool.
    fn takes(&mut self, line: u32, words: &[Word], language: Language) -> bool {
        let mut words = words.iter().peekable();
        while words
            .next_if(|w| AROUND.contains(&w.text.to_ascii_lowercase().as_str()))
            .is_some()
        {}
        let first = words.peek().map(|w| w.text.clone()).unwrap_or_default();
        let unread = |this: &mut ShellCommand| {
            // No more of it: a key may stand there.
            let begin = first.split(['=', '"', '\'']).next().unwrap_or_default();
            this.unread.push((line, begin.chars().take(40).collect()));
        };
        // What it may be called with is no matter here.
        if language == Language::PowerShell && first.to_ascii_lowercase().starts_with("param(") {
            return false;
        }
        if language == Language::PowerShell && first.starts_with('$') {
            let rest: Vec<&Word> = words.collect();
            let written: String = rest.iter().take(2).map(|w| w.text.as_str()).collect();
            let Some((name, glued)) = written.split_once('=') else {
                unread(self);
                return false;
            };
            let lower = name.to_ascii_lowercase();
            let Some(name) = lower.strip_prefix("$env:").map(|_| &name["$env:".len()..]) else {
                // A variable of the command itself: only worth a word where something uses it.
                return false;
            };
            let values: Vec<&&Word> = match rest.iter().position(|w| w.text == "=") {
                Some(at) => rest[at + 1..].iter().collect(),
                None => Vec::new(),
            };
            match values[..] {
                [one] if one.plain => self.set(name, &one.text),
                [] if rest.len() == 1 && rest[0].plain => self.set(name, glued),
                _ => unread(self),
            }
            return false;
        }
        while let Some(word) =
            words.next_if(|w| language == Language::Posix && assignment(w).is_some())
        {
            match assignment(word).filter(|_| word.plain) {
                Some((name, value)) => self.set(name, value),
                None => unread(self),
            }
        }
        let Some(program) = words.next() else {
            return false;
        };
        let Some((tool, _)) = tool_in(Some(&program.text), &[]).filter(|_| program.plain) else {
            unread(self);
            return false;
        };
        self.tool = Some(tool);
        self.program = Some(program.text.clone()).filter(|text| text.contains(['/', '\\']));
        for word in words {
            if HANDED_ON.contains(&word.text.as_str()) {
                continue;
            }
            if word.plain {
                self.args.push(word.text.clone());
            } else {
                unread(self);
            }
        }
        true
    }
}

fn read(text: &str, language: Language, of: Lookup<'_>) -> ShellCommand {
    let mut found = ShellCommand::default();
    for (line, words) in statements(text, language, of) {
        // What follows the tool puts back what was there before.
        if found.takes(line, &words, language) {
            break;
        }
    }
    found.unread.dedup();
    found
}

/// What the variables are worth that people write in such a command.
fn known(name: &str) -> Option<String> {
    let name = match name.to_ascii_lowercase().strip_prefix("env:") {
        Some(_) => &name["env:".len()..],
        None => name,
    };
    const PLACES: [&str; 6] = [
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
    ];
    let name = PLACES
        .into_iter()
        .find(|place| place.eq_ignore_ascii_case(name))?;
    let value = std::env::var(name).ok();
    value.or_else(|| std::env::var("USERPROFILE").ok().filter(|_| name == "HOME"))
}

/// The shells that are asked, one after the other, and how each says what a command is.
fn shells(name: &str) -> Vec<(String, Vec<String>, Language)> {
    if cfg!(windows) {
        let asks = format!(
            "[Console]::OutputEncoding = [Text.Encoding]::UTF8; $c = Get-Command -Name '{name}' -ErrorAction SilentlyContinue; if ($c.CommandType -eq 'Alias') {{ $c = $c.ResolvedCommand }}; if ($c.CommandType -eq 'Function') {{ $c.Definition }}"
        );
        let of = |program: &str| {
            let args = ["-NoLogo", "-NonInteractive", "-Command", &asks].map(str::to_owned);
            (program.to_owned(), args.to_vec(), Language::PowerShell)
        };
        return vec![of("pwsh"), of("powershell")];
    }
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_owned());
    let asks = format!("typeset -f {name} || alias {name}");
    vec![(
        shell,
        vec!["-i".to_owned(), "-c".to_owned(), asks],
        Language::Posix,
    )]
}

/// What `alias name` and `typeset -f name` print around the text itself.
fn itself<'a>(name: &str, printed: &'a str) -> &'a str {
    let text = printed.trim();
    let text = text.strip_prefix("alias ").unwrap_or(text);
    if let Some(alias) = text
        .strip_prefix(name)
        .and_then(|rest| rest.strip_prefix('='))
    {
        return alias.trim_matches('\'');
    }
    match text.strip_prefix(name) {
        Some(rest) if rest.trim_start().starts_with("()") => rest,
        _ => text,
    }
}

/// Asks the person's own shell for the text of `name` and reads it. The shell reads its person's own
/// settings for that, as with every new terminal; the command does not run. `None`: there is no such
/// one. `started` hears the process, as for [`crate::ask`].
pub fn shell_command(name: &str, folder: &Path, timeout: Duration) -> Option<ShellCommand> {
    if !is_command_name(name) {
        return None;
    }
    shells(name)
        .into_iter()
        .find_map(|(program, args, language)| {
            let mut command = quiet(Path::new(&program));
            command.args(args).current_dir(folder);
            let (_, printed) = said(command, timeout)?;
            let text = itself(name, &printed);
            (!text.trim().is_empty()).then(|| read(text, language, &known))
        })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn of(name: &str) -> Option<String> {
        let home = ["HOME", "env:USERPROFILE"].contains(&name);
        home.then(|| "/ev/ışık".to_owned())
    }

    fn power(text: &str) -> ShellCommand {
        read(text, Language::PowerShell, &of)
    }

    fn set(found: &ShellCommand) -> Vec<(&str, &str)> {
        found
            .variables
            .iter()
            .map(|(n, v)| (n.as_str(), v.as_str()))
            .collect()
    }

    /// AC-5: as people write it.
    #[test]
    fn a_function_of_powershell_is_read() {
        for text in [
            "$env:CLAUDE_CONFIG_DIR = \"$HOME\\.claude-demo\"\nclaude @args",
            "$env:CLAUDE_CONFIG_DIR=\"$env:USERPROFILE\\.claude-demo\"; & claude $args",
            "param()\n  # second account\n  $old = $env:CLAUDE_CONFIG_DIR\n  $env:CLAUDE_CONFIG_DIR = \"${HOME}\\.claude-demo\"\n  try { claude @args } finally { $env:CLAUDE_CONFIG_DIR = $old; Remove-Item Env:X }",
        ] {
            let found = power(text);
            assert_eq!(found.tool, Some(Provider::ClaudeCode), "{text}");
            assert_eq!(
                set(&found),
                [("CLAUDE_CONFIG_DIR", r"/ev/ışık\.claude-demo")],
                "{text}"
            );
            assert!(
                found.unread.is_empty() && found.args.is_empty() && found.program.is_none(),
                "{found:?}"
            );
        }
        let more = power(
            "$env:A = 'it; is {one}'\n& 'C:\\Tools of mine\\claude.exe' --model opus \"--add-dir=C:\\x y\" @args",
        );
        assert_eq!(
            more.program.as_deref(),
            Some(r"C:\Tools of mine\claude.exe")
        );
        assert_eq!(more.args, ["--model", "opus", r"--add-dir=C:\x y"]);
        assert_eq!(set(&more), [("A", "it; is {one}")]);
    }

    /// AC-5: nothing is guessed, and a key is not handed on.
    #[test]
    fn what_is_no_plain_value_is_told() {
        let text = "$env:CLAUDE_CONFIG_DIR = Join-Path $HOME '.claude-demo'\n$env:MY_AUTH_COOKIE = 'MARKED'\nSet-Something -Value MARKED\nclaude --name $(Get-Date)";
        let found = power(text);
        assert_eq!(found.tool, Some(Provider::ClaudeCode));
        assert!(found.variables.is_empty());
        assert_eq!(found.keys, ["MY_AUTH_COOKIE"]);
        let lines: Vec<u32> = found.unread.iter().map(|(line, _)| *line).collect();
        assert_eq!(lines, [1, 3, 4]);
        assert!(!format!("{found:?}").contains("MARKED"), "{found:?}");
        assert_eq!(power("Get-Date").tool, None);
    }

    #[test]
    fn a_function_and_an_alias_of_other_shells_are_read() {
        let posix = |text: &str| read(itself("claude-demo", text), Language::Posix, &of);
        for text in [
            "claude-demo () \n{ \n    CLAUDE_CONFIG_DIR=~/.claude-demo claude \"$@\"\n}",
            "claude-demo () {\n\texport CLAUDE_CONFIG_DIR=\"$HOME/.claude-demo\"\n\tclaude \"$@\"\n}",
            "alias claude-demo='CLAUDE_CONFIG_DIR=~/.claude-demo claude'",
            "claude-demo='CLAUDE_CONFIG_DIR=${HOME}/.claude-demo claude'",
        ] {
            let found = posix(text);
            assert_eq!(found.tool, Some(Provider::ClaudeCode), "{text}");
            assert_eq!(
                set(&found),
                [("CLAUDE_CONFIG_DIR", "/ev/ışık/.claude-demo")],
                "{text}: {found:?}"
            );
            assert!(found.unread.is_empty(), "{text}: {found:?}");
        }
        let found = posix("claude-demo () { CLAUDE_CONFIG_DIR=$(pwd)/x claude; }");
        assert!(found.variables.is_empty() && !found.unread.is_empty());
    }

    #[test]
    fn only_a_plain_name_reaches_a_shell() {
        for name in ["claude-demo", "ışık_2", "a.b"] {
            assert!(is_command_name(name), "{name}");
        }
        for name in ["", "-x", "a b", "a;b", "a'b", "$(x)", "a\nb", "../x"] {
            assert!(!is_command_name(name), "{name}");
            assert_eq!(shell_command(name, Path::new("."), Duration::ZERO), None);
        }
    }

    /// AC-5 with the real shell of this computer: the command is asked for and does not run.
    #[cfg(windows)]
    #[test]
    fn the_shell_says_what_a_command_is_and_does_not_run_it() {
        let dir = tempfile::tempdir().unwrap();
        // One that every PowerShell has as a function.
        let found = shell_command("cd..", dir.path(), Duration::from_secs(60));
        assert!(found.is_some_and(|one| one.tool.is_none()));
        assert_eq!(
            shell_command("no-such-command-here", dir.path(), Duration::from_secs(60)),
            None
        );
    }
}
