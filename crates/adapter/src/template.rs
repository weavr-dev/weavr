//! What an agent is doing, read from its terminal screen with a template per tool
//! (`adapter-2`). A template is data: a new tool needs a file, not code. The screen is only
//! read; nothing on it is ever followed as an instruction (WR-SEC-06).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use weavr_types::Stage;

use crate::background::{Background, BackgroundRows};
use crate::procs::{ProcInfo, Script};
use crate::start::NoStart;

/// Matches when every text of `all`, one of `any` and a row starting with one of `row_starts`
/// are there; an empty list asks for nothing. Texts are compared in lower case, and one that the
/// window breaks into two rows is still found.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    /// `null`: a view its owner opened, behind which the agent may be doing anything.
    #[serde(deserialize_with = "Option::deserialize")]
    stage: Option<Stage>,
    /// Only while something else stands where the tool's input row is. A tool draws its questions
    /// there, so that an answer with the same words is not taken for one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    covered: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    all: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    any: Vec<String>,
    /// Patterns, see [`read_row`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    row_starts: Vec<String>,
    /// Patterns of the last rows, in their order. For a tool that draws nothing below its input
    /// row, where a sent message looks the same further up (`adapter-15`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    last_rows: Vec<String>,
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
    /// The folders its script lies in, for a tool that another program runs.
    #[serde(default)]
    scripts: Vec<String>,
    /// How the row a person types into looks. Without it nothing is ever typed into the tool.
    #[serde(default)]
    input: Option<InputRow>,
    /// How its answer is told from the rest of the screen.
    #[serde(default)]
    answer: AnswerRows,
    /// How it is started with a model and a first task (`adapter-10`).
    #[serde(default)]
    start: Option<Starting>,
    /// How many of the last non-empty rows are read.
    #[serde(default = "default_rows")]
    rows: usize,
    /// How it shows work that goes on after its turn ended.
    #[serde(default)]
    background: Option<BackgroundRows>,
    /// The first match wins. Without rules the general ones below are used.
    #[serde(default)]
    rules: Vec<Rule>,
    /// The person's own file that it was read from; `None` for a built-in one.
    #[serde(skip)]
    pub file: Option<PathBuf>,
}

/// What a template reads on a screen, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    /// `None` when the screen does not tell.
    pub stage: Option<Stage>,
    /// The first rule that fits; without one, a screen that is not empty shows an idle tool.
    pub rule: Option<Fitting>,
}

/// A rule, for whoever writes a template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fitting {
    /// Its place among the template's rules, from 1. A file without rules gets general ones.
    pub number: usize,
    /// The rule as JSON.
    pub words: String,
}

/// A file that is no template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Broken {
    pub file: String,
    pub reason: String,
}

/// The row a person types into: what stands before the cursor when nothing is typed, and how
/// the hint shown in an empty row is written ("dim", or a colour: "8", "#808080").
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct InputRow {
    /// One text, or several where the tool draws another sign on another terminal.
    #[serde(deserialize_with = "one_or_more")]
    prompt: Vec<String>,
    #[serde(default)]
    hint: String,
    /// What the hint begins with, for a tool that never leaves an empty row without it. There a
    /// row without these words is not known to be empty: the text may go on in the next row, or
    /// another view may stand here.
    #[serde(default)]
    says: Vec<String>,
}

/// What stands before a value in the one argument that carries it: `--model=` where the file
/// says `--model={model}`. A value of its own would be taken for an option when it looks like one.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Starting {
    /// What stands before everything else, such as a command of the tool (`adapter-15`).
    #[serde(default, deserialize_with = "plain_words")]
    first: Vec<String>,
    #[serde(default, deserialize_with = "before_model")]
    model: Option<BeforeModel>,
    /// Empty for `{task}` alone, which is put behind `--`. Without it the tool gets none.
    #[serde(default, deserialize_with = "before_task")]
    task: Option<String>,
}

/// How the option for the model stands before its name.
#[derive(Debug, Clone, PartialEq, Eq)]
enum BeforeModel {
    /// In the same argument: `--model=`.
    Joined(String),
    /// In one of its own, for a tool that does not read the other form. The name of a model never
    /// begins like an option, so it is not taken for one.
    Apart(String),
}

fn before_model<'de, D: serde::Deserializer<'de>>(
    read: D,
) -> Result<Option<BeforeModel>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Form {
        One(String),
        Two([String; 2]),
    }
    match Form::deserialize(read)? {
        Form::One(argument) => before(&argument, "{model}").map(|o| Some(BeforeModel::Joined(o))),
        Form::Two([option, value]) => {
            let is_option = option.len() > 1 && option.starts_with('-') && option != "--";
            let is_one = is_option && !option.contains(['=', ' ', '{']);
            if is_one && value == "{model}" {
                return Ok(Some(BeforeModel::Apart(option)));
            }
            Err(serde::de::Error::custom(format!(
                "`{option}`, `{value}` have to be written like `--option`, `{{model}}`"
            )))
        }
    }
}

fn before_task<'de, D: serde::Deserializer<'de>>(read: D) -> Result<Option<String>, D::Error> {
    before(&String::deserialize(read)?, "{task}").map(Some)
}

