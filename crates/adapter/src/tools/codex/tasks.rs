//! Codex's subagents (`adapter-14`). Its screen says that one began in a row that scrolls away,
//! so from then on the records tell which of them still work: the one of the conversation names
//! them, and each has one of its own, where every turn begins and ends. Commands in the
//! background are counted on the screen alone; the records do not always tell when one began.
//! Only read, never written.

use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use serde_json::Value;

use crate::template::plain_name;
use crate::tools::Tasks;
use crate::{Child, Kind};

/// The conversations looked through, the last written first.
const LOOKED_THROUGH: usize = 16;
/// How long it takes until work that was not found is looked for again.
const AGAIN: Duration = Duration::from_secs(5);
/// A conversation whose subagent works was written to within this time.
const LATELY: Duration = Duration::from_secs(60 * 60);

/// How the paths of all subagents begin.
const ROOT: &str = "/root/";

#[derive(Debug, Default)]
pub struct CodexTasks {
    conversation: Option<Conversation>,
    looked: Option<Instant>,
}

/// The record of one conversation, read as it grows.
#[derive(Debug)]
struct Conversation {
    lines: Lines,
    begun: Vec<Subagent>,
}

#[derive(Debug)]
struct Subagent {
    id: String,
    name: String,
    /// What the conversation's record said of it last, for as long as it has none of its own.
    works: bool,
    own: Option<Lines>,
}

/// A file that grows by whole lines.
#[derive(Debug)]
struct Lines {
    file: PathBuf,
    read: u64,
}

impl Tasks for CodexTasks {
    fn read(
        &mut self,
        home: &Path,
        _pid: u32,
        shown: &[Child],
        _utc: fn(i64) -> String,
    ) -> Vec<Child> {
        let is_subagent = |c: &&Child| c.kind == Kind::Subagent;
        let names: Vec<&str> = shown
            .iter()
            .filter(is_subagent)
            .filter_map(|c| c.name.as_deref())
            .collect();
        if let Some(conversation) = &mut self.conversation {
            conversation.follow();
        }
        let known = |c: &Conversation| names.iter().all(|name| c.has(name));
        let lately = self.looked.is_some_and(|at| at.elapsed() < AGAIN);
        if !names.is_empty() && !self.conversation.as_ref().is_some_and(known) && !lately {
            self.looked = Some(Instant::now());
            // Another conversation is open by now, or none was found yet.
            if let Some(found) = the_one(home, &names) {
                self.conversation = Some(found);
            }
        }
        let Some(conversation) = self.conversation.as_ref().filter(|c| known(c)) else {
            return shown.to_vec();
        };
        let work = conversation.begun.iter().filter(|s| s.works);
        let mut work: Vec<Child> = work
            .map(|s| Child::new(Kind::Subagent, Some(s.name.clone())))
            .collect();
        work.extend(shown.iter().filter(|c| !is_subagent(c)).cloned());
        work
    }

    /// The records tell what runs, not what it did.
    fn look(&self, _id: &str) -> Option<crate::Work> {
        None
    }
}

/// The conversation in which all of `names` work. None where several fit: nothing on the
/// computer tells which one a process has open.
fn the_one(home: &Path, names: &[&str]) -> Option<Conversation> {
    let mut fitting = newest(home).into_iter().filter_map(|file| {
        let mut conversation = Conversation {
            lines: Lines { file, read: 0 },
            begun: Vec::new(),
        };
        conversation.follow();
        let works = |name: &&str| {
            conversation
                .begun
                .iter()
                .any(|s| s.name == *name && s.works)
        };
        names.iter().all(works).then_some(conversation)
    });
    let one = fitting.next()?;
    fitting.next().is_none().then_some(one)
}

/// The records written to last.
fn newest(home: &Path) -> Vec<PathBuf> {
    let written = |file: PathBuf| {
        let at = std::fs::metadata(&file).ok()?.modified().ok()?;
        let since = SystemTime::now().duration_since(at).unwrap_or_default();
        (since < LATELY).then_some((at, file))
    };
    let mut all: Vec<_> = super::files(home).into_iter().filter_map(written).collect();
    all.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    all.truncate(LOOKED_THROUGH);
    all.into_iter().map(|(_, file)| file).collect()
}

