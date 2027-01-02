//! The names of Claude Code's background work, from the files it keeps itself: which
//! conversation a process has open (`sessions/<pid>.json`), and in that conversation's record
//! what was started in the background and what has ended. What a subagent starts stands only in
//! the subagent's own record, and that it ended mostly in the conversation's. The conversation's
//! also tells that a turn is over, for when the screen does not. Only read, never written.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::Value;

use crate::record::{TAIL_BYTES, read_from};
use crate::template::plain_name;
use crate::tools::{Recorded, Tasks};
use crate::{Child, Kind, Stage, Work, work};

/// What the Claude Code process `pid` says of itself, and the conversation it has open now: also
/// after its owner cleared the one it began with.
fn open_in(claude: &Path, pid: u32) -> Option<(Value, String)> {
    let session = claude.join("sessions").join(format!("{pid}.json"));
    let session: Value = serde_json::from_slice(&std::fs::read(session).ok()?).ok()?;
    let id = session["sessionId"].as_str()?.to_owned();
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
    id.chars().all(plain).then_some((session, id))
}

/// The conversation that the Claude Code process `pid` has open now, in the folder `claude`.
pub fn claude_open_in(claude: &Path, pid: u32) -> Option<String> {
    let (_, id) = open_in(claude, pid)?;
    (!id.is_empty()).then_some(id)
}

/// The conversation that the Claude Code process `pid` has open now.
pub fn claude_open(home: &Path, pid: u32) -> Option<String> {
    claude_open_in(&crate::claude_dir(home), pid)
}

/// The conversation that the Claude Code process `pid` has open now, and since when it has had
/// it: in milliseconds since 1970. `None` when it does not say.
pub fn claude_open_from(home: &Path, pid: u32) -> Option<(String, i64)> {
    let (said, id) = open_in(&crate::claude_dir(home), pid)?;
    // The second one is only there when it went to another conversation after it started.
    let since = said["sessionSince"].as_i64();
    let since = since.or_else(|| said["startedAt"].as_i64())?;
    super::resume::is_id(&id).then_some((id, since))
}

/// The clocks of files and of the service may differ by this much.
const CLOCKS: Duration = Duration::from_secs(2);

/// What a Claude Code in a terminal says of itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeOpen {
    pub conversation: String,
    /// Where it runs; only from there it finds the conversation again.
    pub folder: Option<PathBuf>,
    /// A person talks to it, and no program that wants one answer.
    pub interactive: bool,
}

/// What the Claude Code process `pid` says of itself, in a terminal that started at
/// `started_at_ms`: what an earlier process with the same number left behind is not its own.
pub fn claude_open_since(claude: &Path, pid: u32, started_at_ms: i64) -> Option<ClaudeOpen> {
    let written = std::fs::metadata(claude.join("sessions").join(format!("{pid}.json")));
    let written = written.ok()?.modified().ok()?;
    let started = Duration::from_millis(u64::try_from(started_at_ms).ok()?);
    let own = written + CLOCKS >= SystemTime::UNIX_EPOCH + started;
    let (said, id) = open_in(claude, pid).filter(|_| own)?;
    let is = |field: &str, wanted: &str| said[field].as_str().is_none_or(|v| v == wanted);
    let folder = said["cwd"].as_str().map(PathBuf::from);
    super::resume::is_id(&id).then(|| ClaudeOpen {
        folder: folder.filter(|f| f.is_absolute()),
        interactive: is("kind", "interactive") && is("entrypoint", "cli"),
        conversation: id,
    })
}

/// The background work of one Claude Code process, followed as its record grows.
#[derive(Debug, Default)]
pub struct ClaudeTasks {
    conversation: String,
    record: Option<Record>,
    /// What runs.
    open: Vec<Task>,
    /// What ended last.
    ended: Vec<Task>,
    /// Ends of what is not known to run, and when they were told: the start may be read later,
    /// from another record.
    ends: Vec<(String, String)>,
    /// Some of the subagents' records are left for the next look.
    behind: bool,
    /// Where the process keeps its files, if its line says so.
    folder: Option<PathBuf>,
}

impl ClaudeTasks {
    /// Of a process whose files are in `folder`.
    pub fn within(folder: PathBuf) -> ClaudeTasks {
        ClaudeTasks {
            folder: Some(folder),
            ..ClaudeTasks::default()
        }
    }
}

/// The record of a conversation or of a subagent, followed as it grows.
#[derive(Debug, Default)]
struct Record {
    file: PathBuf,
    /// Where the records of its subagents are.
    subagents: PathBuf,
    /// How far it has been read; `None` before it was there.
    at: Option<u64>,
    /// Tool calls without a result yet.
    calls: HashMap<String, Call>,
    /// To the second: what it tells from before is not running any more.
    since: String,
    /// Its beginning was not read, and something may have started there after `since`.
    cut: bool,
    /// Whether the last turn that it tells of is over; `None` before it told of the end of one.
    over: Option<bool>,
    /// Its last step, in a few words.
    doing: Option<String>,
}

impl Record {
    /// The whole lines it grew by. The last one may be half written; it is read when it is whole.
    fn grown(&mut self) -> Option<Vec<u8>> {
        let length = std::fs::metadata(&self.file).ok()?.len();
        let at = self.at.unwrap_or_else(|| {
            let at = length.saturating_sub(TAIL_BYTES);
            self.cut = at > 0;
            at
        });
        self.at = Some(at);
        if length <= at {
            return None;
        }
        let mut bytes = read_from(&self.file, at)?;
        let whole = bytes.iter().rposition(|b| *b == b'\n')? + 1;
        bytes.truncate(whole);
        self.at = Some(at + whole as u64);
        Some(bytes)
    }

    /// That of the subagent `id`, which it tells of.
    fn of_subagent(&self, id: &str, since: &str) -> Option<Record> {
        is_plain(id).then(|| Record {
            file: self.subagents.join(format!("agent-{id}.jsonl")),
            subagents: self.subagents.clone(),
            since: to_the_second(since).to_owned(),
            ..Record::default()
        })
    }
}

/// Of a time in ISO 8601.
fn to_the_second(at: &str) -> &str {
    at.get(..19).unwrap_or(at)
}

#[derive(Debug)]
struct Call {
    tool: String,
    /// What it was for, in a few words.
    name: Option<String>,
    /// The whole command or task.
    about: Option<String>,
}

#[derive(Debug)]
struct Task {
    id: String,
    kind: Kind,
    name: Option<String>,
    about: Option<String>,
    kept: Option<Kept>,
}

/// Where the rest of a task is.
#[derive(Debug)]
enum Kept {
    Output(PathBuf),
    /// The conversation of a subagent, which tells what it starts itself.
    Conversation(Record),
}

/// How many subagents that ended are still followed and can be looked into, and how many
/// commands.
const ENDED: usize = 20;

/// In the line that Claude Code writes when a turn is over.
const END_OF_TURN: &[u8] = b"\"turn_duration\"";

/// How many ends without a start are remembered. A long conversation has hundreds of them when it
/// is first read, before the records of its subagents are.
const ENDS: usize = 500;

impl Tasks for ClaudeTasks {
    fn read(
        &mut self,
        home: &Path,
        pid: u32,
        _shown: &[Child],
        utc: fn(i64) -> String,
    ) -> Vec<Child> {
        self.follow(home, pid, utc);
        self.running()
    }

    fn recorded(&mut self, home: &Path, pid: u32, utc: fn(i64) -> String) -> Option<Recorded> {
        let busy = self.follow(home, pid, utc)?;
        let record = self.record.as_ref()?;
        let (over, cut) = (record.over?, record.cut);
        let stage = match over {
            // It may still call itself busy then, while subagents run.
            true => Stage::Idle,
            // Not every end is written down.
            false if busy => Stage::Working,
            false => return None,
        };
        let cut = cut || self.behind || self.subagents().any(|(_, record)| record.cut);
        Some(Recorded {
            stage,
            work: self.running(),
            // Busy after the end of a turn it may be about to begin another.
            all: !(cut || over && busy),
        })
    }

