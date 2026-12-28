//! When the owner's phones hear of an agent (`notify-1` N-2, N-3): once that worked for a while
//! has finished, or once that waits for its owner. Pure: it is handed what a look at the agents
//! found, and the time of it.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use weavr_protocol::NoticeKind;
use weavr_types::Stage;

/// Whoever worked less has not kept anybody waiting.
pub(super) const WORKED: Duration = Duration::from_secs(30);
/// So long it has to stay finished, or wait: a screen that is being redrawn looks like either.
pub(super) const QUIET: Duration = Duration::from_secs(10);

/// One agent, as one look found it.
#[derive(Debug, Clone)]
pub(super) struct Look {
    pub session: String,
    /// The tool's process: another one in the same terminal is another agent.
    pub pid: u32,
    /// `None` while its screen does not tell.
    pub stage: Option<Stage>,
    /// Whether something it started runs in the background; `None` as above.
    pub background: Option<bool>,
    /// Its owner has the terminal in front of them.
    pub in_front: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Works,
    Waits,
    Rests,
}

impl Look {
    /// `None`: it is as it was.
    fn state(&self) -> Option<State> {
        match (self.stage?, self.background) {
            (Stage::Waiting, _) => Some(State::Waits),
            (Stage::Idle, Some(false)) => Some(State::Rests),
            (Stage::Idle, None) => None,
            // Also with work in the background: its turn is over, but it has not finished.
            _ => Some(State::Works),
        }
    }
}

/// The agents since the first look at them. How that one found them is no news: after a start of
/// the service or of a link it is what was so before (N-2).
#[derive(Debug, Default)]
pub(super) struct Agents(HashMap<String, Agent>);

#[derive(Debug)]
struct Agent {
    pid: u32,
    /// How long it worked since it finished last.
    worked: Duration,
    /// The last look, if it worked then.
    working: Option<Instant>,
    /// Since when it waits or rests.
    quiet: Option<(State, Instant)>,
    /// It waited since it worked last: to be told no is not to finish.
    waited: bool,
    /// Its owner was told that it waits, or saw it.
    asked: bool,
    /// Its owner saw that it rests.
    seen: bool,
}

impl Agents {
    /// Takes one look at all of them, and returns what the owner's phones are to hear.
    pub fn see(&mut self, now: Instant, looks: &[Look]) -> Vec<NoticeKind> {
        self.0
            .retain(|id, agent| looks.iter().any(|l| l.session == *id && l.pid == agent.pid));
        let mut news = Vec::new();
        for look in looks {
            match (self.0.get_mut(&look.session), look.state()) {
                (Some(agent), state) => news.extend(agent.next(now, state, look.in_front)),
                (None, Some(state)) => {
                    let first = Agent::first(look.pid, now, state);
                    self.0.insert(look.session.clone(), first);
                }
                (None, None) => {}
            }
        }
        news
    }
}

impl Agent {
    fn first(pid: u32, now: Instant, state: State) -> Agent {
        let waits = state == State::Waits;
        Agent {
            pid,
            worked: Duration::ZERO,
            working: (state == State::Works).then_some(now),
            quiet: (state != State::Works).then_some((state, now)),
            waited: waits,
            asked: waits,
            seen: false,
        }
    }