impl Conversation {
    fn has(&self, name: &str) -> bool {
        self.begun.iter().any(|s| s.name == name)
    }

    /// Reads what was added since the last look.
    fn follow(&mut self) {
        let begun = &mut self.begun;
        self.lines.each(|line| {
            let item = &line["payload"]["item"];
            if line["payload"]["type"] != "item_completed" || item["type"] != "SubAgentActivity" {
                return;
            }
            let text = |key: &str| item[key].as_str();
            let (Some(id), Some(kind)) = (text("agent_thread_id"), text("kind")) else {
                return;
            };
            match (begun.iter_mut().find(|s| s.id == id), kind) {
                // It was told something, which may or may not have been work.
                (_, "interacted") => {}
                (Some(known), kind) => known.works = kind == "started",
                (None, "started") => {
                    let path = text("agent_path").unwrap_or_default();
                    let name = plain_name(path.strip_prefix(ROOT).unwrap_or(path));
                    begun.extend(name.map(|name| Subagent {
                        id: id.to_owned(),
                        name,
                        works: true,
                        own: None,
                    }));
                }
                (None, _) => {}
            }
        });
        for subagent in begun {
            subagent.follow(&self.lines.file);
        }
    }
}

impl Subagent {
    /// Its own record knows best: it also goes on after its first turn.
    fn follow(&mut self, conversation: &Path) {
        if self.own.is_none() {
            self.own = record_of(&self.id, conversation).map(|file| Lines { file, read: 0 });
        }
        let Some(own) = &mut self.own else { return };
        let works = &mut self.works;
        own.each(|line| match line["payload"]["type"].as_str() {
            Some("task_started") => *works = true,
            Some("task_complete" | "turn_aborted") => *works = false,
            _ => {}
        });
    }
}

/// Records lie in folders by day. A subagent's is in that of the day it began, which is the day
/// of the conversation or a later one.
fn record_of(id: &str, conversation: &Path) -> Option<PathBuf> {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
    if id.is_empty() || !id.chars().all(plain) {
        return None;
    }
    let end = format!("-{id}.jsonl");
    let sessions = conversation.ancestors().nth(4)?;
    super::in_days(sessions).into_iter().rev().find(|file| {
        let name = file.file_name().unwrap_or_default();
        name.to_string_lossy().ends_with(&end)
    })
}

impl Lines {
    /// Every whole line that was added since the last call, as JSON.
    fn each(&mut self, mut heard: impl FnMut(&Value)) {
        let Ok(mut file) = std::fs::File::open(&self.file) else {
            return;
        };
        if file.seek(SeekFrom::Start(self.read)).is_err() {
            return;
        }
        let (mut file, mut line) = (BufReader::new(file), Vec::new());
        while file.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) && line.ends_with(b"\n") {
            self.read += line.len() as u64;
            if let Ok(value) = serde_json::from_slice(&line) {
                heard(&value);
            }
            line.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::io::Write;

    use serde_json::json;

    use super::*;

    const MAIN: &str = "01a2cb84-0000-7000-8000-000000000001";
    const ONE: &str = "01a2cb84-0000-7000-8000-00000000000a";

    /// Adds `lines` to the record of `id` in the folder of `day`.
    fn add(home: &Path, day: &str, id: &str, lines: &[Value]) {
        let folder = home.join(".codex/sessions/2026/12").join(day);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join(format!("rollout-2026-12-{day}T12-00-00-{id}.jsonl"));
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file);
        let mut file = file.unwrap();
        for line in lines {
            writeln!(file, "{line}").unwrap();
        }
    }

    /// Lines as Codex 0.180.0 writes them, shortened.
    fn activity(id: &str, kind: &str, path: &str) -> Value {
        json!({"type": "event_msg", "payload": {"type": "item_completed", "item":
            {"type": "SubAgentActivity", "kind": kind, "agent_thread_id": id, "agent_path": path}}})
    }

    fn turn(what: &str) -> Value {
        json!({"type": "event_msg", "payload": {"type": what}})
    }

    fn subagent(name: &str) -> Child {
        Child::new(Kind::Subagent, Some(name.into()))
    }

    fn read(tasks: &mut CodexTasks, home: &Path, shown: &[Child]) -> Vec<Child> {
        tasks.read(home, 1, shown, |_| String::new())
    }

