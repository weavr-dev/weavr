//! Antigravity's background work (`adapter-11`). Its screen says what runs, by command and by
//! role; the records it keeps of its conversations say the rest. Nothing on the computer tells
//! which conversation a process has open, so the one is taken that began the work shown and did
//! not end it. Only read, never written.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use serde_json::Value;

use crate::record::{TAIL_BYTES, read_from};
use crate::template::plain_name;
use crate::tools::Tasks;
use crate::{Child, Kind, Work, work};

/// The conversations looked through, the newest first.
const LOOKED_THROUGH: usize = 8;
/// How long it takes until work that was not found is looked for again.
const AGAIN: Duration = Duration::from_secs(5);
/// How many that ended can still be looked into.
const KEPT: usize = 20;

#[derive(Debug, Default)]
pub struct AntigravityTasks {
    shown: Vec<Child>,
    /// As `shown`, with an id where the work was found.
    children: Vec<Child>,
    looked: Option<Instant>,
    /// What was found, also what ended since.
    known: Vec<Begun>,
}

/// Work as a conversation's record has it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Begun {
    id: String,
    kind: Kind,
    /// Its command in one row, or its type and role, as the screen names it.
    name: String,
    about: Option<String>,
    /// Its output, or its own conversation.
    kept: PathBuf,
}

impl Tasks for AntigravityTasks {
    fn read(
        &mut self,
        home: &Path,
        _pid: u32,
        shown: &[Child],
        _utc: fn(i64) -> String,
    ) -> Vec<Child> {
        let found = self.children.iter().all(|c| c.id.is_some());
        let lately = self.looked.is_some_and(|at| at.elapsed() < AGAIN);
        if self.shown != shown || !(found || lately) {
            self.shown = shown.to_vec();
            self.children = self.find(home, shown);
            self.looked = Some(Instant::now());
        }
        self.children.clone()
    }

    fn look(&self, id: &str) -> Option<Work> {
        let begun = self.known.iter().find(|b| b.id == id)?;
        let (rows, more) = match begun.kind {
            Kind::Subagent => work::steps(&begun.kept, step),
            _ => work::output(&begun.kept),
        };
        let (about, long) = work::shown_about(begun.about.as_deref());
        Some(Work {
            kind: begun.kind,
            name: Some(begun.name.clone()),
            about,
            rows,
            running: self.children.iter().any(|c| c.id.as_deref() == Some(id)),
            cut: more || long,
        })
    }

    fn command(&self, id: &str) -> Option<&str> {
        let mut commands = self.known.iter().filter(|b| b.kind == Kind::Shell);
        let command = commands.find(|b| b.id == id)?.about.as_deref();
        command.map(work::whole_words)
    }
}

impl AntigravityTasks {
    fn find(&mut self, home: &Path, shown: &[Child]) -> Vec<Child> {
        let named = shown.iter().any(|c| c.name.is_some());
        let conversations = if named { newest(home) } else { Vec::new() };
        let found = conversations.iter().find_map(|folder| {
            let mut begun = begun_in(folder);
            let of_all: Vec<Option<Begun>> = shown
                .iter()
                .map(|child| {
                    let at = begun.iter().position(|b| is_the_one(child, b))?;
                    Some(begun.remove(at))
                })
                .collect();
            // All that has a name, or it is another conversation's.
            let all = shown.iter().zip(&of_all);
            let mut all = all.filter(|(child, _)| child.name.is_some());
            all.all(|(_, found)| found.is_some()).then_some(of_all)
        });
        let found = found.unwrap_or_else(|| vec![None; shown.len()]);
        let with_id = shown.iter().zip(found).map(|(child, found)| {
            let mut child = child.clone();
            if let Some(begun) = found {
                child.id = Some(begun.id.clone());
                self.known.retain(|k| k.id != begun.id);
                self.known.push(begun);
            }
            child
        });
        let with_id = with_id.collect();
        let old = self.known.len().saturating_sub(KEPT);
        self.known.drain(..old);
        with_id
    }
}

