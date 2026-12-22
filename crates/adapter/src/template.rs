//! What an agent is doing, read from its terminal screen with a template per tool
//! (`adapter-2`). A template is data: a new tool needs a file, not code. The screen is only
//! read; nothing on it is ever followed as an instruction (WR-SEC-06).

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::background::{Background, BackgroundRows};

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
    /// Patterns, see [`read_row`].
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
    /// How the row a person types into looks. Without it nothing is ever typed into the tool.
    #[serde(default)]
    input: Option<InputRow>,
    /// How its answer is told from the rest of the screen.
    #[serde(default)]
    answer: AnswerRows,
    /// How many of the last non-empty rows are read.
    #[serde(default = "default_rows")]
    rows: usize,
    /// How it shows work that goes on after its turn ended.
    #[serde(default)]
    background: Option<BackgroundRows>,
    /// The first match wins. Without rules the general ones below are used.
    #[serde(default)]
    rules: Vec<Rule>,
}

/// The row a person types into: what stands before the cursor when nothing is typed, and how
/// the hint shown in an empty row is written ("dim", or a colour: "8", "#808080").
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct InputRow {
    prompt: String,
    #[serde(default)]
    hint: String,
}

/// Rows between the question and the input row that are not the answer.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct AnswerRows {
    #[serde(default)]
    skip: Vec<String>,
    #[serde(default)]
    skip_starts: Vec<String>,
    /// The row starting with this ends where the conversation's column does.
    #[serde(default)]
    edge: Option<String>,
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

/// Longer names are cut; no list has room for more.
const NAME_LENGTH: usize = 80;

