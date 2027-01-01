//! Work that starts at a set time (`session-20`): the list of it, and when each is due. Who starts
//! it is told from outside.

use std::path::PathBuf;

use weavr_client::{JobCame, JobRun, JobView};
use weavr_types::{Alias, shown_text};

use crate::paths::StatePaths;

/// So late still counts as in time (J-3).
const LATE: i64 = 5 * 60_000;
const MOST: usize = 50;
const MOST_RUNS: usize = 10;
const LONGEST_NAME: usize = 60;
const LONGEST_TASK: usize = 20_000;
const MINUTE: i64 = 60_000;
const DAY: i64 = 24 * 60 * MINUTE;

/// By how much the clock on the wall differs from that of the world at a moment.
pub(crate) type Offset<'a> = &'a dyn Fn(i64) -> i64;

/// The next time after `after` on one of `days` at `minute`.
fn next(days: &[u8], minute: u16, after: i64, offset: Offset<'_>) -> Option<i64> {
    let today = (after + offset(after)).div_euclid(DAY);
    (0..=7).find_map(|ahead| {
        let day = today + ahead;
        // 1970 began on a Thursday.
        let of_week = u8::try_from((day + 3).rem_euclid(7) + 1).ok()?;
        let there = day * DAY + i64::from(minute) * MINUTE;
        // The difference is that of the moment itself, which the first guess is close to.
        let guess = there - offset(after);
        let at = there - offset(there - offset(guess));
        (days.contains(&of_week) && at > after).then_some(at)
    })
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct Kept {
    #[serde(default)]
    jobs: Vec<JobView>,
}

pub(crate) struct Jobs {
    file: PathBuf,
    kept: Kept,
}

/// What is to be started now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Due {
    pub job: JobView,
    /// The session of the time before, and when it began.
    pub before: Option<(String, i64)>,
}

impl Jobs {
    pub fn load(paths: &StatePaths) -> Jobs {
        let file = paths.root.join("jobs.json");
        let kept = crate::files::read_or_put_aside(&file);
        Jobs {
            file,
            kept: kept.ok().flatten().unwrap_or_default(),
        }
    }

    fn save(&self) -> std::io::Result<()> {
        let text = serde_json::to_vec_pretty(&self.kept).map_err(std::io::Error::other)?;
        crate::files::write(&self.file, &text)
    }

    pub fn list(&self) -> &[JobView] {
        &self.kept.jobs
    }

