//! Counts what the agents used (`adapter-21`): when the records are read, and who is told.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use weavr_client::{EntryTokens, Reading, TokenCounts, now_ms};
use weavr_session::wall_offset;
use weavr_types::Provider;

use super::DaemonHandler;
use crate::ipc::{Response, refusal};
use crate::paths::StatePaths;
use crate::tokens::{Source, Sums, day_of, read};

const MOST_DAYS: i64 = 30;
/// Two windows that ask one after the other read once.
const STILL_NEW: Duration = Duration::from_secs(20);
/// Also when nobody looks: the tools delete old records.
const EACH: Duration = Duration::from_secs(60 * 60);
/// A longer time between two looks at the agents is none in which anybody knows what they did.
const LONGEST_LOOK: Duration = Duration::from_secs(60);
/// No clock is changed within one.
const QUARTER_MS: i64 = 15 * 60 * 1000;
const SAVE_EACH: Duration = Duration::from_secs(5 * 60);

pub(super) struct Counting {
    sums: Mutex<Sums>,
    now: Mutex<Now>,
    looked: Mutex<Option<Looked>>,
}

#[derive(Default)]
struct Now {
    reading: Option<Reading>,
    /// Somebody turned one on meanwhile.
    again: bool,
    read: Option<Instant>,
}

/// What the last look at the agents found.
struct Looked {
    at: Instant,
    saved: Instant,
    agents: HashSet<String>,
}

fn locked<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Counting {
    pub fn load(paths: &StatePaths) -> Counting {
        Counting {
            sums: Mutex::new(Sums::load(paths)),
            now: Mutex::default(),
            looked: Mutex::new(None),
        }
    }

    pub fn counts(&self) -> bool {
        locked(&self.sums).any()
    }

    /// T-10. Each agent with whether it works. Those of the first look were started before.
    pub fn looked<'a>(&self, agents: impl Iterator<Item = (&'a str, bool)>) {
        self.looked_at(Instant::now(), agents);
    }

    fn looked_at<'a>(&self, now: Instant, agents: impl Iterator<Item = (&'a str, bool)>) {
        let mut looked = locked(&self.looked);
        if !self.counts() {
            *looked = None;
            return;
        }
        let all: Vec<(&str, bool)> = agents.collect();
        let Some(last) = looked.as_mut() else {
            *looked = Some(Looked {
                at: now,
                saved: now,
                agents: all.iter().map(|(id, _)| (*id).to_owned()).collect(),
            });
            return;
        };
        let since = now.saturating_duration_since(last.at);
        let since = if since > LONGEST_LOOK {
            Duration::ZERO
        } else {
            since
        };
        let work = all.iter().filter(|(_, works)| *works).count() as u128 * since.as_millis();
        // One whose agent is not seen for a moment is no new one afterwards.
        let started = all
            .iter()
            .filter(|(id, _)| last.agents.insert((*id).to_owned()))
            .count();
        last.at = now;
        let mut sums = locked(&self.sums);
        sums.add_work(
            u32::try_from(started).unwrap_or(u32::MAX),
            u64::try_from(work).unwrap_or(u64::MAX),
        );
        if now.saturating_duration_since(last.saved) >= SAVE_EACH {
            last.saved = now;
            let _ = sums.save();
        }
    }

    /// Whether the one who asks has to read now.
    fn begins(&self, again: bool) -> bool {
        let mut now = locked(&self.now);
        if now.reading.is_some() {
            now.again |= again;
            return false;
        }
        let new = now.read.is_some_and(|at| at.elapsed() < STILL_NEW);
        let begins = self.counts() && (again || !new);
        if begins {
            now.reading = Some(Reading::default());
        }
        begins
    }

    fn told(&self, done: usize, of: usize) {
        let number = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        if let Some(reading) = &mut locked(&self.now).reading {
            (reading.done, reading.of) = (number(done), number(of));
        }
    }

    /// Whether it is over.
    fn ends(&self) -> bool {
        let mut now = locked(&self.now);
        let again = std::mem::take(&mut now.again);
        if !again {
            (now.reading, now.read) = (None, Some(Instant::now()));
        }
        !again
    }
}

/// Ends the reading also where it broke off.
struct Reads<'a>(&'a Counting);

impl Drop for Reads<'_> {
    fn drop(&mut self) {
        locked(&self.0.now).reading = None;
    }
}

impl DaemonHandler {
    /// The tools on this computer, and each entry that has an account of its own (T-8).
    fn with_records(&self) -> Vec<(EntryTokens, Option<Source>)> {
        let kept = self.entries.now();
        let mut all = Vec::new();
        for tool in Provider::ALL {
            let counts = weavr_adapter::counts(tool);
            let row = |id: &str, name: &str, account: Option<std::path::PathBuf>| {
                let row = EntryTokens {
                    id: id.to_owned(),
                    tool: tool.id().to_owned(),
                    name: name.to_owned(),
                    tells: counts.is_some(),
                    ..EntryTokens::default()
                };
                let id = id.to_owned();
                (
                    row,
                    counts.map(|counts| Source {
                        id,
                        counts,
                        account,
                    }),
                )
            };
            if weavr_adapter::is_installed(tool) || locked(&self.tokens.sums).is_on(tool.id()) {
                all.push(row(tool.id(), tool.name(), None));
            }
            let Some(variable) = weavr_adapter::choices(Some(tool)).home_variable else {
                continue;
            };
            let own = kept.own().filter(|one| one.tool == tool.id());
            all.extend(own.filter_map(|one| {
                let folder = one.variables.get(variable).filter(|f| !f.is_empty())?;
                Some(row(&one.id, &one.name, Some(folder.into())))
            }));
        }
        all
    }

