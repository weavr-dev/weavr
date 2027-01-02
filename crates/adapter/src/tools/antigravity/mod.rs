//! Antigravity: `agy`. It cannot copy a conversation, so the owner's is left alone and a
//! question starts a new one (§3.6).

mod chat;
mod tasks;
mod tokens;
mod usage;

use weavr_types::ChatMode;

use crate::entries::Choices;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{Keeps, NoAnswer, Said, Tasks, Tool, last_with, owned, text_of};
use crate::ask::Question;
use crate::record::{Event, inside, string};
use crate::start::{NewAgent, NoStart};
use crate::usage::Usage;
use crate::{Feature, Support};

/// Answers it and stays open; as one word, so that the task is never taken for an option.
const TASK: &str = "--prompt-interactive=";

pub(super) struct Antigravity;

impl Tool for Antigravity {
    /// A resumed `agy` run writes into the live conversation, so the question starts a new one:
    /// the live session does not answer, and nothing is added to it (§3.6).
    fn support(&self, feature: Feature) -> Support {
        use Feature::*;
        match feature {
            MatchAnswer | WaitWhenBusy | ReadOnly | NoContextPollution => Support::Yes,
            FindSession | AskInSession | ResumeContext => Support::No,
        }
    }

    fn counts(&self) -> Option<crate::tokens::Counts> {
        Some(tokens::COUNTS)
    }

    fn choices(&self) -> Choices {
        Choices {
            may: &[
                (ChatMode::Ask, &["--mode", "default"]),
                (ChatMode::Edits, &["--mode", "accept-edits"]),
                (ChatMode::Plan, &["--mode", "plan"]),
                (ChatMode::Auto, &["--mode", "auto"]),
                (ChatMode::All, &["--dangerously-skip-permissions"]),
            ],
            ..Choices::default()
        }
    }

    fn starting(&self, _program: &Path, new: &NewAgent<'_>) -> Result<Vec<String>, NoStart> {
        let mut args = new.model.map_or_else(Vec::new, |m| owned(&["--model", m]));
        args.extend(new.task.map(|task| format!("{TASK}{task}")));
        Ok(args)
    }

    fn without_task(&self, args: &[String]) -> Vec<String> {
        let own = args.iter().filter(|word| !word.starts_with(TASK));
        own.cloned().collect()
    }

    fn args(&self, q: &Question<'_>) -> Vec<String> {
        let timeout = format!("{}s", q.timeout.as_secs());
        let mut args = owned(&["--mode", "plan", "--output-format", "json"]);
        args.extend(["--print-timeout".to_owned(), timeout, "-p".to_owned()]);
        args
    }

    fn answer(&self, printed: &[Value]) -> Result<Said, NoAnswer> {
        let result = last_with(printed, "status").ok_or(NoAnswer::Unreadable)?;
        let status = text_of(result, "status");
        let response = text_of(result, "response");
        if status.as_deref() != Some("SUCCESS") {
            let detail = response.filter(|s| !s.is_empty()).or(status);
            return Err(NoAnswer::Error(detail.unwrap_or_default()));
        }
        Ok(Said {
            text: response.unwrap_or_default(),
            conversation: text_of(result, "conversation_id"),
        })
    }

    fn speaks(&self) -> Option<&'static dyn crate::chat::Speaks> {
        Some(&Antigravity)
    }

    fn keeps(&self) -> Option<Keeps> {
        Some(Keeps::Lines { files, read: event })
    }

    fn usage(&self) -> Option<Usage> {
        Some(usage::USAGE)
    }

    fn tasks(&self) -> Option<Box<dyn Tasks>> {
        Some(Box::new(tasks::AntigravityTasks::default()))
    }
}

/// The folders of its conversations.
fn conversations(home: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    inside(&home.join(".gemini").join("antigravity-cli").join("brain"))
}

fn files(home: &Path) -> Vec<PathBuf> {
    let logs = |folder: PathBuf| folder.join(".system_generated").join("logs");
    let folders = conversations(home).map(logs);
    folders.map(|f| f.join("transcript_full.jsonl")).collect()
}

fn event(line: &Value) -> Option<Event> {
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