    fn look(&self, id: &str) -> Option<Work> {
        let of = |tasks: &'_ [Task]| tasks.iter().position(|t| t.id == id);
        let running = of(&self.open);
        let task = running.map(|i| &self.open[i]);
        let task = task.or_else(|| of(&self.ended).map(|i| &self.ended[i]))?;
        let rows = task.kept.as_ref().map(|kept| match kept {
            Kept::Conversation(record) => work::steps(&record.file, step),
            Kept::Output(file) => work::output(file),
        });
        let (rows, more) = rows.unwrap_or_default();
        let (about, long) = work::shown_about(task.about.as_deref());
        Some(Work {
            kind: task.kind,
            name: task.name.clone(),
            about,
            rows,
            running: running.is_some(),
            cut: more || long,
        })
    }

    fn command(&self, id: &str) -> Option<&str> {
        let mut commands = self.open.iter().filter(|t| t.kind != Kind::Subagent);
        let command = commands.find(|t| t.id == id)?.about.as_deref();
        command.map(work::whole_words)
    }
}

/// A line of a subagent's conversation as rows.
fn step(line: &Value) -> Vec<String> {
    let blocks = line["message"]["content"].as_array().into_iter().flatten();
    let row = |block: &Value| match block["type"].as_str() {
        Some("text") if line["type"] == "assistant" => work::said(&text_in(block)),
        Some("tool_use") => work::used(block["name"].as_str().unwrap_or("?"), &block["input"]),
        Some("tool_result") => match &block["content"] {
            Value::Array(parts) => {
                let parts: Vec<String> = parts.iter().map(text_in).collect();
                work::came_back(&parts.join("\n"))
            }
            text => work::came_back(text.as_str().unwrap_or_default()),
        },
        _ => Vec::new(),
    };
    blocks.flat_map(row).collect()
}

fn text_in(block: &Value) -> String {
    block["text"].as_str().unwrap_or_default().to_owned()
}

impl ClaudeTasks {
    fn running(&self) -> Vec<Child> {
        let child = |task: &Task| Child {
            id: Some(task.id.clone()),
            doing: match &task.kept {
                Some(Kept::Conversation(record)) => record.doing.clone(),
                _ => None,
            },
            ..Child::new(task.kind, task.name.clone())
        };
        self.open.iter().map(child).collect()
    }

    /// Reads what is new; whether the process says of itself that it is busy.
    fn follow(&mut self, home: &Path, pid: u32, utc: fn(i64) -> String) -> Option<bool> {
        let claude = (self.folder.clone()).unwrap_or_else(|| crate::claude_dir(home));
        let (session, conversation) = open_in(&claude, pid)?;
        // The work outlives a conversation its owner cleared; its end is told in the next one.
        if conversation != self.conversation {
            self.conversation.clone_from(&conversation);
            self.record = None;
        }
        if self.record.is_none() {
            // What an earlier process of the conversation started ended with it.
            let started = utc(session["startedAt"].as_i64()?);
            self.record = record_of(&claude, &conversation, &started);
        }
        if let Some(mut record) = self.record.take() {
            self.read_on(&mut record);
            self.record = Some(record);
        }
        self.follow_subagents();
        Some(session["status"] == "busy")
    }

    /// Also those that ended: what they started may outlive them. A record can be large; what
    /// is too much for one look is read at the next.
    fn follow_subagents(&mut self) {
        let mut done: Vec<String> = Vec::new();
        let mut read = 0;
        self.behind = true;
        while read < TAIL_BYTES {
            // Found anew each time: one subagent may have started or ended another.
            let next = self
                .subagents()
                .find(|(id, _)| !done.iter().any(|d| d == id));
            let Some((id, record)) = next else {
                self.behind = false;
                return;
            };
            let id = id.to_owned();
            let mut taken = std::mem::take(record);
            read += self.read_on(&mut taken);
            if let Some((_, record)) = self.subagents().find(|(known, _)| *known == id) {
                *record = taken;
            }
            done.push(id);
        }
    }

    /// The subagents and their records: those that run, then those that ended last.
    fn subagents(&mut self) -> impl Iterator<Item = (&str, &mut Record)> {
        let all = self.open.iter_mut().chain(self.ended.iter_mut().rev());
        all.filter_map(|task| match &mut task.kept {
            Some(Kept::Conversation(record)) => Some((&*task.id, record)),
            _ => None,
        })
    }

    /// Takes in what `record` grew by; how much that was.
    fn read_on(&mut self, record: &mut Record) -> u64 {
        let bytes = record.grown().unwrap_or_default();
        let lines = || bytes.split(|b| *b == b'\n');
        if record.cut {
            let lines = lines().filter_map(|l| serde_json::from_slice::<Value>(l).ok());
            let first = lines
                .map(|l| time_of(&l).to_owned())
                .find(|t| !t.is_empty());
            record.cut = first.is_none_or(|at| at >= record.since);
        }
        for line in lines() {
            let has = |text: &[u8]| line.windows(text.len()).any(|w| w == text);
            // Only the first entry after the end of a turn says that another one began.
            let begins = || {
                record.over == Some(true)
                    && (has(b"\"type\":\"user\"") || has(b"\"type\":\"assistant\""))
            };
            if (has(b"\"tool_use") || has(b"<task-notification>") || has(END_OF_TURN) || begins())
                && let Ok(line) = serde_json::from_slice::<Value>(line)
            {
                self.take(record, &line);
            }
        }
        bytes.len() as u64
    }

    fn take(&mut self, record: &mut Record, line: &Value) {
        // Lines of a subagent tell nothing of the turn.
        if line["isSidechain"] != true {
            match line["type"].as_str() {
                Some("system") if line["subtype"] == "turn_duration" => record.over = Some(true),
                Some("user" | "assistant") => record.over = record.over.map(|_| false),
                _ => {}
            }
        }
        let blocks = line["message"]["content"].as_array().into_iter().flatten();
        match line["type"].as_str() {
            Some("assistant") => {
                for call in blocks.filter(|b| b["type"] == "tool_use") {
                    let input = &call["input"];
                    let command = input["command"].as_str();
                    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
                    // The second ones are those of a message to a subagent.
                    let name = input["description"].as_str().or(input["summary"].as_str());
                    let about = input["prompt"].as_str().or(input["message"].as_str());
                    // What it did before it was taken up again is over.
                    if time_of(line) >= &*record.since {
                        record.doing = work::doing(call["name"].as_str().unwrap_or("?"), input);
                    }
                    let call_of = Call {
                        tool: text(&call["name"]),
                        name: name.or(command).and_then(plain_name),
                        about: command.or(about).and_then(work::about),
                    };
                    record.calls.insert(text(&call["id"]), call_of);
                }
            }
            Some("user") => {
                let ids = blocks.filter_map(|b| b["tool_use_id"].as_str());
                let calls: Vec<_> = ids.filter_map(|id| record.calls.remove(id)).collect();
                if let Some(call) = calls.into_iter().next() {
                    self.returned(record, call, line);
                }
            }
            // The same notice is written once more when it is taken from the queue, and by then the
            // subagent may have been taken up again.
            Some("queue-operation") if line["operation"] == "enqueue" => {
                let notice = line["content"].as_str().unwrap_or_default();
                // Without a status it is a monitor that saw something and goes on.
                if notice.starts_with("<task-notification>")
                    && notice.contains("<status>")
                    && let Some((_, rest)) = notice.split_once("<task-id>")
                    && let Some((id, _)) = rest.split_once("</task-id>")
                {
                    self.end(id, time_of(line), &record.since);
                }
            }
            _ => {}
        }
    }