/// The screen cuts a name that is too long for it.
fn is_the_one(child: &Child, begun: &Begun) -> bool {
    let name = child.name.as_deref().map(|n| n.trim_end_matches('…'));
    child.kind == begun.kind && name.is_some_and(|n| !n.is_empty() && begun.name.starts_with(n))
}

pub(super) fn record_in(folder: &Path) -> PathBuf {
    let logs = folder.join(".system_generated").join("logs");
    logs.join("transcript_full.jsonl")
}

/// The folders of the conversations written to last.
fn newest(home: &Path) -> Vec<PathBuf> {
    let written = |folder: PathBuf| {
        let at = std::fs::metadata(record_in(&folder))
            .ok()?
            .modified()
            .ok()?;
        Some((at, folder))
    };
    let mut all: Vec<(SystemTime, PathBuf)> =
        super::conversations(home).filter_map(written).collect();
    all.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    all.truncate(LOOKED_THROUGH);
    all.into_iter().map(|(_, folder)| folder).collect()
}

/// The work begun in a conversation that its record does not say has ended, the oldest first.
fn begun_in(folder: &Path) -> Vec<Begun> {
    let record = record_in(folder);
    let from = std::fs::metadata(&record).map_or(0, |m| m.len());
    let bytes = read_from(&record, from.saturating_sub(TAIL_BYTES)).unwrap_or_default();
    let mut begun = Vec::new();
    // What the subagents of the last message were asked for, by role.
    let mut asked: Vec<(String, String)> = Vec::new();
    for line in bytes.split(|b| *b == b'\n') {
        let Ok(line) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        let content = line["content"].as_str().unwrap_or_default();
        match line["type"].as_str() {
            Some("PLANNER_RESPONSE") => {
                let calls = line["tool_calls"].as_array().into_iter().flatten();
                let subagents = calls.filter(|c| c["name"] == "invoke_subagent");
                let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
                let of = |c: &Value| (text(&c["args"]["Role"]), text(&c["args"]["Prompt"]));
                asked = subagents.map(of).collect();
            }
            Some("GENERIC") => {
                begun.extend(command(folder, content));
                begun.extend(subagents(folder, content, &asked));
            }
            Some("SYSTEM_MESSAGE") => {
                if let Some((_, rest)) = content.split_once("Task id \"")
                    && let Some((id, rest)) = rest.split_once('"')
                    && rest.starts_with(" finished")
                {
                    begun.retain(|b| b.id != id);
                }
            }
            _ => {}
        }
    }
    begun
}

/// "Tool is running as a background task with task id: <conversation>/<task>".
fn command(folder: &Path, content: &str) -> Option<Begun> {
    let (_, rest) = content.split_once("background task with task id: ")?;
    let (id, rest) = rest.split_once('\n')?;
    let (conversation, task) = id.trim().split_once('/')?;
    if !(is_plain(conversation) && is_plain(task)) {
        return None;
    }
    let (_, rest) = rest.split_once("Task Description: ")?;
    let command = rest.split("\nTask logs are available at: ").next()?;
    let tasks = folder.join(".system_generated").join("tasks");
    Some(Begun {
        id: id.trim().to_owned(),
        kind: Kind::Shell,
        name: plain_name(command)?,
        about: work::about(command),
        kept: tasks.join(format!("{task}.log")),
    })
}

