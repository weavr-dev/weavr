//! The last day of messages that are not locked (`conversation-10` 3.5). It stands in the program,
//! so nobody can prolong it by holding releases back, and once it is over it stays over.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use weavr_client::now_ms;
use weavr_types::ms_of_iso8601;

use crate::paths::StatePaths;

/// The last day, as `Some("2027-01-31")`: the planned day of the first release that locks messages
/// and fourteen days. Afterwards it only stays or comes earlier. `ci/release.py` reads this line and
/// compares it with the release before.
const LAST_DAY: Option<&str> = Some("2027-01-13");

// AC-21: a program that locks messages and names no day is not built. One that is built to be tried
// takes another day from `WEAVR_LAST_DAY`; without any nothing goes unlocked in it.
#[cfg(not(debug_assertions))]
const _: () = assert!(
    LAST_DAY.is_some(),
    "a release that locks messages has to say until which day it takes what is not locked"
);

const DAY_MS: i64 = 24 * 3600 * 1000;

/// Whether it is over, by the latest of the clocks that were seen.
pub(crate) struct LastDay {
    /// The first moment after it.
    ends_ms: i64,
    /// Is there once it is over.
    file: PathBuf,
    over: AtomicBool,
    written: AtomicBool,
}

impl LastDay {
    /// With the day of this program, and the day it was built as the first clock.
    pub(crate) fn of_this_program(paths: &StatePaths) -> LastDay {
        let last = LastDay::new(paths, day().as_deref());
        let built = weavr_client::built_at().and_then(|secs| i64::try_from(secs).ok());
        last.saw(built.map_or(0, |secs| secs.saturating_mul(1000)));
        last
    }

    /// Without a day, or with one that is none, it is over.
    pub(crate) fn new(paths: &StatePaths, day: Option<&str>) -> LastDay {
        let begins = day.and_then(|day| ms_of_iso8601(&format!("{day}T00:00:00Z")));
        let file = paths.root.join("only-locked.json");
        // Also a file that cannot be looked at counts.
        let over = begins.is_none() || file.try_exists().unwrap_or(true);
        LastDay {
            ends_ms: begins.map_or(i64::MIN, |at| at.saturating_add(DAY_MS)),
            file,
            over: AtomicBool::new(over),
            // One without a day says nothing to the next program.
            written: AtomicBool::new(over),
        }
    }

    pub(crate) fn is_over(&self) -> bool {
        self.saw(now_ms());
        self.over.load(Ordering::Relaxed)
    }

    /// A clock says that it is `at_ms`: this computer's, the server's, that of the build, or the one
    /// of whoever locked a message.
    pub(crate) fn saw(&self, at_ms: i64) {
        if at_ms >= self.ends_ms {
            self.over.store(true, Ordering::Relaxed);
        }
        if self.over.load(Ordering::Relaxed) && !self.written.load(Ordering::Relaxed) {
            let written = crate::ipc::transport::write_private_file(&self.file, b"{}");
            // What did not work is tried at the next look.
            self.written.store(written.is_ok(), Ordering::Relaxed);
        }
    }
}

/// Tests have one that is far away, so that none of them ends with the day of the program.
fn day() -> Option<String> {
    if cfg!(test) {
        return Some("2999-12-31".into());
    }
    #[cfg(debug_assertions)]
    if let Ok(day) = std::env::var("WEAVR_LAST_DAY") {
        return Some(day);
    }
    LAST_DAY.map(str::to_owned)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    const FAR: &str = "2999-12-31";

    /// AC-20: the day itself is the last one.
    #[test]
    fn ac_20_the_last_day_ends_with_the_day_by_each_clock_alone_and_stays_over() {
        let dir = tempfile::tempdir().unwrap();
        let paths = StatePaths::at(dir.path());
        let at = |text: &str| ms_of_iso8601(text).unwrap();
        let day = LastDay::new(&paths, Some(FAR));
        day.saw(at("2999-12-31T23:59:59Z"));
        assert!(!day.is_over());
        day.saw(at("3000-01-01T00:00:00Z"));
        assert!(day.is_over());
        // Whatever a clock says afterwards, also in the next service.
        day.saw(0);
        assert!(day.is_over() && LastDay::new(&paths, Some(FAR)).is_over());

        // The clock of the computer; and a program that has no day.
        for day in [Some("2026-01-01"), None, Some("soon")] {
            let dir = tempfile::tempdir().unwrap();
            assert!(
                LastDay::new(&StatePaths::at(dir.path()), day).is_over(),
                "{day:?}"
            );
        }
        let today = weavr_types::iso8601_utc(now_ms());
        let dir = tempfile::tempdir().unwrap();
        let day = LastDay::new(&StatePaths::at(dir.path()), today.get(..10));
        assert!(!day.is_over(), "today is still part of it");
    }

    /// A day that could not be written down as over is over all the same, and is written later.
    #[test]
    fn ac_20_an_end_that_cannot_be_written_down_counts_until_it_can() {
        let dir = tempfile::tempdir().unwrap();
        let paths = StatePaths::at(&dir.path().join("not there yet"));
        let day = LastDay::new(&paths, Some(FAR));
        day.saw(i64::MAX);
        assert!(day.is_over() && !day.file.exists());
        std::fs::create_dir(&paths.root).unwrap();
        assert!(day.is_over() && day.file.exists());
    }
}
