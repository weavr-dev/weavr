//! `codex app-server` tells the limits of whoever is logged in there, without a turn of the model.
//! Tried with version 0.180.0 on 2026-12-31.

use serde_json::Value;
use weavr_types::UsageLimit;

use crate::template::plain_name;
use crate::usage::{Reply, Usage, percent};

pub(super) const USAGE: Usage = Usage {
    args: &["app-server"],
    since: None,
    first: r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"weavr","version":"1"}}}"#,
    read,
};

/// The end of the greeting, and the question.
const ASKED: &str = concat!(
    r#"{"jsonrpc":"2.0","method":"initialized"}"#,
    "\n",
    r#"{"jsonrpc":"2.0","id":2,"method":"account/rateLimits/read"}"#
);

fn read(line: &Value) -> Reply {
    // What it tells by itself has no id.
    let id = line.get("id").and_then(Value::as_u64);
    match (id, line.get("result")) {
        (Some(1 | 2), None) if line.get("error").is_some() => Reply::Refused,
        (Some(1), Some(_)) => Reply::Say(ASKED),
        (Some(2), Some(result)) => Reply::Limits(limits(result)),
        _ => Reply::Nothing,
    }
}

fn limits(result: &Value) -> Option<Vec<UsageLimit>> {
    let own = result.get("rateLimits")?;
    let mut all = windows(own, None);
    let id = own.get("limitId").and_then(Value::as_str);
    let others = result
        .get("rateLimitsByLimitId")
        .and_then(Value::as_object)
        .into_iter()
        .flatten();
    for (key, other) in others.filter(|(key, _)| id.is_none_or(|id| *key != id)) {
        let name = other.get("limitName").and_then(Value::as_str);
        all.extend(windows(other, plain_name(name.unwrap_or(key))));
    }
    (!all.is_empty()).then_some(all)
}

fn windows(limits: &Value, about: Option<String>) -> Vec<UsageLimit> {
    let of = |name: &str| {
        let window = limits.get(name)?;
        let mins = window.get("windowDurationMins").and_then(Value::as_u64);
        let renews = window.get("resetsAt").and_then(Value::as_i64);
        Some(UsageLimit {
            window_mins: mins.and_then(|mins| u32::try_from(mins).ok()),
            about: about.clone(),
            used_percent: percent(window.get("usedPercent")?.as_f64()?),
            renews_at_ms: renews.and_then(|secs| secs.checked_mul(1000)),
        })
    };
    ["primary", "secondary"]
        .into_iter()
        .filter_map(of)
        .collect()
}
