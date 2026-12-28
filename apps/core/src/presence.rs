//! When a person last used the programs that show terminals on this computer (`notify-1` N-3).
//! A window that merely stands open says nothing about who sits before it.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// So long after its last sign somebody still counts as there: reading takes a moment.
const THERE: Duration = Duration::from_secs(2 * 60);

/// By program; one whose number the system does not tell is `None`. In memory only.
#[derive(Default)]
pub struct Presence(Mutex<HashMap<Option<u32>, Use>>);

#[derive(Debug, Default, Clone, Copy)]
struct Use {
    /// The program's own word that it is being used.
    said: Option<Instant>,
    /// Something was typed into a terminal through it.
    typed: Option<Instant>,
}

impl Use {
    /// A program that gives its word knows better than what is typed tells.
    fn last(self) -> Option<Instant> {
        self.said.or(self.typed)
    }

    fn is_there(self, now: Instant) -> bool {
        let last = self.last();
        last.is_some_and(|last| now.saturating_duration_since(last) < THERE)
    }
}

impl Presence {
    fn lock(&self) -> MutexGuard<'_, HashMap<Option<u32>, Use>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn said(&self, program: Option<u32>, now: Instant) {
        self.lock().entry(program).or_default().said = Some(now);
    }

    pub fn typed(&self, program: Option<u32>, now: Instant) {
        self.lock().entry(program).or_default().typed = Some(now);
    }

    pub fn is_there(&self, program: Option<u32>, now: Instant) -> bool {
        let last = self.lock().get(&program).copied();
        last.is_some_and(|last| last.is_there(now))
    }

    /// Forgets the programs that nobody used lately and that are not among those that `stay`:
    /// they may have ended, and the system gives their numbers out again.
    pub fn forget(&self, now: Instant, stay: impl Fn(Option<u32>) -> bool) {
        self.lock()
            .retain(|program, last| last.is_there(now) || stay(*program));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDITOR: Option<u32> = Some(7);

    #[test]
    fn somebody_is_there_for_two_minutes_after_the_last_sign() {
        let (presence, begin) = (Presence::default(), Instant::now());
        let at = |second| begin + Duration::from_secs(second);
        assert!(!presence.is_there(EDITOR, at(0)));
        presence.typed(EDITOR, at(0));
        assert!(presence.is_there(EDITOR, at(119)));
        assert!(!presence.is_there(EDITOR, at(120)));
        assert!(!presence.is_there(Some(8), at(0)), "another program");
        presence.typed(EDITOR, at(300));
        assert!(presence.is_there(EDITOR, at(419)));
    }

    /// What a program types by itself does not stand against its word.
    #[test]
    fn a_program_that_gives_its_word_is_taken_at_it() {
        let (presence, begin) = (Presence::default(), Instant::now());
        let at = |second| begin + Duration::from_secs(second);
        presence.said(EDITOR, at(0));
        presence.typed(EDITOR, at(100));
        assert!(presence.is_there(EDITOR, at(119)));
        assert!(!presence.is_there(EDITOR, at(121)));
    }

    #[test]
    fn a_program_that_is_gone_is_forgotten_with_its_word() {
        let (presence, begin) = (Presence::default(), Instant::now());
        let at = |second| begin + Duration::from_secs(second);
        presence.said(EDITOR, at(0));
        presence.said(Some(8), at(0));
        presence.forget(at(60), |_| false);
        assert!(presence.is_there(EDITOR, at(60)), "used a moment ago");
        presence.forget(at(200), |program| program == Some(8));
        // The next one with that number has not said anything yet; the other still has.
        presence.typed(EDITOR, at(210));
        presence.typed(Some(8), at(210));
        assert!(presence.is_there(EDITOR, at(211)));
        assert!(!presence.is_there(Some(8), at(211)));
    }
}
