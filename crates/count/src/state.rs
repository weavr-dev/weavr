//! What is kept on this computer about the daily count, and the rules over it.

use serde::{Deserialize, Serialize};

use crate::CountError;
use crate::message::{Message, ModName, System, Version};

/// The number of the question that is asked now. It rises when a message is to say more than
/// before, which is a decision of its own; an old yes then sends nothing (Q-7).
pub const QUESTION: u32 = 1;

const MINUTE_MS: i64 = 60 * 1000;
const HOUR_MS: i64 = 60 * MINUTE_MS;
const DAY_MS: i64 = 24 * HOUR_MS;
/// A written day further ahead than this was a mistake (T-1).
const DAYS_AHEAD: i64 = 2;
const TRIES: u8 = 3;
/// With how many mods the app may come at once (1.3).
const MOST_MODS: usize = 50;

/// What the service knows of the computer and of itself.
#[derive(Debug, Clone)]
pub struct Here {
    /// `<version>+<commit>` of the running service; without a commit it was built by hand.
    pub build: String,
    /// As `std::env::consts::OS` names it.
    pub system: String,
    /// Weavr keeps its state in another folder than the usual one.
    pub other_folder: bool,
    /// `WEAVR_NO_COUNT` is `1`.
    pub environment: bool,
    /// The count goes to a server on this computer, as in tests. A program built by hand and
    /// another folder are no reason for off then.
    pub trial: bool,
    /// Updates do not come by themselves. No reason for off, but nobody is asked (Q-5).
    pub updates_off: bool,
}

impl Here {
    fn program(&self) -> Option<(Version, System)> {
        let version = self.build.split('+').next().unwrap_or_default();
        let version = Version::try_from(version.to_owned()).ok()?;
        Some((version, System::named(&self.system)?))
    }

    /// A version or a system that no message can name is none either, also in a trial.
    fn is_release(&self) -> bool {
        let commit = self.build.split_once('+').map_or("", |(_, commit)| commit);
        self.program().is_some() && (self.trial || !commit.is_empty())
    }

    /// What holds whatever was answered.
    fn reason(&self) -> Option<Off> {
        if !self.is_release() {
            Some(Off::NotARelease)
        } else if self.other_folder && !self.trial {
            Some(Off::OtherFolder)
        } else if self.environment {
            Some(Off::Environment)
        } else {
            None
        }
    }
}

/// Why nothing is sent. The first that holds is named, in this order (3.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Off {
    NotARelease,
    OtherFolder,
    Environment,
    SaidNo,
    NotAnswered,
}

impl Off {
    /// Stable, as the local contract names it.
    pub fn name(self) -> &'static str {
        match self {
            Off::NotARelease => "not_a_release",
            Off::OtherFolder => "other_folder",
            Off::Environment => "environment",
            Off::SaidNo => "said_no",
            Off::NotAnswered => "not_answered",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Answer {
    question: u32,
    yes: bool,
}

/// One message of a day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    message: Message,
    /// Set before it leaves (T-3). Taken back only if no connection could be opened.
    sent: bool,
    tries: u8,
    /// Not before this time, after a try that found no connection.
    not_before: i64,
    /// The time by chance it waits for, once that is drawn.
    at: Option<i64>,
}

/// A day in UTC and what belongs to it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Day {
    /// Days after 1 January 1970.
    number: i64,
    /// Nothing goes any more on this day, whatever still waits.
    over: bool,
    entries: Vec<Entry>,
}

impl Day {
    fn new(number: i64) -> Day {
        Day {
            number,
            ..Day::default()
        }
    }

    /// Adds a message to the day. One that is there already stays, but as long as it has not
    /// gone it takes the newer version.
    fn add(&mut self, message: Message) {
        let known = self.entries.iter_mut();
        match known.into_iter().find(|e| e.message.same_kind(&message)) {
            Some(entry) if entry.sent => {}
            Some(entry) => entry.message = message,
            None => self.entries.push(Entry {
                message,
                sent: false,
                tries: 0,
                not_before: 0,
                at: None,
            }),
        }
    }
}

/// Everything that is kept, as `count.json`. The one who changes it writes it down before
/// anything else happens: before a question is shown and before a message leaves.
///
/// A field that is added later needs `#[serde(default)]`: without it every older file would count
/// as damaged, and its yes would be lost.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    answer: Option<Answer>,
    /// The number of the last question that was shown; 0: none.
    shown: u32,
    day: Day,
    /// The last day before `day` on which something was sent.
    sent_before: Option<i64>,
}

impl State {
    /// From the content of the file; `None` only where there is none. One that is there and cannot
    /// be read is damaged: give it as empty. A damaged one holds no yes.
    /// It does not bring the question back either, for a no is final (Q-4), and whatever went
    /// today is unknown, so nothing goes until tomorrow (T-3).
    pub fn read(file: Option<&[u8]>, now_ms: i64) -> State {
        let Some(file) = file else {
            return State::default();
        };
        serde_json::from_slice(file).unwrap_or_else(|_| State {
            shown: QUESTION,
            day: Day {
                over: true,
                ..Day::new(day_of(now_ms))
            },
            ..State::default()
        })
    }

    /// What is written down. Which mods somebody uses is not, unless it is on: without that only
    /// what went, or was tried, matters later on this day.
    pub fn kept(&self, here: &Here) -> State {
        let mut kept = self.clone();
        if self.off(here).is_some() {
            kept.day.entries.retain(|e| e.sent || e.tries > 0);
        }
        kept
    }

    /// Why nothing is sent; `None`: it is on.
    pub fn off(&self, here: &Here) -> Option<Off> {
        here.reason().or(match self.answer {
            Some(answer) if !answer.yes => Some(Off::SaidNo),
            // Only a yes to the very question of today: one says nothing about another (Q-7).
            Some(answer) if answer.question == QUESTION => None,
            _ => Some(Off::NotAnswered),
        })
    }

