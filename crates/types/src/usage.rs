//! How much of an account's limits is used, as the tool's own program says it (`adapter-16`).

use serde::{Deserialize, Serialize};

/// One limit of an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageLimit {
    /// How long it counts before it begins anew, where the tool says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_mins: Option<u32>,
    /// What it is for, in the tool's own words, where one of the same length is there too or the
    /// length is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    /// From 0 to 100.
    pub used_percent: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub renews_at_ms: Option<i64>,
}

/// How many tokens were used (`adapter-21`). What was read from and written to the cache stands
/// apart: it is mostly the same text again (T-4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tokens {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_written: u64,
}

impl Tokens {
    pub fn is_none(&self) -> bool {
        *self == Tokens::default()
    }

    /// Each number with that of `other`.
    fn with(self, other: Tokens, both: fn(u64, u64) -> u64) -> Tokens {
        Tokens {
            input: both(self.input, other.input),
            output: both(self.output, other.output),
            cache_read: both(self.cache_read, other.cache_read),
            cache_written: both(self.cache_written, other.cache_written),
        }
    }

    #[must_use]
    pub fn plus(self, other: Tokens) -> Tokens {
        self.with(other, u64::saturating_add)
    }

    /// What came since `before`.
    #[must_use]
    pub fn since(self, before: Tokens) -> Tokens {
        self.with(before, u64::saturating_sub)
    }
}
