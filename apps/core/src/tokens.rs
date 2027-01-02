//! The sums of what the agents used (`adapter-21`): by day and model in Weavr's folder, and what of
//! the tools' records is in them already. No name of a file or a conversation is kept, only numbers
//! made from them (T-3).

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use weavr_adapter::{Counts, Lines, Used};
use weavr_client::{DayTokens, ModelTokens, Worked};
use weavr_types::{Tokens, shown_text};

use crate::paths::StatePaths;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// More days than any surface shows; older ones are forgotten.
pub(crate) const KEPT_DAYS: i64 = 35;
const LONGEST_MODEL: usize = 80;
/// So much of one record goes in at a time: nobody who asks meanwhile waits for a long one.
const AT_ONCE: usize = 2_000;

/// How far this computer is from UTC at a time, in milliseconds.
pub(crate) type Offset<'a> = &'a (dyn Fn(i64) -> i64 + Sync);

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    worked: Option<Worked>,
    entries: BTreeMap<String, One>,
}

/// What is kept of one entry that is on.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct One {
    /// Another one each time it is turned on.
    turn: u64,
    days: BTreeMap<i64, BTreeMap<String, Tokens>>,
    /// The answers that are in the sums, by the day they were given.
    seen: BTreeMap<i64, BTreeSet<u64>>,
    /// How far each record was read.
    files: BTreeMap<u64, Place>,
    /// What a conversation had used, for a tool that only tells that.
    totals: BTreeMap<u64, Tokens>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Place {
    at: u64,
    /// The model that the record named last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
}

/// Where the records of one entry are.
#[derive(Clone)]
pub(crate) struct Source {
    pub id: String,
    pub counts: Counts,
    /// The folder of its own account, where it has one.
    pub account: Option<PathBuf>,
}

pub(crate) struct Sums {
    file: PathBuf,
    kept: Kept,
}