/// "Created the following subagent:" and an object for each.
fn subagents(folder: &Path, content: &str, asked: &[(String, String)]) -> Vec<Begun> {
    let Some((_, rest)) = content.split_once("Created the following subagent") else {
        return Vec::new();
    };
    let Some(at) = rest.find('{') else {
        return Vec::new();
    };
    let objects = serde_json::Deserializer::from_str(&rest[at..]).into_iter::<Value>();
    let objects = objects.map_while(Result::ok);
    let begun = objects.filter_map(|object| {
        let id = object["conversationId"]
            .as_str()
            .filter(|id| is_plain(id))?;
        let about = folder.join(".system_generated").join("subagents");
        let about = std::fs::read(about.join(format!("{id}.json"))).ok()?;
        let about: Value = serde_json::from_slice(&about).ok()?;
        let about = &about["subagentDescriptor"];
        let role = about["role"].as_str()?;
        let prompt = asked.iter().find(|(of, _)| of == role);
        Some(Begun {
            id: id.to_owned(),
            kind: Kind::Subagent,
            name: plain_name(&format!("{}: {role}", about["typeName"].as_str()?))?,
            about: prompt.and_then(|(_, prompt)| work::about(prompt)),
            kept: record_in(&folder.parent()?.join(id)),
        })
    });
    begun.collect()
}

pub(super) fn is_plain(id: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
    !id.is_empty() && id.chars().all(plain)
}

