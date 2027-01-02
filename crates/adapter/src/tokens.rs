//! What the agents used, from the records that the tools keep themselves (`adapter-21`). Only the
//! time, the model and the numbers are taken from a line; nothing else leaves it (T-3).

use std::path::{Path, PathBuf};

use serde_json::Value;
use weavr_types::{Provider, Tokens, ms_of_iso8601};

/// What one answer used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Used {
    /// The same for the same answer, wherever it stands.
    pub key: String,
    /// In milliseconds since 1970.
    pub at_ms: i64,
    /// Empty where the record does not name it.
    pub model: String,
    pub tokens: Tokens,
}

/// Where the numbers of a tool are.
#[derive(Clone, Copy)]
pub enum Counts {
    Lines(Lines),
    /// Of each conversation all that it used so far; `None` when it cannot be read now.
    Totals(fn(&Path) -> Option<Vec<Used>>),
}

/// Files with one JSON value on each line.
#[derive(Clone, Copy)]
pub struct Lines {
    /// All of them, for the home folder of the person and, if it is another one, the folder of the
    /// account.
    pub files: fn(&Path, Option<&Path>) -> Vec<PathBuf>,
    /// A line without any of these words is not looked into.
    pub marks: &'static [&'static str],
    /// What a line says, and the model that holds from it on where the tool names it apart.
    pub read: fn(&Value, &mut Option<String>) -> Option<Used>,
}

/// `None` for a tool whose records have no numbers that Weavr knows (T-9).
pub fn counts(tool: Provider) -> Option<Counts> {
    crate::tools::of(tool).counts()
}

pub(crate) fn number(value: &Value) -> u64 {
    value.as_u64().unwrap_or_default()
}

pub(crate) fn time(value: &Value) -> Option<i64> {
    ms_of_iso8601(value.as_str()?)
}

