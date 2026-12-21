//! Calls to the relay's HTTP API (`identity-1`, `relay-1`). Used only after `weavr login`.

use serde::Deserialize;

/// HTTP methods for [`Remote::api`]; callers need no network crate of their own.
pub use reqwest::Method;
use serde_json::{Value, json};

#[derive(Debug)]
pub enum RemoteError {
    /// The credential is not (or no longer) valid: the device was removed or logged out.
    Unauthorized,
    Unreachable(String),
    Failed(u16, String),
}

#[derive(Debug, Deserialize)]
pub struct LoginStart {
    pub login_id: String,
    pub user_code: String,
    pub verification_uri: String,
    pub interval: u64,
    pub expires_in: u64,
}

pub struct Remote {
    base: String,
    http: reqwest::Client,
}

impl Remote {
    pub fn new(server: &str) -> Remote {
        Remote {
            base: server.trim_end_matches('/').to_owned(),
            http: reqwest::Client::new(),
        }
    }

    async fn send(&self, request: reqwest::RequestBuilder) -> Result<Value, RemoteError> {
        let reply = request
            .send()
            .await
            .map_err(|e| RemoteError::Unreachable(e.to_string()))?;
        let status = reply.status().as_u16();
        if status == 401 {
            return Err(RemoteError::Unauthorized);
        }
        let body: Value = if status == 204 {
            Value::Null
        } else {
            reply.json().await.unwrap_or(Value::Null)
        };
        if (200..300).contains(&status) {
            Ok(body)
        } else {
            let code = body
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("failed")
                .to_owned();
            Err(RemoteError::Failed(status, code))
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
    ) -> Result<LoginStart, RemoteError> {
        let body = json!({"device_name": device_name, "os": os, "dev_login": dev});
        let value = self
            .send(self.http.post(self.url("/api/login/start")).json(&body))
            .await?;
        serde_json::from_value(value).map_err(|e| RemoteError::Failed(200, e.to_string()))
    }

    pub async fn login_poll(&self, login_id: &str) -> Result<Value, RemoteError> {
        self.send(
            self.http
                .post(self.url("/api/login/poll"))
                .json(&json!({"login_id": login_id})),
        )
        .await
    }

    pub async fn me(&self, credential: &str) -> Result<Value, RemoteError> {
        self.send(self.http.get(self.url("/api/me")).bearer_auth(credential))
            .await
    }

    pub async fn devices(&self, credential: &str) -> Result<Vec<Value>, RemoteError> {
        let value = self
            .send(
                self.http
                    .get(self.url("/api/devices"))
                    .bearer_auth(credential),
            )
            .await?;
        Ok(value.as_array().cloned().unwrap_or_default())
    }

    pub async fn rename(&self, credential: &str, id: &str, name: &str) -> Result<(), RemoteError> {
        let request = self
            .http
            .patch(self.url(&format!("/api/devices/{id}")))
            .bearer_auth(credential)
            .json(&json!({"name": name}));
        self.send(request).await.map(|_| ())
    }

    pub async fn remove(&self, credential: &str, id: &str) -> Result<(), RemoteError> {
        self.send(
            self.http
                .delete(self.url(&format!("/api/devices/{id}")))
                .bearer_auth(credential),
        )
        .await
        .map(|_| ())
    }

    /// Any API call with this device's credential; `body` is sent as JSON unless null.
    pub async fn api(
        &self,
        method: reqwest::Method,
        path: &str,
        credential: &str,
        body: Value,
    ) -> Result<Value, RemoteError> {
        let mut request = self
            .http
            .request(method, self.url(path))
            .bearer_auth(credential);
        if !body.is_null() {
            request = request.json(&body);
        }
        self.send(request).await
    }

    pub async fn logout(&self, credential: &str) -> Result<(), RemoteError> {
        self.send(
            self.http
                .post(self.url("/api/logout"))
                .bearer_auth(credential),
        )
        .await
        .map(|_| ())
    }
}
