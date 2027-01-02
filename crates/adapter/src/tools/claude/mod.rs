//! Claude Code.

mod artifacts;
mod chat;
mod folders;
pub(super) mod resume;
mod status_line;
mod tasks;
mod tokens;

use weavr_types::ChatMode;

use crate::entries::Choices;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::Value;

pub use self::folders::{claude_conversation, claude_project_dir};
pub use self::resume::{Known, afresh, continues, continuing, named_conversation, naming};
pub use self::status_line::{
    STATUS_LINE_FILE, TELLS_BY_ITSELF, has_status_line, limits_told, settings_folder,
    status_line_settings, with_status_line,
};
pub use self::tasks::{ClaudeOpen, claude_open, claude_open_from, claude_open_since};

use super::{Conversations, Keeps, NoAnswer, Said, Tasks, Tool, owned, text_of};
use crate::ask::{Question, kind};
use crate::record::{Event, inside, string, texts};
use crate::start::{NewAgent, NoStart};
use crate::{Feature, Stage, Support};

/// With this variable it draws below what is there and not on a screen of its own, so that its history
/// is the terminal's. It wins over what a person has set in its settings (tried with 2.1.358).
pub const CLASSIC_SCREEN: (&str, &str) = ("CLAUDE_CODE_DISABLE_ALTERNATE_SCREEN", "1");

/// Tools it may use for a question: reading only.
const READ_TOOLS: &str = "Read,Grep,Glob";

pub(crate) struct Claude;

impl Tool for Claude {
    /// Real tests: `tests/real_providers.rs` (`claude_*`).
    fn support(&self, _feature: Feature) -> Support {
        Support::Yes
    }

    fn counts(&self) -> Option<crate::tokens::Counts> {
        Some(tokens::COUNTS)
    }

    fn choices(&self) -> Choices {
        Choices {
            efforts: &["low", "medium", "high", "xhigh", "max"],
            may: &[
                (ChatMode::Ask, &["--permission-mode", "manual"]),
                (ChatMode::Edits, &["--permission-mode", "acceptEdits"]),
                (ChatMode::Plan, &["--permission-mode", "plan"]),
                (ChatMode::Auto, &["--permission-mode", "auto"]),
                (ChatMode::All, &["--dangerously-skip-permissions"]),
            ],
            home_variable: Some("CLAUDE_CONFIG_DIR"),
            model_apart: false,
        }
    }

    fn tasks_with(
        &self,
        home: &Path,
        (program, args): (Option<&str>, &[String]),
    ) -> Option<Box<dyn Tasks>> {
        let folder = crate::claude_dir_of(home, program, args);
        Some(Box::new(tasks::ClaudeTasks::within(folder)))
    }

    fn starting(&self, _program: &Path, new: &NewAgent<'_>) -> Result<Vec<String>, NoStart> {
        Ok(super::option_and_words(new))
    }

    fn args(&self, q: &Question<'_>) -> Vec<String> {
        let mut args = vec!["-p".to_owned()];
        if let Some(id) = q.conversation {
            args.extend(owned(&["--resume", id, "--fork-session"]));
        }
        args.extend(owned(&[
            "--permission-mode",
            "plan",
            "--tools",
            READ_TOOLS,
            // `--tools` leaves out only its own: a question would start the programs that the
            // project names as servers, without asking, and have the tools of all of them. Its
            // owner's hooks stay on: they may be what keeps a file from being read.
            "--strict-mcp-config",
            "--disallowedTools",
            "mcp__*",
            // Events while it works, then the same result line as plain `json`.
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
            // A record here would look like another conversation of the folder's owner, and
            // theirs could not be taken up again (`resume`).
            "--no-session-persistence",
        ]));
        args
    }

    fn reads_input(&self) -> bool {
        true
    }

    fn answer(&self, printed: &[Value]) -> Result<Said, NoAnswer> {
        let mut printed = printed.iter().rev();
        let result = printed.find(|v| kind(v) == Some("result"));
        let result = result.ok_or(NoAnswer::Unreadable)?;
        let text = text_of(result, "result").unwrap_or_default();
        if result.get("is_error").and_then(Value::as_bool) == Some(true) {
            return Err(NoAnswer::Error(text));
        }
        Ok(Said {
            text,
            conversation: text_of(result, "session_id"),
        })
    }

    fn copies(&self) -> bool {
        true
    }

    fn stage(&self, line: &Value) -> Option<Stage> {
        if line.pointer("/event/type")?.as_str() != Some("content_block_start") {
            return None;
        }
        match line.pointer("/event/content_block/type")?.as_str()? {
            "thinking" => Some(Stage::Thinking),
            "tool_use" => Some(Stage::Tool),
            "text" => Some(Stage::Working),
            _ => None,
        }
    }

    fn keeps(&self) -> Option<Keeps> {
        Some(Keeps::Lines { files, read: event })
    }

    fn publishes(&self) -> Option<Box<dyn crate::artifacts::Publishes>> {
        Some(Box::new(artifacts::ClaudePublishes::default()))
    }

    fn conversations(&self) -> Option<&'static dyn Conversations> {
        Some(&Claude)
    }

    fn speaks(&self) -> Option<&'static dyn crate::chat::Speaks> {
        Some(&Claude)
    }

    fn tasks(&self) -> Option<Box<dyn Tasks>> {
        Some(Box::<tasks::ClaudeTasks>::default())
    }
}

impl Conversations for Claude {
    fn open(&self, home: &Path, pid: u32) -> Option<String> {
        claude_open(home, pid)
    }

    fn open_with(
        &self,
        home: &Path,
        (program, args): (Option<&str>, &[String]),
        pid: u32,
    ) -> Option<String> {
        let claude = crate::claude_dir_of(home, program, args);
        tasks::claude_open_in(&claude, pid)
    }

    fn open_since(
        &self,
        home: &Path,
        (program, args): (Option<&str>, &[String]),
        pid: u32,
        started_at_ms: i64,
    ) -> Option<ClaudeOpen> {
        let claude = crate::claude_dir_of(home, program, args);
        claude_open_since(&claude, pid, started_at_ms)
    }

    fn open_from(&self, home: &Path, pid: u32) -> Option<(String, i64)> {
        claude_open_from(home, pid)
    }

    fn newest(&self, home: &Path, folder: &Path) -> Option<String> {
        claude_conversation(home, folder)
    }

    fn written(&self, home: &Path, folder: &Path, conversation: &str) -> Option<SystemTime> {
        written_in(&crate::claude_dir(home), folder, conversation)
    }

    fn written_with(
        &self,
        home: &Path,
        (program, args): (Option<&str>, &[String]),
        folder: &Path,
        conversation: &str,
    ) -> Option<SystemTime> {
        let claude = crate::claude_dir_of(home, program, args);
        written_in(&claude, folder, conversation)
    }
}

fn written_in(claude: &Path, folder: &Path, conversation: &str) -> Option<SystemTime> {
    let file = folders::claude_project_dir_in(claude, folder).join(format!("{conversation}.jsonl"));
    std::fs::metadata(file).ok()?.modified().ok()
}

fn files(home: &Path) -> Vec<PathBuf> {
    let projects = crate::claude_dir(home).join("projects");
    let files = inside(&projects).flat_map(|folder| inside(&folder));
    files
        .filter(|f| f.extension().is_some_and(|e| e == "jsonl"))
        .collect()
}

pub(crate) fn event(line: &Value) -> Option<Event> {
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
