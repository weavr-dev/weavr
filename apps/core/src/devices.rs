//! The computers of this account (`identity-1`).

use serde_json::{Value, json};

use crate::credentials;
use crate::desk::{Desk, id_in_url, text};
use crate::ipc::{Response, refusal};
use crate::paths::StatePaths;
use crate::relay::Method;

type Reply = Result<Response, Response>;

/// Whether the relay still knows this computer.
pub async fn check(paths: &StatePaths) -> Reply {
    let value = Desk::open(paths)?.get("/api/me").await?;
    Ok(Response::Json { value })
}

async fn all(desk: &Desk) -> Result<Vec<Value>, Response> {
    let list = desk.get("/api/devices").await?;
    Ok(list.as_array().cloned().unwrap_or_default())
}

pub async fn list(paths: &StatePaths) -> Reply {
    let value = Value::Array(all(&Desk::open(paths)?).await?);
    Ok(Response::Json { value })
}

/// The device named or identified by `wanted` (case-insensitive name, or id).
fn pick(list: Vec<Value>, wanted: &str) -> Result<Value, Response> {
    let lower = wanted.to_lowercase();
    let mut found = list
        .into_iter()
        .filter(|d| text(d, "id") == wanted || text(d, "name").to_lowercase() == lower);
    match (found.next(), found.next()) {
        (Some(one), None) => Ok(one),
        (None, _) => Err(refusal("device_not_found")),
        _ => Err(refusal("device_ambiguous")),
    }
}

pub async fn find(paths: &StatePaths, wanted: &str) -> Reply {
    let value = pick(all(&Desk::open(paths)?).await?, wanted)?;
    Ok(Response::Json { value })
}

pub async fn rename(paths: &StatePaths, id: &str, name: &str) -> Reply {
    let desk = Desk::open(paths)?;
    let path = format!("/api/devices/{}", id_in_url(id)?);
    desk.call(Method::PATCH, &path, json!({"name": name}))
        .await?;
    if id == desk.account.device_id {
        credentials::change(paths, &desk.account, |a| {
            name.clone_into(&mut a.device_name)
        })
        .map_err(not_saved)?;
    }
    Ok(Response::Saved)
}

/// Takes a computer out of the account; `true` when it was this one, which then has to leave.
pub async fn remove(paths: &StatePaths, id: &str) -> Result<bool, Response> {
    let desk = Desk::open(paths)?;
    let path = format!("/api/devices/{}", id_in_url(id)?);
    desk.call(Method::DELETE, &path, Value::Null).await?;
    Ok(id == desk.account.device_id)
}

/// The change was made at the relay, but could not be written down here.
pub fn not_saved(e: std::io::Error) -> Response {
    tracing::warn!(kind = ?e.kind(), "the account could not be saved");
    refusal(&format!("account_not_saved: {e}"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_device_is_found_by_name_or_id_and_never_guessed() {
        let list = || {
            vec![
                json!({"id": "dev_1", "name": "Masaustu"}),
                json!({"id": "dev_2", "name": "Dizustu"}),
                json!({"id": "dev_3", "name": "dizustu"}),
            ]
        };
        assert_eq!(text(&pick(list(), "masaustu").unwrap(), "id"), "dev_1");
        assert_eq!(text(&pick(list(), "dev_3").unwrap(), "id"), "dev_3");
        assert_eq!(pick(list(), "Dizustu"), Err(refusal("device_ambiguous")));
        assert_eq!(pick(list(), "Kasa"), Err(refusal("device_not_found")));
    }
}
