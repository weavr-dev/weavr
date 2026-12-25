//! What a piece of background work did so far, as plain rows (`adapter-11`): the end of a file
//! its output goes to, or the steps in a subagent's own conversation. Only read, never written.

use std::path::Path;

use serde_json::Value;
use weavr_types::shown_text;

use crate::record::read_from;

/// The rows of a work that are shown.
const ROWS: usize = 300;
/// How much of an output's end they are taken from.
const OUTPUT: u64 = 256 * 1024;
/// The same of a conversation, whose lines carry more than what is shown.
const STEPS: u64 = 4 * 1024 * 1024;
/// How much of what a tool gave back is shown.
const RESULT_ROWS: usize = 8;
const ABOUT: usize = 4000;

/// The whole command or task, without what cannot be seen.
pub(crate) fn about(text: &str) -> Option<String> {
    let text: String = shown_text(text).chars().take(ABOUT).collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// What [`about`] kept, without a last word that may be cut.
pub(crate) fn whole_words(about: &str) -> &str {
    if about.chars().count() < ABOUT {
        return about;
    }
    about
        .rsplit_once(char::is_whitespace)
        .map_or("", |(kept, _)| kept)
}

/// The end of the output in `file`; nothing while there is none.
pub(crate) fn output(file: &Path) -> Vec<String> {
    let bytes = end_of(file, OUTPUT).unwrap_or_default();
    last(plain(&String::from_utf8_lossy(&bytes)))
}

/// The end of the conversation in `file`, one JSON value on each line, as `step` shows it.
pub(crate) fn steps(file: &Path, step: fn(&Value) -> Vec<String>) -> Vec<String> {
    let bytes = end_of(file, STEPS).unwrap_or_default();
    let lines = bytes.split(|b| *b == b'\n');
    let lines = lines.filter_map(|l| serde_json::from_slice::<Value>(l).ok());
    last(lines.flat_map(|l| step(&l)).collect())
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
    let given = given.and_then(crate::template::plain_name);
    let tool = crate::template::plain_name(tool).unwrap_or_default();
    vec![match given {
        Some(given) => format!("▸ {tool}: {given}"),
        None => format!("▸ {tool}"),
    }]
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

/// The last `most` bytes of `file`, from the start of a line.
fn end_of(file: &Path, most: u64) -> Option<Vec<u8>> {
    let from = std::fs::metadata(file).ok()?.len().saturating_sub(most);
    let mut bytes = read_from(file, from)?;
    if from > 0 {
        let whole = bytes.iter().position(|b| *b == b'\n').map_or(0, |i| i + 1);
        bytes.drain(..whole);
    }
    Some(bytes)
}

fn last(mut rows: Vec<String>) -> Vec<String> {
    let from = rows.len().saturating_sub(ROWS);
    rows.drain(..from);
    rows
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
    use super::*;

    /// AC-5.
    #[test]
    fn an_output_is_plain_rows_in_their_last_state() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("task.output");
        assert_eq!(output(&file), [""; 0], "nothing was written yet");
        let text = "\u{1b}[32mok\u{1b}[0m a.rs\r\n 10%\r 50%\r100%\n\u{1b}]0;title\u{7}\tdone \
            \u{202e}x\n\u{1b}[31";
        std::fs::write(&file, text).unwrap();
        assert_eq!(output(&file), ["ok a.rs", "100%", "    done x"]);
    }

    #[test]
    fn a_long_output_is_shown_from_its_end_and_from_a_whole_row() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("task.output");
        let text: String = (0..60_000).map(|n| format!("row {n}\n")).collect();
        assert!(text.len() as u64 > OUTPUT);
        std::fs::write(&file, text).unwrap();
        let rows = output(&file);
        assert_eq!(rows.len(), ROWS);
        assert_eq!(rows.last().unwrap(), "row 59999");
        assert_eq!(rows[0], "row 59700");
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