    /// Takes over one that is new, where `new_id` is its name, or changed. The code of why not.
    pub fn set(
        &mut self,
        mut job: JobView,
        new_id: String,
        now: i64,
        offset: Offset<'_>,
    ) -> Result<(), &'static str> {
        job.name = shown_text(job.name.trim()).replace('\n', " ");
        job.task = job.task.trim().to_owned();
        job.days.sort_unstable();
        job.days.dedup();
        let days = !job.days.is_empty() && job.days.iter().all(|d| (1..=7).contains(d));
        if !days || job.minute >= 24 * 60 {
            return Err("job_time_invalid");
        }
        let long = job.name.chars().count() > LONGEST_NAME;
        if long || Alias::from_text(&job.name).is_none() {
            return Err("job_name_invalid");
        }
        if job.task.is_empty() || job.task.len() > LONGEST_TASK {
            return Err("job_task_invalid");
        }
        if !job.cwd.is_absolute() || !job.cwd.is_dir() {
            return Err("folder_missing");
        }
        job.next_ms = match job.on {
            true => next(&job.days, job.minute, now, offset),
            false => None,
        };
        let known = self.kept.jobs.iter().position(|one| one.id == job.id);
        match known {
            Some(at) => {
                // What came of it is the service's to say.
                job.runs = std::mem::take(&mut self.kept.jobs[at].runs);
                self.kept.jobs[at] = job;
            }
            None if !job.id.is_empty() => return Err("job_not_found"),
            None if self.kept.jobs.len() >= MOST => return Err("too_many_jobs"),
            None => {
                (job.id, job.runs) = (new_id, Vec::new());
                self.kept.jobs.push(job);
            }
        }
        self.save().map_err(|_| "jobs_not_saved")
    }

    pub fn delete(&mut self, id: &str) -> Result<(), &'static str> {
        let many = self.kept.jobs.len();
        self.kept.jobs.retain(|job| job.id != id);
        if self.kept.jobs.len() == many {
            return Err("job_not_found");
        }
        self.save().map_err(|_| "jobs_not_saved")
    }

    /// The one with this id, as if it were due.
    pub fn now(&self, id: &str) -> Option<Due> {
        self.kept.jobs.iter().find(|job| job.id == id).map(due)
    }

    /// Those whose time has come. What was missed is written, and each gets its next time first: so
    /// one that fails is not started again and again.
    pub fn take_due(&mut self, now: i64, offset: Offset<'_>) -> Vec<Due> {
        let mut start = Vec::new();
        let mut moved = false;
        for job in &mut self.kept.jobs {
            let Some(at) = job.next_ms.filter(|at| job.on && *at <= now) else {
                continue;
            };
            moved = true;
            job.next_ms = next(&job.days, job.minute, now, offset);
            if now - at > LATE {
                note(job, at, JobCame::Missed);
            } else {
                start.push(due(job));
            }
        }
        if moved && self.save().is_err() {
            tracing::warn!("the list of scheduled work could not be saved");
        }
        start
    }

    pub fn came(&mut self, id: &str, at_ms: i64, came: JobCame) {
        if let Some(job) = self.kept.jobs.iter_mut().find(|job| job.id == id) {
            note(job, at_ms, came);
            if self.save().is_err() {
                tracing::warn!("the list of scheduled work could not be saved");
            }
        }
    }
}

fn due(job: &JobView) -> Due {
    let started = job.runs.iter().find_map(|run| match &run.came {
        JobCame::Started { session_id } => Some((session_id.clone(), run.at_ms)),
        _ => None,
    });
    Due {
        job: job.clone(),
        before: started,
    }
}

