//! Codex. What was tried is version 0.180.0 on Windows (`adapter-14`).
//!
//! It is not asked: a read-only run may run no commands (OQ-22), and Codex reads by running them.

mod chat;
mod history;
mod tasks;
mod tokens;
mod usage;

pub use history::{from_a_list, on_the_normal_screen};

use weavr_types::ChatMode;

use crate::entries::Choices;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{Keeps, NoAnswer, Said, Tasks, Tool, owned, text_of};
use crate::ask::{Question, kind};
use crate::record::{Event, inside, string};
use crate::start::{NewAgent, NoStart};
use crate::usage::Usage;
use crate::{Feature, Support};

pub(super) struct Codex;

impl Tool for Codex {
    fn support(&self, feature: Feature) -> Support {
        match feature {
            Feature::ReadOnly => Support::No,
            _ => Support::Unverified,
        }
    }

    fn counts(&self) -> Option<crate::tokens::Counts> {
        Some(tokens::COUNTS)
    }

    fn choices(&self) -> Choices {
        Choices {
            may: &[
                (
                    ChatMode::Plan,
                    &["--sandbox", "read-only", "--ask-for-approval", "never"],
                ),
                (
                    ChatMode::Auto,
                    &[
                        "--sandbox",
                        "workspace-write",
                        "--ask-for-approval",
                        "on-request",
                    ],
                ),
                (
                    ChatMode::All,
                    &["--dangerously-bypass-approvals-and-sandbox"],
                ),
            ],
            ..Choices::default()
        }
    }

    fn starting(&self, _program: &Path, new: &NewAgent<'_>) -> Result<Vec<String>, NoStart> {
        Ok(super::option_and_words(new))
    }

    fn args(&self, _q: &Question<'_>) -> Vec<String> {
        owned(&["exec", "--sandbox", "read-only", "--json"])
    }

    fn answer(&self, printed: &[Value]) -> Result<Said, NoAnswer> {
        let went_wrong = |v: &&Value| matches!(kind(v), Some("error" | "turn.failed"));
        if let Some(error) = printed.iter().find(went_wrong) {
            let message = error
                .get("message")
                .or_else(|| error.pointer("/error/message"))
                .and_then(Value::as_str);
            return Err(NoAnswer::Error(message.unwrap_or("error").to_owned()));
        }
        let text = printed
            .iter()
            .filter_map(|v| v.get("item"))
            .filter(|item| kind(item) == Some("agent_message"))
            .filter_map(|item| text_of(item, "text"))
            .next_back()
            .ok_or(NoAnswer::Unreadable)?;
        let conversation = printed.iter().find_map(|v| text_of(v, "thread_id"));
        Ok(Said { text, conversation })
    }

    fn speaks(&self) -> Option<&'static dyn crate::chat::Speaks> {
        Some(&Codex)
    }

    fn keeps(&self) -> Option<Keeps> {
        Some(Keeps::Lines { files, read: event })
    }

    fn usage(&self) -> Option<Usage> {
        Some(usage::USAGE)
    }

    fn tasks(&self) -> Option<Box<dyn Tasks>> {
        Some(Box::new(tasks::CodexTasks::default()))
    }
}

/// The records of all conversations, the oldest first: that of a subagent repeats what was said
/// before it began, so a question is found first where it was put.
fn files(home: &Path) -> Vec<PathBuf> {
    let own = std::env::var_os("CODEX_HOME").map(PathBuf::from);
    in_days(&own.unwrap_or_else(|| home.join(".codex")).join("sessions"))
}

/// The files in `sessions/<year>/<month>/<day>`, whose names begin with the time.
fn in_days(sessions: &Path) -> Vec<PathBuf> {
    let days = inside(sessions)
        .flat_map(|y| inside(&y))
        .flat_map(|m| inside(&m));
    let files = days.flat_map(|day| inside(&day));
    let mut files: Vec<_> = files
        .filter(|f| f.extension().is_some_and(|e| e == "jsonl"))
        .collect();
    files.sort();
    files
}

/// What a person sent is told from what Codex adds in their name by its item alone.
fn event(line: &Value) -> Option<Event> {
    let said = &line["payload"];
    match said["type"].as_str()? {
        "task_complete" => Some(Event::Over(true)),
        "turn_aborted" => Some(Event::Over(false)),
        "item_completed" => {
            let item = &said["item"];
            let blocks = item["content"].as_array().into_iter().flatten();
            let texts: Vec<_> = blocks.filter_map(|b| b["text"].as_str()).collect();
            let text = texts.join("\n\n");
            match item["type"].as_str()? {
                "UserMessage" => Some(Event::Said(text)),
                "AgentMessage" => Some(Event::Reply {
                    id: string(&item["id"]),
                    text,
                    // Only the end of the turn says that nothing follows.
                    last: false,
                }),
                _ => None,
            }
        }
        _ => None,
    }
}
