//! What Codex used, as its records say it. Tried with 0.180.0 on 2027-01-02.

use serde_json::Value;
use weavr_types::Tokens;

use crate::tokens::{Counts, Lines, Used, number, time};

pub(super) const COUNTS: Counts = Counts::Lines(Lines {
    files: |home, _| super::files(home),
    marks: &["token_count", "turn_context"],
    read,
});

/// The same numbers are told again when something else changed. All that the conversation used so
/// far tells its answers apart, also in a copy of it.
fn read(line: &Value, model: &mut Option<String>) -> Option<Used> {
    let payload = &line["payload"];
    if line["type"] == "turn_context" {
        *model = payload["model"].as_str().map(str::to_owned);
        return None;
    }
    let info = &payload["info"];
    if payload["type"] != "token_count" || !info.is_object() {
        return None;
    }
    let (all, last) = (&info["total_token_usage"], &info["last_token_usage"]);
    let key = ["input_tokens", "cached_input_tokens", "output_tokens"];
    let key = key.map(|name| number(&all[name]).to_string()).join(" ");
    let (read, written) = (
        number(&last["cached_input_tokens"]),
        number(&last["cache_write_input_tokens"]),
    );
    Some(Used {
        key: format!("{key} {}", number(&last["total_tokens"])),
        at_ms: time(&line["timestamp"])?,
        model: model.clone().unwrap_or_default(),
        tokens: Tokens {
            input: number(&last["input_tokens"]).saturating_sub(read.saturating_add(written)),
            output: number(&last["output_tokens"]),
            cache_read: read,
            cache_written: written,
        },
    })
}
