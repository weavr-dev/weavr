//! A relay that knows logins and nothing else, for the unit tests of the service.

use std::sync::{Arc, Mutex};

use axum::http::{HeaderMap, StatusCode};
use axum::routing::{any, post};
use axum::{Json, Router};
use serde_json::{Value, json};

/// What the relay will say, and what it was told.
pub struct Said {
    /// To whoever asks whether a login was confirmed.
    pub confirmed: Value,
    pub logout: StatusCode,
    pub asked: usize,
    /// The credentials that logged out.
    pub left: Vec<String>,
}

/// Its address. No link comes about.
pub async fn relay(said: &Arc<Mutex<Said>>) -> String {
    let (polled, told) = (Arc::clone(said), Arc::clone(said));
    let start = || async {
        Json(
            json!({"login_id": "l", "user_code": "AB-12", "interval": 0, "expires_in": 600,
            "verification_uri": "https://github.com/login/device"}),
        )
    };
    let poll = move || async move {
        let mut said = polled.lock().unwrap();
        said.asked += 1;
        Json(said.confirmed.clone())
    };
    let logout = move |headers: HeaderMap| async move {
        let mut said = told.lock().unwrap();
        let bearer = headers["authorization"].to_str().unwrap();
        said.left.push(bearer.replace("Bearer ", ""));
        said.logout
    };
    let routes = Router::new()
        .route("/api/login/start", post(start))
        .route("/api/login/poll", post(poll))
        .route("/api/logout", post(logout))
        .fallback(any(|| async { StatusCode::SERVICE_UNAVAILABLE }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, routes).await });
    address
}
