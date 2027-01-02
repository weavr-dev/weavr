//! What Claude Code used, as its records say it. Tried with 2.1.358 on 2027-01-02.

use std::path::{Path, PathBuf};

use serde_json::Value;
use weavr_types::Tokens;

use crate::tokens::{Counts, Lines, Used, number, records_below, time};

/// `<folder>/<conversation>/subagents/` is the deepest place, with room for one more.
const DEEP: usize = 4;

pub(super) const COUNTS: Counts = Counts::Lines(Lines {
    files,
    marks: &["\"usage\""],
    read,
});

fn files(home: &Path, account: Option<&Path>) -> Vec<PathBuf> {
    let claude = account.map_or_else(|| crate::claude_dir(home), Path::to_owned);
    records_below(&claude.join("projects"), DEEP)
}

/// An answer stands in a line for each of its pieces, each time with all its numbers; and again in
/// every conversation that was copied from this one.
fn read(line: &Value, _: &mut Option<String>) -> Option<Used> {
    let (message, usage) = (&line["message"], &line["message"]["usage"]);
    if line["type"] != "assistant" || !usage.is_object() {
        return None;
    }
    let (id, request) = (message["id"].as_str()?, line["requestId"].as_str());
    Some(Used {
        key: format!("{id} {}", request.unwrap_or_default()),
        at_ms: time(&line["timestamp"])?,
        model: message["model"].as_str().unwrap_or_default().to_owned(),
        tokens: Tokens {
            input: number(&usage["input_tokens"]),
            output: number(&usage["output_tokens"]),
            cache_read: number(&usage["cache_read_input_tokens"]),
            cache_written: number(&usage["cache_creation_input_tokens"]),
        },
    })
}
