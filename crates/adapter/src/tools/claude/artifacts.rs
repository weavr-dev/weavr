//! What Claude Code publishes, from the record of its conversation and of its subagents. Tried with
//! the records of 2.1.358 on 2027-01-01.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::artifacts::{Published, Publishes};
use crate::record::{inside, texts};

/// Its own tool, and the end of the name of the one that a server of it brings.
const OWN: &str = "Artifact";
const OF_SERVER: &str = "__publish_files";
/// Less than this is read in one look; the rest in the next one.
const AT_ONCE: u64 = 16 << 20;
const MOST_FILES: usize = 50;
const LONGEST_TITLE: usize = 200;

#[derive(Debug, Default)]
pub(super) struct ClaudePublishes {
    conversation: String,
    record: Option<PathBuf>,
    /// How far each record was read.
    read: HashMap<PathBuf, u64>,
    /// What is being published: the title and files of a call that has no result yet.
    calls: HashMap<String, Published>,
}

impl Publishes for ClaudePublishes {
    fn read(&mut self, home: &Path, pid: u32) -> Vec<Published> {
        // One that is gone may have published something before it went.
        let open = super::claude_open(home, pid).filter(|id| super::resume::is_id(id));
        let id = open.unwrap_or_else(|| self.conversation.clone());
        if id.is_empty() {
            return Vec::new();
        }
        // What the conversation had before is not news; nor is that of the first one that is seen.
        if self.conversation != id {
            *self = ClaudePublishes {
                conversation: id,
                ..ClaudePublishes::default()
            };
        }
        if self.record.is_none() {
            let name = format!("{}.jsonl", self.conversation);
            let mut folders = inside(&crate::claude_dir(home).join("projects"));
            self.record = folders.find_map(|f| Some(f.join(&name)).filter(|f| f.is_file()));
        }
        let Some(record) = self.record.clone() else {
            return Vec::new();
        };
        let first = self.read.is_empty();
        let below = inside(&record.with_extension("").join("subagents"));
        let below = below.filter(|f| f.extension().is_some_and(|e| e == "jsonl"));
        let mut found = Vec::new();
        for file in std::iter::once(record).chain(below) {
            let long = std::fs::metadata(&file).map_or(0, |m| m.len());
            // A subagent that comes later is new from its first line.
            let from = *self
                .read
                .entry(file.clone())
                .or_insert(if first { long } else { 0 });
            if long > from {
                let to = self.lines(&file, from, &mut found);
                self.read.insert(file, to);
            }
        }
        found
    }
}

impl ClaudePublishes {
    /// Reads the whole lines behind `from`, and says where it stopped.
    fn lines(&mut self, file: &Path, from: u64, found: &mut Vec<Published>) -> u64 {
        let Ok(mut file) = std::fs::File::open(file) else {
            return from;
        };
        if file.seek(SeekFrom::Start(from)).is_err() {
            return from;
        }
        let (mut file, mut at, mut line) = (BufReader::new(file), from, Vec::new());
        while at - from < AT_ONCE {
            line.clear();
            match file.read_until(b'\n', &mut line) {
                Ok(read) if line.ends_with(b"\n") => at += read as u64,
                _ => break,
            }
            // Most lines are about something else, and some are large.
            let about = |word: &str| line.windows(word.len()).any(|w| w == word.as_bytes());
            let waits = !self.calls.is_empty() && about("tool_result");
            if waits || about(OF_SERVER) || about("\"Artifact\"") {
                let value = serde_json::from_slice(&line).unwrap_or_default();
                found.extend(self.hear(&value));
            }
        }
        at
    }

    fn hear(&mut self, line: &Value) -> Vec<Published> {
        let blocks = line["message"]["content"].as_array();
        let blocks = blocks.into_iter().flatten();
        let heard = blocks.filter_map(|block| match block["type"].as_str()? {
            "tool_use" => {
                let call = call(block["name"].as_str()?, &block["input"])?;
                self.calls.insert(block["id"].as_str()?.to_owned(), call);
                None
            }
            "tool_result" => {
                // Said twice, it is there only once.
                let call = self.calls.remove(block["tool_use_id"].as_str()?)?;
                (block["is_error"] != true).then(|| result(call, block, &line["toolUseResult"]))?
            }
            _ => None,
        });
        heard.collect()
    }
}

/// A call that publishes files of this computer.
fn call(name: &str, input: &Value) -> Option<Published> {
    let title = input["title"].as_str().unwrap_or_default();
    let files: Vec<(String, PathBuf)> = if name == OWN {
        if !matches!(input["action"].as_str(), None | Some("publish")) {
            return None;
        }
        let path = PathBuf::from(input["file_path"].as_str()?);
        let name = path.file_name()?.to_string_lossy().into_owned();
        vec![(name, path)]
    } else if name.ends_with(OF_SERVER) {
        let files = input["files"].as_array()?.iter().take(MOST_FILES);
        let files = files.filter_map(|file| {
            Some((
                file["as"].as_str()?.to_owned(),
                file["path"].as_str()?.into(),
            ))
        });
        let mut files: Vec<(String, PathBuf)> = files.collect();
        files.sort_by_key(|(name, _)| name != "index.html");
        files
    } else {
        return None;
    };
    (!files.is_empty()).then(|| Published {
        title: title.to_owned(),
        url: None,
        files,
    })
}

