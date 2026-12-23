//! Putting an accepted question to the agent that is open in the session, and waiting for its
//! answer (ADR-0013). Only the service does this, for a question its owner accepted: there is
//! no request that types into a session, so an agent cannot ask for it either (OQ-19).

use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

pub(crate) use weavr_client::{QuestionWait as Wait, QuestionWay as Way};

use weavr_adapter::{Asked, Input, Stage, Template, Templates, Turn};
use weavr_session::{ProcessStatus, PtyProcess, SessionId, SessionRegistry};

use crate::paths::StatePaths;

/// How often the session's screen is looked at.
const LOOK: Duration = Duration::from_millis(250);
/// Looks in a row that must agree before the input row counts as free.
const SURE: u32 = 2;
/// Looks without work on the screen after which a turn that is in no record has ended.
const QUIET: u32 = 16;
/// Looks without work on the screen after which no answer is expected any more.
const GIVEN_UP: u32 = 120;
/// Looks between two readings of the agent's record while it works.
const RECORD_EVERY: u32 = 4;
/// Looks between two searches for the agent itself, which cost more.
const SEARCH_EVERY: u32 = 8;
/// How long the agent may take to start on the question.
const TAKEN_WITHIN: Duration = Duration::from_secs(20);
/// How long its turn may take, its owner's own prompts included.
const TURN_LIMIT: Duration = Duration::from_secs(30 * 60);

/// How long the input row may be out of sight on the screen of an agent that does nothing,
/// before the question goes back to its owner: 🟡 `adapter-4` D-2. Waiting for a busy agent or
/// for an owner who is typing has no such end, and its owner is told which it is.
const UNSEEN_LIMIT: Duration = Duration::from_secs(120);

/// [`UNSEEN_LIMIT`], or what `WEAVR_INPUT_UNSEEN_SECS` says.
fn unseen_limit() -> Duration {
    let secs = std::env::var("WEAVR_INPUT_UNSEEN_SECS").ok();
    let secs = secs.and_then(|s| s.parse().ok());
    secs.map_or(UNSEEN_LIMIT, Duration::from_secs)
}

/// How far a question has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// Nothing was typed yet, and what for.
    Queued(Wait),
    At(Stage),
}

/// Whether the question may still go in, asked right before it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Check {
    Go,
    /// Cannot be told now.
    Wait,
    Stop,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Answer(String),
    /// Read from the screen, so it may have more or less than the answer.
    FromScreen(String),
    Failed(&'static str),
    /// The agent never got it, so its owner can still decide what to do with it.
    NotAsked(&'static str),
    /// The question was taken back, refused or expired meanwhile.
    Stopped,
}

pub(crate) struct Panes {
    registry: SessionRegistry,
    paths: StatePaths,
    /// Sessions whose agent has a teammate's question now: one at a time.
    at_work: Mutex<HashSet<String>>,
}

struct Pane {
    process: Arc<PtyProcess>,
    template: Template,
}

impl Pane {
    fn stage(&self) -> Stage {
        let screen = self.process.screen_rows().join("\n");
        self.template.stage(&screen).unwrap_or(Stage::Working)
    }

    /// The agent waits for a prompt and nothing is typed in it.
    fn free(&self) -> bool {
        self.waits_for().is_none()
    }

    /// What keeps a question from being typed in now.
    fn waits_for(&self) -> Option<Wait> {
        let screen = self.process.screen_rows().join("\n");
        match self.template.stage(&screen) {
            Some(Stage::Waiting) => return Some(Wait::NeedsOwner),
            Some(Stage::Idle) => {}
            Some(Stage::Thinking | Stage::Tool | Stage::Working) => return Some(Wait::Busy),
            // An empty screen, or a view its owner opened.
            None => return Some(Wait::Unseen),
        }
        let (before, after) = self.process.cursor_line();
        let after = after.iter().map(|(t, s)| (t.as_str(), s.as_str()));
        match self.template.input_row(&before, after) {
            Input::Empty => None,
            Input::Typed => Some(Wait::Typing),
            Input::Unseen => Some(Wait::Unseen),
        }
    }
}

/// Frees the session for the next question when this one ends, however it ends.
struct AtWork<'a>(&'a Panes, &'a str);

impl Drop for AtWork<'_> {
    fn drop(&mut self) {
        self.0.busy().remove(self.1);
    }
}

