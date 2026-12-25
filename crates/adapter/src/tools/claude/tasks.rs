//! The names of Claude Code's background work, from the files it keeps itself: which
//! conversation a process has open (`sessions/<pid>.json`), and in that conversation's record
//! what was started in the background and what has ended. Only read, never written.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::Value;

use crate::record::{TAIL_BYTES, read_from};
use crate::template::plain_name;
use crate::tools::Tasks;
use crate::{Child, Kind, Work, work};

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
    record: Option<PathBuf>,
    /// How far the record has been read.
    at: u64,
    /// Tool calls without a result yet.
    calls: HashMap<String, Call>,
    /// What runs.
    open: Vec<Task>,
    /// What ended last.
    ended: Vec<Task>,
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
    /// Where its output is, or the conversation of a subagent.
    kept: Option<PathBuf>,
}

/// How many that ended can still be looked into.
const ENDED: usize = 20;

impl Tasks for ClaudeTasks {
    fn read(
        &mut self,
        home: &Path,
        pid: u32,
        _shown: &[Child],
        utc: fn(i64) -> String,
    ) -> Vec<Child> {
        self.follow(home, pid, utc);
        let child = |task: &Task| Child {
            id: Some(task.id.clone()),
            ..Child::new(task.kind, task.name.clone())
        };
        self.open.iter().map(child).collect()
    }

    fn look(&self, id: &str) -> Option<Work> {
        let of = |tasks: &'_ [Task]| tasks.iter().position(|t| t.id == id);
        let running = of(&self.open);
        let task = running.map(|i| &self.open[i]);
        let task = task.or_else(|| of(&self.ended).map(|i| &self.ended[i]))?;
        let rows = task.kept.as_deref().map(|file| match task.kind {
            Kind::Subagent => work::steps(file, step),
            _ => work::output(file),
        });
        Some(Work {
            kind: task.kind,
            name: task.name.clone(),
            about: task.about.clone(),
            rows: rows.unwrap_or_default(),
            running: running.is_some(),
        })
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
                    let command = input["command"].as_str();
                    let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
                    // The second ones are those of a message to a subagent.
                    let name = input["description"].as_str().or(input["summary"].as_str());
                    let about = input["prompt"].as_str().or(input["message"].as_str());
                    let call_of = Call {
                        tool: text(&call["name"]),
                        name: name.or(command).and_then(plain_name),
                        about: command.or(about).and_then(work::about),
                    };
                    self.calls.insert(text(&call["id"]), call_of);
                }
            }
            Some("user") => {
                let ids = blocks.filter_map(|b| b["tool_use_id"].as_str());
                let calls: Vec<_> = ids.filter_map(|id| self.calls.remove(id)).collect();
                if let Some(call) = calls.into_iter().next() {
                    self.returned(call, line, started);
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
                    self.end(id);
                }
            }
            _ => {}
        }
    }

    /// A tool call came back: either what it started runs on, or it stopped something, or a
    /// subagent that had ended goes on because it was written to.
    fn returned(&mut self, call: Call, line: &Value, started: &str) {
        let result = &line["toolUseResult"];
        let (kind, id) = match &*call.tool {
            "TaskStop" => return self.end(result["task_id"].as_str().unwrap_or_default()),
            "Monitor" => (Kind::Monitor, &result["taskId"]),
            "SendMessage" => (Kind::Subagent, &result["resumedAgentId"]),
            _ if result["isAsync"] == true => (Kind::Subagent, &result["agentId"]),
            _ => (Kind::Shell, &result["backgroundTaskId"]),
        };
        // To the second: what an earlier process of the conversation started ended with it.
        let since = started.get(..19).unwrap_or(started);
        let now = line["timestamp"].as_str().is_some_and(|at| at >= since);
        if let Some(id) = id.as_str().filter(|_| now) {
            if self.open.iter().any(|t| t.id == id) {
                return;
            }
            if let Some(at) = self.ended.iter().position(|t| t.id == id) {
                self.open.push(self.ended.remove(at));
                return;
            }
            let kept = match kind {
                Kind::Subagent => self.conversation_of(id),
                _ => output_of(id, &result["backgroundOutputPath"]),
            };
            self.open.push(Task {
                id: id.to_owned(),
                kind,
                name: call.name,
                about: call.about,
                kept,
            });
        }
    }

    fn end(&mut self, id: &str) {
        if let Some(at) = self.open.iter().position(|t| t.id == id) {
            let task = self.open.remove(at);
            if self.ended.len() == ENDED {
                self.ended.remove(0);
            }
            self.ended.push(task);
        }
    }

    /// Subagents have theirs in a folder beside the record they were started in.
    fn conversation_of(&self, id: &str) -> Option<PathBuf> {
        let folder = self.record.as_ref()?.with_extension("").join("subagents");
        is_plain(id).then(|| folder.join(format!("agent-{id}.jsonl")))
    }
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

        fn names(&mut self) -> Vec<String> {
            let utc = |ms| {
                assert_eq!(ms, STARTED);
                "2026-12-22T15:00:00Z".to_owned()
            };
            let open = self.tasks.read(self.home.path(), 42, &[], utc);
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
