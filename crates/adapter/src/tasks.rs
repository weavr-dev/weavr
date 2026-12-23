//! The names of Claude Code's background work, from the files it keeps itself: which
//! conversation a process has open (`sessions/<pid>.json`), and in that conversation's record
//! what was started in the background and what has ended. Only read, never written.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::Value;

use crate::record::{TAIL_BYTES, read_from};
use crate::template::plain_name;
use crate::{Child, Kind};

/// What the Claude Code process `pid` says of itself, and the conversation it has open now: also
/// after its owner cleared the one it began with.
fn open_in(claude: &Path, pid: u32) -> Option<(Value, String)> {
    let session = claude.join("sessions").join(format!("{pid}.json"));
    let session: Value = serde_json::from_slice(&std::fs::read(session).ok()?).ok()?;
    let id = session["sessionId"].as_str()?.to_owned();
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
    id.chars().all(plain).then_some((session, id))
}

/// The conversation that the Claude Code process `pid` has open now.
pub fn claude_open(home: &Path, pid: u32) -> Option<String> {
    let (_, id) = open_in(&crate::claude_dir(home), pid)?;
    (!id.is_empty()).then_some(id)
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
pub fn claude_open_since(home: &Path, pid: u32, started_at_ms: i64) -> Option<ClaudeOpen> {
    let claude = crate::claude_dir(home);
    let written = std::fs::metadata(claude.join("sessions").join(format!("{pid}.json")));
    let written = written.ok()?.modified().ok()?;
    let started = Duration::from_millis(u64::try_from(started_at_ms).ok()?);
    let own = written + CLOCKS >= SystemTime::UNIX_EPOCH + started;
    let (said, id) = open_in(&claude, pid).filter(|_| own)?;
    let is = |field: &str, wanted: &str| said[field].as_str().is_none_or(|v| v == wanted);
    let folder = said["cwd"].as_str().map(PathBuf::from);
    crate::resume::is_id(&id).then(|| ClaudeOpen {
        folder: folder.filter(|f| f.is_absolute()),
        interactive: is("kind", "interactive") && is("entrypoint", "cli"),
        conversation: id,
    })
}

/// The background work of one Claude Code process, followed as its record grows.
#[derive(Debug, Default)]
pub struct ClaudeTasks {
    conversation: String,
    record: Option<PathBuf>,
    /// How far the record has been read.
    at: u64,
    /// Tool calls without a result yet: the tool and what the call was for.
    calls: HashMap<String, (String, Option<String>)>,
    /// What runs, by the task's id.
    open: Vec<(String, Child)>,
}

impl ClaudeTasks {
    /// What runs now, oldest first. `utc` writes milliseconds since 1970 as ISO 8601.
    pub fn read(&mut self, home: &Path, pid: u32, utc: fn(i64) -> String) -> Vec<Child> {
        self.follow(home, pid, utc);
        self.open.iter().map(|(_, child)| child.clone()).collect()
    }

    fn follow(&mut self, home: &Path, pid: u32, utc: fn(i64) -> String) -> Option<()> {
        let claude = crate::claude_dir(home);
        let (session, conversation) = open_in(&claude, pid)?;
        // The work outlives a conversation its owner cleared; its end is told in the next one.
        if conversation != self.conversation {
            self.conversation.clone_from(&conversation);
            self.record = None;
            self.calls.clear();
        }
        if self.record.is_none() {
            let name = format!("{conversation}.jsonl");
            let folders = std::fs::read_dir(claude.join("projects")).ok()?;
            let mut files = folders.flatten().map(|f| f.path().join(&name));
            let file = files.find(|f| f.is_file())?;
            self.at = std::fs::metadata(&file)
                .ok()?
                .len()
                .saturating_sub(TAIL_BYTES);
            self.record = Some(file);
        }
        let bytes = read_from(self.record.as_ref()?, self.at)?;
        // The last line may be half written; it is read when it is whole.
        let whole = bytes.iter().rposition(|b| *b == b'\n')? + 1;
        self.at += whole as u64;
        let started = utc(session["startedAt"].as_i64()?);
        for line in bytes[..whole].split(|b| *b == b'\n') {
            let has = |text: &[u8]| line.windows(text.len()).any(|w| w == text);
            if (has(b"\"tool_use") || has(b"<task-notification>"))
                && let Ok(line) = serde_json::from_slice::<Value>(line)
            {
                self.take(&line, &started);
            }
        }
        Some(())
    }

    fn take(&mut self, line: &Value, started: &str) {
        let blocks = line["message"]["content"].as_array().into_iter().flatten();
        match line["type"].as_str() {
            Some("assistant") => {
                for call in blocks.filter(|b| b["type"] == "tool_use") {
                    let input = &call["input"];
                    let about = input["description"].as_str().or(input["command"].as_str());
                    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
                    let call_of = (text(&call["name"]), about.and_then(plain_name));
                    self.calls.insert(text(&call["id"]), call_of);
                }
            }
            Some("user") => {
                let ids = blocks.filter_map(|b| b["tool_use_id"].as_str());
                let calls: Vec<_> = ids.filter_map(|id| self.calls.remove(id)).collect();
                if let Some((tool, name)) = calls.into_iter().next() {
                    self.returned(&tool, name, line, started);
                }
            }
            Some("queue-operation") => {
                let notice = line["content"].as_str().unwrap_or_default();
                // Without a status it is a monitor that saw something and goes on.
                if notice.starts_with("<task-notification>")
                    && notice.contains("<status>")
                    && let Some((_, rest)) = notice.split_once("<task-id>")
                    && let Some((id, _)) = rest.split_once("</task-id>")
                {
                    self.open.retain(|(open, _)| open != id);
                }
            }
            _ => {}
        }
    }

    /// A tool call came back: either what it started runs on, or it stopped something.
    fn returned(&mut self, tool: &str, name: Option<String>, line: &Value, started: &str) {
        let result = &line["toolUseResult"];
        let (kind, id) = match tool {
            "TaskStop" => {
                let id = result["task_id"].as_str();
                return self.open.retain(|(open, _)| Some(open.as_str()) != id);
            }
            "Monitor" => (Kind::Monitor, &result["taskId"]),
            _ if result["isAsync"] == true => (Kind::Subagent, &result["agentId"]),
            _ => (Kind::Shell, &result["backgroundTaskId"]),
        };
        // To the second: what an earlier process of the conversation started ended with it.
        let since = started.get(..19).unwrap_or(started);
        let now = line["timestamp"].as_str().is_some_and(|at| at >= since);
        if let Some(id) = id.as_str().filter(|_| now) {
            self.open.push((id.to_owned(), Child { kind, name }));
        }
    }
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

        fn names(&mut self) -> Vec<String> {
            let utc = |ms| {
                assert_eq!(ms, STARTED);
                "2026-12-22T15:00:00Z".to_owned()
            };
            let open = self.tasks.read(self.home.path(), 42, utc);
            open.into_iter()
                .map(|c| format!("{:?} {}", c.kind, c.name.unwrap()))
                .collect()
        }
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
        json!({"type": "queue-operation", "operation": "enqueue", "content": format!(
            "<task-notification>\n<task-id>{task}</task-id>\n{rest}\n</task-notification>")})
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
            claude.tasks.read(claude.home.path(), 42, utc)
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
        let open = |started| claude_open_since(home.path(), 4711, started);
        let said = ClaudeOpen {
            conversation: id.to_owned(),
            folder: Some(home.path().to_owned()),
            interactive: false,
        };
        assert_eq!(open(now - 60_000), Some(said));
        assert_eq!(open(now + 60_000), None);
        assert_eq!(claude_open_since(home.path(), 4712, now), None);
        tell("--continue");
        assert_eq!(open(now - 60_000), None, "goes on a command line");
    }
}