    pub(super) fn token_counts(&self, days: u16) -> Response {
        self.read_tokens(false);
        let today = day_of(now_ms(), &wall_offset);
        let first = today - i64::from(days).clamp(1, MOST_DAYS) + 1;
        let rows = self.with_records();
        // Before the sums are held: a read that begins takes the two the other way around.
        let reading = locked(&self.tokens.now).reading;
        let sums = locked(&self.tokens.sums);
        let entries = rows.into_iter().map(|(mut row, _)| {
            (row.on, row.days) = (sums.is_on(&row.id), sums.days(&row.id, first));
            row
        });
        let all = TokenCounts {
            today,
            entries: entries.collect(),
            reading,
            worked: sums.worked(),
        };
        Response::TokenCounts { all: Box::new(all) }
    }

    pub(super) fn count_tokens(&self, entry: &str, on: bool) -> Response {
        let rows = self.with_records();
        let known = rows
            .iter()
            .any(|(row, source)| row.id == entry && source.is_some());
        if on && !known {
            return refusal("entry_gone");
        }
        let set = locked(&self.tokens.sums).set(entry, on, now_ms());
        if let Err(code) = set {
            return refusal(code);
        }
        if on {
            self.read_tokens(true);
        }
        self.token_counts(u16::try_from(MOST_DAYS).unwrap_or(u16::MAX))
    }

    pub(super) fn read_tokens_each_hour(&self) {
        let me = self.me.clone();
        self.runtime.spawn(async move {
            loop {
                tokio::time::sleep(EACH).await;
                let Some(h) = me.upgrade() else { return };
                h.read_tokens(false);
            }
        });
    }

    /// In the background, one record after the other (T-7).
    fn read_tokens(&self, again: bool) {
        if !self.tokens.begins(again) {
            return;
        }
        let me = self.me.clone();
        self.runtime.spawn_blocking(move || {
            let Some(h) = me.upgrade() else { return };
            let _reads = Reads(&h.tokens);
            let home = weavr_client::user_home().unwrap_or_else(|| h.paths.root.clone());
            // To ask the system for each of a hundred thousand answers would take minutes.
            let known = Mutex::new(HashMap::new());
            let offset = |ms: i64| {
                let mut known = locked(&known);
                let at = known.entry(ms.div_euclid(QUARTER_MS));
                *at.or_insert_with(|| wall_offset(ms))
            };
            loop {
                let rows = h.with_records();
                let sums = &h.tokens.sums;
                locked(sums).keep_only(|id| rows.iter().any(|(row, _)| row.id == id));
                for source in rows.iter().filter_map(|(_, source)| source.as_ref()) {
                    let told = |done, of| h.tokens.told(done, of);
                    read(source, &home, now_ms(), &offset, sums, &told);
                }
                let _ = locked(sums).save();
                if h.tokens.ends() {
                    return;
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    /// T-10.
    #[test]
    fn agents_are_counted_from_the_day_it_is_turned_on() {
        let dir = tempfile::tempdir().unwrap();
        let counting = Counting::load(&StatePaths::at(dir.path()));
        let start = Instant::now();
        let look = |secs: u64, agents: &[(&str, bool)]| {
            counting.looked_at(start + Duration::from_secs(secs), agents.iter().copied());
        };
        look(0, &[("a", true)]);
        look(10, &[("a", true)]);
        assert!(
            locked(&counting.sums).worked().is_none(),
            "nobody turned it on"
        );
        locked(&counting.sums).set("x", true, 5).unwrap();
        look(20, &[("a", true)]);
        look(30, &[("a", true), ("b", true)]);
        look(40, &[("b", false)]);
        look(50, &[("a", true), ("b", false)]);
        // The computer slept.
        look(5000, &[("a", true)]);
        let worked = locked(&counting.sums).worked().unwrap();
        assert_eq!((worked.since_ms, worked.started, worked.ms), (5, 1, 30_000));
        let again = Counting::load(&StatePaths::at(dir.path()));
        assert!(again.counts());
    }

    #[test]
    fn two_who_ask_read_once() {
        let dir = tempfile::tempdir().unwrap();
        let counting = Counting::load(&StatePaths::at(dir.path()));
        assert!(!counting.begins(true), "nothing is on");
        locked(&counting.sums).set("x", true, 5).unwrap();
        assert!(counting.begins(false) && !counting.begins(false));
        assert!(!counting.begins(true));
        assert!(!counting.ends(), "one was turned on meanwhile");
        assert!(counting.ends());
        assert!(!counting.begins(false), "it is still new");
        assert!(counting.begins(true));
    }
}
