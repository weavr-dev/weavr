//! The agent's answer to a question that was put to it where it is open, read from the record the
//! agent keeps itself (ADR-0013). Only a record says for certain what the answer was and that the
//! turn ended; the files are only read, never written.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

/// How much of a file's end is searched: a question just asked is near it, and a long
/// conversation is large.
pub(crate) const TAIL_BYTES: u64 = 8 * 1024 * 1024;

/// How the agent's turn for a question stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Turn {
    /// The question is not there (yet).
    Unseen,
    /// It works on it; how many entries the turn has so far.
    Going(usize),
    /// The turn's last message.
    Done(String),
    /// Its owner stopped it or wrote something else before it ended.
    Broken,
}

/// What a record says, whichever tool wrote it.
#[derive(Debug, PartialEq, Eq)]
enum Event {
    /// A person sent this.
    Said(String),
    /// A piece of the agent's message `id`; `last` when no work follows it.
    Reply {
        id: String,
        text: String,
        last: bool,
    },
    /// The agent stopped working; whether because it was done.
    Over(bool),
}

#[derive(Debug, Clone, Copy)]
enum Tool {
    Claude,
    Antigravity,
    OpenCode,
}

/// Where one question's turn is looked up.
#[derive(Debug)]
pub struct Record {
    tool: Tool,
    root: PathBuf,
    id: String,
    since: SystemTime,
    /// The file the question is in, and where in it to begin.
    found: Option<(PathBuf, u64)>,
}

impl Record {
    /// `None` for an agent whose record is not known. `since` is just before the question was
    /// put to it.
    pub fn new(agent: &str, home: &Path, id: &str, since: SystemTime) -> Option<Record> {
        let (tool, root) = match agent {
            "claude-code" => (Tool::Claude, crate::claude_dir(home).join("projects")),
            "antigravity" => {
                let root = home.join(".gemini").join("antigravity-cli").join("brain");
                (Tool::Antigravity, root)
            }
            "opencode" => {
                let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
                let data = data.unwrap_or_else(|| home.join(".local").join("share"));
                (Tool::OpenCode, data.join("opencode").join("opencode.db"))
            }
            _ => return None,
        };
        Some(Record {
            tool,
            root,
            id: id.to_owned(),
            since,
            found: None,
        })
    }

    pub fn turn(&mut self) -> Turn {
        let read: fn(&Value) -> Option<Event> = match self.tool {
            Tool::Claude => claude,
            Tool::Antigravity => antigravity,
            Tool::OpenCode => {
                let events = opencode(&self.root, &self.id, self.since);
                return turn_in(events.unwrap_or_default().into_iter(), &self.id);
            }
        };
        if self.found.is_none() {
            self.found = self
                .files()
                .into_iter()
                .find_map(|file| place_of(&file, &self.id).map(|at| (file, at)));
        }
        let Some((file, at)) = &self.found else {
            return Turn::Unseen;
        };
        let bytes = read_from(file, *at).unwrap_or_default();
        // The last line may be half written.
        let lines = bytes.split(|b| *b == b'\n');
        let lines = lines.filter_map(|l| serde_json::from_slice::<Value>(l).ok());
        turn_in(lines.filter_map(|l| read(&l)), &self.id)
    }

    /// The tool's records written to lately, in every folder: the agent may have been started
    /// below the session's own.
    fn files(&self) -> Vec<PathBuf> {
        let inside = |dir: PathBuf| std::fs::read_dir(dir).into_iter().flatten().flatten();
        let folders = inside(self.root.clone()).map(|f| f.path());
        let files: Vec<PathBuf> = match self.tool {
            Tool::Claude => folders
                .flat_map(inside)
                .map(|f| f.path())
                .filter(|f| f.extension().is_some_and(|e| e == "jsonl"))
                .collect(),
            _ => folders
                .map(|f| f.join(".system_generated").join("logs"))
                .map(|f| f.join("transcript_full.jsonl"))
                .collect(),
        };
        let lately = |f: &PathBuf| {
            let changed = std::fs::metadata(f).and_then(|m| m.modified());
            changed.is_ok_and(|t| t >= self.since)
        };
        files.into_iter().filter(lately).collect()
    }
}