/// Words of the tool itself: neither options nor places for a value.
fn plain_words<'de, D: serde::Deserializer<'de>>(read: D) -> Result<Vec<String>, D::Error> {
    let words = Vec::<String>::deserialize(read)?;
    let is_plain = |word: &String| {
        word.starts_with(|c: char| c.is_ascii_alphanumeric())
            && word.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    match words.iter().find(|word| !is_plain(word)) {
        Some(bad) => Err(serde::de::Error::custom(format!(
            "`{bad}` in `first` is not a plain word"
        ))),
        None => Ok(words),
    }
}

fn before<E: serde::de::Error>(argument: &str, value: &str) -> Result<String, E> {
    let option = argument.strip_suffix(value).filter(|option| {
        let alone = value == "{task}" && option.is_empty();
        alone || (option.starts_with('-') && option.find('=') == Some(option.len() - 1))
    });
    option.map(str::to_owned).ok_or_else(|| {
        E::custom(format!(
            "`{argument}` has to be written like `--option={value}`"
        ))
    })
}

fn one_or_more<'de, D: serde::Deserializer<'de>>(read: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Texts {
        One(String),
        More(Vec<String>),
    }
    Ok(match Texts::deserialize(read)? {
        Texts::One(text) => vec![text],
        Texts::More(texts) => texts,
    })
}

impl InputRow {
    /// The sign that `row` starts with.
    fn sign(&self, row: &str) -> Option<&str> {
        let signs = self.prompt.iter().map(String::as_str);
        signs.into_iter().find(|p| row.trim_start().starts_with(p))
    }
}

/// What the row under the cursor is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// The input row, with nothing typed in it.
    Empty,
    /// The input row, with text its owner has not sent.
    Typed,
    /// Something else: a menu, another view, or a row Weavr does not know.
    Unseen,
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
    pub broken: Vec<Broken>,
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
    /// `text` is `rows` on one row; `covered`: the input row is not among them.
    fn matches(&self, rows: &[String], text: &str, covered: bool) -> bool {
        let has = |s: &String| text.contains(&s.to_lowercase());
        let starts = |pattern: &String| {
            let pattern = pattern.to_lowercase();
            rows.iter().any(|row| read_row(&pattern, row).is_some())
        };
        (covered || !self.covered)
            && self.all.iter().all(has)
            && (self.any.is_empty() || self.any.iter().any(has))
            && (self.row_starts.is_empty() || self.row_starts.iter().any(starts))
            && self.ends_as_said(rows)
    }

    fn ends_as_said(&self, rows: &[String]) -> bool {
        let Some(first) = rows.len().checked_sub(self.last_rows.len()) else {
            return false;
        };
        let last = self.last_rows.iter().zip(&rows[first..]);
        last.into_iter()
            .all(|(pattern, row)| read_row(&pattern.to_lowercase(), row).is_some())
    }
}

/// Rules for a tool whose file has none.
fn general_rules() -> Vec<Rule> {
    let working = |any: &[&str], row_starts: &[&str]| Rule {
        stage: Some(Stage::Working),
        covered: false,
        all: Vec::new(),
        any: any.iter().map(|s| (*s).to_owned()).collect(),
        row_starts: row_starts.iter().map(|s| (*s).to_owned()).collect(),
        last_rows: Vec::new(),
    };
    vec![
        working(&["esc to interrupt", "ctrl+c to interrupt"], &[]),
        working(&[], &["{spinner}"]),
    ]
}

impl Template {
    fn read(bytes: &[u8]) -> Result<Template, serde_json::Error> {
        let mut template: Template = serde_json::from_slice(bytes)?;
        if template.rules.is_empty() {
            template.rules = general_rules();
        }
        Ok(template)
    }

    /// Whether it says how its tool is started.
    pub fn starts(&self) -> bool {
        self.start.is_some() && !self.programs.is_empty()
    }

    /// Whether the program that would be started is on this computer.
    pub fn is_installed(&self) -> bool {
        let program = self.programs.first();
        program.is_some_and(|name| crate::program::is_there(&self.id, name))
    }

    /// The tool's own arguments for `model` and `task`.
    pub(crate) fn starting(
        &self,
        model: Option<&str>,
        task: Option<&str>,
    ) -> Result<Vec<String>, NoStart> {
        let start = self.start.as_ref().ok_or(NoStart::Refused)?;
        let mut args = start.first.clone();
        if let Some(model) = model {
            match start.model.as_ref().ok_or(NoStart::Model)? {
                BeforeModel::Joined(option) => args.push(format!("{option}{model}")),
                BeforeModel::Apart(option) => args.extend([option.clone(), model.to_owned()]),
            }
        }
        if let Some(task) = task {
            let option = start.task.as_ref().ok_or(NoStart::NoTask)?;
            args.extend(option.is_empty().then(|| "--".to_owned()));
            args.push(format!("{option}{task}"));
        }
        Ok(args)
    }

    /// Whether a question can be put to the tool where it is open.
    pub fn takes_questions(&self) -> bool {
        self.input.is_some()
    }

