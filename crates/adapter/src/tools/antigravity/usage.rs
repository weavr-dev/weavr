//! `agy usage` tells what is left of each limit, without a turn of the model. Tried on 2026-12-31.

use serde_json::Value;
use weavr_types::{UsageLimit, ms_of_iso8601};

use crate::template::plain_name;
use crate::usage::{Reply, Usage, percent};

pub(super) const USAGE: Usage = Usage {
    args: &["usage", "--output-format", "json"],
    since: Some([1, 5, 22]),
    first: "",
    read,
};

fn read(line: &Value) -> Reply {
    match line.get("status").and_then(Value::as_str) {
        None => Reply::Nothing,
        Some("SUCCESS") => Reply::Limits(limits(line)),
        Some(_) => Reply::Refused,
    }
}

fn limits(answer: &Value) -> Option<Vec<UsageLimit>> {
    let groups = answer.pointer("/command/data/groups")?.as_array()?;
    let mut all = Vec::new();
    for group in groups {
        let name = |of: &Value| of.get("name").and_then(Value::as_str).and_then(plain_name);
        let group_name = name(group).filter(|_| groups.len() > 1);
        let buckets = group.get("buckets").and_then(Value::as_array);
        let mut own: Vec<UsageLimit> = buckets
            .into_iter()
            .flatten()
            .filter_map(|bucket| {
                let left = bucket.get("remaining_fraction")?.as_f64()?;
                let window_mins = bucket.get("window").and_then(Value::as_str).and_then(mins);
                let own_name = name(bucket).filter(|_| window_mins.is_none());
                let words: Vec<String> = group_name.iter().cloned().chain(own_name).collect();
                let renews = bucket.get("reset_time").and_then(Value::as_str);
                Some(UsageLimit {
                    window_mins,
                    about: (!words.is_empty()).then(|| words.join(": ")),
                    used_percent: percent((1. - left) * 100.),
                    renews_at_ms: renews.and_then(ms_of_iso8601),
                })
            })
            .collect();
        own.sort_by_key(|limit| limit.window_mins.unwrap_or(u32::MAX));
        all.extend(own);
    }
    (!all.is_empty()).then_some(all)
}

/// `5h`, `weekly`.
fn mins(window: &str) -> Option<u32> {
    match window {
        "weekly" => Some(7 * 24 * 60),
        "daily" => Some(24 * 60),
        hours => hours
            .strip_suffix('h')?
            .parse::<u32>()
            .ok()?
            .checked_mul(60),
    }
}