    /// Whether the window in front shows the question now. True once only (Q-4), and again for
    /// a new question if the last answer was yes (Q-7).
    pub fn ask(&mut self, here: &Here) -> bool {
        let outside = here.reason().is_some() || here.updates_off;
        let open = match self.answer {
            None => self.shown == 0,
            Some(answer) => answer.yes && answer.question.max(self.shown) < QUESTION,
        };
        if outside || !open {
            return false;
        }
        self.shown = QUESTION;
        true
    }

    /// The answer to the question with this number, from any surface at any time. Whatever was
    /// still waiting does not go after a no.
    pub fn answer(&mut self, question: u32, yes: bool) -> Result<(), CountError> {
        if yes && question != QUESTION {
            return Err(CountError::OtherQuestion);
        }
        self.answer = Some(Answer { question, yes });
        if !yes {
            self.stop_waiting();
        }
        Ok(())
    }

    /// The app is open, in this version and with these mods of the gallery on. Refused as a
    /// whole if one of them is not allowed.
    pub fn app_open(
        &mut self,
        here: &Here,
        version: &str,
        mods: &[String],
        now_ms: i64,
    ) -> Result<(), CountError> {
        if mods.len() > MOST_MODS {
            return Err(CountError::Invalid);
        }
        let version = Version::try_from(version.to_owned())?;
        let mods = mods.iter().cloned().map(ModName::try_from);
        let mods = mods.collect::<Result<Vec<_>, _>>()?;
        self.settle(here, now_ms);
        if let Some((_, system)) = here.program() {
            self.day.add(Message::App { version, system });
        }
        for r#mod in mods {
            self.day.add(Message::Mod { r#mod });
        }
        Ok(())
    }

    /// The messages that belong to today, or would if it were on: what surfaces show.
    pub fn messages(&self, here: &Here, now_ms: i64) -> Vec<Message> {
        let mut today = self.clone();
        today.settle(here, now_ms);
        let mut messages: Vec<_> = today.day.entries.into_iter().map(|e| e.message).collect();
        messages.sort();
        messages
    }

    /// The message whose time has come. It is marked as sent already: write the state down, and
    /// send only if that went well. Ask about once a minute, and write the state down after it
    /// whenever it changed. `chance` gives any number, a new one each time.
    ///
    /// Only one at a time. If others are late as well, because the computer slept, they wait
    /// anew: messages that come together could be connected (M-5, T-2).
    pub fn turn(
        &mut self,
        here: &Here,
        now_ms: i64,
        mut chance: impl FnMut() -> u32,
    ) -> Option<Message> {
        if self.off(here).is_some() {
            self.stop_waiting();
            return None;
        }
        self.settle(here, now_ms);
        if self.day.over {
            return None;
        }
        let open = self.day.entries.iter_mut();
        let mut open: Vec<_> = open.filter(|e| !e.sent && e.tries < TRIES).collect();
        for entry in open.iter_mut().filter(|e| e.at.is_none()) {
            let from = entry.not_before.max(now_ms);
            entry.at = Some(from.saturating_add(wait_ms(chance())));
        }
        open.retain(|e| e.at.is_some_and(|at| at <= now_ms));
        open.sort_by_key(|e| e.at);
        let mut due = open.into_iter();
        let next = due.next()?;
        for late in due {
            late.at = Some(now_ms.saturating_add(wait_ms(chance())));
        }
        next.sent = true;
        next.tries += 1;
        next.at = None;
        Some(next.message.clone())
    }

    /// No connection could be opened at all for a message that [`State::turn`] gave. Only then
    /// may it go again, an hour later at the earliest (T-4). After anything else it is over for
    /// the day, because it may have been counted.
    pub fn not_connected(&mut self, message: &Message, now_ms: i64) {
        let sent = |e: &&mut Entry| e.sent && e.message == *message;
        if let Some(entry) = self.day.entries.iter_mut().find(sent) {
            entry.sent = false;
            entry.not_before = now_ms.saturating_add(HOUR_MS);
        }
    }

    /// The last day on which something was sent, as the time of its first moment.
    pub fn last_day_ms(&self) -> Option<i64> {
        let last = self.sent_today().or(self.sent_before)?;
        Some(last.saturating_mul(DAY_MS))
    }

    fn sent_today(&self) -> Option<i64> {
        let sent = self.day.entries.iter().any(|e| e.sent);
        sent.then_some(self.day.number)
    }

    fn stop_waiting(&mut self) {
        for entry in &mut self.day.entries {
            entry.at = None;
        }
    }

    /// Brings the day up to now (T-1), with the message that every day has (M-1).
    fn settle(&mut self, here: &Here, now_ms: i64) {
        let today = day_of(now_ms);
        let ahead = self.day.number.saturating_sub(today);
        if (1..=DAYS_AHEAD).contains(&ahead) {
            // The clock was set back. That day may have been told in part, so it has to pass.
            self.day.over = true;
        } else if ahead != 0 {
            let sent = self.sent_today().or(self.sent_before);
            self.sent_before = sent.filter(|day| *day < today);
            self.day = Day::new(today);
        }
        if let Some((version, system)) = here.program() {
            self.day.add(Message::Weavr { version, system });
        }
    }
}

fn day_of(now_ms: i64) -> i64 {
    now_ms.div_euclid(DAY_MS)
}

/// From 1 to 60 minutes (T-2).
fn wait_ms(chance: u32) -> i64 {
    MINUTE_MS + i64::from(chance) % (59 * MINUTE_MS + 1)
}
