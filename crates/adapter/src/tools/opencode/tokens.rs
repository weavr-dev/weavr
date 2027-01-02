//! What OpenCode used, as its database says it. Tried with 2.7.0 on 2027-01-02. The same file holds
//! logins: nothing but these columns is asked for.

use std::path::Path;

use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use weavr_types::Tokens;

use crate::tokens::{Counts, Used};

pub(super) const COUNTS: Counts = Counts::Totals(|home| totals_in(&super::database(home)));

const COLUMNS: &str = "SELECT id, time_updated, model, tokens_input,
    tokens_output + tokens_reasoning, tokens_cache_read, tokens_cache_write FROM session_v2";

pub(crate) fn totals_in(db: &Path) -> Option<Vec<Used>> {
    let db = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let mut all = db.prepare(COLUMNS).ok()?;
    let rows = all.query_map((), |row| {
        let number = |at: usize| -> rusqlite::Result<u64> {
            let number: Option<i64> = row.get(at)?;
            Ok(u64::try_from(number.unwrap_or_default()).unwrap_or_default())
        };
        let model: Option<String> = row.get(2)?;
        let model = model.and_then(|text| serde_json::from_str::<Value>(&text).ok());
        let model = model.as_ref().and_then(|model| model["id"].as_str());
        Ok(Used {
            key: row.get(0)?,
            at_ms: row.get(1)?,
            model: model.unwrap_or_default().to_owned(),
            tokens: Tokens {
                input: number(3)?,
                output: number(4)?,
                cache_read: number(5)?,
                cache_written: number(6)?,
            },
        })
    });
    let used = rows.ok()?.collect::<Result<Vec<Used>, _>>().ok()?;
    Some(
        used.into_iter()
            .filter(|one| !one.tokens.is_none())
            .collect(),
    )
}