/// What the tool said of it. Without an address it was not published.
fn result(mut call: Published, block: &Value, own: &Value) -> Option<Published> {
    let words = match &block["content"] {
        Value::String(words) => words.clone(),
        blocks => texts(blocks),
    };
    let said: Value = serde_json::from_str(&words).unwrap_or_default();
    let told = |name: &str| own[name].as_str().or_else(|| said[name].as_str());
    let url = told("url").filter(|url| url.starts_with("https://"))?;
    call.url = Some(url.to_owned());
    if let Some(title) = told("title").filter(|title| !title.trim().is_empty()) {
        call.title = title.to_owned();
    }
    if call.title.trim().is_empty() {
        call.title = call.files.first().map(|(name, _)| name.clone())?;
    }
    call.title = weavr_types::shown_text(&call.title).replace('\n', " ");
    call.title = call.title.chars().take(LONGEST_TITLE).collect();
    Some(call)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::io::Write;

    use serde_json::json;

    use super::*;

    const ID: &str = "11111111-2222-4333-8444-555555555555";

    fn uses(id: &str, name: &str, input: &Value) -> Value {
        json!({"message": {"content": [{"type": "tool_use", "id": id, "name": name, "input": input}]}})
    }

    fn says(id: &str, content: &Value, own: &Value) -> Value {
        json!({"toolUseResult": own, "message": {"content": [
            {"type": "tool_result", "tool_use_id": id, "content": content}]}})
    }

    /// AC-1. The shapes are those of real records, the words are invented.
    #[test]
    fn both_ways_to_publish_are_heard_once() {
        let mut reader = ClaudePublishes::default();
        let mut hear = |line: &Value| reader.hear(line);
        let url = "https://claude.ai/artifact/a1";
        let input = json!({"file_path": "C:\\t\\satış.html", "description": "x"});
        assert_eq!(hear(&uses("t1", OWN, &input)), []);
        let own = json!({"url": url, "title": "Satış\nraporu", "version": "v1"});
        let result = says("t1", &json!("Published"), &own);
        let heard = hear(&result);
        assert_eq!(heard.len(), 1);
        assert_eq!(
            (heard[0].title.as_str(), heard[0].url.as_deref()),
            ("Satış raporu", Some(url))
        );
        assert_eq!(
            heard[0].files,
            [("satış.html".into(), "C:\\t\\satış.html".into())]
        );
        assert_eq!(hear(&result), [], "the same line again");

        let files = json!([{"as": "css/a.css", "path": "/t/a.css"}, {"as": "index.html", "path": "/t/i.html"}]);
        let input = json!({"title": "Plan", "files": files});
        hear(&uses("t2", "mcp__claude-artifacts__publish_files", &input));
        let words = json!({"title": "Plan", "url": url}).to_string();
        let blocks = json!([{"type": "text", "text": words}]);
        let heard = hear(&says("t2", &blocks, &blocks));
        assert_eq!(
            heard[0].files[0].0, "index.html",
            "what is opened comes first"
        );
        assert_eq!(heard[0].files.len(), 2);
    }

    #[test]
    fn what_publishes_nothing_is_passed_over() {
        let mut reader = ClaudePublishes::default();
        let read = json!({"action": "read", "url": "https://claude.ai/artifact/a1"});
        reader.hear(&uses("t1", OWN, &read));
        reader.hear(&uses("t2", "Write", &json!({"file_path": "/t/a.html"})));
        assert!(reader.calls.is_empty());
        let input = json!({"file_path": "/t/a.html"});
        reader.hear(&uses("t3", OWN, &input));
        assert_eq!(
            reader.hear(&says("t3", &json!("It was refused"), &json!("Error"))),
            []
        );
        reader.hear(&uses("t4", OWN, &input));
        let mut failed = says(
            "t4",
            &json!(""),
            &json!({"url": "https://claude.ai/artifact/a"}),
        );
        failed["message"]["content"][0]["is_error"] = true.into();
        assert_eq!(reader.hear(&failed), []);
    }

    #[test]
    fn a_record_is_read_on_from_where_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(format!("{ID}.jsonl"));
        let own = json!({"url": "https://claude.ai/artifact/a1", "title": "Ş"});
        let lines = |id: &str| {
            let input = json!({"file_path": "/t/a.html"});
            format!(
                "{}\n{}\n",
                uses(id, OWN, &input),
                says(id, &json!(""), &own)
            )
        };
        std::fs::write(&file, lines("t1")).unwrap();
        let (mut reader, mut found) = (ClaudePublishes::default(), Vec::new());
        let at = reader.lines(&file, 0, &mut found);
        assert_eq!(found.len(), 1);
        let mut more = std::fs::OpenOptions::new()
            .append(true)
            .open(&file)
            .unwrap();
        let (whole, next) = (lines("t2"), lines("t3"));
        write!(more, "{whole}{}", &next[..next.len() - 5]).unwrap();
        let at = reader.lines(&file, at, &mut found);
        assert_eq!(found.len(), 2, "the last line is half written");
        write!(more, "{}", &next[next.len() - 5..]).unwrap();
        reader.lines(&file, at, &mut found);
        assert_eq!(found.len(), 3);
    }
}
