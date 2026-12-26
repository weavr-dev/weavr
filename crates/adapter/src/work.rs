//! What a piece of background work did so far, as plain rows (`adapter-11`): the end of a file
//! its output goes to, or the steps in a subagent's own conversation. Only read, never written.

use std::path::Path;

use serde_json::Value;
use weavr_types::shown_text;

use crate::record::read_from;
use crate::template::plain_name;

/// The rows of a work that are shown.
const ROWS: usize = 300;
/// How much of an output's end they are taken from.
const OUTPUT: u64 = 256 * 1024;
/// The same of a conversation, whose lines carry more than what is shown.
const STEPS: u64 = 4 * 1024 * 1024;
/// How much of what a tool gave back is shown.
const RESULT_ROWS: usize = 8;
const ABOUT: usize = 4000;

/// The whole command or task, without what cannot be seen. One character more than is shown says
/// that it went on.
pub(crate) fn about(text: &str) -> Option<String> {
    let text = shown_text(text);
    let text: String = text.trim().chars().take(ABOUT + 1).collect();
    (!text.is_empty()).then_some(text)
}

/// What is shown of what [`about`] kept, and whether something is missing.
pub(crate) fn shown_about(about: Option<&str>) -> (Option<String>, bool) {
    let shown: Option<String> = about.map(|text| text.chars().take(ABOUT).collect());
    let cut = shown.as_deref() != about;
    (shown, cut)
}

/// What [`about`] kept, without a last word that may be cut.
pub(crate) fn whole_words(about: &str) -> &str {
    if about.chars().count() <= ABOUT {
        return about;
    }
    about
        .rsplit_once(char::is_whitespace)
        .map_or("", |(kept, _)| kept)
}

/// Rows from the end, and whether there were more before them.
pub(crate) type End = (Vec<String>, bool);

/// The end of the output in `file`; nothing while there is none.
pub(crate) fn output(file: &Path) -> End {
    let (bytes, cut) = end_of(file, OUTPUT).unwrap_or_default();
    last(plain(&String::from_utf8_lossy(&bytes)), cut)
}

/// The end of the conversation in `file`, one JSON value on each line, as `step` shows it.
pub(crate) fn steps(file: &Path, step: fn(&Value) -> Vec<String>) -> End {
    let (bytes, cut) = end_of(file, STEPS).unwrap_or_default();
    let lines = bytes.split(|b| *b == b'\n');
    let lines = lines.filter_map(|l| serde_json::from_slice::<Value>(l).ok());
    last(lines.flat_map(|l| step(&l)).collect(), cut)
}

/// What an agent wrote.
pub(crate) fn said(text: &str) -> Vec<String> {
    plain(text.trim())
}

/// A tool and the first thing it was given that says what it did with it.
pub(crate) fn used(tool: &str, input: &Value) -> Vec<String> {
    const TELLING: [&str; 12] = [
        "command",
        "CommandLine",
        "file_path",
        "Path",
        "pattern",
        "Query",
        "query",
        "url",
        "Url",
        "description",
        "prompt",
        "Prompt",
    ];
    let given = TELLING.iter().find_map(|key| input[*key].as_str());
    let given = given.and_then(plain_name);
    let tool = plain_name(tool).unwrap_or_default();
    vec![match given {
        Some(given) => format!("▸ {tool}: {given}"),
        None => format!("▸ {tool}"),
    }]
}

/// A step of a subagent in a few words (`adapter-11` K-7): its own description, or the tool with
/// the name of the file, or of the program of a command. The list is always in view, so it gets
/// neither the path nor the command.
pub(crate) fn doing(tool: &str, input: &Value) -> Option<String> {
    let plain = |text: &str| plain_name(&plain_text(text));
    // What a tool of another server is given has a meaning of its own there.
    let other = tool.strip_prefix("mcp__").and_then(|t| t.split_once("__"));
    if let Some((server, tool)) = other {
        return plain(&format!("{server}: {tool}"));
    }
    let text = |key: &str| input[key].as_str();
    if let Some(told) = text("description").or(text("summary")).and_then(plain) {
        return Some(told);
    }
    let file = text("file_path").or(text("notebook_path")).map(file_name);
    let given = file.or_else(|| program(text("command")?)).and_then(plain);
    match given {
        Some(given) => plain(&format!("{tool}: {given}")),
        None => plain(tool),
    }
}

