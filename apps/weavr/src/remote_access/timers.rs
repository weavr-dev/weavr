//! When a stream says that it is alive, counts as dead, or is renewed (`remote-1` §3.3). Is
//! told the time; keeps no clock.

use tokio::time::Instant;

use super::RemoteLimits;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    Ping,
    Dead,
    Renew,
}

#[derive(Debug)]
pub struct Timers {
    limits: RemoteLimits,
    opened: Instant,
    heard: Instant,
    pinged: Instant,
}

impl Timers {
    pub fn new(limits: RemoteLimits, now: Instant) -> Self {
        Timers {
            limits,
            opened: now,
            heard: now,
            pinged: now,
        }
    }

    /// A record of the browser opened.
    pub fn heard(&mut self, now: Instant) {
        self.heard = now;
    }

    /// What is to be done now, the most serious first.
    pub fn due(&mut self, now: Instant) -> Option<Due> {
        if now >= self.heard + self.limits.dead_after {
            return Some(Due::Dead);
        }
        if now >= self.opened + self.limits.stream_life {
            return Some(Due::Renew);
        }
        if now >= self.pinged + self.limits.ping_every {
            self.pinged = now;
            return Some(Due::Ping);
        }
        None
    }

    /// When to ask next.
    pub fn next(&self) -> Instant {
        (self.heard + self.limits.dead_after)
            .min(self.opened + self.limits.stream_life)
            .min(self.pinged + self.limits.ping_every)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use std::time::Duration;

    use super::*;

    const SECOND: Duration = Duration::from_secs(1);
    const MOMENT: Duration = Duration::from_millis(1);

    #[test]
    fn ac_21_a_stream_pings_dies_and_renews_exactly_at_its_limits() {
        let start = Instant::now();
        let fresh = || Timers::new(RemoteLimits::default(), start);

        let mut t = fresh();
        assert_eq!(t.next(), start + 15 * SECOND);
        assert_eq!(t.due(start + 15 * SECOND - MOMENT), None);
        assert_eq!(t.due(start + 15 * SECOND), Some(Due::Ping));
        assert_eq!(t.due(start + 15 * SECOND), None, "once each time");
        assert_eq!(t.next(), start + 30 * SECOND);
        assert_eq!(t.due(start + 30 * SECOND), Some(Due::Ping));
        assert_eq!(t.next(), start + 40 * SECOND, "nothing came yet");
        assert_eq!(t.due(start + 40 * SECOND - MOMENT), None);
        assert_eq!(t.due(start + 40 * SECOND), Some(Due::Dead));

        let mut t = fresh();
        t.heard(start + 30 * SECOND);
        t.due(start + 60 * SECOND);
        assert_ne!(t.due(start + 70 * SECOND - MOMENT), Some(Due::Dead));
        assert_eq!(t.due(start + 70 * SECOND), Some(Due::Dead));

        let life = 12 * 60 * 60 * SECOND;
        let mut t = fresh();
        t.heard(start + life - SECOND);
        t.due(start + life - SECOND);
        assert_eq!(t.next(), start + life);
        assert_eq!(t.due(start + life - MOMENT), None);
        assert_eq!(t.due(start + life), Some(Due::Renew));
    }
}