impl Panes {
    pub(crate) fn new(registry: SessionRegistry, paths: StatePaths) -> Panes {
        Panes {
            registry,
            paths,
            at_work: Mutex::default(),
        }
    }

    pub(crate) fn registry(&self) -> &SessionRegistry {
        &self.registry
    }

    fn busy(&self) -> std::sync::MutexGuard<'_, HashSet<String>> {
        self.at_work.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The sessions whose agent has a teammate's question now.
    pub(crate) fn at_work(&self) -> Vec<String> {
        self.busy().iter().cloned().collect()
    }

    fn pane(&self, session: &str) -> Option<Pane> {
        let process = self.registry.process(&SessionId::parse(session).ok()?)?;
        let table = crate::platform::processes().ok()?;
        let templates = Templates::load(Some(&self.paths.agents_dir()));
        let known = |p: &_| {
            let found = templates.of_process(p, crate::platform::command_line);
            found.cloned()
        };
        let (template, _) = weavr_adapter::find_program(&table, process.pid()?, known)?;
        Some(Pane { process, template })
    }

    /// Whether a read-only run was tried with the version of the agent installed here. It is
    /// started for that, so this is asked only when a question is about to go to it.
    pub(crate) fn was_tried(&self, session: &str) -> bool {
        let Some(Pane { template, .. }) = self.pane(session) else {
            return true;
        };
        let known = template.programs.iter();
        let mut known = known.filter_map(|p| weavr_types::Provider::from_program(p));
        known.any(weavr_adapter::version_was_tried)
    }

    /// How the agent in `session` can be asked. An `automatic` question, which nobody looked
    /// at, stays with the read-only run and its approval (ADR-0013).
    pub(crate) fn way(&self, session: &str, automatic: bool) -> Way {
        let Some(Pane { template, .. }) = self.pane(session) else {
            return Way::None;
        };
        let known = template.programs.iter();
        let mut known = known.filter_map(|p| weavr_types::Provider::from_program(p));
        if template.takes_questions() && !automatic {
            Way::Live
        } else if known.any(|p| weavr_adapter::can_answer(p).is_ok()) {
            Way::Copy
        } else {
            Way::Yourself
        }
    }