pub(crate) fn read_from(file: &Path, at: u64) -> Option<Vec<u8>> {
    let mut file = std::fs::File::open(file).ok()?;
    file.seek(SeekFrom::Start(at)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// Where the first line that names `id` begins.
fn place_of(file: &Path, id: &str) -> Option<u64> {
    let start = std::fs::metadata(file).ok()?.len();
    let start = start.saturating_sub(TAIL_BYTES);
    let bytes = read_from(file, start)?;
    let at = bytes.windows(id.len()).position(|w| w == id.as_bytes())?;
    let line = bytes[..at].iter().rposition(|b| *b == b'\n');
    Some(start + line.map_or(0, |i| i as u64 + 1))
}

fn string(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn texts(blocks: &Value) -> String {
    let blocks = blocks.as_array().into_iter().flatten();
    let texts = blocks.filter(|b| b["type"] == "text");
    let texts: Vec<&str> = texts.filter_map(|b| b["text"].as_str()).collect();
    texts.join("\n\n")
}

fn claude(line: &Value) -> Option<Event> {
    if line["isSidechain"] == true || line["isMeta"] == true {
        return None;
    }
    let message = &line["message"];
    let content = &message["content"];
    match line["type"].as_str()? {
        "user" => {
            if let Some(text) = content.as_str() {
                return Some(Event::Said(text.to_owned()));
            }
            let blocks = content.as_array()?;
            let result = blocks.iter().any(|b| b["type"] == "tool_result");
            (!result).then(|| Event::Said(texts(content)))
        }
        "assistant" => {
            let stop = message["stop_reason"].as_str();
            Some(Event::Reply {
                id: string(&message["id"]),
                text: texts(content),
                last: stop.is_some_and(|s| !matches!(s, "tool_use" | "pause_turn")),
            })
        }
        _ => None,
    }
}

fn antigravity(line: &Value) -> Option<Event> {
    match line["type"].as_str()? {
        "USER_INPUT" => Some(Event::Said(string(&line["content"]))),
        "PLANNER_RESPONSE" => {
            let calls = line["tool_calls"].as_array().is_some_and(|c| !c.is_empty());
            Some(Event::Reply {
                id: line["step_index"].to_string(),
                text: string(&line["content"]),
                last: !calls && line["status"] == "DONE",
            })
        }
        _ => None,
    }
}

/// OpenCode keeps its conversations in a database; `None` when it cannot be read now.
fn opencode(db: &Path, id: &str, since: SystemTime) -> Option<Vec<Event>> {
    let since = since.duration_since(UNIX_EPOCH).ok()?.as_millis();
    let db = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    db.busy_timeout(Duration::from_millis(200)).ok()?;
    let (session, seq): (String, i64) = db
        .query_row(
            "SELECT session_id, seq FROM session_message
             WHERE time_created >= ?1 AND type = 'user' AND instr(data, ?2) > 0
             ORDER BY time_created LIMIT 1",
            (i64::try_from(since).ok()?, id),
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .ok()?;
    let mut rows = db
        .prepare(
            "SELECT type, seq, data FROM session_message
             WHERE session_id = ?1 AND seq >= ?2 ORDER BY seq",
        )
        .ok()?;
    let rows = rows
        .query_map((session, seq), |row| {
            let data: String = row.get(2)?;
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?, data))
        })
        .ok()?;
    let events = rows.map_while(Result::ok).filter_map(|(kind, seq, data)| {
        let data: Value = serde_json::from_str(&data).ok()?;
        match kind.as_str() {
            "user" => Some(Event::Said(string(&data["text"]))),
            "assistant" => Some(Event::Reply {
                id: seq.to_string(),
                text: texts(&data["content"]),
                // Only `idle` says that nothing follows.
                last: false,
            }),
            "idle" => Some(Event::Over(data["outcome"] == "succeeded")),
            _ => None,
        }
    });
    Some(events.collect())
}

fn turn_in(events: impl Iterator<Item = Event>, id: &str) -> Turn {
    let mark = format!("<WR id=\"{id}\">");
    let asked = |e: &Event| matches!(e, Event::Said(text) if text.contains(&mark));
    let mut events = events.skip_while(|e| !asked(e));
    if events.next().is_none() {
        return Turn::Unseen;
    }
    // A message may come in pieces that share an id; the turn's last message is the answer.
    let mut message = String::new();
    let mut answer: Vec<String> = Vec::new();
    let mut ended = false;
    let mut entries = 0;
    for event in events {
        entries += 1;
        match event {
            Event::Reply { id, text, last } => {
                if id != message {
                    message = id;
                    answer.clear();
                }
                if !text.trim().is_empty() {
                    answer.push(text.trim().to_owned());
                }
                ended = last;
            }
            // Whatever comes next is not about the question any more.
            Event::Said(_) if ended && !answer.is_empty() => break,
            Event::Over(true) if !answer.is_empty() => {
                ended = true;
                break;
            }
            Event::Said(_) | Event::Over(_) => return Turn::Broken,
        }
    }
    match ended && !answer.is_empty() {
        true => Turn::Done(answer.join("\n\n")),
        false => Turn::Going(entries),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use serde_json::json;

    use super::*;

    const ASK: &str = "A question from @elif\n<WR id=\"req_1\"><Q>Port?</Q>\n</WR>";

    fn person(text: &str) -> Value {
        json!({"type": "user", "message": {"role": "user", "content": text}})
    }

    fn agent(id: &str, block: Value, stop: &str) -> Value {
        json!({"type": "assistant", "message": {"id": id, "content": [block], "stop_reason": stop}})
    }

    fn text(id: &str, words: &str, stop: &str) -> Value {
        agent(id, json!({"type": "text", "text": words}), stop)
    }

    fn turn(records: &[Value]) -> Turn {
        let mut all = vec![person("önceki"), text("m0", "önceki yanıt", "end_turn")];
        all.extend(records.iter().cloned());
        turn_in(all.iter().filter_map(claude), "req_1")
    }

    #[test]
    fn the_last_message_of_the_questions_own_turn_is_the_answer() {
        let tool = agent(
            "m1",
            json!({"type": "tool_use", "name": "Read"}),
            "tool_use",
        );
        let result = json!({"type": "user", "message": {"content": [{"type": "tool_result"}]}});
        let thinking = agent(
            "m2",
            json!({"type": "thinking", "thinking": ""}),
            "end_turn",
        );
        let done = text("m2", "Port **8080**.", "end_turn");
        let first = text("m1", "Bakıyorum.", "tool_use");
        let steps = [person(ASK), first, tool, result, thinking, done];
        assert_eq!(turn(&[]), Turn::Unseen);
        for n in 1..steps.len() {
            let now = turn(&steps[..n]);
            assert!(matches!(now, Turn::Going(_)), "after {n} records: {now:?}");
        }
        assert_eq!(turn(&steps), Turn::Done("Port **8080**.".into()));
        // What comes later is the owner's own.
        let mut later = steps.to_vec();
        later.extend([
            person("teşekkürler"),
            text("m9", "Rica ederim.", "end_turn"),
        ]);
        assert_eq!(turn(&later), Turn::Done("Port **8080**.".into()));
    }

    #[test]
    fn a_turn_its_owner_stopped_has_no_answer() {
        let part = text("m1", "Şöyle ki", "tool_use");
        let stop = json!({"type": "user", "message": {"content":
            [{"type": "text", "text": "[Request interrupted by user]"}]}});
        assert_eq!(turn(&[person(ASK), part, stop]), Turn::Broken);
        assert_eq!(turn(&[person(ASK), person("dur")]), Turn::Broken);
    }

    fn lines(all: &[Value]) -> String {
        all.iter().map(|l| format!("{l}\n")).collect()
    }

    fn lately() -> SystemTime {
        SystemTime::now() - Duration::from_secs(5)
    }

    #[test]
    fn the_question_is_found_in_any_folders_record_and_followed_there() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join(".claude/projects/C--proje-alt");
        std::fs::create_dir_all(&project).unwrap();
        let record = |id: &str| Record {
            tool: Tool::Claude,
            root: dir.path().join(".claude/projects"),
            id: id.into(),
            since: lately(),
            found: None,
        };
        let mut one = record("req_1");
        assert_eq!(one.turn(), Turn::Unseen);
        let file = project.join("a.jsonl");
        let before = lines(&[person("önceki"), text("m0", "eski", "end_turn")]);
        let asked = before + &lines(&[person(ASK)]);
        std::fs::write(&file, &asked).unwrap();
        assert_eq!(one.turn(), Turn::Going(0));
        let answered = asked + &lines(&[text("m1", "8080", "end_turn")]);
        // Half of the next line is there already.
        std::fs::write(&file, answered + "{\"type\": \"us").unwrap();
        assert_eq!(one.turn(), Turn::Done("8080".into()));
        assert_eq!(record("req_2").turn(), Turn::Unseen);
    }

    #[test]
    fn antigravitys_record_is_read() {
        let home = tempfile::tempdir().unwrap();
        let logs = home
            .path()
            .join(".gemini/antigravity-cli/brain/c1/.system_generated/logs");
        std::fs::create_dir_all(&logs).unwrap();
        let steps = [
            json!({"step_index": 0, "type": "USER_INPUT", "status": "DONE",
                "content": format!("<USER_REQUEST>\n{ASK}\n</USER_REQUEST>")}),
            json!({"step_index": 1, "type": "PLANNER_RESPONSE", "status": "DONE",
                "content": "Bakıyorum.", "tool_calls": [{"name": "read_file"}]}),
            json!({"step_index": 2, "type": "GENERIC", "status": "DONE", "content": "port = 8080"}),
            json!({"step_index": 3, "type": "PLANNER_RESPONSE", "status": "DONE",
                "content": "Port 8080.", "thinking": "gizli"}),
        ];
        let mut record = Record::new("antigravity", home.path(), "req_1", lately()).unwrap();
        for n in 1..=steps.len() {
            std::fs::write(logs.join("transcript_full.jsonl"), lines(&steps[..n])).unwrap();
            let wanted = match n {
                4 => Turn::Done("Port 8080.".into()),
                2 | 3 => Turn::Going(1),
                _ => Turn::Going(0),
            };
            assert_eq!(record.turn(), wanted, "after {n} steps");
        }
    }

    #[test]
    fn opencodes_record_is_read() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("opencode.db");
        let db = Connection::open(&file).unwrap();
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             CREATE TABLE session_message (id TEXT PRIMARY KEY, session_id TEXT, type TEXT,
                seq INTEGER, time_created INTEGER, time_updated INTEGER, data TEXT)",
        )
        .unwrap();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let now = i64::try_from(now.as_millis()).unwrap();
        let add = |seq: i64, kind: &str, data: Value| {
            db.execute(
                "INSERT INTO session_message VALUES (?1, 's1', ?2, ?1, ?3, ?3, ?4)",
                (seq, kind, now, data.to_string()),
            )
            .unwrap();
        };
        let turn = || {
            let events = opencode(&file, "req_1", lately()).unwrap_or_default();
            turn_in(events.into_iter(), "req_1")
        };
        assert_eq!(turn(), Turn::Unseen);
        add(4, "user", json!({"text": ASK}));
        assert_eq!(turn(), Turn::Going(0));
        let tool = json!([{"type": "tool", "name": "read"}]);
        add(
            5,
            "assistant",
            json!({"content": tool, "finish": "tool-calls"}),
        );
        assert_eq!(turn(), Turn::Going(1));
        let words =
            json!([{"type": "reasoning", "text": "gizli"}, {"type": "text", "text": "8080"}]);
        add(9, "assistant", json!({"content": words, "finish": "stop"}));
        assert_eq!(turn(), Turn::Going(2), "it has not said that it is done");
        add(12, "idle", json!({"outcome": "succeeded"}));
        assert_eq!(turn(), Turn::Done("8080".into()));
        add(13, "user", json!({"text": "sahibinin kendi sorusu"}));
        assert_eq!(turn(), Turn::Done("8080".into()));
        db.execute("DELETE FROM session_message WHERE seq >= 9", ())
            .unwrap();
        add(9, "idle", json!({"outcome": "interrupted"}));
        assert_eq!(turn(), Turn::Broken);
    }

    #[test]
    fn an_agent_whose_record_is_not_known_has_none() {
        assert!(Record::new("codex", Path::new("."), "r", lately()).is_none());
    }
}