/// The records in `folder` and below it. No link is followed: it could lead anywhere, or back.
pub(crate) fn records_below(folder: &Path, deep: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    for entry in entries {
        let (path, Ok(kind)) = (entry.path(), entry.file_type()) else {
            continue;
        };
        if kind.is_dir() && deep > 0 {
            found.extend(records_below(&path, deep - 1));
        } else if kind.is_file() && path.extension().is_some_and(|e| e == "jsonl") {
            found.push(path);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use serde_json::json;

    use super::*;

    const AT: &str = "2027-01-02T10:00:00.123Z";

    fn read(tool: Provider, lines: &[Value]) -> Vec<Used> {
        let Some(Counts::Lines(of)) = counts(tool) else {
            panic!("lines");
        };
        let mut model = None;
        let marked = |line: &&Value| {
            let text = line.to_string();
            of.marks.iter().any(|mark| text.contains(mark))
        };
        let lines = lines.iter().filter(marked);
        lines.filter_map(|l| (of.read)(l, &mut model)).collect()
    }

    fn tokens(input: u64, output: u64, cache_read: u64, cache_written: u64) -> Tokens {
        Tokens {
            input,
            output,
            cache_read,
            cache_written,
        }
    }

    /// AC-1, T-5: as Claude Code 2.1.358 writes them, shortened.
    #[test]
    fn an_answer_of_claude_code_in_three_lines_has_one_key() {
        let line = |id: &str, kind: &str| {
            let usage = json!({"input_tokens": 3, "output_tokens": 40,
                "cache_read_input_tokens": 9000, "cache_creation_input_tokens": 120});
            json!({"type": kind, "timestamp": AT, "requestId": "r1",
                "message": {"id": id, "model": "opus", "usage": usage, "content": "gizli"}})
        };
        let all = [
            line("m1", "assistant"),
            line("m1", "assistant"),
            line("m2", "assistant"),
            line("m3", "user"),
            json!({"type": "assistant", "message": {"usage": "ş"}}),
        ];
        let used = read(Provider::ClaudeCode, &all);
        assert_eq!(used.len(), 3);
        assert_eq!(used[0], used[1]);
        assert_ne!(used[0].key, used[2].key);
        assert_eq!(used[0].tokens, tokens(3, 40, 9000, 120));
        assert_eq!(
            (used[0].model.as_str(), used[0].at_ms),
            ("opus", ms_of_iso8601(AT).unwrap())
        );
    }

    /// As Codex 0.180.0 writes them: what was cached is a part of the input.
    #[test]
    fn codex_says_the_model_before_the_numbers() {
        let count = |all: u64, last: u64| {
            let of = |n: u64| {
                json!({"input_tokens": n, "cached_input_tokens": n / 2,
                "cache_write_input_tokens": 0, "output_tokens": 7, "total_tokens": n + 7})
            };
            let info = json!({"total_token_usage": of(all), "last_token_usage": of(last)});
            json!({"timestamp": AT, "type": "event_msg",
                "payload": {"type": "token_count", "info": info}})
        };
        let all = [
            json!({"timestamp": AT, "type": "turn_context", "payload": {"model": "gpt"}}),
            json!({"timestamp": AT, "type": "event_msg",
                "payload": {"type": "token_count", "info": null}}),
            count(100, 100),
            count(100, 100),
            count(300, 200),
        ];
        let used = read(Provider::Codex, &all);
        assert_eq!(used.len(), 3);
        assert_eq!(used[0].key, used[1].key, "told again");
        assert_ne!(used[0].key, used[2].key);
        assert_eq!(used[2].tokens, tokens(100, 7, 100, 0));
        assert_eq!(used[2].model, "gpt");
    }

    /// As Antigravity 1.6.7 writes them.
    #[test]
    fn antigravity_says_it_with_each_answer() {
        let all = [
            json!({"step_index": 0, "type": "USER_INPUT", "created_at": AT, "content": "x"}),
            json!({"step_index": 1, "type": "PLANNER_RESPONSE", "created_at": AT, "model": "high",
                "input_tokens": 10, "cache_read_tokens": 50, "output_tokens": 4,
                "response_id": "a"}),
        ];
        let used = read(Provider::Antigravity, &all);
        assert_eq!(used.len(), 1);
        assert_eq!(used[0].tokens, tokens(10, 4, 50, 0));
        assert_eq!(
            (used[0].key.as_str(), used[0].model.as_str()),
            ("a", "high")
        );
    }

    /// Only the numbers are asked for: the file holds logins, too.
    #[test]
    fn opencode_keeps_a_sum_for_each_conversation() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("opencode.db");
        let db = rusqlite::Connection::open(&file).unwrap();
        db.execute_batch(
            r#"CREATE TABLE session_v2 (id TEXT, title TEXT, model TEXT, tokens_input INTEGER,
                tokens_output INTEGER, tokens_reasoning INTEGER, tokens_cache_read INTEGER,
                tokens_cache_write INTEGER, time_updated INTEGER);
             INSERT INTO session_v2 VALUES ('s1', 'gizli', '{"id":"big-pickle"}', 5, 6, 1, 7, 8, 99);
             INSERT INTO session_v2 VALUES ('s2', 'gizli', NULL, 0, 0, 0, 0, 0, 99);"#,
        )
        .unwrap();
        let used = crate::tools::opencode::totals_in(&file).unwrap();
        let first = Used {
            key: "s1".into(),
            at_ms: 99,
            model: "big-pickle".into(),
            tokens: tokens(5, 7, 7, 8),
        };
        assert_eq!(used, [first]);
        assert_eq!(
            crate::tools::opencode::totals_in(&home.path().join("x")),
            None
        );
    }

    #[test]
    fn records_are_found_below_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let deep = dir.path().join("ışık/one/subagents");
        std::fs::create_dir_all(&deep).unwrap();
        for file in [
            dir.path().join("a.jsonl"),
            deep.join("b.jsonl"),
            deep.join("c.txt"),
        ] {
            std::fs::write(file, "").unwrap();
        }
        assert_eq!(records_below(dir.path(), 4).len(), 2);
        assert_eq!(records_below(dir.path(), 1).len(), 1);
    }
}