/// A line of a conversation as rows.
fn step(line: &Value) -> Vec<String> {
    let content = line["content"].as_str().unwrap_or_default();
    match line["type"].as_str() {
        Some("PLANNER_RESPONSE") => {
            let mut rows = match content.trim() {
                "" => Vec::new(),
                text => work::said(text),
            };
            for call in line["tool_calls"].as_array().into_iter().flatten() {
                rows.extend(work::used(
                    call["name"].as_str().unwrap_or("?"),
                    &call["args"],
                ));
            }
            rows
        }
        Some("GENERIC") => {
            let times = |row: &&str| {
                !(row.starts_with("Created At: ") || row.starts_with("Completed At: "))
            };
            let rows: Vec<&str> = content.lines().filter(times).collect();
            work::came_back(&rows.join("\n"))
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use serde_json::json;

    use super::*;

    /// Records as Antigravity 1.6.2 writes them, cut to what is read.
    struct Agy {
        home: tempfile::TempDir,
        tasks: AntigravityTasks,
    }

    impl Agy {
        fn new() -> Agy {
            let (home, tasks) = (tempfile::tempdir().unwrap(), AntigravityTasks::default());
            Agy { home, tasks }
        }

        fn folder(&self, conversation: &str) -> PathBuf {
            let brain = self.home.path().join(".gemini/antigravity-cli/brain");
            brain.join(conversation)
        }

        fn writes(&self, conversation: &str, lines: &[Value]) {
            let record = record_in(&self.folder(conversation));
            std::fs::create_dir_all(record.parent().unwrap()).unwrap();
            let mut text = std::fs::read_to_string(&record).unwrap_or_default();
            text.extend(lines.iter().map(|l| format!("{l}\n")));
            std::fs::write(record, text).unwrap();
        }

        /// The ids of what the screen shows; looked for at once.
        fn ids(&mut self, shown: &[Child]) -> Vec<Option<String>> {
            self.tasks.looked = None;
            let read = self
                .tasks
                .read(self.home.path(), 7, shown, |_| String::new());
            read.into_iter().map(|c| c.id).collect()
        }
    }

    fn began(conversation: &str, task: &str, command: &str) -> Value {
        json!({"type": "GENERIC", "status": "RUNNING", "content": format!(
            "Created At: 2026-12-24T09:36:42+03:00\nTool is running as a background task with \
             task id: {conversation}/{task}\nTask Description: {command}\nTask logs are \
             available at: file:///C:/x/{task}.log")})
    }

    fn finished(conversation: &str, task: &str) -> Value {
        json!({"type": "SYSTEM_MESSAGE", "status": "DONE", "content": format!(
            "<SYSTEM_MESSAGE>\n[Message] sender={conversation}/{task} content=Task id \
             \"{conversation}/{task}\" finished with result:\nDuration: 2m1s")})
    }

    fn shell(name: &str) -> Child {
        Child::new(Kind::Shell, Some(name.to_owned()))
    }

    /// `adapter-11` AC-3.
    #[test]
    fn a_command_is_found_by_what_the_screen_shows_of_it() {
        let mut agy = Agy::new();
        agy.writes(
            "c-1",
            &[
                began("c-1", "task-2", "npm test"),
                finished("c-1", "task-2"),
            ],
        );
        agy.writes(
            "c-2",
            &[began("c-2", "task-4", "npm test -- --watch\necho done")],
        );
        assert_eq!(agy.ids(&[shell("npm test")]), [Some("c-2/task-4".into())]);
        let tasks = agy.folder("c-2").join(".system_generated/tasks");
        std::fs::create_dir_all(&tasks).unwrap();
        std::fs::write(tasks.join("task-4.log"), "12 passed\n").unwrap();
        let command = agy.tasks.command("c-2/task-4");
        assert_eq!(command, Some("npm test -- --watch\necho done"));
        let work = agy.tasks.look("c-2/task-4").unwrap();
        assert_eq!(
            work.about.as_deref(),
            Some("npm test -- --watch\necho done")
        );
        assert_eq!(
            (&*work.rows, work.running),
            (&["12 passed".to_owned()][..], true)
        );
        // It ended: the screen shows nothing any more, and its window can still be read.
        assert_eq!(agy.ids(&[]), []);
        assert!(!agy.tasks.look("c-2/task-4").unwrap().running);
    }

    #[test]
    fn work_that_no_conversation_began_or_that_has_no_name_has_no_id() {
        let mut agy = Agy::new();
        agy.writes("c-1", &[began("c-1", "task-2", "npm test")]);
        assert_eq!(
            agy.ids(&[shell("npm test"), shell("cargo test")]),
            [None, None]
        );
        assert_eq!(agy.ids(&[Child::new(Kind::Task, None)]), [None]);
        assert_eq!(agy.ids(&[shell("npm te…")]), [Some("c-1/task-2".into())]);
        // An id is part of a path.
        agy.writes("c-3", &[began("..", "x/../y", "ls")]);
        assert_eq!(agy.ids(&[shell("ls")]), [None]);
    }

    /// `adapter-11` AC-2.
    #[test]
    fn a_subagent_shows_its_task_and_its_steps() {
        let mut agy = Agy::new();
        let created = "Created At: x\nCreated the following subagent:\n{\n  \"conversationId\": \
            \"c-9\"\n}\nThe subagent will send you a message";
        agy.writes(
            "c-1",
            &[
                json!({"type": "PLANNER_RESPONSE", "status": "DONE", "tool_calls": [
                    {"name": "invoke_subagent", "args": {"Prompt": "Count the files.",
                        "Role": "Counter", "TypeName": "self"}}]}),
                json!({"type": "GENERIC", "status": "DONE", "content": created}),
            ],
        );
        let about = agy.folder("c-1").join(".system_generated/subagents");
        std::fs::create_dir_all(&about).unwrap();
        let descriptor = json!({"subagentDescriptor": {"typeName": "self", "role": "Counter"}});
        std::fs::write(about.join("c-9.json"), descriptor.to_string()).unwrap();
        agy.writes(
            "c-9",
            &[
                json!({"type": "PLANNER_RESPONSE", "content": "I count.", "tool_calls": [
                    {"name": "run_command", "args": {"CommandLine": "ls"}}]}),
                json!({"type": "GENERIC", "content": "Created At: x\nCompleted At: y\na.rs\nb.rs"}),
            ],
        );
        let shown = Child::new(Kind::Subagent, Some("self: Counter".into()));
        assert_eq!(agy.ids(&[shown]), [Some("c-9".into())]);
        assert_eq!(agy.tasks.command("c-9"), None);
        let work = agy.tasks.look("c-9").unwrap();
        assert_eq!(work.about.as_deref(), Some("Count the files."));
        assert_eq!(
            work.rows,
            ["I count.", "▸ run_command: ls", "  a.rs", "  b.rs"]
        );
    }
}