/// The last part of a path of any system.
fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The name of the first program that `command` runs after it chose its folder and set its
/// variables. `None` where that is not certain, so that nothing else of the command is told.
fn program(command: &str) -> Option<&str> {
    let lines = command.lines().map(str::trim);
    let lines = lines.filter(|l| !l.starts_with('#'));
    let parts = lines.flat_map(|l| l.split(';')).flat_map(|p| p.split("&&"));
    for part in parts.map(str::trim).filter(|p| !p.is_empty()) {
        let first = part.split_whitespace().next()?;
        if !matches!(first, "cd" | "export") && !first.contains('=') {
            let name = file_name(first);
            let plain = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
            let begins = name.starts_with(|c: char| c.is_ascii_alphanumeric());
            let word = matches!(name, "for" | "while" | "until" | "if");
            return (begins && !word && name.chars().all(plain)).then_some(name);
        }
        // Cut within a value, what follows may be anything.
        let even = |sign: char| part.matches(sign).count() % 2 == 0;
        let closed = part.matches('(').count() == part.matches(')').count();
        if !(closed && ['"', '\'', '`'].into_iter().all(even)) || part.contains("<<") {
            return None;
        }
    }
    None
}

/// The beginning of what a tool gave back.
pub(crate) fn came_back(text: &str) -> Vec<String> {
    let rows = said(text);
    let more = rows.len() > RESULT_ROWS;
    let shown = rows.into_iter().take(RESULT_ROWS);
    let mut shown: Vec<String> = shown.map(|r| format!("  {r}")).collect();
    shown.extend(more.then(|| "  …".to_owned()));
    shown
}

/// The last `most` bytes of `file`, from the start of a line, and whether it has more.
fn end_of(file: &Path, most: u64) -> Option<(Vec<u8>, bool)> {
    let from = std::fs::metadata(file).ok()?.len().saturating_sub(most);
    let mut bytes = read_from(file, from)?;
    if from > 0 {
        let whole = bytes.iter().position(|b| *b == b'\n').map_or(0, |i| i + 1);
        bytes.drain(..whole);
    }
    Some((bytes, from > 0))
}

fn last(mut rows: Vec<String>, cut: bool) -> End {
    let from = rows.len().saturating_sub(ROWS);
    rows.drain(..from);
    (rows, cut || from > 0)
}

/// `text` as a terminal would leave it standing, one string for each row.
fn plain(text: &str) -> Vec<String> {
    let text = without_sequences(text);
    let row = |line: &str| {
        let line = line.trim_end_matches('\r');
        // A row that was written over shows what was written last.
        let line = line.rsplit('\r').next().unwrap_or(line);
        shown_text(line).replace('\t', "    ").trim_end().to_owned()
    };
    text.lines().map(row).collect()
}

/// `text` of a program as anybody may be shown it: without sequences for the terminal and without
/// what cannot be seen.
pub fn plain_text(text: &str) -> String {
    shown_text(&without_sequences(text))
}