/// The same number in every version of Weavr, which the one of the standard library is not: another
/// one would count everything twice.
fn number_of(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

pub(crate) fn day_of(at_ms: i64, offset: Offset<'_>) -> i64 {
    (at_ms + offset(at_ms)).div_euclid(DAY_MS)
}

fn model_of(name: &str) -> String {
    let name = shown_text(name).replace('\n', " ");
    name.trim().chars().take(LONGEST_MODEL).collect()
}

impl One {
    fn add(&mut self, used: &Used, tokens: Tokens, day: i64) {
        if !tokens.is_none() {
            let models = self.days.entry(day).or_default();
            let sum = models.entry(model_of(&used.model)).or_default();
            *sum = sum.plus(tokens);
        }
    }

    /// Each answer once, also where it stands in another record with another time (T-5).
    fn take(&mut self, used: &Used, today: i64, offset: Offset<'_>) {
        let (key, day) = (number_of(&used.key), day_of(used.at_ms, offset));
        let known = self.seen.values().any(|day| day.contains(&key));
        if known || day <= today - KEPT_DAYS || day > today + 1 {
            return;
        }
        self.seen.entry(day).or_default().insert(key);
        self.add(used, used.tokens, day);
    }

    /// What a conversation used since the last look counts for the day on which it went on.
    fn take_total(&mut self, used: &Used, today: i64, offset: Offset<'_>) {
        let before = self.totals.insert(number_of(&used.key), used.tokens);
        let day = day_of(used.at_ms, offset);
        if day > today - KEPT_DAYS && day <= today + 1 {
            self.add(used, used.tokens.since(before.unwrap_or_default()), day);
        }
    }

    fn forget_old(&mut self, today: i64) {
        self.days.retain(|day, _| *day > today - KEPT_DAYS);
        self.seen.retain(|day, _| *day > today - KEPT_DAYS);
    }
}

/// What is new in a record, and how far it is read then. A line without its end is not whole yet.
struct News {
    used: Vec<Used>,
    place: Place,
    /// Whether there is nothing more.
    whole: bool,
}

fn news_in(file: &Path, mut place: Place, lines: &Lines) -> std::io::Result<News> {
    let mut opened = std::fs::File::open(file)?;
    if opened.metadata()?.len() < place.at {
        // It is another one under the same name.
        place = Place::default();
    }
    opened.seek(SeekFrom::Start(place.at))?;
    let (mut reader, mut line, mut used) = (BufReader::new(opened), Vec::new(), Vec::new());
    loop {
        line.clear();
        let long = reader.read_until(b'\n', &mut line)?;
        if line.last() != Some(&b'\n') {
            return Ok(News {
                used,
                place,
                whole: true,
            });
        }
        place.at += long as u64;
        let has = |mark: &&str| line.windows(mark.len()).any(|w| w == mark.as_bytes());
        if lines.marks.iter().any(has)
            && let Ok(value) = serde_json::from_slice(&line)
        {
            used.extend((lines.read)(&value, &mut place.model));
        }
        if used.len() >= AT_ONCE {
            return Ok(News {
                used,
                place,
                whole: false,
            });
        }
    }
}

impl Sums {
    pub fn load(paths: &StatePaths) -> Sums {
        let file = paths.root.join("tokens.json");
        let kept = crate::files::read_or_put_aside(&file);
        Sums {
            file,
            kept: kept.ok().flatten().unwrap_or_default(),
        }
    }

    pub fn save(&self) -> Result<(), &'static str> {
        let text = serde_json::to_vec(&self.kept).map_err(|_| "tokens_not_saved")?;
        crate::files::write(&self.file, &text).map_err(|e| {
            tracing::warn!(kind = ?e.kind(), "what the agents used could not be saved");
            "tokens_not_saved"
        })
    }

    pub fn is_on(&self, id: &str) -> bool {
        self.kept.entries.contains_key(id)
    }

    pub fn any(&self) -> bool {
        !self.kept.entries.is_empty()
    }

    pub fn worked(&self) -> Option<Worked> {
        self.kept.worked
    }

    /// Off, its sums are gone, and with the last one how long the agents worked (T-6).
    pub fn set(&mut self, id: &str, on: bool, now_ms: i64) -> Result<(), &'static str> {
        match on {
            true if self.is_on(id) => return Ok(()),
            true => {
                let turn = u64::try_from(now_ms).unwrap_or_default();
                let one = One {
                    turn,
                    ..One::default()
                };
                self.kept.entries.insert(id.to_owned(), one);
                self.kept.worked.get_or_insert(Worked {
                    since_ms: now_ms,
                    ..Worked::default()
                });
            }
            false => {
                self.kept.entries.remove(id);
                if !self.any() {
                    self.kept.worked = None;
                }
            }
        }
        self.save()
    }

    /// Forgets those that are not in the list any more.
    pub fn keep_only(&mut self, known: impl Fn(&str) -> bool) {
        self.kept.entries.retain(|id, _| known(id));
    }

    pub fn add_work(&mut self, started: u32, ms: u64) {
        if let Some(worked) = &mut self.kept.worked {
            worked.started = worked.started.saturating_add(started);
            worked.ms = worked.ms.saturating_add(ms);
        }
    }

    /// The days from `first` on.
    pub fn days(&self, id: &str, first: i64) -> Vec<DayTokens> {
        let days = self.kept.entries.get(id).map(|one| one.days.range(first..));
        let models = |(model, tokens): (&String, &Tokens)| ModelTokens {
            model: model.clone(),
            tokens: *tokens,
        };
        let day = |(day, all): (&i64, &BTreeMap<String, Tokens>)| DayTokens {
            day: *day,
            models: all.iter().map(models).collect(),
        };
        days.into_iter().flatten().map(day).collect()
    }
}

