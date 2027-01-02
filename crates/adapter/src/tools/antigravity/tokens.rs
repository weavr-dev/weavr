//! What Antigravity used, as its records say it. Tried with 1.6.7 on 2027-01-02.

use serde_json::Value;
use weavr_types::Tokens;

use crate::tokens::{Counts, Lines, Used, number, time};

pub(super) const COUNTS: Counts = Counts::Lines(Lines {
    files: |home, _| super::files(home),
    marks: &["output_tokens"],
    read,
});

fn read(line: &Value, _: &mut Option<String>) -> Option<Used> {
    Some(Used {
        key: line["response_id"].as_str()?.to_owned(),
        at_ms: time(&line["created_at"])?,
        model: line["model"].as_str().unwrap_or_default().to_owned(),
        tokens: Tokens {
            input: number(&line["input_tokens"]),
            output: number(&line["output_tokens"]),
            cache_read: number(&line["cache_read_tokens"]),
            cache_written: 0,
        },
    })
}