    /// A tool call came back: either what it started runs on, or it stopped something, or a
    /// subagent that had ended goes on because it was written to.
    fn returned(&mut self, record: &Record, call: Call, line: &Value) {
        let result = &line["toolUseResult"];
        let at = time_of(line);
        let (kind, id) = match &*call.tool {
            "TaskStop" => {
                let id = result["task_id"].as_str().unwrap_or_default();
                return self.end(id, at, &record.since);
            }
            "Monitor" => (Kind::Monitor, &result["taskId"]),
            "SendMessage" => (Kind::Subagent, &result["resumedAgentId"]),
            _ if result["isAsync"] == true => (Kind::Subagent, &result["agentId"]),
            _ => (Kind::Shell, &result["backgroundTaskId"]),
        };
        let Some(id) = id.as_str().filter(|_| at >= &*record.since) else {
            return;
        };
        if self.open.iter().any(|t| t.id == id) {
            return;
        }
        // A command runs once, and its start may be written after its end. A subagent may have
        // been taken up again since.
        let over = |(ended, when): &(String, String)| {
            ended == id && (kind != Kind::Subagent || when.as_str() > at)
        };
        let over = self.ends.iter().any(over);
        let known = self.ended.iter().position(|t| t.id == id);
        let task = match known.map(|i| self.ended.remove(i)) {
            Some(mut task) => {
                if let Some(Kept::Conversation(record)) = &mut task.kept {
                    record.doing = None;
                }
                task
            }
            None => Task {
                id: id.to_owned(),
                kind,
                name: call.name,
                about: call.about,
                kept: match kind {
                    Kind::Subagent => {
                        // One that is only taken up here may have begun things long ago that
                        // nobody saw end.
                        let begun = result["isAsync"] == true;
                        let since = if begun { &record.since } else { at };
                        let record = record.of_subagent(id, since);
                        record.map(Kept::Conversation)
                    }
                    _ => output_of(id, &result["backgroundOutputPath"]).map(Kept::Output),
                },
            },
        };
        match over {
            true => self.keep(task),
            false => self.open.push(task),
        }
    }

    /// `at` that time the work `id` ended; what ended before `since` is of no interest.
    fn end(&mut self, id: &str, at: &str, since: &str) {
        if let Some(i) = self.open.iter().position(|t| t.id == id) {
            let task = self.open.remove(i);
            self.keep(task);
        } else if !id.is_empty() && at >= since {
            self.ends.retain(|(known, _)| known != id);
            if self.ends.len() == ENDS {
                self.ends.remove(0);
            }
            self.ends.push((id.to_owned(), at.to_owned()));
        }
    }

    /// Of what ended, the last ones: commands and subagents each for themselves, since a subagent
    /// may go on again and there are many more commands.
    fn keep(&mut self, task: Task) {
        let subagent = task.kind == Kind::Subagent;
        let alike = |t: &Task| (t.kind == Kind::Subagent) == subagent;
        if self.ended.iter().filter(|t| alike(t)).count() == ENDED
            && let Some(oldest) = self.ended.iter().position(alike)
        {
            self.ended.remove(oldest);
        }
        self.ended.push(task);
    }
}

/// The record of `conversation`, wherever its project is.
fn record_of(claude: &Path, conversation: &str, started: &str) -> Option<Record> {
    let name = format!("{conversation}.jsonl");
    let folders = std::fs::read_dir(claude.join("projects")).ok()?;
    let mut files = folders.flatten().map(|f| f.path().join(&name));
    let file = files.find(|f| f.is_file())?;
    Some(Record {
        // Subagents have theirs in a folder beside it.
        subagents: file.with_extension("").join("subagents"),
        since: to_the_second(started).to_owned(),
        file,
        ..Record::default()
    })
}

fn time_of(line: &Value) -> &str {
    line["timestamp"].as_str().unwrap_or_default()
}

/// The file the record names for the output of the task `id`, and no other kind of file.
fn output_of(id: &str, path: &Value) -> Option<PathBuf> {
    let path = PathBuf::from(path.as_str()?);
    let own = path.file_name()?.to_str()? == format!("{id}.output");
    (own && is_plain(id) && path.is_absolute()).then_some(path)
}