    /// Whether the input row is there and empty: `before` is its text left of the cursor and
    /// `after` the characters right of it with their style. Only into an empty one is anything
    /// typed, so never into a menu or into what its owner is writing.
    pub fn input_row<'a>(
        &self,
        before: &str,
        after: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Input {
        let Some(input) = &self.input else {
            return Input::Unseen;
        };
        let Some(sign) = input.sign(before) else {
            return Input::Unseen;
        };
        if before.trim() != sign {
            return Input::Typed;
        }
        // Other columns of the screen stand apart from the row by a gap.
        let mut gap = 0;
        let mut hint = String::new();
        for (text, style) in after {
            hint.push_str(text);
            if text.trim().is_empty() {
                gap += 1;
                if gap > 2 {
                    break;
                }
                continue;
            }
            gap = 0;
            if input.hint.is_empty() || style != input.hint {
                return Input::Typed;
            }
        }
        let known = |says: &String| hint.starts_with(says.as_str());
        match input.says.is_empty() || input.says.iter().any(known) {
            true => Input::Empty,
            false => Input::Unseen,
        }
    }

    /// The answer on the screen to the question `id`; `cursor` is the input row's place in
    /// `rows`. `None` when that may not be the answer and nothing else: the question has scrolled
    /// away, or something was typed in after it. A screen shows more than the answer, so a
    /// person looks at this one before it goes anywhere.
    pub fn answer(&self, rows: &[String], cursor: usize, id: &str) -> Option<String> {
        let above = &rows[..cursor.min(rows.len())];
        // What its owner sent begins as the input row does; a quoted row of an answer stands
        // further in.
        let input = rows.get(cursor).map_or("", String::as_str);
        let sign = self.input.as_ref().and_then(|i| i.sign(input));
        let indent = |row: &str| row.chars().take_while(|c| *c == ' ').count();
        let typed = |row: &str| -> Option<String> {
            let rest = row.trim_start().strip_prefix(sign?)?;
            (indent(row) <= indent(input)).then(|| rest.trim().to_owned())
        };
        let mark = crate::live::mark(id);
        let start = above.iter().rposition(|r| r.contains(&mark))?;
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
        let written = lines.iter().filter(|l| !l.is_empty());
        let margin = written.map(|l| indent(l)).min().unwrap_or(0);
        let lines = lines.iter().map(|l| l.chars().skip(margin).collect());
        let text = lines.collect::<Vec<String>>().join("\n");
        let text = crate::marks::without_end(text.trim());
        (!text.is_empty() && !typed_since).then(|| text.to_owned())
    }

    /// The stage `screen` shows, one row per line; `None` when it does not tell: it is empty, or
    /// its owner opened a view over it.
    pub fn stage(&self, screen: &str) -> Option<Stage> {
        match self.rule_for(screen)? {
            Some((_, rule)) => rule.stage,
            None => Some(Stage::Idle),
        }
    }

    /// Whether a rule says that this view hides what the tool does. An empty screen is no view.
    pub fn tells_nothing(&self, screen: &str) -> bool {
        let rule = self.rule_for(screen).flatten();
        rule.is_some_and(|(_, rule)| rule.stage.is_none())
    }

    /// The stage, and the rule that decided it.
    pub fn reading(&self, screen: &str) -> Reading {
        let rule = self.rule_for(screen).flatten();
        Reading {
            stage: self.stage(screen),
            rule: rule.map(|(at, rule)| Fitting {
                number: at + 1,
                words: serde_json::to_string(rule).unwrap_or_default(),
            }),
        }
    }

    /// The first rule that fits `screen`, and its place; `None` for an empty screen.
    fn rule_for(&self, screen: &str) -> Option<Option<(usize, &Rule)>> {
        let rows: Vec<String> = screen
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_lowercase)
            .collect();
        if rows.is_empty() {
            return None;
        }
        let covered = !self.shows_input(&rows);
        let rows = &rows[rows.len().saturating_sub(self.rows)..];
        let text = rows.join(" ");
        let mut rules = self.rules.iter().enumerate();
        Some(rules.find(|(_, r)| r.matches(rows, &text, covered)))
    }

    /// Whether the tool's input row is among `rows`. Never for a tool that is not known to have
    /// one.
    fn shows_input(&self, rows: &[String]) -> bool {
        let Some(shown) = &self.background else {
            return false;
        };
        let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
        shown.input_at(&rows, self.signs()).is_some()
    }

    fn signs(&self) -> &[String] {
        self.input.as_ref().map_or(&[][..], |i| &i.prompt)
    }

    /// The work `screen` shows in the background; `None` when it cannot be told now, as while a
    /// menu covers the place. A tool without a known way to show it has none.
    pub fn background(&self, screen: &str) -> Option<Background> {
        let Some(shown) = &self.background else {
            return Some(Background::default());
        };
        let rows: Vec<&str> = screen.lines().map(str::trim).collect();
        let rows: Vec<&str> = rows.into_iter().filter(|r| !r.is_empty()).collect();
        shown.read(&rows, self.signs())
    }
}

const BUILT_IN: &[&str] = &[
    include_str!("../templates/claude-code.json"),
    include_str!("../templates/antigravity.json"),
    include_str!("../templates/opencode.json"),
    include_str!("../templates/codex.json"),
    include_str!("../templates/qwen.json"),
    include_str!("../templates/gemini.json"),
    include_str!("../templates/copilot.json"),
    include_str!("../templates/cline.json"),
    include_str!("../templates/cursor.json"),
    include_str!("../templates/pi.json"),
    include_str!("../templates/goose.json"),
    include_str!("../templates/kimi.json"),
];