/// Without colours, titles and movements of the cursor.
fn without_sequences(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('[') => {
                // Up to the letter that says what it does; a line end is not part of one.
                while let Some(c) = chars.next_if(|c| *c != '\n') {
                    if ('\u{40}'..='\u{7e}').contains(&c) {
                        break;
                    }
                }
            }
            Some(']' | 'P' | '_' | '^' | 'X') => {
                while let Some(c) = chars.next_if(|c| *c != '\n') {
                    if c == '\u{7}' {
                        break;
                    }
                    if c == '\u{1b}' {
                        chars.next_if_eq(&'\\');
                        break;
                    }
                }
            }
            Some('\n') => out.push('\n'),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use serde_json::json;

    use super::*;

    /// AC-5.
    #[test]
    fn an_output_is_plain_rows_in_their_last_state() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("task.output");
        assert_eq!(output(&file).0, [""; 0], "nothing was written yet");
        let text = "\u{1b}[32mok\u{1b}[0m a.rs\r\n 10%\r 50%\r100%\n\u{1b}]0;title\u{7}\tdone \
            \u{202e}x\n\u{1b}[31";
        std::fs::write(&file, text).unwrap();
        let rows = ["ok a.rs", "100%", "    done x"].map(String::from);
        assert_eq!(output(&file), (rows.to_vec(), false));
    }

    #[test]
    fn a_long_output_is_shown_from_its_end_and_from_a_whole_row() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("task.output");
        let text: String = (0..60_000).map(|n| format!("row {n}\n")).collect();
        assert!(text.len() as u64 > OUTPUT);
        std::fs::write(&file, text).unwrap();
        let (rows, cut) = output(&file);
        assert_eq!(rows.len(), ROWS);
        assert_eq!(rows.last().unwrap(), "row 59999");
        assert_eq!(rows[0], "row 59700");
        assert!(cut);
    }

    /// `remote-3` AC-8: at each limit nothing is missing, one above it something is, and that is
    /// said.
    #[test]
    fn what_was_cut_is_told() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("task.output");
        let rows = |number: usize| "x\n".repeat(number);
        // One row fills the file up, so that its number stays below the other limit.
        let long = |bytes: u64| {
            format!(
                "first\n{}\n",
                "x".repeat(usize::try_from(bytes).unwrap() - 7)
            )
        };
        for (text, cut) in [
            (rows(ROWS), false),
            (rows(ROWS + 1), true),
            (long(OUTPUT), false),
            (long(OUTPUT + 1), true),
        ] {
            std::fs::write(&file, &text).unwrap();
            assert_eq!(output(&file).1, cut, "{} bytes", text.len());
        }
        let line = |n: usize| json!(n).to_string() + "\n";
        for (number, cut) in [(ROWS, false), (ROWS + 1, true)] {
            std::fs::write(&file, (0..number).map(line).collect::<String>()).unwrap();
            assert_eq!(steps(&file, |v| vec![v.to_string()]).1, cut);
        }
        for (length, cut) in [(ABOUT, false), (ABOUT + 1, true), (3 * ABOUT, true)] {
            let kept = about(&format!(" {} ", "ş".repeat(length)));
            let (shown, missing) = shown_about(kept.as_deref());
            assert_eq!(shown.unwrap().chars().count(), ABOUT);
            assert_eq!(missing, cut, "{length}");
        }
        assert_eq!(shown_about(None), (None, false));
    }

    /// AC-6: the words of a step, whatever system its paths are from.
    #[test]
    fn a_step_is_told_by_its_description_or_by_a_name_and_never_by_a_path() {
        let told = |tool: &str, input: Value| doing(tool, &input).unwrap();
        let bash = |command: &str| told("Bash", json!({"command": command}));
        let both = json!({"command": "npm test", "description": "Run the tests"});
        assert_eq!(told("Bash", both), "Run the tests");
        assert_eq!(
            told("Read", json!({"file_path": "/shop/src/cart.rs"})),
            "Read: cart.rs"
        );
        assert_eq!(
            told("Read", json!({"file_path": "C:\\shop\\cart.rs"})),
            "Read: cart.rs"
        );
        assert_eq!(told("Read", json!({"file_path": "/shop/src/"})), "Read");
        assert_eq!(
            told("Grep", json!({"pattern": "total", "path": "/shop"})),
            "Grep"
        );
        let card = json!({"description": "Everything about the customer"});
        assert_eq!(told("mcp__board__add_card", card), "board: add_card");
        for (command, name) in [
            ("npm test -- --key abc", "Bash: npm"),
            ("cd \"/shop/my cart\" && /usr/bin/git status", "Bash: git"),
            (
                "# all of it\ncd shop; export KEY=abc\nA='b c' \nsh tools/x.sh",
                "Bash: sh",
            ),
            ("(npm test)", "Bash"),
            ("$TOOL --key abc", "Bash"),
            ("cd shop", "Bash"),
            // What stands in quotes is no program, wherever the command is cut.
            ("KEY=\"abc; def ghi\" npm test", "Bash"),
            ("cd 'a && b' && ls", "Bash"),
            ("A=$(node - <<'E'\nconst key = 1\nE\n)", "Bash"),
            ("export A=`cat <<E\nabc\nE\n`", "Bash"),
            // Behind the name of the program it does no harm.
            ("grep \"a; b\" cart.rs", "Bash: grep"),
            ("cat > a.txt <<'E'\nabc\nE", "Bash: cat"),
            ("# it's all; of it\nnpm test", "Bash: npm"),
            ("for f in *; do npm test; done", "Bash"),
            ("", "Bash"),
        ] {
            assert_eq!(bash(command), name, "{command}");
        }
    }

    /// AC-7.
    #[test]
    fn a_step_is_one_plain_row_of_limited_length() {
        let told = |name: &str| doing("Bash", &json!({"description": name}));
        let colours = "\u{1b}[31mRun\u{1b}[0m \u{202e}the\u{200b} tests\u{7}\r\nand more";
        assert_eq!(told(colours).as_deref(), Some("Run the tests"));
        let long = "x".repeat(300);
        let limit = plain_name(&long).unwrap().len();
        assert_eq!(told(&long).unwrap().len(), limit);
        let file = json!({"file_path": format!("/shop/{long}\n.rs")});
        let file = doing("Read", &file).unwrap();
        assert_eq!((file.len(), file.lines().count()), (limit, 1));
        // Without words of its own it is named by its tool.
        assert_eq!(told(" \u{1b}[0m ").as_deref(), Some("Bash"));
    }

    #[test]
    fn only_the_beginning_of_what_came_back_is_shown() {
        let text: String = (0..20).map(|n| format!("{n}\n")).collect();
        let rows = came_back(&text);
        assert_eq!(rows.len(), RESULT_ROWS + 1);
        assert_eq!((&*rows[0], &*rows[8]), ("  0", "  …"));
        assert_eq!(came_back("one"), ["  one"]);
    }
}
