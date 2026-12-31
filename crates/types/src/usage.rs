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
