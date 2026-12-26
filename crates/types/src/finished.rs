//! Helpers that finished leave the list by themselves: some time after they ended without an
//! error, unless a person keeps them or a helper of their own is still in the list. Every
//! surface with a list follows this one rule (`session-10`, H-9).

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// So long one stays after its end, for a person to see that it is done.
pub const HELPER_STAYS: Duration = Duration::from_secs(30);

/// A session whose program ended, at one look at it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Finished {
    pub id: String,
    /// The session from inside which it was started.
    pub starter: Option<String>,
    /// With what code its program ended, if that is known.
    pub code: Option<i32>,
    /// It ended with the service, not by itself.
    pub left: bool,
    /// When it ended, as the service wrote it down; `None`: it does not say.
    pub ended_ms: Option<i64>,
    /// A person looks at it, or has pinned it.
    pub kept: bool,
}

impl Finished {
    /// Whether it leaves at all. `starters` are those of everything that is in the list, whether
    /// that runs or has ended.
    pub fn may_leave<'a>(&self, starters: impl IntoIterator<Item = &'a str>) -> bool {
        let without_error = self.code == Some(0) && !self.left;
        let mut starters = starters.into_iter();
        self.starter.is_some() && without_error && !starters.any(|starter| starter == self.id)
    }
}

/// When the time of each is over; `None` while a person keeps it.
#[derive(Debug, Default)]
pub struct Leaving(HashMap<String, Option<Instant>>);

impl Leaving {
    /// Takes how things are at `now`, which nobody can set. `clock_ms` is the clock by which the
    /// service writes its times. It can be set, so it is read once for each: what it says later
    /// changes nothing.
    pub fn see(&mut self, now: Instant, clock_ms: i64, all: &[Finished]) {
        self.0.retain(|id, _| all.iter().any(|one| one.id == *id));
        for one in all {
            let at = match self.0.get(&one.id) {
                _ if one.kept => None,
                Some(Some(at)) => Some(*at),
                // Nobody keeps it any more.
                Some(None) => Some(now + HELPER_STAYS),
                None => Some(now + HELPER_STAYS.saturating_sub(since(one.ended_ms, clock_ms))),
            };
            self.0.insert(one.id.clone(), at);
        }
    }

    pub fn at(&self, id: &str) -> Option<Instant> {
        *self.0.get(id)?
    }
}

/// How long ago it ended: nothing where that is not known, or lies ahead.
fn since(ended_ms: Option<i64>, clock_ms: i64) -> Duration {
    let passed = ended_ms.map_or(0, |ended| clock_ms.saturating_sub(ended));
    Duration::from_millis(u64::try_from(passed).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    /// "lead" runs and started it; its program ended without an error.
    fn helper(id: &str) -> Finished {
        Finished {
            id: id.into(),
            starter: Some("lead".into()),
            code: Some(0),
            ..Finished::default()
        }
    }

    #[test]
    fn only_a_helper_that_ended_without_an_error_leaves() {
        // Itself is in the list too.
        let may = |one: &Finished| one.may_leave(["lead"]);
        assert!(may(&helper("a")));
        let by_hand = Finished {
            starter: None,
            ..helper("a")
        };
        assert!(!may(&by_hand), "a person started it");
        for code in [Some(3), Some(-1), None] {
            let failed = Finished {
                code,
                ..helper("a")
            };
            assert!(!may(&failed), "{code:?}: it failed, or nobody knows");
        }
        let left = Finished {
            left: true,
            ..helper("a")
        };
        assert!(!may(&left), "it stopped with the service");
    }

    #[test]
    fn one_with_a_helper_of_its_own_in_the_list_stays() {
        assert!(!helper("a").may_leave(["lead", "a"]));
        assert!(helper("a").may_leave(["lead", "b"]), "those of others");
        assert!(helper("a").may_leave([]));
    }

    #[test]
    fn it_leaves_after_its_time_and_not_before() {
        let (mut leaving, begin) = (Leaving::default(), Instant::now());
        leaving.see(begin, 0, &[helper("a")]);
        assert_eq!(leaving.at("a"), Some(begin + HELPER_STAYS));
        // Seen again and again, its time does not begin anew.
        leaving.see(begin + 20 * SECOND, 20_000, &[helper("a")]);
        assert_eq!(leaving.at("a"), Some(begin + HELPER_STAYS));
        // Of one that is gone nothing is remembered.
        leaving.see(begin + 25 * SECOND, 25_000, &[]);
        assert_eq!(leaving.at("a"), None);
    }

    /// The interface was opened later, or did not look for a while.
    #[test]
    fn the_time_runs_from_the_end_that_the_service_wrote_down() {
        let (mut leaving, now) = (Leaving::default(), Instant::now());
        let ended = |id: &str, ended_ms| Finished {
            ended_ms: Some(ended_ms),
            ..helper(id)
        };
        let all = [ended("new", 90_000), ended("old", 1_000)];
        leaving.see(now, 100_000, &all);
        assert_eq!(leaving.at("new"), Some(now + HELPER_STAYS - 10 * SECOND));
        assert_eq!(leaving.at("old"), Some(now), "at once");
    }

    #[test]
    fn a_clock_that_jumps_does_no_harm() {
        let (mut leaving, begin) = (Leaving::default(), Instant::now());
        let all = [Finished {
            ended_ms: Some(100_000),
            ..helper("a")
        }];
        leaving.see(begin, 100_000, &all);
        for clock in [9_000_000_000, 0] {
            leaving.see(begin + SECOND, clock, &all);
            let at = Some(begin + HELPER_STAYS);
            assert_eq!(leaving.at("a"), at, "it was read once");
        }
        // Set back since the end: no longer than its time, whatever the clock says.
        let mut leaving = Leaving::default();
        leaving.see(begin, i64::MIN, &all);
        assert_eq!(leaving.at("a"), Some(begin + HELPER_STAYS));
    }

    #[test]
    fn while_a_person_keeps_it_no_time_runs() {
        let (mut leaving, begin) = (Leaving::default(), Instant::now());
        let kept = |kept| {
            [Finished {
                kept,
                ended_ms: Some(0),
                ..helper("a")
            }]
        };
        leaving.see(begin, 0, &kept(false));
        leaving.see(begin + 29 * SECOND, 29_000, &kept(true));
        assert_eq!(leaving.at("a"), None);
        leaving.see(begin + 500 * SECOND, 500_000, &kept(true));
        assert_eq!(leaving.at("a"), None);
        let left = begin + 501 * SECOND;
        leaving.see(left, 501_000, &kept(false));
        let all_of_it = Some(left + HELPER_STAYS);
        assert_eq!(leaving.at("a"), all_of_it, "from then on");
        // Also where it was kept when it was seen first.
        let mut leaving = Leaving::default();
        leaving.see(begin, 900_000, &kept(true));
        leaving.see(left, 900_000, &kept(false));
        assert_eq!(leaving.at("a"), all_of_it);
    }
}
