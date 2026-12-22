//! What each session's agent is doing, over time (`adapter-2` A-4–A-6): from one stage per
//! second to "it finished" and "it needs you", each said once.

use std::collections::HashMap;

use weavr_adapter::Stage;

/// Samples in a row that must agree before the owner is told: a screen being redrawn can look
/// idle for a moment.
const SURE: u8 = 2;

/// One agent's stage as the service saw it; `None` when its screen was empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sample {
    pub session: String,
    /// The workspace's key.
    pub workspace: String,
    pub stage: Option<Stage>,
}

/// What the interface shows next to a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mark {
    Working,
    Tool,
    Thinking,
    /// Finished, and its owner has not looked yet.
    Done,
    Waiting,
}

impl Mark {
    pub fn symbol(self) -> char {
        match self {
            Mark::Working | Mark::Tool | Mark::Thinking => '…',
            Mark::Done => '✓',
            Mark::Waiting => '!',
        }
    }

    /// Its words in the message catalog.
    pub fn key(self) -> &'static str {
        match self {
            Mark::Working => "tui.stage.working",
            Mark::Tool => "tui.stage.tool",
            Mark::Thinking => "tui.stage.thinking",
            Mark::Done => "tui.stage.done",
            Mark::Waiting => "tui.stage.waiting",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum News {
    Finished,
    NeedsYou,
}

#[derive(Debug, Default)]
pub struct Watch {
    seen: HashMap<String, Seen>,
}

#[derive(Debug)]
struct Seen {
    workspace: String,
    mark: Option<Mark>,
    /// It worked since the last news, so becoming idle means it finished.
    worked: bool,
    /// Samples in a row with the same quiet stage (idle or waiting).
    same: u8,
    last: Stage,
}

impl Seen {
    /// The first sample is how things already were, not news.
    fn first(workspace: String, stage: Stage) -> Seen {
        let mut seen = Seen {
            workspace,
            mark: None,
            worked: false,
            same: SURE,
            last: stage,
        };
        if stage == Stage::Waiting {
            seen.mark = Some(Mark::Waiting);
        } else {
            seen.next(stage);
        }
        seen
    }

    fn next(&mut self, stage: Stage) -> Option<News> {
        self.same = if stage == self.last {
            self.same.saturating_add(1)
        } else {
            1
        };
        self.last = stage;
        match stage {
            Stage::Thinking => self.mark = Some(Mark::Thinking),
            Stage::Tool => self.mark = Some(Mark::Tool),
            Stage::Working => self.mark = Some(Mark::Working),
            Stage::Waiting | Stage::Idle if self.same != SURE => return None,
            Stage::Waiting => {
                self.mark = Some(Mark::Waiting);
                self.worked = false;
                return Some(News::NeedsYou);
            }
            Stage::Idle => {
                let finished = std::mem::take(&mut self.worked);
                self.mark = finished.then_some(Mark::Done);
                return finished.then_some(News::Finished);
            }
        }
        self.worked = true;
        None
    }
}

impl Watch {
    /// Takes the latest samples of all agents; returns what the owner should hear about.
    pub fn observe(&mut self, samples: Vec<Sample>) -> Vec<(String, News)> {
        let present = |id: &String| samples.iter().any(|s| s.session == *id);
        self.seen.retain(|id, _| present(id));
        let mut news = Vec::new();
        for sample in samples {
            let Some(stage) = sample.stage else { continue };
            match self.seen.get_mut(&sample.session) {
                Some(seen) => {
                    if let Some(told) = seen.next(stage) {
                        news.push((sample.session, told));
                    }
                }
                None => {
                    let seen = Seen::first(sample.workspace, stage);
                    self.seen.insert(sample.session, seen);
                }
            }
        }
        news
    }

    /// Whether a known agent runs in the session.
    pub fn follows(&self, session: &str) -> bool {
        self.seen.contains_key(session)
    }

    pub fn mark(&self, session: &str) -> Option<Mark> {
        self.seen.get(session)?.mark
    }

    /// The most pressing mark among a workspace's sessions.
    pub fn workspace_mark(&self, workspace: &str) -> Option<Mark> {
        let here = self.seen.values().filter(|s| s.workspace == workspace);
        here.filter_map(|s| s.mark).max()
    }

    /// The owner typed into or clicked the session: "finished" has been seen.
    pub fn looked_at(&mut self, session: &str) {
        if let Some(seen) = self.seen.get_mut(session)
            && seen.mark == Some(Mark::Done)
        {
            seen.mark = None;
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn sample(session: &str, stage: Stage) -> Sample {
        Sample {
            session: session.into(),
            workspace: "proje".into(),
            stage: Some(stage),
        }
    }

    /// Feeds one session's stages; returns the news of each step.
    fn feed(watch: &mut Watch, stages: &[Stage]) -> Vec<Option<News>> {
        stages
            .iter()
            .map(|s| watch.observe(vec![sample("a", *s)]).first().map(|n| n.1))
            .collect()
    }

    #[test]
    fn finishing_is_told_once_and_a_blink_is_not_finishing() {
        let mut watch = Watch::default();
        let news = feed(
            &mut watch,
            &[Stage::Thinking, Stage::Idle, Stage::Tool, Stage::Idle],
        );
        assert_eq!(news, [None; 4]);
        assert_eq!(watch.mark("a"), Some(Mark::Tool), "still shown as working");
        let news = feed(&mut watch, &[Stage::Idle, Stage::Idle, Stage::Idle]);
        assert_eq!(news, [Some(News::Finished), None, None]);
        assert_eq!(watch.mark("a"), Some(Mark::Done));
        watch.looked_at("a");
        assert_eq!(watch.mark("a"), None);
    }

    #[test]
    fn a_prompt_for_the_owner_is_told_once_and_answering_no_is_not_finishing() {
        let mut watch = Watch::default();
        let news = feed(
            &mut watch,
            &[
                Stage::Tool,
                Stage::Waiting,
                Stage::Waiting,
                Stage::Waiting,
                Stage::Idle,
                Stage::Idle,
            ],
        );
        let mut wanted = [None; 6];
        wanted[2] = Some(News::NeedsYou);
        assert_eq!(news, wanted);
        assert_eq!(watch.mark("a"), None);
    }

    #[test]
    fn what_was_already_so_when_the_interface_opened_is_not_news() {
        let mut watch = Watch::default();
        assert_eq!(feed(&mut watch, &[Stage::Waiting; 4]), [None; 4]);
        assert_eq!(watch.mark("a"), Some(Mark::Waiting));
        let mut watch = Watch::default();
        assert_eq!(feed(&mut watch, &[Stage::Idle; 4]), [None; 4]);
        assert_eq!(watch.mark("a"), None);
    }

    #[test]
    fn a_workspace_shows_its_most_pressing_session_and_gone_ones_leave() {
        let mut watch = Watch::default();
        watch.observe(vec![
            sample("a", Stage::Thinking),
            sample("b", Stage::Waiting),
        ]);
        assert_eq!(watch.workspace_mark("proje"), Some(Mark::Waiting));
        assert_eq!(watch.workspace_mark("başka"), None);
        watch.observe(vec![sample("a", Stage::Thinking)]);
        assert_eq!(watch.mark("b"), None);
        assert_eq!(watch.workspace_mark("proje"), Some(Mark::Thinking));
        // An empty screen says nothing new.
        let empty = Sample {
            stage: None,
            ..sample("a", Stage::Idle)
        };
        watch.observe(vec![empty.clone()]);
        assert!(watch.observe(vec![empty]).is_empty());
        assert_eq!(watch.mark("a"), Some(Mark::Thinking));
    }
}
