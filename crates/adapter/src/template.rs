//! What an agent is doing, read from its terminal screen with a template per tool
//! (`adapter-2`). A template is data: a new tool needs a file, not code. The screen is only
//! read; nothing on it is ever followed as an instruction (WR-SEC-06).

use std::path::Path;

use serde::{Deserialize, Serialize};

/// What the screen says the agent is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Thinking,
    /// Running a tool: a command, a file read, an edit.
    Tool,
    /// Busy with something the screen does not name, usually writing its answer.
    Working,
    /// A permission or another question for its owner.
    Waiting,
    /// No rule matched. Never means "safe to type into".
    Idle,
}

impl Stage {
    pub fn busy(self) -> bool {
        matches!(self, Stage::Thinking | Stage::Tool | Stage::Working)
    }
}

/// Matches when every text of `all`, one of `any` and a row starting with one of `row_starts`
/// are there; an empty list asks for nothing. Texts are compared in lower case.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    stage: Stage,
    #[serde(default)]
    all: Vec<String>,
    #[serde(default)]
    any: Vec<String>,
    /// `{spinner}` stands for the braille dots many tools turn while they work.
    #[serde(default)]
    row_starts: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Template {
    /// The stable name; a file with a built-in's id replaces it.
    pub id: String,
    /// The product's own name, for people.
    pub name: String,
    /// Program names without `.exe`.
    pub programs: Vec<String>,
    /// How many of the last non-empty rows are read.
    #[serde(default = "default_rows")]
    rows: usize,
    /// The first match wins. Without rules the general ones below are used.
    #[serde(default)]
    rules: Vec<Rule>,
}

fn default_rows() -> usize {
    14
}

/// The templates in use, and the files that could not be read.
#[derive(Debug, Clone, Default)]
pub struct Templates {
    pub list: Vec<Template>,
    pub broken: Vec<String>,
}

/// The dots (U+2800–U+28FF) that turn while a tool works.
fn is_spinner(c: char) -> bool {
    ('\u{2801}'..='\u{28ff}').contains(&c)
}

fn row_starts_with(row: &str, pattern: &str) -> bool {
    match pattern.split_once("{spinner}") {
        Some((before, after)) => row.strip_prefix(before).is_some_and(|rest| {
            let mut chars = rest.chars();
            chars.next().is_some_and(is_spinner) && chars.as_str().starts_with(after)
        }),
        None => row.starts_with(pattern),
    }
}

impl Rule {
    fn matches(&self, rows: &[String], text: &str) -> bool {
        let has = |s: &String| text.contains(&s.to_lowercase());
        let starts = |pattern: &String| {
            let pattern = pattern.to_lowercase();
            rows.iter().any(|row| row_starts_with(row, &pattern))
        };
        self.all.iter().all(has)
            && (self.any.is_empty() || self.any.iter().any(has))
            && (self.row_starts.is_empty() || self.row_starts.iter().any(starts))
    }
}

/// Rules for a tool whose file has none.
fn general_rules() -> Vec<Rule> {
    let working = |any: &[&str], row_starts: &[&str]| Rule {
        stage: Stage::Working,
        all: Vec::new(),
        any: any.iter().map(|s| (*s).to_owned()).collect(),
        row_starts: row_starts.iter().map(|s| (*s).to_owned()).collect(),
    };
    vec![
        working(&["esc to interrupt", "ctrl+c to interrupt"], &[]),
        working(&[], &["{spinner}"]),
    ]
}

impl Template {
    fn read(bytes: &[u8]) -> Option<Template> {
        let mut template: Template = serde_json::from_slice(bytes).ok()?;
        if template.rules.is_empty() {
            template.rules = general_rules();
        }
        Some(template)
    }

    /// The stage `screen` shows, one row per line; `None` when it is empty.
    pub fn stage(&self, screen: &str) -> Option<Stage> {
        let rows: Vec<String> = screen
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_lowercase)
            .collect();
        if rows.is_empty() {
            return None;
        }
        let rows = &rows[rows.len().saturating_sub(self.rows)..];
        let text = rows.join("\n");
        let rule = self.rules.iter().find(|r| r.matches(rows, &text));
        Some(rule.map_or(Stage::Idle, |r| r.stage))
    }
}