    #[test]
    fn a_subagent_works_until_its_own_record_says_that_its_turn_is_over() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        let (one, shell) = (subagent("one"), Child::new(Kind::Shell, None));
        let mut tasks = CodexTasks::default();
        assert_eq!(read(&mut tasks, home, &[]), []);
        add(home, "30", MAIN, &[activity(ONE, "started", "/root/one")]);
        // It begins with what it was given of the conversation, whose turn it leaves.
        let given = ["task_started", "turn_aborted", "task_started"].map(turn);
        add(home, "31", ONE, &given);
        let both = [one.clone(), shell.clone()];
        assert_eq!(read(&mut tasks, home, &both), both);
        // Its row has scrolled away.
        assert_eq!(read(&mut tasks, home, &[]), [subagent("one")]);
        assert_eq!(read(&mut tasks, home, std::slice::from_ref(&shell)), both);
        add(home, "31", ONE, &[turn("task_complete")]);
        assert_eq!(read(&mut tasks, home, &[]), []);
        // The row that says so is written a moment later than the record.
        assert_eq!(read(&mut tasks, home, std::slice::from_ref(&one)), []);
        // It gets more to do.
        add(
            home,
            "30",
            MAIN,
            &[activity(ONE, "interacted", "/root/one")],
        );
        assert_eq!(read(&mut tasks, home, &[]), []);
        add(home, "31", ONE, &[turn("task_started")]);
        assert_eq!(read(&mut tasks, home, &[]), [subagent("one")]);
        add(home, "31", ONE, &[turn("turn_aborted")]);
        assert_eq!(read(&mut tasks, home, &[]), []);
    }

    #[test]
    fn without_a_record_of_its_own_the_conversation_tells() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        let mut tasks = CodexTasks::default();
        add(home, "31", MAIN, &[activity(ONE, "started", "/root/one")]);
        assert_eq!(
            read(&mut tasks, home, &[subagent("one")]),
            [subagent("one")]
        );
        add(
            home,
            "31",
            MAIN,
            &[activity(ONE, "interacted", "/root/one")],
        );
        assert_eq!(read(&mut tasks, home, &[]), [subagent("one")]);
        for end in ["completed", "interrupted", "a word of a later version"] {
            add(home, "31", MAIN, &[activity(ONE, "started", "/root/one")]);
            assert_eq!(read(&mut tasks, home, &[]), [subagent("one")]);
            add(home, "31", MAIN, &[activity(ONE, end, "/root/one")]);
            assert_eq!(read(&mut tasks, home, &[]), [], "{end}");
        }
    }

    /// Two agents gave their subagents the same name: only the screen tells then.
    #[test]
    fn of_two_conversations_that_fit_none_is_taken() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        let other = MAIN.replace("0001", "0002");
        add(home, "31", MAIN, &[activity(ONE, "started", "/root/one")]);
        add(home, "31", &other, &[activity("b", "started", "/root/one")]);
        let mut tasks = CodexTasks::default();
        assert_eq!(
            read(&mut tasks, home, &[subagent("one")]),
            [subagent("one")]
        );
        assert_eq!(read(&mut tasks, home, &[]), []);
        // One whose subagent has ended does not fit.
        add(
            home,
            "31",
            &other,
            &[activity("b", "completed", "/root/one")],
        );
        let mut tasks = CodexTasks::default();
        assert_eq!(
            read(&mut tasks, home, &[subagent("one")]),
            [subagent("one")]
        );
        assert_eq!(read(&mut tasks, home, &[]), [subagent("one")]);
    }

    #[test]
    fn a_line_that_is_half_written_is_read_when_it_is_whole() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("x.jsonl");
        std::fs::write(&file, "{\"a\":1}\n{\"a\":").unwrap();
        let mut lines = Lines {
            file: file.clone(),
            read: 0,
        };
        let mut heard = Vec::new();
        lines.each(|l| heard.push(l["a"].clone()));
        std::fs::write(&file, "{\"a\":1}\n{\"a\":2}\n").unwrap();
        lines.each(|l| heard.push(l["a"].clone()));
        assert_eq!(heard, [json!(1), json!(2)]);
    }
}