fn is_plain(id: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    !id.is_empty() && id.chars().all(plain)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::io::Write;
    use std::path::PathBuf;

    use serde_json::{Value, json};

    use super::*;

    /// Records as Claude Code 2.1.355 writes them, cut to what is read.
    struct Claude {
        home: tempfile::TempDir,
        tasks: ClaudeTasks,
    }

    /// 2026-12-22T15:00:00Z.
    const STARTED: i64 = 1_797_951_600_000;

    impl Claude {
        fn new() -> Claude {
            let home = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(home.path().join(".claude/sessions")).unwrap();
            std::fs::create_dir_all(home.path().join(".claude/projects/C--proje")).unwrap();
            let claude = Claude {
                home,
                tasks: ClaudeTasks::default(),
            };
            claude.opens("s-1");
            claude
        }

        fn opens(&self, conversation: &str) {
            let file = self.home.path().join(".claude/sessions/42.json");
            let session = json!({"pid": 42, "sessionId": conversation, "startedAt": STARTED});
            std::fs::write(file, session.to_string()).unwrap();
        }

        fn record(&self, conversation: &str) -> PathBuf {
            let folder = self.home.path().join(".claude/projects/C--proje");
            folder.join(format!("{conversation}.jsonl"))
        }

        fn writes(&self, conversation: &str, lines: &[Value]) {
            let mut options = std::fs::OpenOptions::new();
            let file = options.create(true).append(true);
            let mut file = file.open(self.record(conversation)).unwrap();
            for line in lines {
                writeln!(file, "{line}").unwrap();
            }
        }

        /// The same for the record of the subagent `id`.
        fn subagent_writes(&self, id: &str, lines: &[Value]) {
            let folder = self.record("s-1").with_extension("").join("subagents");
            std::fs::create_dir_all(&folder).unwrap();
            let mut options = std::fs::OpenOptions::new();
            let file = options.create(true).append(true);
            let mut file = file.open(folder.join(format!("agent-{id}.jsonl"))).unwrap();
            for line in lines {
                writeln!(file, "{line}").unwrap();
            }
        }

        fn names(&mut self) -> Vec<String> {
            named(self.tasks.read(self.home.path(), 42, &[], utc))
        }

        fn doing(&mut self) -> Vec<Option<String>> {
            let work = self.tasks.read(self.home.path(), 42, &[], utc);
            work.into_iter().map(|child| child.doing).collect()
        }

        /// What it says of itself besides, in the same file.
        fn is(&self, status: &str) {
            let file = self.home.path().join(".claude/sessions/42.json");
            let mut session: Value =
                serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
            session["status"] = status.into();
            std::fs::write(file, session.to_string()).unwrap();
        }

        /// The stage, the work, and whether that is all.
        fn recorded(&mut self) -> Option<(Stage, Vec<String>, bool)> {
            let told = self.tasks.recorded(self.home.path(), 42, utc)?;
            Some((told.stage, named(told.work), told.all))
        }
    }

    fn utc(ms: i64) -> String {
        assert_eq!(ms, STARTED);
        "2026-12-22T15:00:00Z".to_owned()
    }

    fn named(work: Vec<Child>) -> Vec<String> {
        work.into_iter()
            .map(|c| format!("{:?} {}", c.kind, c.name.unwrap()))
            .collect()
    }

    /// What Claude Code writes when a turn is over.
    fn over() -> Value {
        json!({"type": "system", "subtype": "turn_duration", "durationMs": 41000,
            "isSidechain": false, "isMeta": false, "timestamp": NOW})
    }

    /// A line of the conversation, by `user` or `assistant`.
    fn says(who: &str, text: &str) -> Value {
        json!({"type": who, "isSidechain": false, "timestamp": NOW,
            "message": {"content": [{"type": "text", "text": text}]}})
    }

    /// More than is read at one look, written at `at`.
    fn too_much(at: &str) -> Vec<Value> {
        let mut line = says("assistant", &"x".repeat(1 << 20));
        line["timestamp"] = at.into();
        vec![line; (TAIL_BYTES >> 20) as usize + 1]
    }

    fn call(id: &str, tool: &str, input: Value) -> Value {
        json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "id": id, "name": tool, "input": input}]}})
    }

    fn result(id: &str, at: &str, result: Value) -> Value {
        json!({"type": "user", "timestamp": at, "toolUseResult": result, "message": {"content": [
            {"type": "tool_result", "tool_use_id": id, "content": "…"}]}})
    }

    const NOW: &str = "2026-12-22T15:03:10.500Z";

    fn shell(id: &str, task: &str, name: &str, at: &str) -> [Value; 2] {
        let input = json!({"command": "sleep 9", "description": name, "run_in_background": true});
        [
            call(id, "Bash", input),
            result(id, at, json!({"stdout": "", "backgroundTaskId": task})),
        ]
    }

    fn notice(task: &str, rest: &str) -> Value {
        json!({"type": "queue-operation", "operation": "enqueue", "timestamp": NOW,
            "content": format!(
            "<task-notification>\n<task-id>{task}</task-id>\n{rest}\n</task-notification>")})
    }

    fn agent(id: &str, agent: &str, name: &str) -> [Value; 2] {
        let input = json!({"description": name, "prompt": "…"});
        let began = json!({"isAsync": true, "status": "async_launched", "agentId": agent});
        [call(id, "Agent", input), result(id, NOW, began)]
    }

    fn stop(id: &str, task: &str) -> [Value; 2] {
        let stopped = json!({"message": "Successfully stopped", "task_id": task});
        [
            call(id, "TaskStop", json!({"task_id": task})),
            result(id, NOW, stopped),
        ]
    }

    const ENDED_WELL: &str = "<status>completed</status>";

    const WAITS: &str = "Shell Wait for the build";

    /// `adapter-5` AC-7: the turn is over, and only what it began still runs.
    #[test]
    fn a_turn_that_ended_is_idle_together_with_the_work_that_still_runs() {
        let mut claude = Claude::new();
        claude.writes("s-1", &[says("user", "Build it")]);
        claude.writes("s-1", &shell("u1", "b1", "Wait for the build", NOW));
        claude.writes("s-1", &[says("assistant", "I wait."), over()]);
        let waits = || vec![WAITS.to_owned()];
        assert_eq!(claude.recorded(), Some((Stage::Idle, waits(), true)));
        claude.is("idle");
        assert_eq!(claude.recorded(), Some((Stage::Idle, waits(), true)));
        // It may say so of a turn that is over; its work still runs.
        claude.is("busy");
        assert_eq!(claude.recorded(), Some((Stage::Idle, waits(), false)));
        claude.writes("s-1", &[notice("b1", ENDED_WELL)]);
        assert_eq!(claude.recorded(), Some((Stage::Idle, vec![], false)));
        claude.is("idle");
        assert_eq!(claude.recorded(), Some((Stage::Idle, vec![], true)));
    }

    #[test]
    fn what_comes_after_the_end_of_a_turn_is_work_while_the_tool_is_busy() {
        let mut claude = Claude::new();
        claude.is("busy");
        claude.writes("s-1", &[says("user", "Build it")]);
        // Not every end is written down, so without one nothing is known.
        assert_eq!(claude.recorded(), None);
        claude.writes("s-1", &shell("u1", "b1", "Wait for the build", NOW));
        claude.writes("s-1", &[over()]);
        assert_eq!(claude.recorded().unwrap().0, Stage::Idle);
        let mut meta = says("user", "Go on");
        meta["isMeta"] = true.into();
        for first in [meta, says("user", "And now?"), says("assistant", "Now")] {
            claude.is("busy");
            claude.writes("s-1", &[first]);
            let works = Some((Stage::Working, vec![WAITS.to_owned()], true));
            assert_eq!(claude.recorded(), works);
            assert_eq!(claude.recorded(), works, "also when nothing new came");
            // It was interrupted, or its owner only typed a command of the tool.
            claude.is("idle");
            assert_eq!(claude.recorded(), None);
            claude.is("waiting");
            assert_eq!(claude.recorded(), None);
            claude.opens("s-1");
            assert_eq!(claude.recorded(), None, "it does not say what it does");
            claude.writes("s-1", &[over()]);
            assert_eq!(claude.recorded().unwrap().0, Stage::Idle);
        }
    }

    #[test]
    fn only_the_conversation_itself_tells_of_its_turn() {
        let mut claude = Claude::new();
        claude.writes("s-1", &agent("u1", "a1", "Check the first part"));
        claude.writes("s-1", &[over()]);
        claude.is("busy");
        let still = vec!["Subagent Check the first part".to_owned()];
        let idle = Some((Stage::Idle, still.clone(), false));
        assert_eq!(claude.recorded(), idle);
        let mut aside = says("assistant", "I read it.");
        aside["isSidechain"] = true.into();
        claude.writes("s-1", std::slice::from_ref(&aside));
        // What is no entry of the conversation, whatever it quotes.
        let other = json!({"type": "file-history-snapshot", "text": "\"type\":\"user\""});
        claude.writes("s-1", &[other]);
        claude.subagent_writes("a1", &[aside, says("user", "And now?")]);
        assert_eq!(claude.recorded(), idle);
        // Nor does the end of a turn there, or one that is only quoted.
        claude.writes("s-1", &[says("user", "What is turn_duration?")]);
        claude.subagent_writes("a1", &[over()]);
        claude.writes("s-1", &[says("assistant", "\"subtype\":\"turn_duration\"")]);
        assert_eq!(claude.recorded(), Some((Stage::Working, still, true)));
    }

    /// "No work" would be told as "finished", with the bell.
    #[test]
    fn a_record_that_is_not_read_from_its_beginning_does_not_say_that_nothing_runs() {
        let mut claude = Claude::new();
        claude.writes("s-1", &shell("u1", "b1", "Wait for the build", NOW));
        claude.writes("s-1", &too_much(NOW));
        claude.writes("s-1", &[over()]);
        assert_eq!(claude.recorded(), Some((Stage::Idle, vec![], false)));
        // What was cut off is from before the process, and ended with the one before it.
        let mut claude = Claude::new();
        claude.writes("s-1", &too_much("2026-12-22T14:00:00.000Z"));
        claude.writes("s-1", &[over()]);
        assert_eq!(claude.recorded(), Some((Stage::Idle, vec![], true)));
        // It grew by more than that while it was followed.
        claude.writes("s-1", &too_much(NOW));
        claude.writes("s-1", &[over()]);
        assert_eq!(claude.recorded(), Some((Stage::Idle, vec![], true)));
    }

    #[test]
    fn the_records_of_subagents_have_to_be_read_as_well() {
        let mut claude = Claude::new();
        let ends = |id: &str| notice(id, ENDED_WELL);
        claude.writes("s-1", &agent("u1", "a1", "Check the first part"));
        claude.writes("s-1", &[ends("a1"), over()]);
        claude.subagent_writes("a1", &too_much(NOW));
        assert_eq!(claude.recorded(), Some((Stage::Idle, vec![], false)));
        assert_eq!(claude.recorded(), Some((Stage::Idle, vec![], false)));
        // Of these two one is left for the next look.
        let mut claude = Claude::new();
        for (call, id) in [("u1", "a1"), ("u2", "a2")] {
            claude.writes("s-1", &agent(call, id, "Check one part"));
            claude.writes("s-1", &[ends(id)]);
            claude.subagent_writes(id, &[says("assistant", "I look.")]);
        }
        claude.writes("s-1", &[over()]);
        assert_eq!(claude.recorded(), Some((Stage::Idle, vec![], true)));
        for id in ["a1", "a2"] {
            claude.subagent_writes(id, &too_much(NOW));
        }
        claude.subagent_writes("a1", &shell("u3", "b3", "Wait for the build", NOW));
        let told = claude.recorded().unwrap();
        assert!(!told.2, "one of them is not read yet: {told:?}");
        while !claude.recorded().unwrap().2 {}
        let all = Some((Stage::Idle, vec![WAITS.to_owned()], true));
        assert_eq!(claude.recorded(), all);
    }

    #[test]
    fn the_turn_of_another_conversation_is_not_this_ones() {
        let mut claude = Claude::new();
        claude.writes("s-1", &[over()]);
        assert_eq!(claude.recorded().unwrap().0, Stage::Idle);
        claude.opens("s-2");
        assert_eq!(claude.recorded(), None, "it has no record yet");
        claude.writes("s-2", &[says("user", "Another thing")]);
        claude.is("busy");
        assert_eq!(claude.recorded(), None);
        claude.opens("s-1");
        assert_eq!(claude.recorded().unwrap().0, Stage::Idle);
        std::fs::remove_file(claude.home.path().join(".claude/sessions/42.json")).unwrap();
        assert_eq!(
            claude.recorded(),
            None,
            "it says nothing of itself any more"
        );
    }

    /// `adapter-5` AC-5: only the record of the subagent tells that its command began, and only
    /// that of the conversation that it ended.
    #[test]
    fn what_a_subagent_started_is_listed_until_it_ends() {
        let mut claude = Claude::new();
        let output = claude.home.path().join("b9.output");
        std::fs::write(&output, "waiting\n").unwrap();
        claude.writes("s-1", &agent("u1", "a1", "Check the first part"));
        assert_eq!(claude.names(), ["Subagent Check the first part"]);
        let input = json!({"command": "sleep 90", "description": "Wait for the build"});
        let began = json!({"backgroundTaskId": "b9", "backgroundOutputPath": &output});
        // The conversation itself says nothing meanwhile.
        claude.subagent_writes("a1", &[call("u9", "Bash", input), result("u9", NOW, began)]);
        let both = ["Subagent Check the first part", "Shell Wait for the build"];
        assert_eq!(claude.names(), both);
        assert_eq!(claude.names(), both, "nothing is there twice");
        let work = claude.tasks.look("b9").unwrap();
        assert_eq!(work.about.as_deref(), Some("sleep 90"));
        assert_eq!(
            (work.rows, work.running),
            (vec!["waiting".to_owned()], true)
        );
        claude.writes("s-1", &[notice("b9", ENDED_WELL)]);
        assert_eq!(claude.names(), ["Subagent Check the first part"]);
        assert_eq!(claude.names().len(), 1, "it does not come back");
        assert!(!claude.tasks.look("b9").unwrap().running);
        // One it stopped itself: the conversation is not told.
        claude.subagent_writes("a1", &shell("u10", "b10", "Watch the log", NOW));
        assert_eq!(claude.names().len(), 2);
        claude.subagent_writes("a1", &stop("u11", "b10"));
        assert_eq!(claude.names(), ["Subagent Check the first part"]);
    }

    /// The two stand in different files, and what a command gave back may be written late.
    #[test]
    fn an_end_that_is_read_before_its_start_counts() {
        let mut claude = Claude::new();
        claude.writes("s-1", &agent("u1", "a1", "Check the first part"));
        claude.writes("s-1", &[notice("b9", ENDED_WELL)]);
        claude.subagent_writes("a1", &shell("u9", "b9", "Wait for the build", NOW));
        assert_eq!(claude.names(), ["Subagent Check the first part"]);
        claude.writes("s-1", &[notice("b10", ENDED_WELL)]);
        assert_eq!(claude.names().len(), 1);
        let later = "2026-12-22T15:03:12.910Z";
        claude.subagent_writes("a1", &shell("u10", "b10", "Watch the log", later));
        assert_eq!(claude.names(), ["Subagent Check the first part"]);
        // Also within one record.
        let [asked, began] = shell("u2", "b2", "List the files", later);
        claude.writes("s-1", &[asked, notice("b2", ENDED_WELL), began]);
        assert_eq!(claude.names(), ["Subagent Check the first part"]);
        // A long conversation tells of many before the records of its subagents are read.
        claude.writes("s-1", &[notice("b11", ENDED_WELL)]);
        let others: Vec<Value> = (1..ENDS)
            .map(|n| notice(&format!("x{n}"), ENDED_WELL))
            .collect();
        claude.writes("s-1", &others);
        claude.subagent_writes("a1", &shell("u11", "b11", "Run the tests", NOW));
        assert_eq!(claude.names(), ["Subagent Check the first part"]);
        assert_eq!(claude.tasks.ends.len(), ENDS);
    }

    #[test]
    fn a_command_outlives_the_subagent_that_started_it() {
        let mut claude = Claude::new();
        claude.writes("s-1", &agent("u1", "a1", "Check the first part"));
        claude.subagent_writes("a1", &shell("u9", "b9", "Wait for the build", NOW));
        assert_eq!(claude.names().len(), 2);
        claude.writes("s-1", &[notice("a1", ENDED_WELL)]);
        assert_eq!(claude.names(), ["Shell Wait for the build"]);
        // One that had ended before its record was looked into.
        claude.writes("s-1", &agent("u2", "a2", "Check the second part"));
        claude.writes("s-1", &[notice("a2", ENDED_WELL)]);
        claude.subagent_writes("a2", &shell("u10", "b10", "Watch the log", NOW));
        assert_eq!(
            claude.names(),
            ["Shell Wait for the build", "Shell Watch the log"]
        );
        claude.writes(
            "s-1",
            &[notice("b9", ENDED_WELL), notice("b10", ENDED_WELL)],
        );
        assert!(claude.names().is_empty());
        // Taken up again, a subagent does not begin again what it had begun.
        let write = json!({"to": "a1", "message": "go on"});
        let resumed = json!({"success": true, "resumedAgentId": "a1"});
        claude.writes(
            "s-1",
            &[call("u3", "SendMessage", write), result("u3", NOW, resumed)],
        );
        assert_eq!(claude.names(), ["Subagent Check the first part"]);
        claude.subagent_writes("a1", &shell("u11", "b11", "Run the tests", NOW));
        assert_eq!(
            claude.names(),
            ["Subagent Check the first part", "Shell Run the tests"]
        );
    }

    /// Their records stand side by side.
    #[test]
    fn a_subagent_of_a_subagent_is_followed_too() {
        let mut claude = Claude::new();
        claude.writes("s-1", &agent("u1", "a1", "Check the first part"));
        claude.subagent_writes("a1", &agent("u2", "a2", "Read the tests"));
        claude.subagent_writes("a2", &shell("u3", "b3", "Wait for the build", NOW));
        let all = [
            "Subagent Check the first part",
            "Subagent Read the tests",
            "Shell Wait for the build",
        ];
        assert_eq!(claude.names(), all);
        assert!(claude.tasks.look("a2").is_some_and(|w| w.running));
        claude.writes("s-1", &[notice("a2", ENDED_WELL)]);
        assert_eq!(claude.names(), [all[0], all[2]]);
        // Taken up again and ended once more between two looks: the times tell.
        let at = |line: Value, at: &str| {
            let mut line = line;
            line["timestamp"] = at.into();
            line
        };
        let resumed = json!({"success": true, "resumedAgentId": "a2"});
        let write = call("u4", "SendMessage", json!({"to": "a2", "message": "go on"}));
        let again = result("u4", "2026-12-22T15:05:00.000Z", resumed);
        claude.subagent_writes("a1", &[write, again]);
        let end = notice("a2", ENDED_WELL);
        claude.writes("s-1", &[at(end, "2026-12-22T15:06:00.000Z")]);
        assert_eq!(claude.names(), [all[0], all[2]]);
    }

    #[test]
    fn subagents_are_followed_after_the_owner_cleared_the_conversation() {
        let mut claude = Claude::new();
        claude.writes("s-1", &agent("u1", "a1", "Check the first part"));
        assert_eq!(claude.names().len(), 1);
        claude.opens("s-2");
        // The new conversation has no record yet.
        claude.subagent_writes("a1", &shell("u9", "b9", "Wait for the build", NOW));
        assert_eq!(claude.names().len(), 2);
        claude.writes("s-2", &[notice("b9", ENDED_WELL)]);
        assert_eq!(claude.names(), ["Subagent Check the first part"]);
    }

    /// The record of one that was taken up again still tells of the earlier process.
    #[test]
    fn what_a_subagent_started_in_an_earlier_process_is_not_running() {
        let mut claude = Claude::new();
        let before = "2026-12-22T14:40:00.000Z";
        claude.subagent_writes("a9", &shell("u1", "b1", "Old build", before));
        let write = json!({"to": "a9", "message": "go on", "summary": "Go on with it"});
        let resumed = json!({"success": true, "resumedAgentId": "a9"});
        claude.writes(
            "s-1",
            &[call("u2", "SendMessage", write), result("u2", NOW, resumed)],
        );
        claude.subagent_writes("a9", &shell("u3", "b3", "New build", NOW));
        assert_eq!(
            claude.names(),
            ["Subagent Go on with it", "Shell New build"]
        );
    }

    /// It is followed from then on, not from the beginning of its record.
    #[test]
    fn a_subagent_that_was_forgotten_does_not_bring_back_what_it_started() {
        let mut claude = Claude::new();
        claude.writes("s-1", &agent("u1", "a1", "Check the first part"));
        claude.subagent_writes("a1", &shell("u9", "b9", "Wait for the build", NOW));
        assert_eq!(claude.names().len(), 2);
        claude.writes("s-1", &[notice("b9", ENDED_WELL), notice("a1", ENDED_WELL)]);
        for n in 0..ENDED {
            let id = format!("n{n}");
            claude.writes("s-1", &agent(&format!("c{n}"), &id, "Read"));
            claude.writes("s-1", &[notice(&id, ENDED_WELL)]);
        }
        assert!(claude.names().is_empty());
        assert!(claude.tasks.look("a1").is_none());
        let write = json!({"to": "a1", "message": "go on", "summary": "Go on with it"});
        let resumed = json!({"success": true, "resumedAgentId": "a1"});
        let later = "2026-12-22T15:20:00.000Z";
        claude.writes(
            "s-1",
            &[
                call("u2", "SendMessage", write),
                result("u2", later, resumed),
            ],
        );
        assert_eq!(claude.names(), ["Subagent Go on with it"]);
    }

    /// `adapter-5` S-7: it goes on under its old name.
    #[test]
    fn many_commands_do_not_push_out_a_subagent_that_ended() {
        let mut claude = Claude::new();
        claude.writes("s-1", &agent("u1", "a1", "Check the first part"));
        for n in 0..=ENDED {
            let task = format!("b{n}");
            claude.subagent_writes("a1", &shell(&format!("c{n}"), &task, "Build", NOW));
            claude.writes("s-1", &[notice(&task, ENDED_WELL)]);
        }
        claude.writes("s-1", &[notice("a1", ENDED_WELL)]);
        assert!(claude.names().is_empty());
        for n in 0..=ENDED {
            let task = format!("d{n}");
            claude.writes("s-1", &shell(&format!("e{n}"), &task, "Test", NOW));
            claude.writes("s-1", &[notice(&task, ENDED_WELL)]);
        }
        assert!(claude.names().is_empty());
        assert!(
            claude.tasks.look("d0").is_none(),
            "only the last ones are kept"
        );
        assert!(claude.tasks.look(&format!("d{ENDED}")).is_some());
        let write = json!({"to": "a1", "message": "go on"});
        let resumed = json!({"success": true, "resumedAgentId": "a1"});
        claude.writes(
            "s-1",
            &[call("u2", "SendMessage", write), result("u2", NOW, resumed)],
        );
        assert_eq!(claude.names(), ["Subagent Check the first part"]);
    }

    /// A subagent that was stopped or had ended goes on when it is written to.
    #[test]
    fn a_subagent_that_is_taken_up_again_runs_again() {
        let mut claude = Claude::new();
        let asked = json!({"description": "Kod oku", "prompt": "Read all of it"});
        let begun = json!({"isAsync": true, "status": "async_launched", "agentId": "a1"});
        let write = json!({"to": "a1", "message": "go on with your task"});
        let resumed = json!({"success": true, "message": "Resuming agent a1",
            "resumedAgentId": "a1", "revivedAgentId": "a1"});
        claude.writes(
            "s-1",
            &[
                call("u1", "Agent", asked),
                result("u1", NOW, begun),
                call("u2", "TaskStop", json!({"task_id": "a1"})),
                result(
                    "u2",
                    NOW,
                    json!({"task_id": "a1", "task_type": "local_agent"}),
                ),
                notice("a1", "<status>killed</status>"),
            ],
        );
        assert!(claude.names().is_empty());
        let again = [
            call("u3", "SendMessage", write.clone()),
            result("u3", NOW, resumed.clone()),
        ];
        claude.writes("s-1", &again);
        let mut taken = notice("a1", "<status>killed</status>");
        taken["operation"] = "remove".into();
        claude.writes("s-1", &[taken]);
        assert_eq!(claude.names(), ["Subagent Kod oku"]);
        let work = claude.tasks.look("a1").unwrap();
        assert_eq!(
            (work.about.as_deref(), work.running),
            (Some("Read all of it"), true)
        );
        // Written to while it runs, it is not there twice.
        let more = json!({"success": true, "message": "Message queued for delivery"});
        claude.writes(
            "s-1",
            &[
                call("u4", "SendMessage", write.clone()),
                result("u4", NOW, more),
            ],
        );
        let twice = [call("u5", "SendMessage", write), result("u5", NOW, resumed)];
        claude.writes("s-1", &twice);
        assert_eq!(claude.names(), ["Subagent Kod oku"]);
        claude.writes("s-1", &[notice("a1", "<status>completed</status>")]);
        assert!(claude.names().is_empty());

        // One of an earlier process, which this one never saw begin.
        let write = json!({"to": "a9", "message": "go on", "summary": "Go on with the review"});
        let resumed = json!({"success": true, "resumedAgentId": "a9"});
        claude.writes(
            "s-1",
            &[call("u6", "SendMessage", write), result("u6", NOW, resumed)],
        );
        assert_eq!(claude.names(), ["Subagent Go on with the review"]);
    }

    #[test]
    fn work_is_named_from_its_start_until_its_end() {
        let mut claude = Claude::new();
        assert!(claude.names().is_empty(), "no record yet");
        claude.writes("s-1", &shell("u1", "b1", "Derleme izle", NOW));
        // Subagents run in the background also when they were not asked to.
        claude.writes(
            "s-1",
            &[
                call(
                    "u2",
                    "Agent",
                    json!({"description": "Kod oku", "prompt": "…"}),
                ),
                result(
                    "u2",
                    NOW,
                    json!({"isAsync": true, "status": "async_launched", "agentId": "a1",
                        "description": "Kod oku"}),
                ),
                call(
                    "u3",
                    "Monitor",
                    json!({"command": "tail -f log", "description": "Log"}),
                ),
                result("u3", NOW, json!({"taskId": "m1", "timeoutMs": 1000})),
                call(
                    "u4",
                    "Bash",
                    json!({"command": "ls", "description": "Kısa"}),
                ),
                result("u4", NOW, json!({"stdout": "a"})),
                call("u5", "Bash", json!({"command": "sleep 5\nls"})),
                result("u5", NOW, json!({"backgroundTaskId": "b2"})),
            ],
        );
        let all = [
            "Shell Derleme izle",
            "Subagent Kod oku",
            "Monitor Log",
            "Shell sleep 5",
        ];
        assert_eq!(claude.names(), all);
        // A monitor tells what it saw and goes on.
        claude.writes("s-1", &[notice("m1", "<event>x</event>")]);
        assert_eq!(claude.names(), all);
        claude.writes(
            "s-1",
            &[
                notice("b1", "<status>killed</status>"),
                notice("a1", "<status>completed</status>"),
                call("u6", "TaskStop", json!({"task_id": "b2"})),
                result(
                    "u6",
                    NOW,
                    json!({"message": "Successfully stopped", "task_id": "b2"}),
                ),
            ],
        );
        assert_eq!(claude.names(), ["Monitor Log"]);
    }

    /// `adapter-11` AC-1.
    #[test]
    fn a_shell_can_be_looked_into_while_it_runs_and_after() {
        let mut claude = Claude::new();
        let output = claude.home.path().join("b1.output");
        std::fs::write(&output, "starting\n").unwrap();
        let input = json!({"command": "npm run build\nnpm test", "description": "Derleme"});
        let started = json!({"backgroundTaskId": "b1", "backgroundOutputPath": &output});
        claude.writes(
            "s-1",
            &[call("u1", "Bash", input), result("u1", NOW, started)],
        );
        assert_eq!(claude.names(), ["Shell Derleme"]);
        let work = claude.tasks.look("b1").unwrap();
        assert_eq!(work.about.as_deref(), Some("npm run build\nnpm test"));
        assert_eq!(
            (&*work.rows, work.running),
            (&["starting".to_owned()][..], true)
        );
        std::fs::write(&output, "starting\nbuilt\n").unwrap();
        claude.writes("s-1", &[notice("b1", "<status>completed</status>")]);
        assert!(claude.names().is_empty());
        let work = claude.tasks.look("b1").unwrap();
        assert_eq!((work.rows.len(), work.running), (2, false));
        assert_eq!(claude.tasks.look("b2"), None);
    }

    /// A record that names another file does not lead there.
    #[test]
    fn only_the_output_of_the_task_itself_is_read() {
        let mut claude = Claude::new();
        let other = claude.home.path().join("private.txt");
        std::fs::write(&other, "private").unwrap();
        for (task, path) in [
            ("b1", other.clone()),
            ("../b2", other),
            ("b3", "b3.output".into()),
        ] {
            let input = json!({"command": "ls", "description": "x"});
            let started = json!({"backgroundTaskId": task, "backgroundOutputPath": path});
            claude.writes(
                "s-1",
                &[call(task, "Bash", input), result(task, NOW, started)],
            );
            claude.names();
            assert_eq!(claude.tasks.look(task).unwrap().rows, [""; 0], "{task}");
        }
    }

    /// `adapter-11` AC-2.
    #[test]
    fn a_subagent_shows_its_task_and_its_steps() {
        let mut claude = Claude::new();
        let input = json!({"description": "Kod oku", "prompt": "Read a.rs and sum it up."});
        let started = json!({"isAsync": true, "agentId": "a1"});
        claude.writes(
            "s-1",
            &[call("u1", "Agent", input), result("u1", NOW, started)],
        );
        assert_eq!(claude.names(), ["Subagent Kod oku"]);
        assert_eq!(
            claude.tasks.look("a1").unwrap().rows,
            [""; 0],
            "it did nothing yet"
        );
        let folder = claude.record("s-1").with_extension("").join("subagents");
        std::fs::create_dir_all(&folder).unwrap();
        let said = json!({"type": "assistant", "message": {"content": [
            {"type": "thinking", "thinking": "hm"}, {"type": "text", "text": "I read it."}]}});
        let came = json!({"type": "user", "message": {"content": [{"type": "tool_result",
            "tool_use_id": "u9", "content": [{"type": "text", "text": "fn main() {}"}]}]}});
        let lines = [
            json!({"type": "user", "message": {"content": "Read a.rs and sum it up."}}),
            said,
            call("u9", "Read", json!({"file_path": "src/a.rs"})),
            came,
        ];
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        std::fs::write(folder.join("agent-a1.jsonl"), text).unwrap();
        let work = claude.tasks.look("a1").unwrap();
        assert_eq!(work.about.as_deref(), Some("Read a.rs and sum it up."));
        assert_eq!(
            work.rows,
            ["I read it.", "▸ Read: src/a.rs", "  fn main() {}"]
        );
    }

    /// A step of a subagent, at `at`.
    fn step_at(at: &str, tool: &str, input: Value) -> Value {
        let mut line = call("u9", tool, input);
        line["isSidechain"] = true.into();
        line["timestamp"] = at.into();
        line
    }

    /// `adapter-11` AC-6.
    #[test]
    fn a_subagent_says_what_it_does_now() {
        let mut claude = Claude::new();
        claude.writes("s-1", &agent("u1", "a1", "Check the cart"));
        claude.writes("s-1", &shell("u2", "b1", "Build", NOW));
        assert_eq!(claude.doing(), [None, None], "it did nothing yet");
        let steps = [
            (
                "Bash",
                json!({"command": "cd shop && npm test", "description": "Run the tests"}),
                "Run the tests",
            ),
            (
                "Read",
                json!({"file_path": "C:\\code\\shop\\src\\cart.rs"}),
                "Read: cart.rs",
            ),
            (
                "Edit",
                json!({"file_path": "/home/deniz/shop/total.rs"}),
                "Edit: total.rs",
            ),
        ];
        for (tool, input, told) in steps {
            claude.subagent_writes("a1", &[step_at(NOW, tool, input)]);
            assert_eq!(claude.doing(), [Some(told.to_owned()), None]);
            // What came back and what it writes is no step; the last one stands until the next.
            let mut wrote = says("assistant", "The cart adds up twice.");
            wrote["isSidechain"] = true.into();
            claude.subagent_writes("a1", &[result("u9", NOW, json!({})), wrote]);
            assert_eq!(claude.doing(), [Some(told.to_owned()), None]);
        }
        // A copy of what was sent to the model is no step either.
        let mut sent = step_at(NOW, "Read", json!({"file_path": "old.rs"}));
        sent["type"] = "api-request-blob".into();
        claude.subagent_writes("a1", &[sent]);
        // Nor is what its starter does.
        claude.writes("s-1", &[call("u3", "Read", json!({"file_path": "b.rs"}))]);
        assert_eq!(claude.doing()[0].as_deref(), Some("Edit: total.rs"));
        // It is told as well while the screen shows something else.
        claude.writes("s-1", &[over()]);
        let told = claude.tasks.recorded(claude.home.path(), 42, utc).unwrap();
        assert_eq!(told.work[0].doing.as_deref(), Some("Edit: total.rs"));
    }

    /// `adapter-11` AC-6: what it did before it ended is not what it does now.
    #[test]
    fn a_subagent_that_is_taken_up_again_does_not_begin_with_its_old_step() {
        let resumed = |id: &str, agent: &str, at: &str| {
            let write = json!({"to": agent, "message": "go on", "summary": "Go on with it"});
            let back = json!({"success": true, "resumedAgentId": agent});
            [call(id, "SendMessage", write), result(id, at, back)]
        };
        let test = || json!({"command": "npm test", "description": "Run the tests"});
        let mut claude = Claude::new();
        claude.writes("s-1", &agent("u1", "a1", "Check the cart"));
        claude.subagent_writes("a1", &[step_at(NOW, "Bash", test())]);
        assert_eq!(claude.doing(), [Some("Run the tests".to_owned())]);
        claude.writes("s-1", &[notice("a1", ENDED_WELL)]);
        assert_eq!(claude.doing(), []);
        let later = "2026-12-22T15:05:00.000Z";
        claude.writes("s-1", &resumed("u2", "a1", later));
        assert_eq!(claude.doing(), [None]);
        claude.subagent_writes(
            "a1",
            &[step_at(later, "Read", json!({"file_path": "a.rs"}))],
        );
        assert_eq!(claude.doing(), [Some("Read: a.rs".to_owned())]);
        // One that an earlier process began.
        claude.subagent_writes("a9", &[step_at(NOW, "Bash", test())]);
        claude.writes("s-1", &resumed("u3", "a9", later));
        assert_eq!(claude.doing()[1], None);
        claude.subagent_writes("a9", &[step_at(later, "Bash", test())]);
        assert_eq!(claude.doing()[1].as_deref(), Some("Run the tests"));
    }

    /// `adapter-11` AC-8: a look costs what was added since the last one.
    #[test]
    fn only_what_a_subagents_record_grew_by_is_read() {
        let mut claude = Claude::new();
        let step = |name: &str| {
            let input = json!({"command": "npm test", "description": name});
            step_at(NOW, "Bash", input)
        };
        claude.writes("s-1", &agent("u1", "a1", "Check the cart"));
        claude.subagent_writes("a1", &[step("Run the tests")]);
        assert_eq!(claude.doing(), [Some("Run the tests".to_owned())]);
        // What was read already is not looked at again, whatever stands there now.
        let folder = claude.record("s-1").with_extension("").join("subagents");
        let file = folder.join("agent-a1.jsonl");
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, text.replace("Run the tests", "Fix the tests")).unwrap();
        assert_eq!(claude.doing(), [Some("Run the tests".to_owned())]);
        claude.subagent_writes("a1", &[step("Read the docs")]);
        assert_eq!(claude.doing(), [Some("Read the docs".to_owned())]);
    }

    /// `session-10` AC-9: what a subagent was asked is no command.
    #[test]
    fn the_command_of_what_runs_is_known_in_whole_words() {
        let mut claude = Claude::new();
        claude.writes("s-1", &shell("u1", "b1", "Build", NOW));
        claude.writes("s-1", &agent("u2", "a1", "Check the first part"));
        let long = format!("await {}review-10", "x ".repeat(1993));
        let watch = json!({"command": long, "description": "Log"});
        claude.writes(
            "s-1",
            &[
                call("u3", "Monitor", watch),
                result("u3", NOW, json!({"taskId": "m1"})),
            ],
        );
        assert_eq!(claude.names().len(), 3);
        assert_eq!(claude.tasks.command("b1"), Some("sleep 9"));
        assert_eq!(claude.tasks.command("a1"), None);
        let kept = claude.tasks.look("m1").unwrap().about.unwrap();
        assert!(kept.ends_with(" review-1"), "cut in the middle of a word");
        assert!(claude.tasks.command("m1").unwrap().ends_with(" x"));
        claude.writes("s-1", &[notice("b1", ENDED_WELL)]);
        claude.names();
        assert_eq!(claude.tasks.command("b1"), None, "it ended");
    }

    /// Those of a conversation that was closed and opened again ended with the old process.
    #[test]
    fn work_from_before_the_process_started_is_not_running() {
        let mut claude = Claude::new();
        claude.writes(
            "s-1",
            &shell("u1", "b1", "eski", "2026-12-22T14:59:59.900Z"),
        );
        claude.writes("s-1", &shell("u2", "b2", "yeni", NOW));
        assert_eq!(claude.names(), ["Shell yeni"]);
    }

    #[test]
    fn work_goes_on_when_the_owner_clears_the_conversation() {
        let mut claude = Claude::new();
        claude.writes("s-1", &shell("u1", "b1", "Derleme izle", NOW));
        assert_eq!(claude.names(), ["Shell Derleme izle"]);
        claude.opens("s-2");
        assert_eq!(claude.names(), ["Shell Derleme izle"]);
        claude.writes("s-2", &[notice("b1", "<status>completed</status>")]);
        assert!(claude.names().is_empty());
    }

    #[test]
    fn a_line_is_read_once_it_is_whole() {
        let mut claude = Claude::new();
        let [asked, started] = shell("u1", "b1", "Derleme izle", NOW);
        claude.writes("s-1", &[asked]);
        let text = started.to_string();
        let (first, second) = text.split_at(text.len() / 2);
        let add = |part: &str| {
            let file = claude.record("s-1");
            let mut all = std::fs::read_to_string(&file).unwrap();
            all.push_str(part);
            std::fs::write(file, all).unwrap();
        };
        add(first);
        let half = {
            let utc = |_| String::from("2026-12-22T15:00:00Z");
            claude.tasks.read(claude.home.path(), 42, &[], utc)
        };
        assert_eq!(half, []);
        let file = claude.record("s-1");
        let whole = std::fs::read_to_string(&file).unwrap() + second + "\n";
        std::fs::write(&file, whole).unwrap();
        assert_eq!(claude.names(), ["Shell Derleme izle"]);
    }

    #[test]
    fn a_name_is_one_plain_row() {
        let mut claude = Claude::new();
        let long = format!("a\u{1b}[31m\u{202e}b\nikinci {}", "x".repeat(300));
        claude.writes("s-1", &shell("u1", "b1", &long, NOW));
        assert_eq!(claude.names(), ["Shell a[31mb"]);
        // Names a file outside the records' folder.
        claude.opens("../../../s-1");
        assert_eq!(claude.names(), ["Shell a[31mb"]);
    }

    #[test]
    fn what_an_earlier_process_with_the_same_number_left_is_not_its_own() {
        let home = tempfile::tempdir().unwrap();
        let folder = crate::claude_dir(home.path()).join("sessions");
        std::fs::create_dir_all(&folder).unwrap();
        let id = "11111111-2222-4333-8444-555555555555";
        let tell = |id: &str| {
            let said =
                json!({"sessionId": id, "cwd": home.path(), "entrypoint": "sdk"}).to_string();
            std::fs::write(folder.join("4711.json"), said).unwrap();
        };
        tell(id);
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let now = i64::try_from(now.unwrap().as_millis()).unwrap();
        let open = |started| claude_open_since(&crate::claude_dir(home.path()), 4711, started);
        let said = ClaudeOpen {
            conversation: id.to_owned(),
            folder: Some(home.path().to_owned()),
            interactive: false,
        };
        assert_eq!(open(now - 60_000), Some(said));
        assert_eq!(open(now + 60_000), None);
        assert_eq!(
            claude_open_since(&crate::claude_dir(home.path()), 4712, now),
            None
        );
        tell("--continue");
        assert_eq!(open(now - 60_000), None, "goes on a command line");
    }

    #[test]
    fn a_process_says_since_when_it_has_its_conversation() {
        let home = tempfile::tempdir().unwrap();
        let folder = crate::claude_dir(home.path()).join("sessions");
        std::fs::create_dir_all(&folder).unwrap();
        let id = "11111111-2222-4333-8444-555555555555";
        let tell = |pid: u32, said: Value| {
            std::fs::write(folder.join(format!("{pid}.json")), said.to_string()).unwrap();
        };
        tell(1, json!({"sessionId": id, "startedAt": 1000}));
        // It took this one up later, with `/resume` or `/clear`.
        tell(
            2,
            json!({"sessionId": id, "startedAt": 1000, "sessionSince": 5000}),
        );
        // Without a time, or with nothing that is a conversation, it says nothing.
        tell(3, json!({"sessionId": id}));
        tell(4, json!({"sessionId": "--continue", "startedAt": 1000}));
        let had = |pid| claude_open_from(home.path(), pid);
        assert_eq!(had(1), Some((id.to_owned(), 1000)));
        assert_eq!(had(2), Some((id.to_owned(), 5000)));
        assert_eq!([3, 4, 5].map(had), [None, None, None]);
    }
}