/// The text of the built-in template `id`, to begin a file of one's own with.
pub fn built_in(id: &str) -> Option<&'static str> {
    let is_it = |text: &&&str| Template::read(text.as_bytes()).is_ok_and(|t| t.id == id);
    BUILT_IN.iter().find(is_it).copied()
}

impl Templates {
    /// The built-in templates, then those in `folder` (`*.json`).
    pub fn load(folder: Option<&Path>) -> Templates {
        let mut found = Templates {
            list: BUILT_IN
                .iter()
                .filter_map(|text| Template::read(text.as_bytes()).ok())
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
            let read = std::fs::read(&file).map_err(|e| e.to_string());
            match read.and_then(|bytes| Template::read(&bytes).map_err(|e| e.to_string())) {
                Ok(mut new) => {
                    new.file = Some(file);
                    found.list.retain(|t| t.id != new.id);
                    found.list.push(new);
                }
                Err(reason) => {
                    let name = file.file_name().unwrap_or_default();
                    found.broken.push(Broken {
                        file: name.to_string_lossy().into_owned(),
                        reason,
                    });
                }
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

    /// The template of the tool that `process` is. A tool that is a script has the name of the
    /// program that runs it; then the command line tells, which `command_line` is asked for when
    /// the list of processes came without it. It is only compared, never kept.
    pub fn of_process(
        &self,
        process: &ProcInfo,
        command_line: impl Fn(u32) -> Option<String>,
    ) -> Option<&Template> {
        if let Some(found) = self.of_program(&process.name) {
            return Some(found);
        }
        let script = if !process.command_line.is_empty() {
            Script::of(&process.command_line)
        } else if Script::has_runner_name(&process.name) {
            Script::of(&command_line(process.pid)?)
        } else {
            None
        }?;
        self.of_script(&script)
    }

    fn of_script(&self, script: &Script) -> Option<&Template> {
        self.list.iter().find(|t| {
            t.scripts.iter().any(|f| script.is_in(f))
                || t.programs.iter().any(|p| script.is_called(p))
        })
    }

    /// The template of the tool that `program` with `args` runs, itself or as a script.
    pub(crate) fn started_by(&self, program: Option<&str>, args: &[String]) -> Option<&Template> {
        let name = program?.rsplit(['/', '\\']).next()?;
        let script = args.first().filter(|_| Script::has_runner_name(name));
        let of_script = || self.of_script(&Script::at(script?));
        self.of_program(name).or_else(of_script)
    }

    /// `args` without the task that a tool started from its template began with: that is not
    /// given a second time.
    pub fn without_task(&self, program: Option<&str>, args: &[String]) -> Vec<String> {
        let found = self.started_by(program, args);
        let start = found.and_then(|t| t.start.as_ref());
        let Some(task) = start.and_then(|start| start.task.as_ref()) else {
            return args.to_vec();
        };
        let own = args.iter().take_while(|word| *word != "--");
        let is_task = |word: &&String| !task.is_empty() && word.starts_with(task);
        own.filter(|word| !is_task(word)).cloned().collect()
    }

    pub fn by_id(&self, id: &str) -> Option<&Template> {
        self.list.iter().find(|t| t.id == id)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use serde_json::Value;

    use super::*;

    fn stage(program: &str, screen: &str) -> Option<Stage> {
        Templates::load(None)
            .of_program(program)
            .unwrap()
            .stage(screen)
    }

    /// `adapter-10` AC-1, AC-4.
    #[test]
    fn a_tool_is_started_as_its_template_says_and_gets_its_task_once() {
        let templates = Templates::load(None);
        let starts = templates.list.iter().filter(|t| t.starts());
        let mut ids: Vec<_> = starts.map(|t| t.id.as_str()).collect();
        ids.sort_unstable();
        assert_eq!(
            ids,
            ["copilot", "cursor", "gemini", "goose", "kimi", "pi", "qwen"]
        );
        for (id, option) in [
            ("qwen", "--prompt-interactive="),
            ("gemini", "--prompt-interactive="),
            ("copilot", "--interactive="),
        ] {
            let tool = templates.by_id(id).unwrap();
            let args = tool.starting(Some("m-1"), Some("--yolo; x")).unwrap();
            assert_eq!(
                args,
                ["--model=m-1".to_owned(), format!("{option}--yolo; x")]
            );
            assert_eq!(tool.starting(None, None).unwrap(), Vec::<String>::new());
            let left = templates.without_task(Some(id), &args);
            assert_eq!(left, ["--model=m-1"]);
        }
        // One that Node.js runs, and a program that is no tool.
        let script = r"C:\npm\node_modules\@qwen-code\qwen-code\cli.js";
        let args = [script, "--prompt-interactive=x"].map(str::to_owned);
        let node = Some(r"C:\nodejs\node.exe");
        assert_eq!(templates.without_task(node, &args), [script]);
        assert_eq!(templates.without_task(Some("cargo"), &args), args);
        assert_eq!(templates.without_task(None, &args), args);
    }

    /// `adapter-10` AC-2.
    #[test]
    fn a_way_to_start_that_could_turn_a_task_into_an_option_is_no_template() {
        let read = |start: &str| {
            let text =
                format!(r#"{{"id": "x", "name": "X", "programs": ["x"], "start": {start}}}"#);
            Template::read(text.as_bytes())
        };
        let alone = read(r#"{"task": "{task}"}"#).unwrap();
        let args = alone.starting(None, Some("--yolo")).unwrap();
        assert_eq!(args, ["--", "--yolo"]);
        assert_eq!(alone.starting(Some("m-1"), None), Err(NoStart::Model));
        let mut one = Templates::default();
        one.list.push(alone);
        assert_eq!(one.without_task(Some("x"), &args), Vec::<String>::new());
        for bad in [
            r#"{"task": "-i {task}"}"#,
            r#"{"task": "-i"}"#,
            r#"{"task": "run={task}"}"#,
            r#"{"task": "--a=b={task}"}"#,
            r#"{"task": "{task}", "model": "{model}"}"#,
            r#"{"task": "{task}", "shell": true}"#,
            r#"{"model": ["{model}", "--model"]}"#,
            r#"{"model": ["--model=", "{model}"]}"#,
            r#"{"model": ["--", "{model}"]}"#,
            r#"{"model": ["--model", "-{model}"]}"#,
            r#"{"model": ["--a", "--model", "{model}"]}"#,
            r#"{"first": ["--yolo"]}"#,
            r#"{"first": ["run {task}"]}"#,
            r#"{"first": [""]}"#,
        ] {
            assert!(read(bad).is_err(), "{bad}");
        }
    }

    /// `adapter-15`: a sent message further up looks like the input row, so only the end counts.
    #[test]
    fn a_rule_may_be_about_the_last_rows_alone() {
        let text = r#"{"id": "x", "name": "X", "programs": ["x"], "rules": [
            {"stage": "idle", "last_rows": ["--", "> "]}, {"stage": null}]}"#;
        let tool = Template::read(text.as_bytes()).unwrap();
        assert_eq!(tool.stage("--- 1%\n> fix it"), Some(Stage::Idle));
        assert_eq!(tool.stage("--- 1%\n> fix it\nHere it is"), None);
        assert_eq!(tool.stage("> fix it"), None, "one row is not two");
        assert_eq!(tool.stage("Here it is\n> a quoted row"), None);
    }

    /// `adapter-15` AC-7, AC-8.
    #[test]
    fn a_tool_may_have_words_before_and_take_no_task() {
        let read = |start: &str| {
            let text =
                format!(r#"{{"id": "x", "name": "X", "programs": ["x"], "start": {start}}}"#);
            Template::read(text.as_bytes()).unwrap()
        };
        let tool = read(r#"{"first": ["session"], "model": ["--model", "{model}"]}"#);
        assert!(tool.starts());
        assert_eq!(
            tool.starting(Some("m-1"), None).unwrap(),
            ["session", "--model", "m-1"]
        );
        assert_eq!(tool.starting(None, Some("fix")), Err(NoStart::NoTask));
        let mut one = Templates::default();
        one.list.push(tool);
        // Nothing of it was a task, whatever it looks like.
        let args = ["session", "--model", "m-1"].map(str::to_owned);
        assert_eq!(one.without_task(Some("x"), &args), args);
        assert_eq!(
            read("{}").starting(Some("m-1"), None),
            Err(NoStart::Model),
            "it says nothing of a model"
        );
    }

    /// `adapter-15` AC-7, AC-8: as each tool's own help and source say.
    #[test]
    fn the_arguments_of_cursor_pi_goose_and_kimi_code() {
        let templates = Templates::load(None);
        let args = |id: &str, model, task| templates.by_id(id).unwrap().starting(model, task);
        let words = |words: &[&str]| Ok(words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>());
        let (model, task) = (Some("m-1"), Some("--yolo; x"));
        assert_eq!(
            args("cursor", model, task),
            words(&["--model=m-1", "--", "--yolo; x"])
        );
        assert_eq!(args("pi", model, None), words(&["--model", "m-1"]));
        assert_eq!(args("goose", None, None), words(&["session"]));
        assert_eq!(args("goose", model, None), Err(NoStart::Model));
        assert_eq!(args("kimi", model, None), words(&["--model=m-1"]));
        for id in ["pi", "goose", "kimi"] {
            assert_eq!(args(id, None, task), Err(NoStart::NoTask), "{id}");
        }
        for (id, script) in [
            (
                "pi",
                r"C:\npm\node_modules\@earendil-works\pi-coding-agent\dist\bundle\cli.js",
            ),
            (
                "kimi",
                r"C:\npm\node_modules\@moonshot-ai\kimi-code\dist\main.mjs",
            ),
        ] {
            let found = templates.started_by(Some("node.exe"), &[script.to_owned()]);
            assert_eq!(found.map(|t| t.id.as_str()), Some(id));
        }
    }

    #[test]
    fn a_tool_that_runs_as_a_script_is_known_by_its_place() {
        let package = r"C:\npm\node_modules\@qwen-code\qwen-code\cli.js";
        let process = |name: &str, command_line: &str| crate::ProcInfo {
            pid: 7,
            parent: 1,
            name: name.into(),
            command_line: command_line.into(),
        };
        let templates = Templates::load(None);
        let id = |process: &crate::ProcInfo, line: Option<&str>| {
            let asked = std::cell::Cell::new(false);
            let line = |pid| {
                assert_eq!(pid, 7);
                asked.set(true);
                line.map(str::to_owned)
            };
            let found = templates.of_process(process, line).map(|t| t.id.clone());
            (found, asked.get())
        };
        let qwen = Some("qwen".to_owned());
        let line = format!("node.exe {package}");
        // Windows lists no command lines, so it is asked for; only for what runs scripts.
        assert_eq!(
            id(&process("node.exe", ""), Some(&line)),
            (qwen.clone(), true)
        );
        assert_eq!(id(&process("node.exe", ""), None), (None, true));
        assert_eq!(id(&process("cmd.exe", ""), Some(&line)), (None, false));
        let claude = Some("claude-code".to_owned());
        assert_eq!(id(&process("claude.exe", ""), None), (claude, false));
        let place = r"C:\Users\elif\AppData\Local\cursor-agent\versions\2026.12.15\index.js";
        let line = format!(r#""node.exe" "{place}" agent"#);
        let cursor = Some("cursor".to_owned());
        assert_eq!(id(&process("node.exe", ""), Some(&line)), (cursor, true));
        // Elsewhere it is in the list; Node.js gives its main thread another name there.
        for name in ["node", "MainThread"] {
            let listed = process(name, "node /usr/local/bin/qwen");
            assert_eq!(id(&listed, None), (qwen.clone(), false));
        }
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

    #[test]
    fn a_tools_own_words_in_an_answer_ask_nothing_while_its_input_row_is_there() {
        let at = |body: &str| {
            let input = "────\n❯\n────\n  ⏵⏵ auto mode on (shift+tab to cycle)";
            stage("claude", &format!("● {body}\n{input}"))
        };
        for body in [
            "Would you like to proceed?\n  1. Yes\n  2. No",
            "Its footer reads: enter to select, or esc\n  to cancel.",
            "Showing detailed transcript · esc to close",
        ] {
            assert_eq!(at(body), Some(Stage::Idle), "{body}");
        }
        let quoted = "  ┃  Questions about esc dismiss\n     OK\n  ┃\n  ╹▀▀▀▀\n   ctrl+p commands";
        assert_eq!(stage("opencode", quoted), Some(Stage::Idle));
        let agy = "  This needs you to decide.\n────\n>\n────\n? for shortcuts     auto · high";
        assert_eq!(stage("agy", agy), Some(Stage::Idle));
    }

    /// A subagent that waits for a permission while the main turn is over.
    #[test]
    fn antigravitys_flag_in_the_footer_means_its_owner() {
        let footer = "? for shortcuts   auto · high · 1 subagent · /agents · ⚑ 1 needs you";
        let screen = format!("  OK\n────\n>\n────\n{footer}");
        assert_eq!(stage("agy", &screen), Some(Stage::Waiting));
    }

    fn empty(program: &str, before: &str, after: &str, style: &str) -> bool {
        let templates = Templates::load(None);
        let cells: Vec<String> = after.chars().map(String::from).collect();
        let cells = cells.iter().map(|c| (c.as_str(), style));
        templates
            .of_program(program)
            .unwrap()
            .input_row(before, cells)
            == Input::Empty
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
            !empty("cursor-agent", "→ ", "", ""),
            "a tool whose row is not known"
        );
    }

    /// Claude Code 2.1.357 draws ">" where the terminal does not say that it knows "❯", as in
    /// a service that was not started from Windows Terminal.
    #[test]
    fn claude_codes_plain_sign_is_its_input_row_too() {
        assert!(empty("claude", ">\u{a0}", "      ", ""));
        assert!(empty("claude", ">\u{a0}", "Try \"fix lint errors\"", "dim"));
        assert!(!empty("claude", ">\u{a0}yarım", "", ""));
        assert!(!empty("claude", ">\u{a0}", "yarım", ""));
        assert!(!empty("claude", "  > 1. Çay", "", ""), "a menu");
        assert!(!empty("claude", "C:\\proje>", "", ""), "a shell");
    }

    #[test]
    fn a_row_with_text_is_told_from_one_that_is_not_there() {
        let templates = Templates::load(None);
        let claude = templates.of_program("claude").unwrap();
        let row = |before: &str| claude.input_row(before, []);
        assert_eq!(row(">\u{a0}"), Input::Empty);
        assert_eq!(row("❯\u{a0}yarım"), Input::Typed);
        assert_eq!(row("!\u{a0}"), Input::Unseen, "its shell mode");
        // Its transcript: the cursor is hidden at the end of the last row.
        let transcript = "  Showing detailed transcript · ctrl+o to toggle";
        assert_eq!(row(transcript), Input::Unseen);
        let cursor = templates.of_program("cursor-agent").unwrap();
        assert_eq!(cursor.input_row("→ ", []), Input::Unseen);
    }

    /// Rows of Codex 0.180.0, in panes of 30 to 100 columns. An empty row always has its hint.
    #[test]
    fn codexs_input_row_is_empty_only_with_its_own_hint() {
        let templates = Templates::load(None);
        let codex = templates.of_program("codex").unwrap();
        let row = |before: &str, after: &str, style: &str| {
            let cells: Vec<String> = after.chars().map(String::from).collect();
            codex.input_row(before, cells.iter().map(|c| (c.as_str(), style)))
        };
        let hint = "Ask Codex to do anything        ";
        assert_eq!(row("› ", hint, "dim"), Input::Empty);
        assert_eq!(
            row("› ", hint, ""),
            Input::Typed,
            "its owner typed the same"
        );
        assert_eq!(row("› yarım bir satır", "", ""), Input::Typed);
        assert_eq!(row("› ", "yarım bir satır", ""), Input::Typed);
        assert_eq!(row("› ", "", ""), Input::Unseen, "the text begins below");
        assert_eq!(row("  iki", "", ""), Input::Unseen, "its second row");
        assert_eq!(row("! ", "", ""), Input::Unseen, "its shell mode");
        assert_eq!(row("  enter select · esc back", "", ""), Input::Unseen);
        let other = "Viewing sub-agent — direct input is disabled";
        assert_eq!(row("› ", other, "dim"), Input::Unseen);
        assert!(codex.takes_questions());
    }

    /// Taken from Claude Code 2.1.357 with its plain signs, in panes of 34 to 120 columns.
    #[test]
    fn claude_codes_stages_with_its_plain_signs() {
        let rule = "────────────────────";
        let at = |body: &str, footer: &str| {
            let screen = format!("{body}\n{rule}\n>\u{a0}\n{rule}\n{footer}");
            stage("claude", &screen)
        };
        let auto = "  ⏵⏵ auto mode on (shift+tab to cycle)";
        let busy = "  ⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt";
        let asked = "  [weavr:req_1]\n\n";
        assert_eq!(
            at(
                &format!("{asked}✽ Harmonizing… (2s · ↓ 110 tokens · thinking)"),
                busy
            ),
            Some(Stage::Thinking)
        );
        assert_eq!(at("✽ Harmonizing…", busy), Some(Stage::Working));
        assert_eq!(
            at("● Bir limandır.\n\n✻ Churned for 3s · done 19:47", auto),
            Some(Stage::Idle)
        );
        assert_eq!(
            at(
                "● OK\n✻ Worked for 3s · done 19:48 · 1 shell still running",
                "  ⏵⏵ auto mode on · 1 shell · ↓ to manage"
            ),
            Some(Stage::Idle)
        );
        assert_eq!(
            at("✻ Sautéed for 17s · done 19:50", "  ⏵⏵ auto mode on"),
            Some(Stage::Idle)
        );
        let menu = "  Ask · İçecek\n  Çay mı kahve mi?\n  > 1. Çay\n    2. Kahve\n    3. Type something else\n  ↑/↓ to navigate · enter to select · esc to cancel";
        assert_eq!(stage("claude", menu), Some(Stage::Waiting));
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
        assert_eq!(opencode.input_row("  ┃  ", cells), Input::Empty);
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
        let agy = "> A question from @elif\n  │ Port?\n  [weavr:r]\n● Explored 1 file (ayar.toml) (ctrl+o to expand)\n\n▸ Thought for 3s, 430 tokens\n\n  The port is 8080.\n    - see ayar.toml\n\n────────\n> [here]\n────────";
        let wanted = "The port is 8080.\n  - see ayar.toml";
        assert_eq!(answer("agy", agy).as_deref(), Some(wanted));
        let claude = "❯ A question\n  [weavr:r]\n  Searched for 1 pattern, read 1 file (ctrl+o to expand)\n● It is 8080.\n  Really.\n✻ Crunched for 4s · done 16:31\n────\n❯ [here]";
        assert_eq!(
            answer("claude", claude).as_deref(),
            Some("It is 8080.\nReally.")
        );
        // Its plain signs; a quoted row in the answer is not taken for its owner's.
        let plain = "> A question\n  [weavr:r]\n● It is 8080.\n  > said so\n✻ Crunched for 4s · done 16:31\n────\n>\u{a0}[here]";
        assert_eq!(
            answer("claude", plain).as_deref(),
            Some("It is 8080.\n> said so")
        );
        let later =
            "> A question\n  [weavr:r]\n● Yanıt\n> kendi sorum\n● özel\n────\n>\u{a0}[here]";
        assert_eq!(answer("claude", later), None);
        let opencode = "  ┃  │ Port?                      Context\n  ┃  [weavr:r]                    13K tokens\n  ┃\n     → Explored: 1 read           $0.07\n     It is 8080.                  LSP\n     Build · Opus · 47.2 tok/s\n  ┃\n  ┃  [here]\n  ╹▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀";
        assert_eq!(answer("opencode", opencode).as_deref(), Some("It is 8080."));
    }

    #[test]
    fn an_answer_whose_question_scrolled_away_is_not_read() {
        assert_eq!(answer("agy", "  son satırlar\n────\n> [here]"), None);
    }

    #[test]
    fn neither_an_older_question_nor_what_its_owner_typed_is_taken_for_the_answer() {
        let old = "> A question\n  [weavr:old]\n  eski yanıt\n────\n> [here]";
        assert_eq!(answer("agy", old), None);
        let later = "> A question\n  [weavr:r]\n  yanıt\n> kendi sorum\n  özel\n────\n> [here]";
        assert_eq!(answer("agy", later), None);
        let quoting = "> A question\n  [weavr:r]\n  İşaret: [weavr:r2]\n  Son.\n────\n> [here]";
        assert_eq!(
            answer("agy", quoting).as_deref(),
            Some("İşaret: [weavr:r2]\nSon.")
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

    /// The words are from Codex's public source of December 2026; it was not run.
    #[test]
    fn codexs_questions_as_its_source_has_them() {
        for asks in [
            "  Would you like to run the following command?\n  $ cargo test\n› 1. Yes, proceed (y)\n  2. No, and tell Codex what to do differently (esc)\n  Press enter to confirm or esc to cancel",
            "  Question 1/2 (2 unanswered)\n  Which one?\n  › 1. A\n    2. B\n  tab to add notes | enter to submit answer\n  ←/→ to navigate questions | esc to interrupt",
            "  Submit with unanswered questions?\n  › 1. Proceed\n    2. Go back\n  Press enter to confirm or esc to go back",
            "  Implement this plan?\n› 1. Yes, implement this plan\n  2. No, stay in Plan mode\n  Press enter to confirm or esc to go back",
            "  Field 1/1\n  Allow this request?\n  › 1. Allow\n  enter to submit | esc to cancel",
            "  Folder access\n  /code/api\n  Trust this folder? Codex can read,\n  edit, and run files here.\n› 1. Trust and continue\n  2. Quit\n  enter continue · esc quit",
            "  Folder access\n  /code/api\n› 1. Open restricted\n  2. Back to Agent Command Center\n  enter continue · esc back",
        ] {
            assert_eq!(stage("codex", asks), Some(Stage::Waiting), "{asks}");
        }
        let transcript = "/ T R A N S C R I P T / / / /\n• Done.\n─────── 100% ─\n ↑/↓ to scroll · pgup/pg\n q close";
        assert_eq!(stage("codex", transcript), None, "a turn may go on behind");
        let subagent = "• Working (3s • esc to interrupt)\n────\n› Viewing sub-agent — direct input is disabled\n────\n  ← for agents";
        assert_eq!(stage("codex", subagent), None, "not the agent's own");
        let menu = "  Select Model\n› 1. One\n  2. Two\n  Press enter to confirm or esc to go back";
        assert_eq!(stage("codex", menu), Some(Stage::Idle), "its owner's menu");
    }

    /// From the words in its published package of December 2026; it was not run.
    #[test]
    fn cursors_stages_from_the_words_it_has() {
        let at = |s: &str| stage("cursor-agent", s);
        let asks = "  $ cargo test\n  Run this command?\n  → Run (once) (y)\n    Skip (esc or n)";
        assert_eq!(at(asks), Some(Stage::Waiting));
        let edit = "  Waiting for approval...\n  → Accept (y)\n    Reject (esc or n or p)";
        assert_eq!(at(edit), Some(Stage::Waiting));
        let works = "  ⬢ Reading files\n\n  → Add a follow-up      ctrl+c to stop";
        assert_eq!(at(works), Some(Stage::Working));
        assert_eq!(at("  Done.\n\n  → Add a follow-up"), Some(Stage::Idle));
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
        write(
            "eksik.json",
            r#"{"id": "eksik", "name": "Eksik", "programs": ["eksik"], "rules": [{"any": ["x"]}]}"#,
        );
        write("not.txt", "şablon değil");
        let found = Templates::load(Some(dir.path()));
        let broken: Vec<&str> = found.broken.iter().map(|b| b.file.as_str()).collect();
        assert_eq!(broken, ["bozuk.json", "eksik.json"]);
        assert!(
            found.broken[1].reason.contains("missing field"),
            "{found:?}"
        );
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

    #[test]
    fn the_rule_that_decided_is_named() {
        let screen = "● Bash(cargo test)\n\n✻ Working… (esc to interrupt)\n❯ ";
        let templates = Templates::load(None);
        let claude = templates.of_program("claude").unwrap();
        let read = claude.reading(screen);
        assert_eq!(read.stage, Some(Stage::Working));
        let rule = read.rule.unwrap();
        let words: Value = serde_json::from_str(&rule.words).unwrap();
        assert_eq!(words["any"][0], "esc to interrupt");
        assert_eq!(words["stage"], "working");
        assert!(words.get("all").is_none(), "only what it asks for: {words}");
        // Counted as they stand in the file.
        let rules: Value = serde_json::from_str(built_in("claude-code").unwrap()).unwrap();
        assert_eq!(rules["rules"][rule.number - 1]["any"], words["any"]);
        let idle = claude.reading("● OK\n❯ ");
        assert_eq!((idle.stage, idle.rule), (Some(Stage::Idle), None));
        assert_eq!(claude.reading("").stage, None);
    }

    #[test]
    fn a_template_knows_the_file_it_came_from_and_a_built_in_one_can_be_saved() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(built_in("nobody"), None);
        for template in Templates::load(None).list {
            assert_eq!(template.file, None);
            let text = built_in(&template.id).unwrap();
            std::fs::write(dir.path().join(format!("{}.json", template.id)), text).unwrap();
        }
        let own = Templates::load(Some(dir.path()));
        assert!(own.broken.is_empty(), "{:?}", own.broken);
        assert_eq!(own.list.len(), BUILT_IN.len());
        for template in own.list {
            let file = dir.path().join(format!("{}.json", template.id));
            assert_eq!(template.file, Some(file));
        }
    }
}
