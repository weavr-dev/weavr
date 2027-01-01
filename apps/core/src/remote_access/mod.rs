//! Reaching this computer from its owner's own browser (`remote-1`).

use std::time::Duration;

pub mod access;
pub mod icons;
pub mod messages;
pub mod near;
pub mod noise;
pub mod ops;
pub mod pair;
pub mod questions;
mod shares;
pub mod state;
pub mod store;
pub mod stream;
#[cfg(test)]
pub(crate) mod testing;
pub mod timers;
mod typist;
pub mod view;
pub mod work;

/// Limits that may change without changing the protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemoteLimits {
    /// How long a pairing code works.
    pub code_life: Duration,
    /// How many attempts a pairing code takes.
    pub code_tries: u32,
    /// How long this computer tries to join a stream it was called to.
    pub join_wait: Duration,
    /// How long the browser may take for each step up to its `hello`.
    pub hello_wait: Duration,
    pub ping_every: Duration,
    /// A stream on which nothing came for this long is over.
    pub dead_after: Duration,
    /// After this long, or this many records one way, the browser connects anew.
    pub stream_life: Duration,
    pub max_records: u64,
    pub max_streams: usize,
    pub max_views: usize,
    /// Handshakes this computer answers within a minute.
    pub handshakes_per_minute: usize,
    /// Calls to a stream it follows within a minute.
    pub calls_per_minute: usize,
    /// Request numbers remembered per stream, to refuse one used twice; at the limit the
    /// browser connects anew.
    pub max_requests: usize,
    /// How long a stream that ends may take for what is being sent, and for each of its last
    /// words.
    pub last_words: Duration,
    /// How long the sign still names a teammate who has gone: windows look once a second, and
    /// people less often.
    pub sign_stays: Duration,
}

impl Default for RemoteLimits {
    fn default() -> Self {
        RemoteLimits {
            code_life: Duration::from_secs(5 * 60),
            code_tries: 5,
            join_wait: Duration::from_secs(10),
            hello_wait: Duration::from_secs(10),
            ping_every: Duration::from_secs(15),
            dead_after: Duration::from_secs(40),
            stream_life: Duration::from_secs(12 * 60 * 60),
            max_records: 1 << 24,
            max_streams: weavr_protocol::remote::MAX_STREAMS,
            max_views: weavr_protocol::remote::MAX_VIEWS,
            handshakes_per_minute: 30,
            calls_per_minute: 30,
            max_requests: 100_000,
            last_words: Duration::from_millis(500),
            sign_stays: Duration::from_secs(10),
        }
    }
}
