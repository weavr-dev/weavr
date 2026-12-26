//! What an agent is doing, and what it still runs in the background.

use serde::{Deserialize, Serialize};

/// What the screen says the agent is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Thinking,
    /// Running a tool: a command, a file read, an edit.
    Tool,
    /// A permission or another question for its owner.
    Waiting,
    /// No rule matched. Never means "safe to type into".
    Idle,
    /// Busy with something the screen does not name, usually writing its answer. Also what a
    /// surface makes of a stage it was built too early to know.
    #[serde(other)]
    Working,
}

impl Stage {
    pub fn busy(self) -> bool {
        matches!(self, Stage::Thinking | Stage::Tool | Stage::Working)
    }
}

/// What a program says about itself in its terminal (`adapter-9`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Said {
    Working,
    /// It cannot go on until a person does something.
    Blocked,
    /// At rest or finished.
    Idle,
}

impl Said {
    /// The stage of a tool whose screen shows `seen`. Its word raises that and never lowers it;
    /// a screen at rest outweighs `Working`, which a tool may forget to take back.
    pub fn with(self, seen: Option<Stage>) -> Option<Stage> {
        match self {
            Said::Blocked => Some(Stage::Waiting),
            Said::Working => seen.or(Some(Stage::Working)),
            Said::Idle => seen,
        }
    }
}

impl From<Said> for Stage {
    fn from(said: Said) -> Stage {
        match said {
            Said::Working => Stage::Working,
            Said::Blocked => Stage::Waiting,
            Said::Idle => Stage::Idle,
        }
    }
}

/// What a piece of background work is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Shell,
    Monitor,
    Subagent,
    /// The screen counts it but does not say what it is, or a later service does.
    #[serde(other)]
    Task,
}

/// One piece of background work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Child {
    pub kind: Kind,
    /// What it was started for, or its command; `None` when only its number is known.
    pub name: Option<String>,
    /// Names it for [`Work`]; `None` when there is nothing more to see of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The id of a running session that its agent started and that this command names: it only
    /// waits for that one. A surface that lists the session gives the command no row of its own;
    /// it still counts as running.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waits_for: Option<String>,
    /// What a subagent does now, in a few words; `None` where that is not known. For the owner's
    /// own surfaces, like the name (`adapter-11` K-6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doing: Option<String>,
}

impl Child {
    pub fn new(kind: Kind, name: Option<String>) -> Child {
        Child {
            kind,
            name,
            id: None,
            waits_for: None,
            doing: None,
        }
    }
}

/// What one piece of background work was started for and what it did so far (`adapter-11`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Work {
    pub kind: Kind,
    pub name: Option<String>,
    /// The whole command, or the task of a subagent.
    pub about: Option<String>,
    /// The end of its output, or the steps of a subagent.
    pub rows: Vec<String>,
    pub running: bool,
    /// `about` or `rows` is not all there was.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
}

/// What an agent is doing, as lists and teammates see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentState {
    Busy,
    /// Waiting for its owner: a permission or confirmation prompt on its screen.
    Blocked,
    Idle,
    Unknown,
}

impl From<Stage> for AgentState {
    fn from(stage: Stage) -> AgentState {
        match stage {
            Stage::Waiting => AgentState::Blocked,
            Stage::Idle => AgentState::Idle,
            Stage::Thinking | Stage::Tool | Stage::Working => AgentState::Busy,
        }
    }
}

/// How an answer was produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerSource {
    /// With the session's own conversation as context (a fork of it).
    LiveSession,
    /// A separate call in the session's folder, without the conversation.
    SeparateCall,
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    /// An earlier surface reads what a later service says, and the other way round.
    #[test]
    fn what_a_command_waits_for_is_left_out_where_it_waits_for_nothing() {
        let mut child = Child::new(Kind::Shell, Some("Wait for the review".into()));
        let without = serde_json::json!({"kind": "shell", "name": "Wait for the review"});
        assert_eq!(serde_json::json!(child), without);
        assert_eq!(serde_json::from_value::<Child>(without).unwrap(), child);
        child.waits_for = Some("ses_1".into());
        let mut with = serde_json::json!(child);
        assert_eq!(with["waits_for"], "ses_1");
        assert_eq!(
            serde_json::from_value::<Child>(with.clone()).unwrap(),
            child
        );
        with["said_later"] = true.into();
        assert_eq!(serde_json::from_value::<Child>(with).unwrap(), child);
    }

    /// `adapter-11` AC-6.
    #[test]
    fn what_a_subagent_does_now_is_left_out_where_it_is_not_known() {
        let without = serde_json::json!({"kind": "subagent", "name": "Check the cart"});
        let child = serde_json::from_value::<Child>(without.clone()).unwrap();
        assert_eq!(serde_json::json!(child), without);
        let mut with = without;
        with["doing"] = "Run the tests".into();
        let child = serde_json::from_value::<Child>(with.clone()).unwrap();
        assert_eq!(serde_json::json!(child), with);
    }

    /// `adapter-9` AC-3.
    #[test]
    fn a_tools_own_word_raises_what_its_screen_shows_and_never_lowers_it() {
        let screens = [
            None,
            Some(Stage::Idle),
            Some(Stage::Tool),
            Some(Stage::Waiting),
        ];
        for seen in screens {
            assert_eq!(Said::Blocked.with(seen), Some(Stage::Waiting));
            assert_eq!(Said::Idle.with(seen), seen);
            assert_eq!(Said::Working.with(seen), seen.or(Some(Stage::Working)));
        }
    }
}
