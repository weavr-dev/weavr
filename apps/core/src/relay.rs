//! Calls to the relay's HTTP API (`identity-1`, `relay-1`). Used only for and after a login.

use std::sync::LazyLock;
use std::time::Duration;

use serde::Deserialize;

/// HTTP methods for [`Relay::api`]; callers need no network crate of their own.
pub use reqwest::Method;
use serde_json::{Value, json};

use weavr_client::RELAY_LIMIT;

use crate::ipc::RelayError;

/// The relay did not say what came of a change: it may have been made.
const UNANSWERED: (u16, &str) = (504, "unanswered");

#[derive(Debug, Deserialize)]
pub struct LoginStart {
    pub login_id: String,
    pub user_code: String,
    pub verification_uri: String,
    pub interval: u64,
    pub expires_in: u64,
}

/// One for all calls, so that they share a connection.
static HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        // Shorter than the whole call: what never got through was not done either.
        .connect_timeout(RELAY_LIMIT / 2)
        // Well before a server closes it, or a change could meet a connection that just ended.
        .pool_idle_timeout(Duration::from_secs(10))
        .build()
        .unwrap_or_default()
});

pub struct Relay {
    base: String,
    http: reqwest::Client,
}

impl Relay {
    pub fn new(server: &str) -> Relay {
        Relay {
            base: server.trim_end_matches('/').to_owned(),
            http: HTTP.clone(),
        }
    }

    async fn send(&self, request: reqwest::RequestBuilder) -> Result<Value, RelayError> {
        let request = request.timeout(RELAY_LIMIT).build();
        let request = request.map_err(|e| RelayError::Unreachable(e.to_string()))?;
        let reads = request.method() == Method::GET;
        let failed = |e: reqwest::Error| {
            if reads || e.is_connect() {
                RelayError::Unreachable(e.to_string())
            } else {
                RelayError::Failed(UNANSWERED.0, UNANSWERED.1.into())
            }
        };
        let reply = self.http.execute(request).await.map_err(failed)?;
        let status = reply.status().as_u16();
        if status == 401 {
            return Err(RelayError::Unauthorized);
        }
        let body: Value = if status == 204 {
            Value::Null
        } else {
            match reply.json().await {
                Err(e) if e.is_timeout() => return Err(failed(e)),
                body => body.unwrap_or(Value::Null),
            }
        };
        if (200..300).contains(&status) {
            Ok(body)
        } else {
            let code = body
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("failed")
                .to_owned();
            Err(RelayError::Failed(status, code))
        }
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }

    pub async fn login_start(
        &self,
        device_name: &str,
        os: &str,
        dev: Option<&str>,
    ) -> Result<LoginStart, RelayError> {
        let body = json!({"device_name": device_name, "os": os, "dev_login": dev});
        let value = self
            .send(self.http.post(self.url("/api/login/start")).json(&body))
            .await?;
        serde_json::from_value(value).map_err(|e| RelayError::Failed(200, e.to_string()))
    }

    pub async fn login_poll(&self, login_id: &str) -> Result<Value, RelayError> {
        self.send(
            self.http
                .post(self.url("/api/login/poll"))
                .json(&json!({"login_id": login_id})),
        )
        .await
    }

    /// Any API call with this device's credential; `body` is sent as JSON unless null.
    pub async fn api(
        &self,
        method: reqwest::Method,
        path: &str,
        credential: &str,
        body: Value,
    ) -> Result<Value, RelayError> {
        let mut request = self
            .http
            .request(method, self.url(path))
            .bearer_auth(credential);
        if !body.is_null() {
            request = request.json(&body);
        }
        self.send(request).await
    }
}
