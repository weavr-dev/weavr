//! The logged-in account at its relay: what every request about devices, teams and shared
//! sessions goes through. The credential stays in here.

use serde_json::Value;

use crate::account::{self, Account};
use crate::credentials;
use crate::ipc::{RelayError, Response};
use crate::paths::StatePaths;
use crate::relay::{Method, Relay};

pub struct Desk {
    pub account: Account,
    credential: String,
    relay: Relay,
}

/// A refusal with its stable code (WR-CODE-17); the surface words it.
pub fn refusal(code: &str) -> Response {
    Response::Error { code: code.into() }
}

/// What the relay said instead of doing it, passed on.
pub fn relay_refused(error: RelayError) -> Response {
    Response::RelayRefused { error }
}

/// `id` as part of an address, if it has an id's characters only. Otherwise the relay has
/// nothing under it, and is not asked.
pub fn id_in_url(id: &str) -> Result<&str, Response> {
    let ok = !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'));
    if ok {
        Ok(id)
    } else {
        Err(relay_refused(RelayError::Failed(404, "not_found".into())))
    }
}

impl Desk {
    pub fn open(paths: &StatePaths) -> Result<Desk, Response> {
        let account = account::load(paths).ok_or_else(|| refusal("not_logged_in"))?;
        let credential =
            credentials::credential(&account).ok_or_else(|| refusal("credential_missing"))?;
        let relay = Relay::new(&account.server);
        Ok(Desk {
            account,
            credential,
            relay,
        })
    }

    /// The relay's own answer, for who has something to do about a refusal.
    pub async fn try_call(
        &self,
        method: Method,
        path: &str,
        body: Value,
    ) -> Result<Value, RelayError> {
        self.relay.api(method, path, &self.credential, body).await
    }

    pub async fn call(&self, method: Method, path: &str, body: Value) -> Result<Value, Response> {
        self.try_call(method, path, body)
            .await
            .map_err(relay_refused)
    }

    pub async fn get(&self, path: &str) -> Result<Value, Response> {
        self.call(Method::GET, path, Value::Null).await
    }

    /// A list every relay that has the feature answers with, even an empty one: 404 means that
    /// the relay is from before it.
    pub async fn list(&self, path: &str) -> Result<Value, Response> {
        match self.try_call(Method::GET, path, Value::Null).await {
            Err(RelayError::Failed(404, _)) => Err(refusal("server_unsupported")),
            reply => reply.map_err(relay_refused),
        }
    }
}

/// A field of a relay's answer; empty if it is missing.
pub fn text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_id_becomes_part_of_an_address() {
        for good in ["team_0a1b", "acc_1", "inv-2"] {
            assert_eq!(id_in_url(good), Ok(good));
        }
        let long = "a".repeat(65);
        for bad in ["", "a/b", "..", "a?b=c", "a b", "ş", "%2e%2e", &long] {
            assert!(id_in_url(bad).is_err(), "{bad:?}");
        }
    }
}