const BUILT_IN: [&str; 4] = [
    include_str!("../templates/claude-code.json"),
    include_str!("../templates/antigravity.json"),
    include_str!("../templates/opencode.json"),
    include_str!("../templates/codex.json"),
];

impl Templates {
    /// The built-in templates, then those in `folder` (`*.json`).
    pub fn load(folder: Option<&Path>) -> Templates {
        let mut found = Templates {
            list: BUILT_IN
                .iter()
                .filter_map(|text| Template::read(text.as_bytes()))
                .collect(),
            broken: Vec::new(),
        };
        let mut files: Vec<_> = folder
            .and_then(|f| std::fs::read_dir(f).ok())
            .into_iter()
            .flatten()
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .collect();
        files.sort();
        for file in files {
            let read = std::fs::read(&file).ok();
            match read.and_then(|bytes| Template::read(&bytes)) {
                Some(new) => {
                    found.list.retain(|t| t.id != new.id);
                    found.list.push(new);
                }
                None => found.broken.push(
                    file.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                ),
            }
        }
        found
    }

    /// The template of a program called `name` (`claude.exe`, `agy`, …).
    pub fn of_program(&self, name: &str) -> Option<&Template> {
        let lower = name.to_lowercase();
        let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
        let known = |t: &&Template| t.programs.iter().any(|p| p.to_lowercase() == stem);
        self.list.iter().find(known)
    }

