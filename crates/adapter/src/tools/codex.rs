//! Codex. Its read-only run was not tried yet, so it is not asked.

use std::path::Path;

use serde_json::Value;

use super::{NoAnswer, Said, Tool, owned, text_of};
use crate::ask::{Question, kind};
use crate::start::{NewAgent, NoStart};
use crate::{Feature, Support};

pub(super) struct Codex;

impl Tool for Codex {
    fn support(&self, _feature: Feature) -> Support {
        Support::Unverified
    }

    fn starting(&self, _program: &Path, new: &NewAgent<'_>) -> Result<Vec<String>, NoStart> {
        Ok(super::option_and_words(new))
    }

    fn args(&self, _q: &Question<'_>, prompt: String) -> Vec<String> {
        let mut args = owned(&["exec", "--sandbox", "read-only", "--json"]);
        args.push(prompt);
        args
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
}
