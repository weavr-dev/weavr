//! What a person set for an agent, as the command line of its tool (`adapter-20`).

use std::collections::BTreeMap;

use weavr_types::{ChatMode, Provider};

use crate::tools::of;

/// What can be set for a tool. Empty: it has no such choice.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Choices {
    pub efforts: &'static [&'static str],
    /// What it may do unasked, and its own options for that in a terminal.
    pub may: &'static [(ChatMode, &'static [&'static str])],
    /// The variable with the folder in which it keeps its login.
    pub home_variable: Option<&'static str>,
    /// Its model is no option of its line: it has to be made ready first.
    pub model_apart: bool,
}

impl Choices {
    pub fn modes(&self) -> Vec<ChatMode> {
        self.may.iter().map(|(mode, _)| *mode).collect()
    }
}

pub fn choices(tool: Option<Provider>) -> Choices {
    tool.map(|tool| of(tool).choices()).unwrap_or_default()
}

/// What stands before the model and the task of a new agent. What the tool has no option for is
/// left out: then it starts as the tool has it.
pub fn options_for(
    tool: Provider,
    effort: Option<&str>,
    may: Option<ChatMode>,
    args: &[String],
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Some(effort) = effort.filter(|e| choices(Some(tool)).efforts.contains(e)) {
        out.extend(["--effort".to_owned(), effort.to_owned()]);
    }
    let has = choices(Some(tool)).may;
    let may = has.iter().filter(|(mode, _)| Some(*mode) == may);
    out.extend(may.flat_map(|(_, words)| words.iter().map(|word| (*word).to_owned())));
    out.extend(args.iter().cloned());
    out
}

/// Options with which a tool asks for nothing, whatever follows them.
const ALL: [&str; 6] = [
    "--dangerously-skip-permissions",
    "--allow-dangerously-skip-permissions",
    "--dangerously-bypass-approvals-and-sandbox",
    "--yolo",
    "--full-auto",
    "--auto",
];
/// The same where the value says it.
const ALL_BY_VALUE: [(&str, &str); 4] = [
    ("--permission-mode", "bypassPermissions"),
    ("--sandbox", "danger-full-access"),
    ("-s", "danger-full-access"),
    ("--approval-mode", "yolo"),
];
/// Settings of a tool as a variable: they can allow everything, too.
const SETTINGS: [&str; 2] = ["OPENCODE_CONFIG_CONTENT", "OPENCODE_PERMISSION"];

/// Where the words begin and end in `args` that give full access.
fn giving_all(args: &[String]) -> Option<std::ops::Range<usize>> {
    args.iter().enumerate().find_map(|(at, word)| {
        let (name, value) = match word.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (word.as_str(), None),
        };
        if ALL.contains(&name) {
            return Some(at..at + 1);
        }
        let wide = ALL_BY_VALUE.iter().filter(|(option, _)| *option == name);
        let next = args.get(at + 1).map(String::as_str);
        wide.into_iter().find_map(|(_, wide)| match value {
            Some(value) => (value == *wide).then_some(at..at + 1),
            None => (next == Some(wide)).then_some(at..at + 2),
        })
    })
}

/// Whether these let the tool do everything without asking.
pub fn gives_all(args: &[String], variables: &BTreeMap<String, String>) -> bool {
    giving_all(args).is_some()
        || variables
            .keys()
            .any(|name| SETTINGS.contains(&name.as_str()))
}

/// The same without what gives full access: for an agent that no person started by hand (E-12).
pub fn without_all(args: &mut Vec<String>, variables: &mut BTreeMap<String, String>) {
    while let Some(place) = giving_all(args) {
        args.drain(place);
    }
    variables.retain(|name, _| !SETTINGS.contains(&name.as_str()));
}

/// Parts of names under which keys are kept, and beginnings of keys.
const NAMES: [&str; 8] = [
    "KEY",
    "TOKEN",
    "SECRET",
    "PASSWORD",
    "PASSWD",
    "CREDENTIAL",
    "AUTH",
    "COOKIE",
];
const BEGINNINGS: [&str; 8] = [
    "sk-",
    "ghp_",
    "gho_",
    concat!("github", "_pat_"),
    "xoxb-",
    "xoxp-",
    "AKIA",
    "eyJ",
];

/// Whether a variable seems to hold a key, which is written into no file (E-16).
pub fn looks_like_a_key(name: &str, value: &str) -> bool {
    let name = name.to_ascii_uppercase();
    let is_place = value.contains(['/', '\\']);
    let long = value.len() >= 32
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.=+".contains(&b));
    NAMES.iter().any(|part| name.contains(part))
        || BEGINNINGS.iter().any(|begin| value.starts_with(begin))
        || (long && !is_place)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    /// AC-1.
    #[test]
    fn each_choice_is_the_tools_own_option_and_none_is_none() {
        for tool in Provider::ALL {
            assert!(options_for(tool, None, None, &[]).is_empty(), "{tool:?}");
            for mode in choices(Some(tool)).modes() {
                let given = options_for(tool, None, Some(mode), &[]);
                assert!(!given.is_empty(), "{tool:?} {mode:?}");
                let all = gives_all(&given, &BTreeMap::new());
                assert_eq!(all, mode == ChatMode::All, "{tool:?} {mode:?}");
            }
        }
        let claude = options_for(
            Provider::ClaudeCode,
            Some("high"),
            Some(ChatMode::Plan),
            &words("--add-dir ../a"),
        );
        let line = "--effort high --permission-mode plan --add-dir ../a";
        assert_eq!(claude, words(line));
        // What the tool does not have changes nothing.
        let codex = options_for(Provider::Codex, Some("high"), Some(ChatMode::Edits), &[]);
        assert!(codex.is_empty());
    }

    /// AC-2, as far as the line goes.
    #[test]
    fn what_gives_full_access_is_found_and_taken_out() {
        let none = BTreeMap::new();
        for all in [
            "--dangerously-skip-permissions",
            "--model x --permission-mode bypassPermissions",
            "--permission-mode=bypassPermissions",
            "-s danger-full-access",
            "--auto",
        ] {
            let mut args = words(all);
            assert!(gives_all(&args, &none), "{all}");
            without_all(&mut args, &mut BTreeMap::new());
            assert!(!gives_all(&args, &none), "{all}");
        }
        let line = "--yolo --model x --sandbox danger-full-access --search --permission-mode plan";
        let mut args = words(line);
        let mut variables = BTreeMap::from([
            ("OPENCODE_PERMISSION".to_owned(), "{}".to_owned()),
            ("CLAUDE_CONFIG_DIR".to_owned(), "/x".to_owned()),
        ]);
        assert!(gives_all(&[], &variables));
        without_all(&mut args, &mut variables);
        assert_eq!(args, words("--model x --search --permission-mode plan"));
        assert_eq!(variables.len(), 1);
    }

    /// AC-6.
    #[test]
    fn a_key_is_known_by_its_name_or_its_look() {
        for (name, value) in [
            ("ANTHROPIC_API_KEY", "x"),
            ("my_token", "x"),
            ("OTHER", "sk-abc"),
            ("OTHER", &"a1".repeat(20)),
        ] {
            assert!(looks_like_a_key(name, value), "{name}");
        }
        for (name, value) in [
            (
                "CLAUDE_CONFIG_DIR",
                r"C:\Users\deniz\.claude-demo-with-a-long-name-of-its-own",
            ),
            ("HTTPS_PROXY", "http://localhost:8080"),
            ("LANG", "tr_TR.UTF-8"),
        ] {
            assert!(!looks_like_a_key(name, value), "{name}");
        }
    }
}