/// Reads what is new of `source`. `sums` is held only while something goes in; `told` hears how many
/// of how many records are done. How many bytes were read.
pub(crate) fn read(
    source: &Source,
    home: &Path,
    now_ms: i64,
    offset: Offset<'_>,
    sums: &Mutex<Sums>,
    told: &dyn Fn(usize, usize),
) -> u64 {
    let today = day_of(now_ms, offset);
    let held = || sums.lock().unwrap_or_else(PoisonError::into_inner);
    let turn = held().kept.entries.get(&source.id).map(|one| one.turn);
    // `false` once it was turned off, or off and on again: then this read is for nothing.
    let with = |does: &mut dyn FnMut(&mut One)| {
        let mut sums = held();
        let one = sums.kept.entries.get_mut(&source.id);
        let one = one.filter(|one| Some(one.turn) == turn);
        one.map(does).is_some()
    };
    if turn.is_none() {
        return 0;
    }
    let lines = match &source.counts {
        Counts::Lines(lines) => lines,
        Counts::Totals(totals) => {
            let all = totals(home).unwrap_or_default();
            with(&mut |one| {
                all.iter()
                    .for_each(|used| one.take_total(used, today, offset));
                one.forget_old(today);
            });
            return 0;
        }
    };
    let oldest = now_ms - KEPT_DAYS * DAY_MS;
    let is_new = |file: &PathBuf| {
        let changed = std::fs::metadata(file).and_then(|m| m.modified());
        let since = changed.map(|at| at.duration_since(UNIX_EPOCH).unwrap_or_default());
        since.is_ok_and(|since| {
            i128::try_from(since.as_millis()).is_ok_and(|ms| ms >= oldest.into())
        })
    };
    let files = (lines.files)(home, source.account.as_deref());
    let files: Vec<PathBuf> = files.into_iter().filter(is_new).collect();
    let (many, mut bytes) = (files.len(), 0);
    for (done, file) in files.iter().enumerate() {
        told(done, many);
        let name = number_of(&file.to_string_lossy());
        loop {
            let mut place = Place::default();
            if !with(&mut |one| place = one.files.get(&name).cloned().unwrap_or_default()) {
                return bytes;
            }
            let from = place.at;
            let Ok(news) = news_in(file, place, lines) else {
                break;
            };
            bytes += news.place.at.saturating_sub(from);
            with(&mut |one| {
                news.used
                    .iter()
                    .for_each(|used| one.take(used, today, offset));
                one.files.insert(name, news.place.clone());
            });
            if news.whole {
                break;
            }
        }
    }
    let there: BTreeSet<u64> = files
        .iter()
        .map(|f| number_of(&f.to_string_lossy()))
        .collect();
    with(&mut |one| {
        one.files.retain(|name, _| there.contains(name));
        one.forget_old(today);
    });
    bytes
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use serde_json::json;
    use weavr_types::{Provider, iso8601_utc, ms_of_iso8601};

    use super::*;

    const NOW: &str = "2027-01-02T10:00:00Z";

    struct Here {
        dir: tempfile::TempDir,
        sums: Mutex<Sums>,
    }

    impl Here {
        fn new() -> Here {
            let dir = tempfile::tempdir().unwrap();
            let sums = Mutex::new(Sums::load(&StatePaths::at(dir.path())));
            sums.lock().unwrap().set("a", true, 1).unwrap();
            std::fs::create_dir_all(dir.path().join("projects/gizli-proje/c/subagents")).unwrap();
            Here { dir, sums }
        }

        fn record(&self, name: &str) -> PathBuf {
            self.dir.path().join("projects/gizli-proje").join(name)
        }

        fn read(&self) -> u64 {
            let source = Source {
                id: "a".into(),
                counts: weavr_adapter::counts(Provider::ClaudeCode).unwrap(),
                account: Some(self.dir.path().to_owned()),
            };
            let now = ms_of_iso8601(NOW).unwrap();
            read(
                &source,
                Path::new("none"),
                now,
                &|_| 0,
                &self.sums,
                &|_, _| {},
            )
        }

        fn outputs(&self) -> Vec<(i64, u64)> {
            let days = self.sums.lock().unwrap().days("a", 0);
            let sum = |day: &DayTokens| day.models.iter().map(|m| m.tokens.output).sum();
            days.iter().map(|day| (day.day, sum(day))).collect()
        }
    }

    fn answer(id: &str, at: &str) -> String {
        let usage = json!({"input_tokens": 1, "output_tokens": 10});
        let message = json!({"id": id, "model": "opus", "usage": usage, "content": "GIZLI"});
        let line = json!({"type": "assistant", "timestamp": at, "requestId": id,
            "message": message});
        format!("{line}\n")
    }

    fn today() -> i64 {
        day_of(ms_of_iso8601(NOW).unwrap(), &|_| 0)
    }

    /// AC-1, T-5: three lines, a copied conversation, a subagent, a cut line, an old answer.
    #[test]
    fn each_answer_counts_once() {
        let here = Here::new();
        let one = answer("m1", "2027-01-02T09:00:00Z");
        let day_before = answer("m2", "2027-01-01T09:00:00Z");
        std::fs::write(
            here.record("a.jsonl"),
            [&*one, &one, &one, &day_before].concat(),
        )
        .unwrap();
        let copied = one.replace("09:00", "09:30") + &answer("m3", "2027-01-02T09:31:00Z");
        std::fs::write(here.record("b.jsonl"), copied).unwrap();
        let old = answer("m4", "2026-11-01T09:00:00Z");
        let below = old + &answer("m5", "2027-01-02T09:00:00Z") + "{\"usage\" \n";
        std::fs::write(here.record("c/subagents/d.jsonl"), below).unwrap();
        here.read();
        assert_eq!(here.outputs(), [(today() - 1, 10), (today(), 30)]);
    }

    /// AC-2.
    #[test]
    fn a_second_look_reads_only_what_is_new() {
        let here = Here::new();
        for n in 0..1000 {
            let line = answer(&format!("m{n}"), "2027-01-02T09:00:00Z");
            std::fs::write(here.record(&format!("{n}.jsonl")), line).unwrap();
        }
        assert!(here.read() > 100_000);
        assert_eq!(here.read(), 0);
        let (half, rest) = ("{\"type\":", answer("x", "2027-01-02T09:00:00Z"));
        let add = |text: &str| {
            let file = std::fs::OpenOptions::new()
                .append(true)
                .open(here.record("7.jsonl"));
            std::io::Write::write_all(&mut file.unwrap(), text.as_bytes()).unwrap();
        };
        add(half);
        assert_eq!(here.read(), 0, "half a line is none");
        add(&rest["{\"type\":".len()..]);
        // The order of the names is not that of the line above.
        let read = here.read();
        assert!(read > 0 && read < 1000, "{read}");
        // After a restart, too.
        here.sums.lock().unwrap().save().unwrap();
        *here.sums.lock().unwrap() = Sums::load(&StatePaths::at(here.dir.path()));
        assert_eq!(here.read(), 0);
        // A record that was written anew counts nothing twice.
        std::fs::write(here.record("7.jsonl"), answer("m7", "2027-01-02T09:00:00Z")).unwrap();
        here.read();
        assert!(here.outputs()[0].1 <= 10_010);
    }

    /// AC-3, AC-4.
    #[test]
    fn only_numbers_are_kept_and_off_nothing() {
        let here = Here::new();
        std::fs::write(
            here.record("a.jsonl"),
            answer("GIZLI-id", "2027-01-02T09:00:00Z"),
        )
        .unwrap();
        here.read();
        here.sums.lock().unwrap().save().unwrap();
        let file = here.dir.path().join("tokens.json");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(
            text.contains("opus") && !text.to_lowercase().contains("gizli"),
            "{text}"
        );

        here.sums.lock().unwrap().add_work(2, 5);
        here.sums.lock().unwrap().set("a", false, 9).unwrap();
        assert!(!std::fs::read_to_string(&file).unwrap().contains("opus"));
        assert_eq!(
            (here.read(), here.outputs()),
            (0, Vec::new()),
            "no record is opened"
        );
        assert!(here.sums.lock().unwrap().worked().is_none());
    }

    /// A tool that only tells the sum of a conversation.
    #[test]
    fn of_a_sum_only_what_came_since_counts() {
        let used = |output: u64, day: i64| Used {
            key: "s".into(),
            at_ms: day * DAY_MS,
            model: "ş\u{7}".into(),
            tokens: Tokens {
                output,
                ..Tokens::default()
            },
        };
        let (mut one, today) = (One::default(), 100);
        one.take_total(&used(50, 20), today, &|_| 0);
        assert!(one.days.is_empty(), "long ago");
        one.take_total(&used(70, 99), today, &|_| 0);
        one.take_total(&used(70, 99), today, &|_| 0);
        one.take_total(&used(75, 100), today, &|_| 0);
        let sums: Vec<u64> = one.days.values().map(|d| d["ş"].output).collect();
        assert_eq!(sums, [20, 5]);
        one.forget_old(today + KEPT_DAYS);
        assert!(one.days.is_empty());
    }

    #[test]
    fn a_day_begins_at_midnight_of_this_computer() {
        let late = ms_of_iso8601("2027-01-01T22:30:00Z").unwrap();
        let three_hours = |_| 3 * 60 * 60 * 1000;
        assert_eq!(day_of(late, &three_hours), day_of(late, &|_| 0) + 1);
        assert!(iso8601_utc(day_of(late, &three_hours) * DAY_MS).starts_with("2027-01-02"));
    }
}