    fn next(&mut self, now: Instant, state: Option<State>, in_front: bool) -> Option<NoticeKind> {
        if let Some(last) = self.working.take() {
            self.worked += now.saturating_duration_since(last);
        }
        let state = state?;
        if state == State::Works {
            self.working = Some(now);
            // It rested long enough to have finished, though no look came at the end of that.
            if let Some((State::Rests, since)) = self.quiet.take()
                && now.saturating_duration_since(since) >= QUIET
            {
                self.worked = Duration::ZERO;
            }
            (self.waited, self.asked, self.seen) = (false, false, false);
            return None;
        }
        let since = self.quiet.filter(|(was, _)| *was == state);
        let since = since.map_or(now, |(_, since)| since);
        self.quiet = Some((state, since));
        let stayed = now.saturating_duration_since(since) >= QUIET;
        match state {
            State::Waits => {
                self.waited = true;
                self.asked |= in_front;
                let news = stayed && !self.asked;
                self.asked |= news;
                news.then_some(NoticeKind::AgentWaiting)
            }
            State::Rests => {
                self.seen |= in_front;
                if !stayed {
                    return None;
                }
                // It ends here: what comes after is another piece of work, or another question.
                let worked = std::mem::take(&mut self.worked);
                let news = worked >= WORKED && !self.waited && !self.seen;
                (self.waited, self.asked) = (false, false);
                news.then_some(NoticeKind::AgentDone)
            }
            State::Works => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use NoticeKind::{AgentDone, AgentWaiting};

    fn look(stage: Stage) -> Look {
        Look {
            session: "ses_1".into(),
            pid: 7,
            stage: Some(stage),
            background: Some(false),
            in_front: false,
        }
    }

    fn in_front(stage: Stage) -> Look {
        Look {
            in_front: true,
            ..look(stage)
        }
    }

    /// What was told at which second. Each step holds from its second on; there is a look every
    /// second, up to `end`.
    fn told(steps: &[(u64, Look)], end: u64) -> Vec<(u64, NoticeKind)> {
        let (mut agents, begin) = (Agents::default(), Instant::now());
        let mut told = Vec::new();
        for second in 0..=end {
            let holds = steps.iter().rev().find(|(from, _)| *from <= second);
            let looks: Vec<Look> = holds.map(|(_, look)| look.clone()).into_iter().collect();
            let news = agents.see(begin + Duration::from_secs(second), &looks);
            told.extend(news.into_iter().map(|kind| (second, kind)));
        }
        told
    }

    /// Rests from the start, works for `secs`, and rests again.
    fn work_of(secs: u64) -> Vec<(u64, Look)> {
        let rest = || look(Stage::Idle);
        vec![(0, rest()), (5, look(Stage::Working)), (5 + secs, rest())]
    }

    #[test]
    fn ac_2_one_that_worked_thirty_seconds_and_stayed_finished_is_told_once() {
        assert_eq!(told(&work_of(29), 200), []);
        assert_eq!(told(&work_of(30), 44), [], "finished for nine seconds");
        assert_eq!(told(&work_of(30), 200), [(45, AgentDone)]);
        assert_eq!(told(&work_of(31), 200), [(46, AgentDone)]);
    }

    #[test]
    fn ac_2_one_that_waits_for_ten_seconds_is_told_once() {
        let waits = |until| {
            [
                (0, look(Stage::Tool)),
                (3, look(Stage::Waiting)),
                (until, look(Stage::Tool)),
            ]
        };
        assert_eq!(told(&waits(12), 12), [], "nine seconds");
        assert_eq!(told(&waits(13), 25), [], "answered in time");
        assert_eq!(told(&waits(14), 25), [(13, AgentWaiting)]);
        assert_eq!(told(&waits(500), 400), [(13, AgentWaiting)]);
        // A question after more work is another one.
        let again = [
            (0, look(Stage::Tool)),
            (3, look(Stage::Waiting)),
            (20, look(Stage::Tool)),
            (22, look(Stage::Waiting)),
        ];
        let twice = [(13, AgentWaiting), (32, AgentWaiting)];
        assert_eq!(told(&again, 100), twice);
    }

    #[test]
    fn ac_2_background_work_counts_as_working() {
        let left = Look {
            background: Some(true),
            ..look(Stage::Idle)
        };
        let steps = [
            (0, look(Stage::Working)),
            (10, left.clone()),
            (60, look(Stage::Idle)),
        ];
        assert_eq!(told(&steps, 59), [], "it still runs");
        assert_eq!(told(&steps, 200), [(70, AgentDone)]);
        let steps = [(0, left), (30, look(Stage::Idle))];
        assert_eq!(told(&steps, 200), [(40, AgentDone)]);
    }

    #[test]
    fn ac_2_nothing_is_told_of_a_terminal_in_front_of_its_owner() {
        let watched = [(0, look(Stage::Working)), (60, in_front(Stage::Idle))];
        assert_eq!(told(&watched, 200), []);
        let watched = [(0, look(Stage::Working)), (60, in_front(Stage::Waiting))];
        assert_eq!(told(&watched, 200), []);
        // Who saw it and went away need not be told either; nor who came before it was told.
        for stage in [Stage::Idle, Stage::Waiting] {
            let left = [
                (0, look(Stage::Working)),
                (60, in_front(stage)),
                (63, look(stage)),
            ];
            assert_eq!(told(&left, 200), [], "{stage:?}");
            let came = [
                (0, look(Stage::Working)),
                (60, look(stage)),
                (69, in_front(stage)),
                (75, look(stage)),
            ];
            assert_eq!(told(&came, 200), [], "{stage:?}");
        }
        // Who only saw it work is told how it ended.
        let went = [
            (0, in_front(Stage::Working)),
            (50, look(Stage::Working)),
            (60, look(Stage::Idle)),
        ];
        assert_eq!(told(&went, 200), [(70, AgentDone)]);
    }

    /// The service, the link or the wish of a phone is new: what was so already is no news.
    #[test]
    fn how_the_first_look_finds_an_agent_is_no_news() {
        assert_eq!(told(&[(0, look(Stage::Idle))], 200), []);
        assert_eq!(told(&[(0, look(Stage::Waiting))], 200), []);
        // Of work that had begun before, only what was seen counts.
        let begun = |secs| [(0, look(Stage::Working)), (secs, look(Stage::Idle))];
        assert_eq!(told(&begun(29), 200), []);
        assert_eq!(told(&begun(30), 200), [(40, AgentDone)]);
    }

    #[test]
    fn a_moment_of_rest_does_not_end_the_work_and_a_wait_is_no_work() {
        let blinks = [
            (0, look(Stage::Working)),
            (20, look(Stage::Idle)),
            (29, look(Stage::Working)),
            (39, look(Stage::Idle)),
        ];
        assert_eq!(told(&blinks, 200), [(49, AgentDone)]);
        // Two short pieces of work are not a long one.
        let two = [
            (0, look(Stage::Working)),
            (20, look(Stage::Idle)),
            (30, look(Stage::Working)),
            (50, look(Stage::Idle)),
        ];
        assert_eq!(told(&two, 200), []);
        let waited = [
            (0, look(Stage::Working)),
            (10, look(Stage::Waiting)),
            (15, look(Stage::Working)),
            (25, look(Stage::Idle)),
        ];
        assert_eq!(told(&waited, 200), [], "twenty seconds of work");
        // Redrawn while it waits: still the same question.
        let redrawn = [
            (0, look(Stage::Working)),
            (10, look(Stage::Waiting)),
            (30, look(Stage::Idle)),
            (32, look(Stage::Waiting)),
        ];
        assert_eq!(told(&redrawn, 200), [(20, AgentWaiting)]);
    }

    #[test]
    fn to_be_told_no_is_not_to_finish_but_to_go_on_and_end_is() {
        let refused = [
            (0, look(Stage::Working)),
            (60, look(Stage::Waiting)),
            (65, look(Stage::Idle)),
        ];
        assert_eq!(told(&refused, 200), []);
        let allowed = [
            (0, look(Stage::Working)),
            (60, look(Stage::Waiting)),
            (65, look(Stage::Working)),
            (66, look(Stage::Idle)),
        ];
        assert_eq!(told(&allowed, 200), [(76, AgentDone)]);
        // It rested and asks, and nobody saw it work in between.
        let asks = [
            (0, look(Stage::Working)),
            (60, look(Stage::Idle)),
            (80, look(Stage::Waiting)),
        ];
        assert_eq!(told(&asks, 200), [(70, AgentDone), (90, AgentWaiting)]);
    }

    /// As while a menu covers the screen.
    #[test]
    fn what_a_screen_does_not_tell_is_neither_work_nor_an_end() {
        let covered = Look {
            stage: None,
            background: None,
            ..look(Stage::Idle)
        };
        let half = Look {
            background: None,
            ..look(Stage::Idle)
        };
        for untold in [covered, half] {
            let steps = [(0, look(Stage::Working)), (60, untold.clone())];
            assert_eq!(told(&steps, 200), []);
            let steps = [
                (0, look(Stage::Working)),
                (10, untold.clone()),
                (60, look(Stage::Idle)),
            ];
            assert_eq!(told(&steps, 200), [], "nobody knows that it worked");
            let steps = [
                (0, look(Stage::Working)),
                (40, look(Stage::Idle)),
                (45, untold.clone()),
                (55, look(Stage::Idle)),
            ];
            assert_eq!(told(&steps, 200), [(55, AgentDone)]);
            let steps = [(0, untold), (40, look(Stage::Idle))];
            assert_eq!(told(&steps, 200), []);
        }
    }

    #[test]
    fn each_agent_counts_for_itself() {
        let begin = Instant::now();
        let at = |second| begin + Duration::from_secs(second);
        let of = |session: &str, pid, stage| Look {
            session: session.into(),
            pid,
            ..look(stage)
        };
        let mut agents = Agents::default();
        let both = |one, two| [of("ses_1", 7, one), of("ses_2", 8, two)];
        let none: [NoticeKind; 0] = [];
        let busy = Stage::Working;
        assert_eq!(agents.see(at(0), &both(busy, busy)), none);
        assert_eq!(agents.see(at(40), &both(Stage::Idle, busy)), none);
        assert_eq!(agents.see(at(50), &both(Stage::Idle, busy)), [AgentDone]);
        // Another tool was started in the same terminal, and one is gone.
        assert_eq!(agents.see(at(60), &[of("ses_2", 9, Stage::Idle)]), none);
        assert_eq!(agents.see(at(90), &both(Stage::Idle, Stage::Idle)), none);
        assert_eq!(agents.see(at(120), &both(Stage::Idle, Stage::Idle)), none);
    }
}