/// A name read from a screen or a record, on one row and fit to be shown.
pub(crate) fn plain_name(text: &str) -> Option<String> {
    let turns = |c: char| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let row = text.trim().lines().next()?;
    let kept = row.chars().filter(|c| !c.is_control() && !turns(*c));
    let name: String = kept.take(NAME_LENGTH).collect();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// The dots (U+2800–U+28FF) that turn while a tool works.
fn is_spinner(c: char) -> bool {
    ('\u{2801}'..='\u{28ff}').contains(&c)
}

/// Whether `row` starts like `pattern`, and the name in it. `{name}` is the name, `{skip}` any
/// other text, `{spinner}` one of the dots that turn and `{star}` one of Claude Code's turning
/// stars. A text goes on until what follows it in the pattern; at the pattern's end until a
/// gap, after which another column begins.
pub(crate) fn read_row(mut pattern: &str, mut row: &str) -> Option<Option<String>> {
    let mut name = None;
    while let Some((before, (what, next))) = pattern
        .split_once('{')
        .and_then(|(before, rest)| Some((before, rest.split_once('}')?)))
    {
        row = row.strip_prefix(before)?;
        pattern = next;
        match what {
            "spinner" => row = row.strip_prefix(is_spinner)?,
            "star" => row = row.strip_prefix(['·', '*', '✢', '✳', '✶', '✻', '✽'])?,
            _ => {
                row = row.trim_start();
                let end = match next.split('{').next() {
                    Some("") | None => row.find("  ").unwrap_or(row.len()),
                    Some(until) => row.find(until)?,
                };
                if what == "name" {
                    name = plain_name(&row[..end]);
                }
                row = &row[end..];
            }
        }
    }
    row.starts_with(pattern).then_some(name)
}

impl Rule {
    fn matches(&self, rows: &[String], text: &str) -> bool {
        let has = |s: &String| text.contains(&s.to_lowercase());
        let starts = |pattern: &String| {
            let pattern = pattern.to_lowercase();
            rows.iter().any(|row| read_row(&pattern, row).is_some())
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

    /// Whether a question can be put to the tool where it is open.
    pub fn takes_questions(&self) -> bool {
        self.input.is_some()
    }

    /// Whether the input row is there and empty: `before` is its text left of the cursor and
    /// `after` the characters right of it with their style. A row that is not recognised counts
    /// as not empty, so nothing is typed into a prompt or into what its owner is writing.
    pub fn input_empty<'a>(
        &self,
        before: &str,
        after: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> bool {
        let Some(input) = &self.input else {
            return false;
        };
        if before.trim() != input.prompt {
            return false;
        }
        // Other columns of the screen stand apart from the row by a gap.
        let mut gap = 0;
        for (text, style) in after {
            if text.trim().is_empty() {
                gap += 1;
                if gap > 2 {
                    break;
                }
                continue;
            }
            gap = 0;
            if input.hint.is_empty() || style != input.hint {
                return false;
            }
        }
        true
    }

    /// The answer on the screen to the question `id`; `cursor` is the input row's place in
    /// `rows`. `None` when that may not be the answer and nothing else: the question has scrolled
    /// away, or something was typed in after it. A screen shows more than the answer, so a
    /// person looks at this one before it goes anywhere.
    pub fn answer(&self, rows: &[String], cursor: usize, id: &str) -> Option<String> {
        let above = &rows[..cursor.min(rows.len())];
        let prompt = self.input.as_ref().map_or("", |i| i.prompt.as_str());
        let typed = |row: &str| -> Option<String> {
            let rest = row.trim_start().strip_prefix(prompt)?;
            Some(rest.trim().to_owned())
        };
        let ends = |row: &String| {
            let inside = typed(row).unwrap_or_else(|| row.trim().to_owned());
            inside.starts_with(crate::live::END)
        };
        let mark = format!("id=\"{id}\"");
        let asked = above.iter().rposition(|r| r.contains(&mark));
        let start = asked.and_then(|a| above[a..].iter().position(ends).map(|e| a + e))?;
        let edge = self.answer.edge.as_deref();
        let edge = edge.and_then(|e| rows.iter().rev().find(|r| r.trim_start().starts_with(e)));
        let width = edge.map_or(usize::MAX, |r| r.trim_end().chars().count());
        let body: Vec<String> = above[start + 1..]
            .iter()
            .map(|r| r.chars().take(width).collect::<String>())
            .map(|r| r.trim_end().to_owned())
            .collect();
        let typed_since = body.iter().filter_map(|r| typed(r)).any(|t| !t.is_empty());
        let kept = |row: &&String| {
            let text = row.trim_start();
            let rule = !text.is_empty() && text.chars().all(|c| "─━═▀".contains(c));
            let starts = |s: &String| text.starts_with(s.trim_end());
            !(rule
                || self.answer.skip.iter().any(|s| text.contains(s.as_str()))
                || self.answer.skip_starts.iter().any(starts))
        };
        // The dot some tools put before an answer is not part of it.
        let lines = body
            .iter()
            .filter(kept)
            .map(|l| match l.strip_prefix("● ") {
                Some(rest) => format!("  {rest}"),
                None => l.clone(),
            });
        let lines: Vec<String> = lines.collect();
        let indent = |l: &String| l.chars().take_while(|c| *c == ' ').count();
        let written = lines.iter().filter(|l| !l.is_empty());
        let margin = written.map(indent).min().unwrap_or(0);
        let lines = lines.iter().map(|l| l.chars().skip(margin).collect());
        let text = lines.collect::<Vec<String>>().join("\n");
        let text = text.trim();
        (!text.is_empty() && !typed_since).then(|| text.to_owned())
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

    /// The work `screen` shows in the background; `None` when it cannot be told now, as while a
    /// menu covers the place. A tool without a known way to show it has none.
    pub fn background(&self, screen: &str) -> Option<Background> {
        let Some(shown) = &self.background else {
            return Some(Background::default());
        };
        let rows: Vec<&str> = screen.lines().map(str::trim).collect();
        let rows: Vec<&str> = rows.into_iter().filter(|r| !r.is_empty()).collect();
        let prompt = self.input.as_ref().map_or("", |i| i.prompt.as_str());
        shown.read(&rows, prompt)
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

    /// Work in the background takes the footer's room, and "esc to interrupt" is cut away first.
    #[test]
    fn a_working_claude_code_in_a_narrow_pane_is_not_idle() {
        let at = |row: &str| {
            let footer = "  ⏵⏵ auto mode on · 7 background tasks · /tasks to see …";
            stage("claude", &format!("● OK\n{row}\n────\n❯\n────\n{footer}"))
        };
        for row in [
            "* Perusing… (5s · ↓ 471 tokens)",
            "✶ Reading the files… (running PostToolUse hook · 28s)",
        ] {
            assert_eq!(at(row), Some(Stage::Working), "{row}");
        }
        for row in [
            "✻ Cooked for 2m 58s · done 18:09 · 1 shell still running",
            "- Bir… (iki)",
        ] {
            assert_eq!(at(row), Some(Stage::Idle), "{row}");
        }
    }

    #[test]
    fn a_question_inside_an_answer_is_not_a_prompt() {
        let prose = "● The script prints \"Do you want to continue?\" before it deletes.\n────\n❯\n────\n  ? for shortcuts";
        assert_eq!(stage("claude", prose), Some(Stage::Idle));
    }

    fn empty(program: &str, before: &str, after: &str, style: &str) -> bool {
        let templates = Templates::load(None);
        let cells: Vec<String> = after.chars().map(String::from).collect();
        let cells = cells.iter().map(|c| (c.as_str(), style));
        templates
            .of_program(program)
            .unwrap()
            .input_empty(before, cells)
    }

    // The rows below are those of the real tools (Claude Code 2.1.355, Antigravity 1.6.2,
    // OpenCode 2.0.32).
    #[test]
    fn only_an_empty_input_row_can_be_typed_into() {
        assert!(empty("claude", "❯\u{a0}", "   ", ""));
        assert!(empty(
            "claude",
            "❯\u{a0}",
            "Try \"how does <filepath> work?\"",
            "dim"
        ));
        assert!(
            !empty("claude", "❯\u{a0}yarım metin", "", ""),
            "half a sentence"
        );
        assert!(
            !empty("claude", "❯\u{a0}", "yarım metin", ""),
            "with the cursor at its start"
        );
        assert!(!empty("claude", "!\u{a0}", "", ""), "its shell mode");
        assert!(!empty("claude", " ❯ 1. Yes", "", ""), "a menu");
        assert!(!empty("claude", "C:\\proje>", "", ""), "a shell");
        assert!(empty("agy", "> ", "Auto mode: edits & safe commands", "8"));
        assert!(!empty("agy", "> ", "yarım", ""));
        assert!(empty(
            "opencode",
            "             ┃  ",
            "Ask anything…      Context 13K",
            "#808080"
        ));
        assert!(
            !empty("codex", "› ", "", ""),
            "a tool whose row is not known"
        );
    }

    #[test]
    fn another_column_does_not_make_the_row_look_full() {
        let templates = Templates::load(None);
        let opencode = templates.of_program("opencode").unwrap();
        let cells = [
            ("A", "#808080"),
            (" ", ""),
            (" ", ""),
            (" ", ""),
            ("C", "#eeeeee"),
        ];
        assert!(opencode.input_empty("  ┃  ", cells));
    }

    fn answer(program: &str, screen: &str) -> Option<String> {
        let rows: Vec<String> = screen.lines().map(str::to_owned).collect();
        let cursor = rows.iter().rposition(|r| r.contains("[here]")).unwrap();
        let templates = Templates::load(None);
        templates
            .of_program(program)
            .unwrap()
            .answer(&rows, cursor, "r")
    }

    #[test]
    fn the_answer_is_read_from_the_screen() {
        let agy = "> A question from @elif\n  <WR id=\"r\"><Q>Port?</Q>\n  </WR>\n● Explored 1 file (ayar.toml) (ctrl+o to expand)\n\n▸ Thought for 3s, 430 tokens\n\n  The port is 8080.\n    - see ayar.toml\n\n────────\n> [here]\n────────";
        let wanted = "The port is 8080.\n  - see ayar.toml";
        assert_eq!(answer("agy", agy).as_deref(), Some(wanted));
        let claude = "❯ A question\n  <WR id=\"r\">\n  </WR>\n  Searched for 1 pattern, read 1 file (ctrl+o to expand)\n● It is 8080.\n  Really.\n✻ Crunched for 4s · done 16:31\n────\n❯ [here]";
        assert_eq!(
            answer("claude", claude).as_deref(),
            Some("It is 8080.\nReally.")
        );
        let opencode = "  ┃  <WR id=\"r\">                 Context\n  ┃  </WR>                        13K tokens\n  ┃\n     → Explored: 1 read           $0.07\n     It is 8080.                  LSP\n     Build · Opus · 47.2 tok/s\n  ┃\n  ┃  [here]\n  ╹▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀";
        assert_eq!(answer("opencode", opencode).as_deref(), Some("It is 8080."));
    }

    #[test]
    fn an_answer_whose_question_scrolled_away_is_not_read() {
        assert_eq!(answer("agy", "  son satırlar\n────\n> [here]"), None);
    }

    #[test]
    fn neither_an_older_question_nor_what_its_owner_typed_is_taken_for_the_answer() {
        let old = "> A question\n  <WR id=\"old\">\n  </WR>\n  eski yanıt\n────\n> [here]";
        assert_eq!(answer("agy", old), None);
        let later = "> A question\n  <WR id=\"r\">\n  </WR>\n  yanıt\n> kendi sorum\n  özel\n────\n> [here]";
        assert_eq!(answer("agy", later), None);
        let quoting =
            "> A question\n  <WR id=\"r\">\n  </WR>\n  İşaret: </WR>\n  Son.\n────\n> [here]";
        assert_eq!(
            answer("agy", quoting).as_deref(),
            Some("İşaret: </WR>\nSon.")
        );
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
        let asks = "● Ran 2 commands (ping ×2)\nCommand\n────\nRequesting permission for:\n   ping\nRun this command?\n> 1. Yes, run command\n  4. No, cancel\n  ↑/↓ Navigate · tab Amend · ctrl+g edit/expand command\nesc to cancel      auto · high · ⚑ 1 needs you";
        assert_eq!(stage("agy", asks), Some(Stage::Waiting));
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
