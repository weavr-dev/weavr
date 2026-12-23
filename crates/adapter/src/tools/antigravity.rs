//! Antigravity: `agy`. It cannot copy a conversation, so the owner's is left alone and a
//! question starts a new one (§3.6).

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{Keeps, NoAnswer, Said, Tool, last_with, owned, text_of};
use crate::ask::Question;
use crate::record::{Event, inside, string};
use crate::{Feature, Support};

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

    fn args(&self, q: &Question<'_>, prompt: String) -> Vec<String> {
        let timeout = format!("{}s", q.timeout.as_secs());
        let mut args = vec!["-p".to_owned(), prompt];
        args.extend(owned(&["--mode", "plan", "--output-format", "json"]));
        args.extend(["--print-timeout".to_owned(), timeout]);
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

    fn keeps(&self) -> Option<Keeps> {
        Some(Keeps::Lines { files, read: event })
    }
}

fn files(home: &Path) -> Vec<PathBuf> {
    let brain = home.join(".gemini").join("antigravity-cli").join("brain");
    let logs = |folder: PathBuf| folder.join(".system_generated").join("logs");
    let folders = inside(&brain).map(logs);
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