    pub fn by_id(&self, id: &str) -> Option<&Template> {
        self.list.iter().find(|t| t.id == id)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn stage(program: &str, screen: &str) -> Option<Stage> {
        Templates::load(None)
            .of_program(program)
            .unwrap()
            .stage(screen)
    }

    // The screens below were taken from the tools themselves (Claude Code 2.1.355, OpenCode and
    // Antigravity of December 2026) with invented file names.

    #[test]
    fn claude_code_stages() {
        let bottom =
            "────────\n❯\n────────\n  ⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt";
        let at = |body: &str| stage("claude.exe", &format!("{body}\n{bottom}"));
        assert_eq!(
            at("❯ Read ayar.toml\n✢ Boondoggling… (1s · thinking)"),
            Some(Stage::Thinking)
        );
        assert_eq!(
            at(
                "● Reading ayar.toml\n  ⎿  ayar.toml\n✢ Boondoggling… (3s · ↓ 170 tokens · thought for 1s)"
            ),
            Some(Stage::Tool)
        );
        assert_eq!(
            at("● ayar.toml is a small settings file.\n✻ Boondoggling… (9s · ↓ 330 tokens)"),
            Some(Stage::Working)
        );
        let done = "● ayar.toml is a small settings file.\n✻ Brewed for 12s · done 13:28\n────\n❯\n────\n  ⏵⏵ auto mode on (shift+tab to cycle)";
        assert_eq!(stage("claude", done), Some(Stage::Idle));
        let asks = " Create file\n deneme.txt\n  1 merhaba\n Do you want to create deneme.txt?\n ❯ 1. Yes\n   3. No\n tab to amend · esc to cancel";
        assert_eq!(stage("claude", asks), Some(Stage::Waiting));
        let trust = " Trust this folder?\n ❯ No, exit\n   Yes, I trust this folder\n enter to confirm · esc to cancel";
        assert_eq!(stage("claude", trust), Some(Stage::Waiting));
    }

    #[test]
    fn a_question_inside_an_answer_is_not_a_prompt() {
        let prose = "● The script prints \"Do you want to continue?\" before it deletes.\n────\n❯\n────\n  ? for shortcuts";
        assert_eq!(stage("claude", prose), Some(Stage::Idle));
    }

    #[test]
    fn antigravity_stages() {
        let bottom = "────\n>\n────\nesc to cancel                      auto · high";
        let at = |body: &str| stage("agy.exe", &format!("{body}\n{bottom}"));
        assert_eq!(at("> soru\n⡿ Generating..."), Some(Stage::Thinking));
        assert_eq!(
            at("○ Running (ping)\n⣾ Running command... 1s"),
            Some(Stage::Tool)
        );
        assert_eq!(
            at("● Ran (ping) failed\n⡿ Trying again... 1s"),
            Some(Stage::Working)
        );
        let idle = "● Bitti.\n────\n>\n────\n? for shortcuts                    auto · high";
        assert_eq!(stage("agy", idle), Some(Stage::Idle));
        let trust = "Do you trust the contents of this project?\n> Yes, I trust this folder\n  No, exit\n  ↑/↓ Navigate · enter Confirm";
        assert_eq!(stage("agy", trust), Some(Stage::Waiting));
    }

    #[test]
    fn opencode_stages() {
        let bottom = "  ┃  Build · Model\n  ╹▀▀▀▀\n   ⬝■■■■⬝ esc interrupt        ctrl+p commands";
        assert_eq!(
            stage("opencode", &format!("  ┃  ⠧ ping -n 3 127.0.0.1\n{bottom}")),
            Some(Stage::Tool)
        );
        assert_eq!(
            stage("opencode", &format!("   Dosya açıklaması\n{bottom}")),
            Some(Stage::Working)
        );
        let asks = "  ┃  ⠧ ping -n 3 127.0.0.1\n  ┃  △ Permission required\n  ┃    → Edit ikinci.txt\n  ┃   Allow once   Always allow   Reject      ⇆ select  enter confirm";
        assert_eq!(stage("opencode", asks), Some(Stage::Waiting));
        let done = "     Build · Model · 11.5s · 65.1 tok/s\n  ┃\n  ╹▀▀▀▀\n   ctrl+p commands";
        assert_eq!(stage("opencode", done), Some(Stage::Idle));
    }

    #[test]
    fn codex_stages() {
        let at = |s: &str| stage("codex", s);
        let bottom = "▌ Working (8s • Esc to interrupt)";
        assert_eq!(
            at(&format!("• Running cargo test\n{bottom}")),
            Some(Stage::Tool)
        );
        assert_eq!(at(bottom), Some(Stage::Working));
        assert_eq!(
            at("Allow command?\n  $ rm -rf target\n  › Yes   No"),
            Some(Stage::Waiting)
        );
    }

    #[test]
    fn an_empty_screen_says_nothing_and_old_rows_do_not_count() {
        assert_eq!(stage("claude", "  \n\n "), None);
        let mut old = String::from("Do you want to proceed?\n❯ 1. Yes\n");
        for n in 0..20 {
            old.push_str(&format!("line {n}\n"));
        }
        assert_eq!(stage("claude", &old), Some(Stage::Idle));
    }

    #[test]
    fn a_file_adds_a_tool_or_replaces_a_built_in_one() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
        write(
            "yeni.json",
            r#"{"id": "yeni", "name": "Yeni CLI", "programs": ["yeni-cli"]}"#,
        );
        write(
            "codex.json",
            r#"{"id": "codex", "name": "Codex", "programs": ["codex"],
                "rules": [{"stage": "tool", "any": ["MEŞGUL"]}]}"#,
        );
        write("bozuk.json", "{bozuk");
        write("not.txt", "şablon değil");
        let found = Templates::load(Some(dir.path()));
        assert_eq!(found.broken, ["bozuk.json"]);
        let new = found.of_program("yeni-cli.exe").unwrap();
        // Without rules of its own, the general ones: a turning sign or "esc to interrupt".
        assert_eq!(new.stage("⠹ okuyor\n> "), Some(Stage::Working));
        assert_eq!(new.stage("Esc to interrupt"), Some(Stage::Working));
        assert_eq!(new.stage("hazır\n> "), Some(Stage::Idle));
        let codex = found.of_program("codex").unwrap();
        assert_eq!(codex.stage("meşgul"), Some(Stage::Tool));
        assert!(found.of_program("claude").is_some(), "the others stay");
        assert_eq!(found.list.iter().filter(|t| t.id == "codex").count(), 1);
    }

    #[test]
    fn every_built_in_template_is_read() {
        let built_in = Templates::load(None);
        assert!(built_in.broken.is_empty(), "{:?}", built_in.broken);
        for provider in crate::Provider::ALL {
            let template = built_in.by_id(provider.id()).unwrap();
            assert_eq!(template.programs, [provider.program()]);
            assert_eq!(template.name, provider.name());
        }
    }
}