fn note(job: &mut JobView, at_ms: i64, came: JobCame) {
    job.runs.insert(0, JobRun { at_ms, came });
    job.runs.truncate(MOST_RUNS);
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    const HOUR: i64 = 60 * MINUTE;
    /// Friday, 1 January 2027, 00:00 of the world.
    const FRIDAY: i64 = 1_798_761_600_000;
    const WORKDAYS: [u8; 5] = [1, 2, 3, 4, 5];

    fn east(_: i64) -> i64 {
        3 * HOUR
    }

    struct Place {
        home: tempfile::TempDir,
        jobs: Jobs,
    }

    impl Place {
        fn new() -> Place {
            let home = tempfile::tempdir().unwrap();
            let jobs = Jobs::load(&StatePaths::at(home.path()));
            Place { home, jobs }
        }

        fn job(&self) -> JobView {
            JobView {
                name: "sabah özeti".into(),
                tool: "claude-code".into(),
                task: "Gece değişenleri özetle".into(),
                cwd: self.home.path().into(),
                days: WORKDAYS.into(),
                minute: 9 * 60,
                on: true,
                ..JobView::default()
            }
        }

        fn add(&mut self, now: i64) {
            let job = self.job();
            self.jobs.set(job, "1".into(), now, &east).unwrap();
        }
    }

    /// AC-1.
    #[test]
    fn the_next_time_is_the_next_chosen_day() {
        let nine = FRIDAY + 6 * HOUR;
        assert_eq!(next(&WORKDAYS, 540, FRIDAY, &east), Some(nine));
        assert_eq!(
            next(&WORKDAYS, 540, nine, &east),
            Some(nine + 3 * DAY),
            "over the weekend"
        );
        assert_eq!(
            next(&[5], 540, nine, &east),
            Some(nine + 7 * DAY),
            "only on Fridays"
        );
        // Half past midnight on Saturday here is still Friday for the world.
        assert_eq!(
            next(&[6], 30, nine, &east),
            Some(FRIDAY + 21 * HOUR + HOUR / 2)
        );
        // The clock goes forward by an hour at noon of Saturday.
        let summer = |ms: i64| {
            if ms < FRIDAY + 36 * HOUR {
                HOUR
            } else {
                2 * HOUR
            }
        };
        let all = [1, 2, 3, 4, 5, 6, 7];
        let saturday = next(&all, 540, FRIDAY + 9 * HOUR, &summer).unwrap();
        assert_eq!(saturday, FRIDAY + 32 * HOUR);
        assert_eq!(next(&all, 540, saturday, &summer), Some(FRIDAY + 55 * HOUR));
    }

    /// AC-2, AC-3.
    #[test]
    fn what_is_missed_is_written_and_not_made_up_for() {
        let mut place = Place::new();
        place.add(FRIDAY);
        let nine = FRIDAY + 6 * HOUR;
        assert_eq!(place.jobs.take_due(nine - 1, &east), []);
        let due = place.jobs.take_due(nine + LATE, &east);
        assert_eq!((due.len(), due[0].before.clone()), (1, None));
        assert_eq!(place.jobs.take_due(nine + LATE, &east), [], "once");
        let session_id = "ses_1".to_owned();
        place.jobs.came("1", nine, JobCame::Started { session_id });
        // The computer was off from Monday to Wednesday evening.
        let evening = nine + 5 * DAY + 9 * HOUR;
        assert_eq!(place.jobs.take_due(evening, &east), []);
        let job = &place.jobs.list()[0];
        assert_eq!(job.next_ms, Some(nine + 6 * DAY));
        assert_eq!(
            job.runs[0],
            JobRun {
                at_ms: nine + 3 * DAY,
                came: JobCame::Missed
            }
        );
        assert_eq!(job.runs.len(), 2, "written once");
        let due = place.jobs.take_due(nine + 6 * DAY, &east);
        assert_eq!(
            due[0].before,
            Some(("ses_1".to_owned(), nine)),
            "whoever starts looks whether it runs"
        );

        let again = Jobs::load(&StatePaths::at(place.home.path()));
        assert_eq!(again.list(), place.jobs.list());
    }

    /// AC-4.
    #[test]
    fn what_cannot_run_is_refused() {
        let mut place = Place::new();
        let refused = |change: fn(&mut JobView), place: &mut Place| {
            let mut job = place.job();
            change(&mut job);
            place.jobs.set(job, "1".into(), FRIDAY, &east).unwrap_err()
        };
        assert_eq!(refused(|j| j.days.clear(), &mut place), "job_time_invalid");
        assert_eq!(
            refused(|j| j.days = vec![8], &mut place),
            "job_time_invalid"
        );
        assert_eq!(refused(|j| j.minute = 1440, &mut place), "job_time_invalid");
        assert_eq!(
            refused(|j| j.name = " ".into(), &mut place),
            "job_name_invalid"
        );
        assert_eq!(
            refused(|j| j.task = "\n".into(), &mut place),
            "job_task_invalid"
        );
        assert_eq!(
            refused(|j| j.cwd = "yok".into(), &mut place),
            "folder_missing"
        );
        assert_eq!(refused(|j| j.id = "2".into(), &mut place), "job_not_found");
        place.add(FRIDAY);
        let mut off = place.jobs.list()[0].clone();
        off.on = false;
        place.jobs.set(off, String::new(), FRIDAY, &east).unwrap();
        assert_eq!(place.jobs.list()[0].next_ms, None);
        assert_eq!(place.jobs.take_due(FRIDAY + 30 * DAY, &east), []);
        place.jobs.delete("1").unwrap();
        assert_eq!(place.jobs.delete("1"), Err("job_not_found"));
    }
}