    /// Types the question in as soon as the agent is free, and waits for the answer. `open`
    /// tells whether the question still stands; `check` is asked once more before typing. While
    /// it waits, `step` hears what for; the agent has the question from [`Step::At`] on.
    pub(crate) fn ask(
        &self,
        session: &str,
        asked: &Asked<'_>,
        open: impl Fn() -> bool,
        check: impl Fn() -> Check,
        step: impl Fn(Step),
    ) -> Outcome {
        let keys = weavr_adapter::paste(&weavr_adapter::frame(asked));
        let mut looks = 0;
        let mut free = 0;
        let mut pane = None;
        // Since when the input row is out of sight; one look may fall in the middle of a redraw.
        let mut unseen: Option<Instant> = None;
        let (lost_after, settled) = (unseen_limit(), LOOK * SURE);
        let (pane, _turn) = loop {
            if !open() {
                return Outcome::Stopped;
            }
            if looks % SEARCH_EVERY == 0 || free == SURE {
                pane = self.pane(session);
            }
            looks += 1;
            let Some(here) = &pane else {
                return Outcome::NotAsked("no_agent");
            };
            let other = self.busy().contains(session);
            let waits = match other {
                true => Some(Wait::OtherQuestion),
                false => here.waits_for(),
            };
            free = if waits.is_none() { free + 1 } else { 0 };
            if waits == Some(Wait::Unseen) {
                let since = unseen.get_or_insert_with(Instant::now).elapsed();
                if since >= lost_after {
                    return Outcome::NotAsked("input_unseen");
                }
                if since >= settled {
                    step(Step::Queued(Wait::Unseen));
                }
            } else {
                unseen = None;
                if let Some(waits) = waits {
                    step(Step::Queued(waits));
                }
            }
            if free > SURE && self.busy().insert(session.to_owned()) {
                let turn = AtWork(self, session);
                match check() {
                    Check::Stop => return Outcome::Stopped,
                    // The check takes a moment, in which its owner may have begun to type.
                    Check::Go if here.free() => {
                        // From here on it cannot be taken back; it may just have been.
                        step(Step::At(Stage::Working));
                        if !open() {
                            return Outcome::Stopped;
                        }
                        if here.process.write_input(&keys).is_err() {
                            return Outcome::Failed("agent_gone");
                        }
                        if let Some(here) = pane.take() {
                            break (here, turn);
                        }
                    }
                    Check::Go => {}
                    Check::Wait => step(Step::Queued(Wait::Unverified)),
                }
                free = 0;
            }
            std::thread::sleep(LOOK);
        };
        self.follow(&pane, asked.id, open, step)
    }

    /// Waits for the answer. Only the agent's own record tells for certain what it is; one read
    /// from the screen goes to its owner first.
    fn follow(
        &self,
        pane: &Pane,
        id: &str,
        open: impl Fn() -> bool,
        step: impl Fn(Step),
    ) -> Outcome {
        let started = Instant::now();
        // File times are coarse on some systems.
        let since = SystemTime::now() - Duration::from_secs(3);
        let home = weavr_client::user_home().unwrap_or_default();
        let mut record = weavr_adapter::Record::new(&pane.template.id, &home, id, since);
        let mut turn = Turn::Unseen;
        let (mut taken, mut quiet, mut looks) = (false, 0_u32, 0_u32);
        loop {
            std::thread::sleep(LOOK);
            looks += 1;
            if !open() {
                return Outcome::Stopped;
            }
            if pane.process.status() != ProcessStatus::Running {
                return Outcome::Failed("agent_gone");
            }
            let stage = pane.stage();
            if stage == Stage::Idle {
                quiet += 1;
            } else {
                quiet = 0;
                taken = true;
                step(Step::At(stage));
            }
            if let Some(record) = &mut record
                && (quiet > 0 || looks % RECORD_EVERY == 0)
            {
                let now = record.turn();
                // Twice the same: the last message may come in pieces.
                match &now {
                    Turn::Broken => return Outcome::Failed("interrupted"),
                    Turn::Done(text) if now == turn => return Outcome::Answer(text.clone()),
                    _ => {}
                }
                // A record that grows is work, also when the screen is not understood.
                if now != turn {
                    quiet = quiet.min(1);
                }
                turn = now;
            }
            taken |= turn != Turn::Unseen;
            if turn == Turn::Unseen && quiet >= QUIET && pane.free() {
                let (rows, cursor) = pane.process.rows_and_cursor();
                if let Some(text) = pane.template.answer(&rows, cursor, id) {
                    return Outcome::FromScreen(text);
                }
                if taken {
                    return Outcome::Failed("no_answer");
                }
            }
            // Stopped before it said anything, some agents put the question back into their
            // input row and keep no word of it.
            if taken && quiet >= GIVEN_UP {
                return Outcome::Failed("interrupted");
            }
            if !taken && started.elapsed() > TAKEN_WITHIN {
                return Outcome::Failed("not_taken");
            }
            if started.elapsed() > TURN_LIMIT {
                return Outcome::Failed("timed_out");
            }
        }
    }
}
